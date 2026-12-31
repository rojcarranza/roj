//! `roj check`: runs the project's own format, lint and test commands from `[checks]`, keeps
//! their output as proof in the ledger and stops the run on a failure (tech spec, `roj check`;
//! ADR-0011). A check is a command, not a skill: it gives the same answer every time.

use crate::atomic_file::{self, Scratch};
use crate::error::{Error, Kind, Result};
use crate::ledger::{self, Ledger, RunState, Step, StepState};
use crate::lookup;
use crate::manifest::Manifest;
use crate::output::Report;
use crate::process::{self, StopSignals};
use crate::registry::Ctx;
use crate::tickets::TICKET;
use crate::tool::{self, ToolInfo};
use crate::view::{Cell, Mark, Row, View};
use serde::Serialize;
use std::fmt::Write as _;
use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TAIL_LINES: usize = 40;

pub struct CheckArgs {
    /// Names from `[checks]`; none means all, in the order written, or with `run` the step's own checks.
    pub names: Vec<String>,
    pub run: Option<String>,
    pub step: Option<usize>,
    pub timeout_secs: u64,
    pub keep_going: bool,
}

pub fn check(ctx: &Ctx, args: &CheckArgs) -> Result<CheckResult> {
    let all = of_project(ctx)?;
    if all.is_empty() {
        return Err(no_checks());
    }
    let led = match &args.run {
        Some(id) => Some(open_ledger(ctx, id, args.step)?),
        None if args.step.is_some() => {
            return Err(Error::new(Kind::Usage, "--step goes with --run"));
        }
        None => None,
    };
    let step = led.as_ref().map(|l| step_for(l, args.step)).transpose()?;
    if let (Some(l), Some(n)) = (&led, step) {
        takes_checks(l, n)?;
        crate::commands::ledger::require_outside_yes(l, n)?;
    }
    // With a ledger, the step's own checks are the default, so a step is never marked done
    // on the proof of some other set of commands.
    let step_checks = own_checks(led.as_ref().zip(step), &args.names)?;
    let wanted: &[String] = if args.names.is_empty() {
        &step_checks
    } else {
        &args.names
    };
    let chosen = choose(all, wanted)?;
    marked_tools_wait(ctx, &chosen, led.as_ref().zip(step))?;

    let root = ctx.project_root();
    let scratch = Scratch::new(&ctx.dirs.data, "check")?;
    let mut rows: Vec<CheckRow> = Vec::new();
    let mut proof = String::new();
    let mut ended: Vec<String> = Vec::new();
    let mut failed: Option<String> = None;
    let mut passed_names: Vec<&str> = Vec::new();
    let mut interrupted = false;
    // Held back to the end of the command, not for each check: a signal between two checks must
    // still leave the proof of the first one recorded.
    let signals = StopSignals::hold();
    for (i, (name, command)) in chosen.iter().enumerate() {
        if failed.is_some() && !args.keep_going {
            rows.push(CheckRow::skipped(name, command));
            continue;
        }
        let held = before_next(led.as_ref().zip(step), &ended)?;
        let ran = run_one(
            held,
            &signals,
            &root,
            command,
            Duration::from_secs(args.timeout_secs),
            &scratch.path().join(format!("output-{i}.txt")),
        );
        let _ = writeln!(
            proof,
            "$ {command}\n{}: {}\n{}",
            ran.verdict(),
            ran.exit_text(),
            ran.output.trim_end()
        );
        proof.push('\n');
        ended.push(format!("{name} {} ({})", ran.verdict(), ran.exit_text()));
        if ran.passed() {
            passed_names.push(name);
        } else if failed.is_none() {
            failed = Some(name.clone());
        }
        rows.push(CheckRow::of(name, command, &ran));
        if ran.interrupted {
            // Roj was told to stop: keep what ran as proof, and start nothing else.
            interrupted = true;
            for (later, cmd) in &chosen[i + 1..] {
                rows.push(CheckRow::skipped(later, cmd));
            }
            break;
        }
    }

    let mut recorded = Recorded::default();
    if let (Some(led), Some(step)) = (led.as_ref(), step) {
        recorded = record(
            &led.path,
            (step, &led.steps[step - 1]),
            &proof,
            failed.as_deref(),
            &step_checks,
            &passed_names,
            interrupted,
        )?;
    }
    Ok(CheckResult {
        result: if interrupted {
            "interrupted"
        } else if failed.is_some() {
            "failed"
        } else {
            "passed"
        },
        failed_check: failed,
        checks: rows,
        run: args.run.clone(),
        step,
        stopped_run: recorded.stopped_run,
        not_recorded: recorded.not_recorded,
    })
}

/// The names and commands under `[checks]` of the project this command runs in.
pub(crate) fn of_project(ctx: &Ctx) -> Result<Vec<(String, String)>> {
    match ctx.project(false) {
        Some(scope) => Ok(Manifest::load(&scope.manifest)?.checks()),
        None => Ok(Vec::new()),
    }
}

/// The marked tool a check starts by itself. One it reaches through a script, a shell or another
/// program is not seen.
pub(crate) fn starts_marked<'a>(tools: &'a [ToolInfo], command: &str) -> Option<&'a ToolInfo> {
    tool::marked_program(tools, split_command(command).ok()?.first()?)
}

/// Refuses a check that starts a tool marked as acting outside, unless its step lists it and is
/// marked so: the yes to such a step, which is looked at beside this, is then a yes to the check.
fn marked_tools_wait(
    ctx: &Ctx,
    chosen: &[(String, String)],
    at: Option<(&Ledger, usize)>,
) -> Result<()> {
    let tools = tool::all_tools(ctx)?;
    for (name, command) in chosen {
        let Some(t) = starts_marked(&tools, command) else {
            continue;
        };
        let what = format!(
            "check {name} starts {}, which acts outside this machine",
            t.name
        );
        let refuse = |why: String, next: String| Err(Error::new(Kind::Refused, why).next(next));
        let Some((led, n)) = at else {
            return refuse(
                format!("{what}, and no plan has a yes for it"),
                format!(
                    "show a plan with a step that lists {name}, wait for a yes, then roj ledger approve and roj check --run <id>; or name only the other checks"
                ),
            );
        };
        let step = &led.steps[n - 1];
        if !step.checks.contains(name) {
            return refuse(
                format!("{what}, and step {n} of the plan does not list it"),
                format!(
                    "revise the plan so a step lists {name}, then roj ledger show {}",
                    led.id
                ),
            );
        }
        if !step.outside {
            return refuse(
                format!("{what}, and step {n} of the plan is not marked as acting outside it"),
                format!(
                    "revise the plan so step {n} is outside, then roj ledger show {}",
                    led.id
                ),
            );
        }
    }
    Ok(())
}

/// Whether the next check of step `n` may start, looked at under the ledger's lock, which the
/// caller holds until the check has started. The checks before it can take minutes, in which the
/// person can stop the run or change its plan. A step that stays on this machine is not
/// held; `record` drops a result the run no longer wants.
fn still_planned(path: &Path, n: usize, opened: &Step) -> Result<File> {
    let held = Ledger::lock(path)?;
    let led = Ledger::load(path)?;
    if !opened.outside && !led.steps.get(n - 1).is_some_and(|s| s.outside) {
        return Ok(held);
    }
    under_way(&led)?;
    if !led.step_is(n, opened) {
        return Err(Error::new(
            Kind::Refused,
            format!("step {n} was replaced in the plan, and its next check did not start"),
        )
        .next(format!("roj ledger show {}", led.id)));
    }
    crate::commands::ledger::require_outside_yes(&led, n)?;
    Ok(held)
}

/// The lock to start the next check under. Its refusal is all the person gets, and the checks
/// before it may have acted outside, so it says how each of them ended.
fn before_next(at: Option<(&Ledger, usize)>, ended: &[String]) -> Result<Option<File>> {
    let Some((led, n)) = at else {
        return Ok(None);
    };
    still_planned(&led.path, n, &led.steps[n - 1])
        .map(Some)
        .map_err(|mut e| {
            if !ended.is_empty() {
                e.message = format!("{}; already run: {}", e.message, ended.join(", "));
            }
            e
        })
}

#[derive(Default)]
struct Recorded {
    /// The run's id when this failure stopped it.
    stopped_run: Option<String>,
    /// Why the ledger was left as it was.
    not_recorded: Option<String>,
}

/// Writes a step's proof and outcome to its ledger. The checks ran for a long while, so the
/// ledger is read again under its lock and the result is added to what it holds now: a run
/// the user stopped or a plan they revised meanwhile keeps that, and a run that has ended
/// gets nothing written.
fn record(
    path: &Path,
    (step, opened): (usize, &Step),
    proof: &str,
    failed: Option<&str>,
    step_checks: &[String],
    passed_names: &[&str],
    interrupted: bool,
) -> Result<Recorded> {
    let (_, _, recorded) = Ledger::update(path, |led| {
        if led.state.closed() {
            return Ok(Recorded {
                stopped_run: None,
                not_recorded: Some(format!(
                    "the run ended ({}) while the checks ran, so its ledger was left as it is",
                    led.state.name()
                )),
            });
        }
        // The plan may have been revised while the checks ran; what the old step's checks
        // showed says nothing about a step that replaced it, nor does the yes it had.
        if !led.step_is(step, opened) {
            return Ok(Recorded {
                stopped_run: None,
                not_recorded: Some(format!(
                    "step {step} was replaced in the plan while the checks ran, so its ledger was left as it is"
                )),
            });
        }
        if let Err(e) = crate::commands::ledger::require_outside_yes(led, step) {
            return Ok(Recorded {
                stopped_run: None,
                not_recorded: Some(format!("{}, so its ledger was left as it is", e.message)),
            });
        }
        Ok(Recorded {
            stopped_run: record_into(
                led,
                step,
                proof,
                failed,
                step_checks,
                passed_names,
                interrupted,
            ),
            not_recorded: None,
        })
    })?;
    Ok(recorded)
}

fn record_into(
    led: &mut Ledger,
    step: usize,
    proof: &str,
    failed: Option<&str>,
    step_checks: &[String],
    passed_names: &[&str],
    interrupted: bool,
) -> Option<String> {
    let mut stopped_run = None;
    led.set_proof(step, proof);
    if interrupted {
        // A cancelled command is not a failed check: the step and run keep their states so
        // the same plan can run the check again.
        led.push_event(
            &format!("step {step} interrupted"),
            Some("roj was told to stop while a check ran"),
        );
        return None;
    }
    let n = led.steps[step - 1].job.clone();
    if let Some(name) = failed {
        led.steps[step - 1].state = StepState::Failed;
        led.push_event(
            &format!("step {step} failed"),
            Some(&format!("check {name} failed")),
        );
        if matches!(led.state, RunState::Running | RunState::Checking) {
            led.enter(
                RunState::Stopped,
                Some(&format!("check {name} failed in step {step} ({n})")),
            );
            stopped_run = Some(led.id.clone());
        }
    } else if step_checks.is_empty() {
        // Every check passing over an empty list would say nothing about the step: one that
        // lists no checks is finished with `roj ledger step`.
        led.push_event(
            &format!("step {step} checked"),
            Some("it lists no checks of its own, so it keeps its state"),
        );
    } else if step_checks
        .iter()
        .all(|c| passed_names.contains(&c.as_str()))
    {
        led.steps[step - 1].state = StepState::Done;
        led.push_event(&format!("step {step} done"), Some("every check passed"));
    } else {
        led.push_event(
            &format!("step {step} checked"),
            Some("some of its checks have not run yet"),
        );
    }
    stopped_run
}

/// The named checks in the order named; none named means all of them.
fn choose(all: Vec<(String, String)>, wanted: &[String]) -> Result<Vec<(String, String)>> {
    if wanted.is_empty() {
        return Ok(all);
    }
    wanted
        .iter()
        .map(|n| {
            all.iter()
                .find(|(name, _)| name == n)
                .cloned()
                .ok_or_else(|| {
                    let have: Vec<&str> = all.iter().map(|(k, _)| k.as_str()).collect();
                    Error::new(Kind::NotFound, format!("no check named {n}"))
                        .next(format!("the checks are {}", have.join(", ")))
                })
        })
        .collect()
}

fn no_checks() -> Error {
    Error::new(
        Kind::NotFound,
        "this project has no [checks] in its roj.toml",
    )
    .next("roj setup --checks")
}

fn open_ledger(ctx: &Ctx, id: &str, step: Option<usize>) -> Result<Ledger> {
    let led = Ledger::load(&ledger::find(ctx, id)?)?;
    under_way(&led)?;
    if let Some(n) = step
        && (n == 0 || n > led.steps.len())
    {
        return Err(Error::new(
            Kind::NotFound,
            format!("the plan has steps 1 to {}, not {n}", led.steps.len()),
        ));
    }
    Ok(led)
}

fn under_way(led: &Ledger) -> Result<()> {
    if matches!(led.state, RunState::Running | RunState::Checking) {
        return Ok(());
    }
    Err(Error::new(
        Kind::State,
        format!(
            "ledger {} is {}: checks run while it is running or checking",
            led.id,
            led.state.name()
        ),
    ))
}

/// The step the proof belongs to: the one named, else the first step that lists checks.
fn step_for(led: &Ledger, given: Option<usize>) -> Result<usize> {
    given
        .or_else(|| {
            led.steps
                .iter()
                .position(|s| !s.checks.is_empty())
                .map(|i| i + 1)
        })
        .ok_or_else(|| {
            Error::new(Kind::Usage, "no step of this plan lists checks").next(format!(
                "name the checks and the step to keep their proof on: roj check <name> --run {} --step <n>",
                led.id
            ))
        })
}

/// A check keeps its output as the step's proof, which for a search would replace the verdict
/// and links it ended with, and for a ticket the keys that were read; a failed one would stop
/// the run over a step no check judges.
fn takes_checks(led: &Ledger, n: usize) -> Result<()> {
    let job = &led.steps[n - 1].job;
    let does = match job.as_str() {
        lookup::KNOWN_FIX => "is a search",
        TICKET => "only reads tickets",
        _ => return Ok(()),
    };
    Err(Error::new(
        Kind::Usage,
        format!("step {n} ({job}) {does}, so no check runs on it"),
    )
    .next(format!(
        "roj check <name> --run {} --step <the step the check is for>",
        led.id
    )))
}

/// The checks a ledger step lists, none without a ledger.
fn own_checks(at: Option<(&Ledger, usize)>, names: &[String]) -> Result<Vec<String>> {
    let Some((led, n)) = at else {
        return Ok(Vec::new());
    };
    let checks = led.steps[n - 1].checks.clone();
    // Refused rather than run as nothing: an empty list means every check in `[checks]` to
    // `choose`, and a `passed` with no check run would read as proof that the step is done.
    if checks.is_empty() && names.is_empty() {
        return Err(without_checks(led, n));
    }
    Ok(checks)
}

fn without_checks(led: &Ledger, n: usize) -> Error {
    Error::new(
        Kind::Usage,
        format!(
            "step {n} ({}) lists no checks, so roj check has none of its own to run",
            led.steps[n - 1].job
        ),
    )
    .next(format!(
        "roj ledger step {id} {n} --state done once its work is done, or roj check <name> --run {id} --step {n} to keep a check's proof on it",
        id = led.id
    ))
}

struct Ran {
    code: Option<i32>,
    output: String,
    timed_out: bool,
    /// Roj itself was told to stop (interrupt, terminate or hang-up) while it ran.
    interrupted: bool,
    /// Why the command never ran.
    start_error: Option<String>,
}

impl Ran {
    fn passed(&self) -> bool {
        self.code == Some(0) && !self.timed_out && !self.interrupted
    }

    fn verdict(&self) -> &'static str {
        if self.passed() { "pass" } else { "fail" }
    }

    fn exit_text(&self) -> String {
        if self.interrupted {
            "interrupted".into()
        } else if self.timed_out {
            "timed out".into()
        } else if let Some(e) = &self.start_error {
            format!("cannot start: {e}")
        } else {
            self.code
                .map_or_else(|| "killed".into(), |c| format!("exit {c}"))
        }
    }
}

/// `held` is the ledger's lock, let go once the command has started: the command may itself be
/// what changes the run.
fn run_one(
    held: Option<File>,
    stop: &StopSignals,
    root: &Path,
    command: &str,
    timeout: Duration,
    file: &Path,
) -> Ran {
    let failed = |why: String| Ran {
        code: None,
        output: String::new(),
        timed_out: false,
        interrupted: false,
        start_error: Some(why),
    };
    let words = match split_command(command) {
        Ok(w) if !w.is_empty() => w,
        Ok(_) => return failed("the command is empty".into()),
        Err(e) => return failed(e),
    };
    let program = tool::find_program(&words[0]).unwrap_or_else(|| words[0].clone().into());
    // One file takes both streams, so the lines keep the order the command wrote them in.
    let Ok(out) = atomic_file::create_output_file(file) else {
        return failed("no scratch file for the output".into());
    };
    let Ok(out2) = out.try_clone() else {
        return failed("no scratch file for the output".into());
    };
    let mut command = Command::new(&program);
    command
        .args(&words[1..])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(out2));
    // So a timeout can stop what the command started as well.
    process::own_group(&mut command);
    let spawned = command.spawn();
    drop(held);
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => return failed(e.to_string()),
    };
    let started = Instant::now();
    let mut interrupted = false;
    let (code, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status.code(), false),
            Ok(None) if stop.came() => {
                process::kill_tree(&mut child);
                let _ = child.wait();
                interrupted = true;
                break (None, false);
            }
            Ok(None) if started.elapsed() >= timeout => {
                process::kill_tree(&mut child);
                let _ = child.wait();
                break (None, true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break (None, false),
        }
    };
    let output = atomic_file::read(file)
        .map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
        .unwrap_or_default();
    Ran {
        code,
        output,
        timed_out,
        interrupted,
        start_error: None,
    }
}

/// A command line split into words the way a shell reads quotes, with no other shell syntax:
/// no pipes, no variables, no globs. Backslash is an escape only where the system's own
/// shells use it as one, so a Windows path keeps its backslashes.
pub(crate) fn split_command(line: &str) -> std::result::Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') if !cfg!(windows) => match chars.next() {
                Some(n @ ('"' | '\\')) => cur.push(n),
                Some(n) => {
                    cur.push('\\');
                    cur.push(n);
                }
                None => cur.push('\\'),
            },
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') if !cfg!(windows) => {
                cur.push(chars.next().unwrap_or('\\'));
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (None, c) => {
                cur.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("a quote is not closed".into());
    }
    if started {
        words.push(cur);
    }
    Ok(words)
}

#[derive(Debug, Serialize)]
pub struct CheckRow {
    pub name: String,
    pub command: String,
    /// `pass`, `fail` or `skipped` (a check after a failure that stopped the run).
    pub status: &'static str,
    pub exit: Option<i32>,
    pub timed_out: bool,
    /// The last 40 lines of what the command wrote, or why it never started.
    pub tail: Vec<String>,
}

impl CheckRow {
    fn skipped(name: &str, command: &str) -> CheckRow {
        CheckRow {
            name: name.into(),
            command: command.into(),
            status: "skipped",
            exit: None,
            timed_out: false,
            tail: Vec::new(),
        }
    }

    fn of(name: &str, command: &str, ran: &Ran) -> CheckRow {
        let mut lines: Vec<String> = ran.output.lines().map(str::to_string).collect();
        if lines.len() > TAIL_LINES {
            lines.drain(..lines.len() - TAIL_LINES);
        }
        if let Some(e) = &ran.start_error {
            lines = vec![format!("cannot start: {e}")];
        }
        CheckRow {
            name: name.into(),
            command: command.into(),
            status: ran.verdict(),
            exit: ran.code,
            timed_out: ran.timed_out,
            tail: lines,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CheckResult {
    /// `passed`, `failed` or `interrupted`.
    pub result: &'static str,
    pub failed_check: Option<String>,
    pub checks: Vec<CheckRow>,
    pub run: Option<String>,
    pub step: Option<usize>,
    /// The ledger this failure moved to `stopped`.
    pub stopped_run: Option<String>,
    /// Why the result was not written to the ledger: the run ended, the plan replaced the step, or
    /// the step lost its yes while the checks ran.
    pub not_recorded: Option<String>,
}

impl Report for CheckResult {
    fn view(&self, v: &mut View) {
        let n = self.checks.len();
        match &self.failed_check {
            Some(name) if self.result == "interrupted" => {
                v.answer(Mark::Attention, format!("Interrupted in {name}"));
            }
            Some(name) => {
                let failed = self
                    .checks
                    .iter()
                    .filter(|c| c.status == "fail")
                    .count()
                    .max(1);
                v.answer(Mark::Fail, format!("{failed} of {n} checks failed: {name}"));
            }
            None if n == 0 => {
                v.answer(Mark::Nothing, "No checks are set up");
            }
            None => {
                v.answer(
                    Mark::Ok,
                    format!("{n} {} passed", if n == 1 { "check" } else { "checks" }),
                );
            }
        }
        v.table(
            self.checks
                .iter()
                .map(|c| {
                    let exit = match (c.timed_out, c.exit) {
                        (true, _) => "timed out".to_string(),
                        (_, Some(code)) if c.status == "fail" => format!("exit {code}"),
                        _ if c.status == "skipped" => "skipped".to_string(),
                        _ => String::new(),
                    };
                    let mark = match c.status {
                        "pass" => Mark::Ok,
                        "fail" => Mark::Fail,
                        _ => Mark::Nothing,
                    };
                    let row = Row::new(vec![
                        Cell::Mark(mark),
                        Cell::name(c.name.clone()),
                        Cell::dim(exit),
                    ]);
                    if c.status == "fail" {
                        row.detail(c.tail.clone())
                    } else {
                        row
                    }
                })
                .collect(),
        );
        if let Some(id) = &self.stopped_run {
            v.context(format!("The run {id} is stopped."));
        }
        if let Some(why) = &self.not_recorded {
            v.context(format!("Not written to the ledger: {why}"));
        }
        match &self.failed_check {
            Some(name) if self.result == "interrupted" => {
                v.next(format!("run roj check {name} again"), None);
            }
            Some(name) => {
                v.next(format!("fix {name}, then roj check {name}"), None);
            }
            None => {}
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("checks[{}]:", self.checks.len())];
        for c in &self.checks {
            let exit = match (c.timed_out, c.exit) {
                (true, _) => "timed out".to_string(),
                (_, Some(code)) => code.to_string(),
                _ if c.status == "skipped" => "-".into(),
                _ => "no exit".into(),
            };
            lines.push(format!("  {}  {}  {exit}", c.name, c.status));
            if c.status == "fail" {
                lines.extend(c.tail.iter().map(|l| format!("    {l}")));
            }
        }
        match &self.failed_check {
            Some(name) if self.result == "interrupted" => {
                lines.push(format!(
                    "result: interrupted in {name}  next: run roj check {name} again"
                ));
            }
            Some(name) => {
                lines.push(format!(
                    "result: failed  next: fix {name}, then roj check {name}"
                ));
                if let Some(id) = &self.stopped_run {
                    lines.push(format!("run: {id} stopped"));
                }
            }
            None => lines.push("result: passed".into()),
        }
        if let Some(why) = &self.not_recorded {
            lines.push(format!("ledger: {why}"));
        }
        lines
    }

    fn exit(&self) -> u8 {
        if self.failed_check.is_some() {
            Kind::Refused.exit_code()
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    //! Intent: a check is "a command line split by the platform's rules" (tech spec, `roj
    //! check`): quotes group words, and nothing else of a shell is read.
    //! Layer: unit, because the splitting is a pure function and every shell character is
    //! cheaper to try here than through a process.
    use super::*;

    #[test]
    fn quotes_group_words_and_other_shell_syntax_stays_plain() {
        let got = split_command(r#"git -c "alias.slow=!sleep 5" log 'a b' $HOME | cat"#).unwrap();
        assert_eq!(
            got,
            [
                "git",
                "-c",
                "alias.slow=!sleep 5",
                "log",
                "a b",
                "$HOME",
                "|",
                "cat"
            ]
        );
    }

    #[test]
    fn an_open_quote_is_an_error_not_a_guess() {
        assert!(split_command("cargo test \"unclosed").is_err());
    }

    #[test]
    fn an_empty_quoted_word_is_kept() {
        assert_eq!(split_command(r#"echo "" x"#).unwrap(), ["echo", "", "x"]);
    }
}
