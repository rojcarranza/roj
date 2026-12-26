//! Stopping a command Roj started together with everything it started, when it runs too long or
//! when Roj itself is told to stop.

use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::sync::atomic::Ordering::SeqCst;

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
