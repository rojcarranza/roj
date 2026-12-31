//! `roj run`: starts a registered tool, after three checks, with the arguments as given and
//! no shell in between (architecture, "Running a tool"; ADR-0017). The tool's output and exit
//! code pass through unchanged; Roj keeps a capped copy in the run's ledger and one tools
//! entry per tool in the run's journal line.

use crate::again;
use crate::allow::{AllowList, Allowed};
use crate::atomic_file::{self, Scratch};
use crate::clock;
use crate::commands::load::KINDS;
use crate::error::{Error, Kind, Result};
use crate::infinitary;
use crate::journal::{self, Journal, Line, ToolUse};
use crate::ledger::{self, Ledger, RunState, StepState};
use crate::lookup;
use crate::paths::display;
use crate::profile::{self, Memory};
use crate::registry::{Ctx, short};
use crate::tickets::TICKET;
use crate::tool::{self, ToolInfo, ToolKind};
use serde::Serialize;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

/// Where the tool's standard input comes from. A host that talks to Roj over its own standard
/// input, as `roj mcp` does, gives the tool none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Inherit,
    Null,
}

pub struct RunArgs {
    /// The registered name, or the tool's own part of `source/tool` when that is unambiguous.
    pub tool: String,
    /// Passed on exactly as given.
    pub args: Vec<OsString>,
    /// The run to record this call in; a ledger's id is also its run's id.
    pub run: Option<String>,
    /// The plan step this call belongs to, when the tool has several.
    pub step: Option<usize>,
    pub host: Option<String>,
    pub input: Input,
    /// The caller is a host with no terminal: no yes can be recorded there, so a tool or a
    /// step that acts outside this machine is refused.
    pub no_terminal: bool,
}

/// Where the tool's bytes go. The core never prints; the program decides.
pub trait Sink: Send {
    fn stdout(&mut self, bytes: &[u8]);
    fn stderr(&mut self, bytes: &[u8]);
}

#[derive(Debug, Serialize)]
pub struct RunResult {
    pub tool: String,
    /// The tool's own exit code; 128 plus the signal when a signal ended it.
    pub exit_code: i32,
    pub run: Option<String>,
    /// The plan step whose proof holds the capped copy of the output.
    pub ledger_step: Option<usize>,
    /// Why the record could not be written; the tool had already run, so this never changes
    /// the exit code.
    pub record_error: Option<String>,
}

/// The newest bytes of the tool's output, at most the ledger's cap.
struct Tail {
    bytes: Vec<u8>,
}

impl Tail {
    const KEEP: usize = ledger::PROOF_CAP;

    fn push(&mut self, chunk: &[u8]) {
        self.bytes.extend_from_slice(chunk);
        if self.bytes.len() > 2 * Self::KEEP {
            let cut = self.bytes.len() - Self::KEEP;
            self.bytes.drain(..cut);
        }
    }
}

pub fn run(ctx: &Ctx, args: &RunArgs, sink: &mut dyn Sink) -> Result<RunResult> {
    let tools = tool::all_tools(ctx)?;
    let t = tool::find_tool(&tools, &args.tool).map_err(|mut e| {
        if e.kind == Kind::NotFound {
            e.kind = Kind::NotRegistered;
        }
        e
    })?;
    let program = ready(ctx, t)?;
    let led = match &args.run {
        Some(id) => ledger::find_ledger(ctx, id)?,
        None => None,
    };
    may_start(led.as_ref(), t, args)?;
    let own = match &args.run {
        Some(id) => Some(own_run(ctx, id, led.as_ref(), args.host.as_deref())?),
        None => None,
    };

    let mut command = Command::new(&program);
    // Held until the tool ends: the private copy is deleted with it.
    let copy;
    if t.kind == ToolKind::Script {
        copy = private_copy(ctx, t)?;
        command.arg(display(&copy.script));
        command.args(t.run.iter().skip(2));
    }
    command.args(&args.args);
    command.stdin(match args.input {
        Input::Inherit => Stdio::inherit(),
        Input::Null => Stdio::null(),
    });
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let (child, opened) = match &led {
        Some(seen) => start_as_planned(&mut command, &seen.path, t, args)?,
        None => (start(&mut command, &t.program)?, None),
    };
    let mut tail = Tail { bytes: Vec::new() };
    let exit_code = pass_on(child, &t.program, sink, &mut tail)?;

    let output = String::from_utf8_lossy(&tail.bytes).into_owned();
    let opened = opened.as_ref().map(|(n, step)| (*n, step));
    let record = record(ctx, args, own, t, exit_code, opened, &output);
    let (run_id, ledger_step, record_error) = match record {
        Ok((run_id, saved)) => (args.run.is_some().then_some(run_id), saved, None),
        Err(e) => (None, None, Some(e.message)),
    };
    Ok(RunResult {
        tool: t.name.clone(),
        exit_code,
        run: run_id,
        ledger_step,
        record_error,
    })
}

/// A script copied into a folder only this run uses, where the script started is the script
/// checked.
struct PrivateCopy {
    script: std::path::PathBuf,
    // Declared before the folder so the lock is released first; a folder that holds an open
    // file cannot be removed on Windows.
    _lock: std::fs::File,
    _scratch: Scratch,
}

/// Names a run's private folders in `data/tmp`; each holds `RUN_LOCK`.
const COPY_FOLDER: &str = "tool-run";
const RUN_LOCK: &str = "run.lock";

/// Removes the private folders of runs that were killed: the folder is removed on a normal
/// end, but a signal or a kill ends the program with no chance to clean up. The operating
/// system frees a run's lock whenever it ends, so a lock this command can take belongs to a
/// run that is gone, and one it cannot take belongs to a run still going.
fn sweep_dead_copies(data: &std::path::Path) {
    let tmp = data.join("tmp");
    let Ok(entries) = std::fs::read_dir(&tmp) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(COPY_FOLDER) {
            continue;
        }
        let Ok(file) = atomic_file::open_existing_lock_file(&entry.path().join(RUN_LOCK)) else {
            continue;
        };
        // An empty lock file is a run that has created it but not yet locked it and marked it.
        let dead = file.try_lock().is_ok() && file.metadata().is_ok_and(|m| m.len() > 0);
        drop(file);
        if dead {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    // Fails, and stays, while any other command still has a folder there.
    let _ = std::fs::remove_dir(&tmp);
}

/// Copies the stored entry and script into a private folder, hashes that copy and starts
/// nothing unless the copy is the version the lock names and the allow list allows. Starting
/// the stored path after hashing it would let an update or an edit in between run a version
/// nobody allowed, because the interpreter opens the path after the check, not the bytes
/// that were checked.
fn private_copy(ctx: &Ctx, t: &ToolInfo) -> Result<PrivateCopy> {
    let missing = || Error::new(Kind::State, format!("{} has no stored script", t.name));
    let (Some(dir), Some(path), Some(script), Some(locked)) =
        (&t.dir, &t.path, t.script_rel(), &t.hash)
    else {
        return Err(missing());
    };
    sweep_dead_copies(&ctx.dirs.data);
    let scratch = Scratch::new(&ctx.dirs.data, COPY_FOLDER)?;
    let lock_path = scratch.path().join(RUN_LOCK);
    let lock = atomic_file::create_lock_file(&lock_path)?;
    lock.lock()
        .map_err(|e| Error::io(display(&lock_path), &e))?;
    // Marks the lock as taken by a run, so a sweep that finds the file before the lock is
    // held does not mistake the run for a dead one.
    (&lock)
        .write_all(b"1")
        .map_err(|e| Error::io(display(&lock_path), &e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        atomic_file::set_permissions(scratch.path(), std::fs::Permissions::from_mode(0o700))?;
    }
    tool::pause_for_test("ROJ_TEST_PAUSE_BEFORE_COPY", "before the copy");
    for part in [path.as_str(), script] {
        let target = scratch.path().join(part);
        if let Some(parent) = target.parent() {
            atomic_file::create_dir_all(parent)?;
        }
        atomic_file::write(&target, atomic_file::read(dir.join(part))?)?;
    }
    let hash = tool::hash(scratch.path(), path, Some(script))?;
    if &hash != locked {
        return Err(Error::new(
            Kind::State,
            format!(
                "the stored copy of {} changed while it was starting and differs from the version the lock names",
                t.name
            ),
        )
        .next("run it again"));
    }
    let allow = AllowList::load(&ctx.dirs)?;
    let state = allow.check(&t.name, &hash);
    if state != Allowed::Allowed {
        return Err(not_allowed(t, state));
    }
    Ok(PrivateCopy {
        script: scratch.path().join(script),
        _lock: lock,
        _scratch: scratch,
    })
}

/// The refusal of a script that is new or changed since its allow.
fn not_allowed(t: &ToolInfo, state: Allowed) -> Error {
    let at = t.commit.as_deref().map(short).unwrap_or_default();
    let what = if state == Allowed::Changed {
        format!("script {} changed since the version you allowed", t.name)
    } else {
        format!("script {} is new at {at} and was never allowed", t.name)
    };
    Error::new(Kind::Refused, what).next(format!(
        "roj show {0}, read the script, then roj tool allow {0} --version <the version roj show prints>",
        t.name
    ))
}

/// The program to start, once the tool can run at all: found on the path, stored as the lock
/// names it and, for a script, allowed at this exact version. This comes before the yes check:
/// no yes may start a copy that is not the locked version, and the refusal names that copy.
pub(crate) fn ready(ctx: &Ctx, t: &ToolInfo) -> Result<std::path::PathBuf> {
    if !t.stored {
        let gone = Error::new(
            Kind::State,
            format!(
                "the stored copy of {} is missing or differs from the version the lock names",
                t.name
            ),
        );
        return Err(match &t.registered {
            Some(source) => gone.next(again::for_tool(ctx, t.scope, source)),
            None => gone,
        });
    }
    if t.kind == ToolKind::Script
        && let Some(state) = t.allowed
        && state != Allowed::Allowed
    {
        return Err(not_allowed(t, state));
    }
    t.found.clone().ok_or_else(|| {
        let next = t.install.as_ref().map_or_else(
            || format!("install {} so it is on the path", t.program),
            |hint| format!("install it: {hint}"),
        );
        Error::new(
            Kind::Io,
            format!(
                "{} is registered but {} is not on the path",
                t.name, t.program
            ),
        )
        .next(next)
    })
}

/// The plan step this call belongs to, once nothing in the plan holds the tool back.
fn may_start(led: Option<&Ledger>, t: &ToolInfo, args: &RunArgs) -> Result<Option<usize>> {
    let step = match led {
        Some(l) => pick_step(l, t, args.step)?,
        None => None,
    };
    let at = led.zip(step);
    if let Some((l, n)) = at
        && l.steps[n - 1].job == TICKET
    {
        return Err(only_reads(l, n));
    }
    // The plan's mark counts as much as the tool's own: the person said yes to the plan, and
    // the tool may have been registered without it.
    if t.outside || at.is_some_and(|(l, n)| l.steps[n - 1].outside) {
        require_yes(t, led, step, args.no_terminal)?;
    }
    if let Some((l, n)) = at
        && l.steps[n - 1].job == lookup::KNOWN_FIX
    {
        under_way(l, n)?;
    }
    Ok(step)
}

/// A yes to read tickets starts nothing but the two reads: jira-cli can also write.
fn only_reads(led: &Ledger, n: usize) -> Error {
    Error::new(
        Kind::Refused,
        format!("step {n} ({TICKET}) only reads tickets, so roj run starts nothing for it"),
    )
    .next(format!(
        "roj ticket read <KEY> --run {0}, or roj ticket sprint --run {0}",
        led.id
    ))
}

/// Starts the tool under the plan as it stands at that moment. The plan was read a while ago,
/// before the script was copied, and may have been changed or stopped since; under the ledger's
/// lock it is read again, and nobody changes it before the tool has started. The lock is let go
/// then, because the tool may run for hours and may itself be what changes the run.
fn start_as_planned(
    command: &mut Command,
    path: &std::path::Path,
    t: &ToolInfo,
    args: &RunArgs,
) -> Result<(Child, Option<(usize, ledger::Step)>)> {
    let _unchanged = Ledger::lock(path)?;
    let led = Ledger::load(path)?;
    let step = may_start(Some(&led), t, args)?;
    let child = start(command, &t.program)?;
    Ok((child, step.map(|n| (n, led.steps[n - 1].clone()))))
}

/// The plan step this call belongs to: the one `--step` names, else the first step of the run
/// that uses the tool and is not finished, else the last one that does.
fn pick_step(led: &Ledger, t: &ToolInfo, wanted: Option<usize>) -> Result<Option<usize>> {
    let names = |s: &ledger::Step, name: &str| s.tool.as_deref() == Some(name);
    // A plan made by an older Roj may hold a collection's tool by its short name. Such a step
    // still counts, so that its mark holds the tool back; `require_yes` takes no yes from it.
    let exact = led.steps.iter().any(|s| names(s, &t.name));
    let uses = |s: &ledger::Step| names(s, &t.name) || (!exact && names(s, t.short()));
    if let Some(n) = wanted {
        return match led.steps.get(n.wrapping_sub(1)) {
            Some(s) if uses(s) => Ok(Some(n)),
            Some(_) => Err(Error::new(
                Kind::Refused,
                format!("step {n} of run {} does not use {}", led.id, t.name),
            )
            .next(format!("roj ledger show {}", led.id))),
            None => Err(Error::new(
                Kind::NotFound,
                format!("the plan has steps 1 to {}, not {n}", led.steps.len()),
            )),
        };
    }
    let open = led
        .steps
        .iter()
        .position(|s| uses(s) && !s.state.finished());
    let last = led.steps.iter().rposition(uses);
    Ok(open.or(last).map(|i| i + 1))
}

/// The tool of a search or a read starts only while its step is running: one that ended or was
/// skipped is not done again, and nothing would be kept of it.
pub(crate) fn under_way(led: &Ledger, n: usize) -> Result<()> {
    let step = &led.steps[n - 1];
    if step.state == StepState::Running {
        return Ok(());
    }
    Err(Error::new(
        Kind::State,
        format!(
            "step {n} ({}) is {}, and its tool starts only while it is running",
            step.job,
            step.state.name()
        ),
    )
    .next(if step.state.finished() {
        format!("roj ledger show {} names the next step", led.id)
    } else {
        format!("roj ledger step {} {n} --state running", led.id)
    }))
}

/// The third check: a tool or a step that acts outside this machine runs only inside a plan
/// whose yes covers its step.
pub(crate) fn require_yes(
    t: &ToolInfo,
    led: Option<&Ledger>,
    step: Option<usize>,
    no_terminal: bool,
) -> Result<()> {
    let refuse = |why: String, next: String| Err(Error::new(Kind::Refused, why).next(next));
    let what = match led.zip(step) {
        Some((l, n)) if !t.outside => {
            format!(
                "step {n} ({}) acts outside this machine",
                l.steps[n - 1].job
            )
        }
        _ => format!("{} acts outside this machine", t.name),
    };
    if no_terminal {
        return refuse(
            format!("{what}, and a host with no terminal cannot record a yes"),
            "run it from an agent that has a terminal, after the plan has the user's yes".into(),
        );
    }
    let (Some(led), Some(n)) = (led, step) else {
        return refuse(
            format!("{what}, and the plan has no step for it"),
            "show the plan with a step for this tool, wait for a yes, then roj ledger approve and roj run --run <id>".into(),
        );
    };
    let id = &led.id;
    if led.state.closed() || led.state == RunState::Planned || !led.run_approved() {
        return refuse(
            format!("{what}, and the plan has no yes"),
            format!(
                "show the plan and wait for a yes, then roj ledger approve {id} --rev {}",
                led.revision
            ),
        );
    }
    if let Some(m) = led.step_without_yes()
        && m <= n
    {
        return refuse(
            format!("{what}, and step {m} was added or changed after the yes"),
            format!(
                "show the changed plan, wait for a yes, then roj ledger approve {id} --rev {}",
                led.revision
            ),
        );
    }
    if let Some(named) = led.steps[n - 1].tool.as_deref()
        && named != t.name
    {
        return refuse(
            format!(
                "{what}, and step {n} of the plan names {named}, not {}",
                t.name
            ),
            format!(
                "revise the plan so step {n} names {}, then roj ledger show {id}",
                t.name
            ),
        );
    }
    if !led.steps[n - 1].outside {
        return refuse(
            format!("{what}, and step {n} of the plan is not marked as acting outside it"),
            format!("revise the plan so step {n} is outside, then roj ledger show {id}"),
        );
    }
    if !led.step_approved(n) {
        return refuse(
            format!("{what}, and step {n} has no yes of its own"),
            format!(
                "show the plan, wait for a yes, then roj ledger approve {id} --rev {} --step {n}",
                led.revision
            ),
        );
    }
    Ok(())
}

/// Where a run named with `--run` is recorded. Settled before the tool starts, so a mistyped id
/// or a run this journal does not take never costs a run of the tool, and settings that change
/// while the tool runs do not move the record.
pub(crate) struct OwnRun {
    memory: Memory,
    /// The line of a run that has a ledger and no journal line yet.
    first: Option<Line>,
}

pub(crate) fn own_run(
    ctx: &Ctx,
    id: &str,
    led: Option<&Ledger>,
    host: Option<&str>,
) -> Result<OwnRun> {
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    if let Some(led) = led {
        let first = Some(led.first_line(ctx, &memory, host)?);
        return Ok(OwnRun { memory, first });
    }
    let journal = Journal::open(ctx, &memory)?;
    if journal.read()?.runs.iter().any(|r| r.latest.id == id) {
        return Ok(OwnRun {
            memory,
            first: None,
        });
    }
    Err(Error::new(
        Kind::NotFound,
        format!(
            "no run {id} in the {} journal of this machine",
            memory.profile
        ),
    )
    .next("roj load <skill> starts a run and prints its id"))
}

fn start(command: &mut Command, name: &str) -> Result<Child> {
    command.spawn().map_err(|e| {
        Error::new(Kind::Io, format!("could not start {name}: {e}"))
            .next("check that the program runs by itself, then try again")
    })
}

/// Passes the tool's two streams on as they arrive and waits for its end. Both are drained to
/// the end whatever the sink does with them, so a closed pipe never stalls the tool.
fn pass_on(mut child: Child, name: &str, sink: &mut dyn Sink, tail: &mut Tail) -> Result<i32> {
    let streams = (child.stdout.take(), child.stderr.take());
    let shared = Mutex::new((sink, tail));
    std::thread::scope(|scope| {
        let pump = |pipe: Option<Box<dyn std::io::Read + Send>>, is_err: bool| {
            let shared = &shared;
            move || {
                let Some(mut pipe) = pipe else { return };
                let mut buf = vec![0u8; 16 * 1024];
                while let Ok(n) = pipe.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let Ok(mut guard) = shared.lock() else { break };
                    let (sink, tail) = &mut *guard;
                    if is_err {
                        sink.stderr(&buf[..n]);
                    } else {
                        sink.stdout(&buf[..n]);
                    }
                    tail.push(&buf[..n]);
                }
            }
        };
        let out: Option<Box<dyn std::io::Read + Send>> = streams.0.map(|p| Box::new(p) as _);
        let err: Option<Box<dyn std::io::Read + Send>> = streams.1.map(|p| Box::new(p) as _);
        scope.spawn(pump(out, false));
        scope.spawn(pump(err, true));
    });
    let status = child
        .wait()
        .map_err(|e| Error::io(format!("waiting for {name}"), &e))?;
    Ok(exit_code(status))
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    status.code().unwrap_or(1)
}

/// Counts one start of `tool` in the run's journal line, and returns the run's id. A call with no
/// run of its own gets a line of its own.
pub(crate) fn count(
    ctx: &Ctx,
    own: OwnRun,
    run: Option<&str>,
    host: Option<&str>,
    tool: &str,
    ended_well: bool,
) -> Result<String> {
    let OwnRun { memory, first } = own;
    let line = Journal::open(ctx, &memory)?.append(run, |previous| {
        let mut line = if let Some(prev) = previous {
            let mut next = prev.clone();
            next.seq += 1;
            next
        } else if let Some(first) = first {
            first
        } else {
            Line {
                id: clock::new_id(),
                seq: 1,
                t: String::new(),
                project: journal::project_id(ctx),
                host: infinitary::resolve_host(host),
                profile: memory.profile.clone(),
                kind: KINDS[8].into(),
                need: String::new(),
                playbook: None,
                mode: "direct".into(),
                skills: Vec::new(),
                tools: Vec::new(),
                // A call with no run of its own is a whole run.
                outcome: if ended_well { "done" } else { "partial" }.into(),
                lookup: None,
                wiki: None,
                note: None,
            }
        };
        line.t = clock::now();
        match line.tools.iter_mut().find(|u| u.name == tool) {
            Some(u) => u.count += 1,
            None => line.tools.push(ToolUse {
                name: tool.to_string(),
                count: 1,
            }),
        }
        Ok(line)
    })?;
    Ok(line.id)
}

/// The ledger's capped copy and the journal's count. Returns the run's id and the step that
/// holds the copy.
fn record(
    ctx: &Ctx,
    args: &RunArgs,
    own: Option<OwnRun>,
    t: &ToolInfo,
    exit_code: i32,
    opened: Option<(usize, &ledger::Step)>,
    output: &str,
) -> Result<(String, Option<usize>)> {
    let (memory, first) = match own {
        Some(own) => (own.memory, own.first),
        None => (profile::memory(ctx, &profile::current(ctx)?)?, None),
    };
    let planned = match &args.run {
        Some(id) => ledger::find_ledger(ctx, id)?,
        None => None,
    };
    let own = OwnRun { memory, first };
    let (run, host) = (args.run.as_deref(), args.host.as_deref());
    let id = count(ctx, own, run, host, &t.name, exit_code == 0)?;
    let mut saved = None;
    if let (Some(led), Some((n, opened))) = (planned, opened) {
        // The proof is added under the ledger's lock to the step as it is there now. A run
        // that ended keeps its proof as it was, and a step the plan replaced while the tool
        // ran gets none: the output belongs to the step that asked for it.
        let (_, _, wrote) = Ledger::update(&led.path, |led| {
            if led.state.closed() || !led.step_is(n, opened) || !led.keeps_output(n) {
                return Ok(false);
            }
            let mut text = led.proofs.get(n - 1).cloned().unwrap_or_default();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            let _ = write!(text, "[{} exited {exit_code}]\n{output}", t.name);
            led.set_proof(n, &text);
            Ok(true)
        })?;
        if wrote {
            saved = Some(n);
        }
    }
    Ok((id, saved))
}

impl crate::output::Report for RunResult {
    fn lines(&self) -> Vec<String> {
        vec![format!("{} exited {}", self.tool, self.exit_code)]
    }
}
