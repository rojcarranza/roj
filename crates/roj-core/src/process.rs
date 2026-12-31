//! Stopping a command Roj started together with everything it started, when it runs too long or
//! when Roj itself is told to stop.

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
#[cfg(unix)]
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Gives the command its own process group, so `kill_tree` reaches what it starts.
pub(crate) fn own_group(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(not(unix))]
    let _ = command;
}

/// Stops the command and everything it started: grandchildren would otherwise outlive a
/// timeout and keep writing.
pub(crate) fn kill_tree(child: &mut Child) {
    let pid = child.id().to_string();
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

/// Holds back the signals that end Roj while it runs a command in a group of its own: by
/// default Roj would end at once and leave that group running. Once dropped, they end Roj as
/// before.
pub(crate) struct StopSignals(());

/// One pair of flags and handlers for the whole program, never unregistered: `signal-hook`
/// leaves a signal ignored after that, and `roj mcp` would outlive its host.
#[cfg(unix)]
struct Held {
    /// No command is running, so a signal ends Roj by its default action.
    idle: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The number of the signal that came while one ran, or zero.
    came: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(unix)]
static HELD: std::sync::LazyLock<Held> = std::sync::LazyLock::new(|| {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::sync::Arc;
    let held = Held {
        idle: Arc::new(true.into()),
        came: Arc::new(0.into()),
    };
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        let number = usize::try_from(signal).unwrap_or_default();
        // Noted first and acted on second, and `let_go` in the other order, so a signal that
        // comes just then is seen by one of the two.
        let _ = signal_hook::flag::register_usize(signal, Arc::clone(&held.came), number);
        let _ = signal_hook::flag::register_conditional_default(signal, Arc::clone(&held.idle));
    }
    held
});

#[cfg(unix)]
impl StopSignals {
    /// Call it before the command starts, so no signal falls between the two.
    pub(crate) fn hold() -> Self {
        HELD.came.store(0, SeqCst);
        HELD.idle.store(false, SeqCst);
        Self(())
    }

    /// Whether one came: stop the command.
    #[allow(clippy::unused_self, reason = "only a holder may ask")]
    pub(crate) fn came(&self) -> bool {
        HELD.came.load(SeqCst) != 0
    }

    /// Lets go, and ends Roj now by the signal that came, if one did.
    pub(crate) fn let_go(self) {
        drop(self);
        let came = i32::try_from(HELD.came.load(SeqCst)).unwrap_or_default();
        if came != 0 {
            let _ = signal_hook::low_level::emulate_default_handler(came);
        }
    }
}

#[cfg(unix)]
impl Drop for StopSignals {
    fn drop(&mut self) {
        HELD.idle.store(true, SeqCst);
    }
}

/// Windows has no signal handling here: a timeout still stops the command's process tree.
#[cfg(not(unix))]
impl StopSignals {
    pub(crate) fn hold() -> Self {
        Self(())
    }

    #[allow(clippy::unused_self, reason = "same call as the unix version")]
    pub(crate) fn came(&self) -> bool {
        false
    }

    #[allow(clippy::unused_self, reason = "same call as the unix version")]
    pub(crate) fn let_go(self) {}
}

/// `None` when the command had to be stopped, with everything it started.
pub(crate) fn wait_by(
    mut child: Child,
    signals: &StopSignals,
    deadline: Instant,
) -> std::io::Result<Option<ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if signals.came() || Instant::now() >= deadline || time_is_up() {
            kill_tree(&mut child);
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Lets a test say that a command's time is up, without waiting for it: once the file
/// `ROJ_TEST_TIME_IS_UP` names is there. It is taken away, so that it ends one command. Not in
/// release builds.
#[cfg(debug_assertions)]
fn time_is_up() -> bool {
    std::env::var_os("ROJ_TEST_TIME_IS_UP").is_some_and(|file| std::fs::remove_file(file).is_ok())
}

#[cfg(not(debug_assertions))]
fn time_is_up() -> bool {
    false
}

/// A command whose answer is read from pipes and written nowhere.
pub(crate) struct Asked {
    child: Child,
    signals: StopSignals,
    out: Receiver<Vec<u8>>,
    err: Receiver<Vec<u8>>,
}

/// Starts a command in a group of its own, with nothing on its standard input.
pub(crate) fn ask(command: &mut Command) -> std::io::Result<Asked> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_group(command);
    let signals = StopSignals::hold();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            signals.let_go();
            return Err(e);
        }
    };
    Ok(Asked {
        out: drained(child.stdout.take()),
        err: drained(child.stderr.take()),
        child,
        signals,
    })
}

impl Asked {
    /// What the command printed, or `None` when it was stopped at the deadline. Told to stop
    /// meanwhile, Roj stops it and ends.
    pub(crate) fn answer_by(self, deadline: Instant) -> std::io::Result<Option<Output>> {
        let ended = wait_by(self.child, &self.signals, deadline);
        self.signals.let_go();
        let Some(status) = ended? else {
            return Ok(None);
        };
        // A helper the command left behind can hold a pipe open after its end.
        let rest = |pipe: Receiver<Vec<u8>>| {
            pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        };
        Ok(match (rest(self.out), rest(self.err)) {
            (Ok(stdout), Ok(stderr)) => Some(Output {
                status,
                stdout,
                stderr,
            }),
            _ => None,
        })
    }
}

/// Reads a pipe to its end on a thread of its own, so a long answer never stalls the command.
fn drained(pipe: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut all);
        }
        let _ = send.send(all);
    });
    receive
}
