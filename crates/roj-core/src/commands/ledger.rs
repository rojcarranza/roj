//! `roj ledger`: the plan of a multi-step run as a file that outlives the chat (tech spec,
//! `roj ledger`). The engine records the yes; it does not ask for it, except under
//! `[safety] approve = "tty"`, where it asks on the terminal itself.

mod page;

use crate::ask::Ask;
use crate::atomic_file;
use crate::clock;
use crate::commands::load::KINDS;
use crate::error::{Error, Kind, Result};
use crate::journal;
use crate::ledger::{self, Approval, Event, Ledger, RunState, Step, StepState, yes_no};
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::profile;
use crate::registry::Ctx;
use crate::skill::ensure_clean_name;
use crate::tool;
use crate::view::{Cell, Mark, Row, View, friendly_path, plural};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::PathBuf;

pub use page::{LedgerPageResult, ledger_page};

const MODES: [&str; 3] = ["playbook", "crew", "handoff"];
const MAX_STEPS: usize = 40;
const DESIGN_CAP: usize = 64 * 1024;

/// The plan as the skill writes it, on standard input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanIn {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    touches: Vec<String>,
    steps: Vec<StepIn>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepIn {
    job: String,
    skill: Option<String>,
    tool: Option<String>,
    #[serde(default)]
    checks: Vec<String>,
    #[serde(default)]
    crew: bool,
    #[serde(default)]
    outside: bool,
}

/// A setting from the project's `roj.toml`, else the machine's.
pub(crate) fn setting(
    ctx: &Ctx,
    read: impl Fn(&Manifest) -> Option<String>,
) -> Result<Option<String>> {
    for scope in ctx.scopes() {
        if let Some(v) = read(&Manifest::load(&scope.manifest)?) {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

/// A safety setting across every scope, keeping the value that asks for the most: a project
/// file, even one in a cloned repository, can tighten what the person set but never loosen it.
pub(crate) fn strictest(
    ctx: &Ctx,
    read: impl Fn(&Manifest) -> Option<String>,
    strictness: impl Fn(&str) -> u8,
) -> Result<Option<String>> {
    let mut best: Option<String> = None;
    for scope in ctx.scopes() {
        if let Some(v) = read(&Manifest::load(&scope.manifest)?)
            && best
                .as_deref()
                .is_none_or(|b| strictness(&v) > strictness(b))
        {
            best = Some(v);
        }
    }
    Ok(best)
}

/// How much an `ask` value asks: `never` waits for nothing, `always` for every plan.
pub(crate) fn ask_strictness(v: &str) -> u8 {
    match v {
        "never" => 0,
        "always" => 2,
        _ => 1,
    }
}

/// A step moves past planned only with the yes it needs: the run's yes at the plan revision
/// the step belongs to, and its own yes when it acts outside the machine.
pub(crate) fn require_outside_yes(led: &Ledger, n: usize) -> Result<()> {
    if let Some(m) = led.step_without_yes()
        && m <= n
    {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "step {m} ({}) was added or changed after the yes",
                led.steps[m - 1].job
            ),
        )
        .next(format!(
            "show the changed plan, wait for a yes, then roj ledger approve {} --rev {}",
            led.id, led.revision
        )));
    }
    if led.steps[n - 1].outside && !led.step_approved(n) {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "step {n} ({}) acts outside this machine and has no yes",
                led.steps[n - 1].job
            ),
        )
        .next(format!(
            "show the plan, wait for a yes, then roj ledger approve {} --rev {} --step {n}",
            led.id, led.revision
        )));
    }
    Ok(())
}

fn parse_plan(ctx: &Ctx, text: &str) -> Result<(Vec<Step>, Vec<String>, Option<String>)> {
    let plan: PlanIn = serde_json::from_str(text).map_err(|e| {
        Error::new(Kind::Parse, format!("the plan on standard input: {e}"))
            .next(r#"{"steps":[{"job":"debug","skill":"source/skill"}],"touches":["src"]}"#)
    })?;
    if plan.steps.is_empty() || plan.steps.len() > MAX_STEPS {
        return Err(Error::new(
            Kind::Parse,
            format!("a plan has 1 to {MAX_STEPS} steps"),
        ));
    }
    let tools = tool::all_tools(ctx)?;
    let project = ctx.project(false).map(|s| Manifest::load(&s.manifest));
    let known: Vec<String> = match project {
        Some(m) => m?.checks().into_iter().map(|(n, _)| n).collect(),
        None => Vec::new(),
    };
    let mut steps = Vec::new();
    for s in plan.steps {
        ensure_clean_name(&s.job)?;
        for text in [&s.skill, &s.tool].into_iter().flatten() {
            if text.is_empty() || text.chars().any(char::is_control) {
                return Err(Error::new(Kind::Parse, "a skill or tool name is not text"));
            }
        }
        let mut outside = s.outside;
        if let Some(name) = &s.tool {
            // A tool Roj has not been told about cannot be judged safe, so the plan stops.
            let info = tool::find_tool(&tools, name)?;
            outside |= info.outside;
        }
        for c in &s.checks {
            if !known.contains(c) {
                return Err(Error::new(
                    Kind::NotFound,
                    format!("this project has no check named {c}"),
                )
                .next("roj setup --checks"));
            }
        }
        steps.push(Step {
            job: s.job,
            skill: s.skill,
            tool: s.tool,
            checks: s.checks,
            crew: s.crew,
            outside,
            state: StepState::Planned,
            rev: 1,
        });
    }
    Ok((steps, plan.touches, plan.mode))
}

fn read_text(file: &PathBuf, what: &str) -> Result<String> {
    let text = atomic_file::read_to_string(file)?;
    if text.len() > DESIGN_CAP {
        return Err(Error::new(
            Kind::Usage,
            format!("{what} is over {} KiB", DESIGN_CAP / 1024),
        ));
    }
    Ok(text)
}

pub struct LedgerNewArgs {
    pub need: String,
    pub kind: String,
    pub design: Option<PathBuf>,
    /// The plan as JSON.
    pub plan: String,
}

pub fn ledger_new(ctx: &Ctx, args: &LedgerNewArgs) -> Result<LedgerResult> {
    if !KINDS.contains(&args.kind.as_str()) {
        return Err(Error::new(
            Kind::Usage,
            format!("--kind is one of {}, not {}", KINDS.join(", "), args.kind),
        ));
    }
    let (steps, touches, mode) = parse_plan(ctx, &args.plan)?;
    let mode = mode.unwrap_or_else(|| "playbook".into());
    if !MODES.contains(&mode.as_str()) {
        return Err(Error::new(
            Kind::Usage,
            format!("mode is one of {}, not {mode}", MODES.join(", ")),
        ));
    }
    let design = match &args.design {
        Some(f) => read_text(f, "the design")?,
        None => String::new(),
    };
    let id = clock::new_id();
    let now = clock::now();
    let path = ledger::project_dir(ctx).join(format!("{id}.md"));
    let proofs = vec![String::new(); steps.len()];
    let led = Ledger {
        id,
        project: journal::project_id(ctx),
        profile: profile::current(ctx)?,
        kind: args.kind.clone(),
        mode,
        state: RunState::Planned,
        revision: 1,
        created: now.clone(),
        steps,
        touches,
        approvals: Vec::new(),
        history: vec![Event {
            what: "planned".into(),
            t: now,
            reason: None,
        }],
        words: args.need.clone(),
        design,
        proofs,
        path,
    };
    led.create()?;
    Ok(LedgerResult::of(&led, true, false))
}

pub struct LedgerIdArgs {
    pub id: String,
}

pub fn ledger_show(ctx: &Ctx, args: &LedgerIdArgs) -> Result<LedgerResult> {
    let led = Ledger::load(&ledger::find(ctx, &args.id)?)?;
    Ok(LedgerResult::of(&led, false, true))
}

pub struct LedgerReviseArgs {
    pub id: String,
    pub plan: String,
}

/// Replaces the steps that have not started. A step that has started or finished stays as it
/// was, so the record of what happened is never rewritten by a new plan.
pub fn ledger_revise(ctx: &Ctx, args: &LedgerReviseArgs) -> Result<LedgerResult> {
    let (steps, touches, _) = parse_plan(ctx, &args.plan)?;
    let (led, _, ()) = Ledger::update(&ledger::find(ctx, &args.id)?, |led| {
        if led.state.closed() {
            return Err(closed(led));
        }
        let started = led
            .steps
            .iter()
            .rposition(|s| s.state != StepState::Planned)
            .map_or(0, |i| i + 1);
        let same_plan = |a: &Step, b: &Step| {
            Step {
                state: b.state,
                rev: b.rev,
                ..a.clone()
            } == *b
        };
        if steps.len() < started
            || !steps[..started]
                .iter()
                .zip(&led.steps)
                .all(|(a, b)| same_plan(a, b))
        {
            return Err(Error::new(
                Kind::State,
                format!("steps 1 to {started} have started and cannot change"),
            )
            .next("keep them as they are in the new plan"));
        }
        let mut steps = steps;
        let revision = led.revision + 1;
        for (i, new) in steps.iter_mut().enumerate() {
            match led.steps.get(i) {
                Some(old) if i < started => *new = old.clone(),
                // A step the person said yes to keeps that yes; a new or changed one asks again.
                Some(old) if same_plan(new, old) => new.rev = old.rev,
                _ => new.rev = revision,
            }
        }
        led.approvals.retain(|a| {
            a.step
                .is_none_or(|n| match (steps.get(n - 1), led.steps.get(n - 1)) {
                    (Some(new), Some(old)) => same_plan(new, old),
                    _ => false,
                })
        });
        led.steps = steps;
        led.touches = touches;
        led.proofs.resize(led.steps.len(), String::new());
        led.revision += 1;
        led.push_event("plan revised", Some(&format!("revision {}", led.revision)));
        Ok(())
    })?;
    Ok(LedgerResult::of(&led, true, false))
}

pub struct LedgerDesignArgs {
    pub id: String,
    pub file: PathBuf,
}

pub fn ledger_design(ctx: &Ctx, args: &LedgerDesignArgs) -> Result<LedgerResult> {
    let design = read_text(&args.file, "the design")?;
    let (led, _, ()) = Ledger::update(&ledger::find(ctx, &args.id)?, |led| {
        if led.state.closed() {
            return Err(closed(led));
        }
        led.design = design;
        led.push_event("design saved", None);
        Ok(())
    })?;
    Ok(LedgerResult::of(&led, true, false))
}

pub struct LedgerStepArgs {
    pub id: String,
    pub step: usize,
    pub state: String,
    pub proof: Option<String>,
}

pub fn ledger_step(ctx: &Ctx, args: &LedgerStepArgs) -> Result<LedgerResult> {
    let to = StepState::parse(&args.state).ok_or_else(|| {
        Error::new(
            Kind::Usage,
            "a step is planned, running, done, failed or skipped",
        )
    })?;
    let n = args.step;
    let (led, _, ()) = Ledger::update(&ledger::find(ctx, &args.id)?, |led| {
        if n == 0 || n > led.steps.len() {
            return Err(Error::new(
                Kind::NotFound,
                format!("the plan has steps 1 to {}, not {n}", led.steps.len()),
            ));
        }
        if !matches!(led.state, RunState::Running | RunState::Checking) {
            return Err(Error::new(
                Kind::State,
                format!(
                    "the run is {}: steps move only while it is running",
                    led.state.name()
                ),
            )
            .next(match led.state {
                RunState::Planned => {
                    format!("roj ledger approve {} --rev {}", led.id, led.revision)
                }
                RunState::Approved => format!("roj ledger state {} --to running", led.id),
                _ => format!("roj ledger show {}", led.id),
            }));
        }
        if to == StepState::Running
            && let Some(open) = led.steps[..n - 1].iter().position(|s| !s.state.finished())
        {
            return Err(Error::new(
                Kind::State,
                format!(
                    "step {} is {}: steps run in order",
                    open + 1,
                    led.steps[open].state.name()
                ),
            ));
        }
        // A step that is skipped or marked failed acts on nothing, so it needs no yes.
        if matches!(to, StepState::Running | StepState::Done) {
            require_outside_yes(led, n)?;
        }
        led.steps[n - 1].state = to;
        if let Some(p) = &args.proof {
            led.set_proof(n, p);
        }
        led.push_event(&format!("step {n} {}", to.name()), None);
        Ok(())
    })?;
    Ok(LedgerResult::of(&led, true, false))
}

pub struct LedgerStateArgs {
    pub id: String,
    pub to: String,
    pub reason: Option<String>,
}

pub fn ledger_state(ctx: &Ctx, args: &LedgerStateArgs) -> Result<LedgerResult> {
    let to = RunState::parse(&args.to).ok_or_else(|| {
        Error::new(
            Kind::Usage,
            format!(
                "a run state is {}",
                RunState::ALL.map(RunState::name).join(", ")
            ),
        )
    })?;
    let (led, _, ()) = Ledger::update(&ledger::find(ctx, &args.id)?, |led| {
        move_state(led, to, args.reason.as_deref())
    })?;
    Ok(LedgerResult::of(&led, true, false))
}

/// Moves a run to a state when the table and the steps allow it; saves nothing.
fn move_state(led: &mut Ledger, to: RunState, reason: Option<&str>) -> Result<()> {
    if to == RunState::Approved {
        return Err(
            Error::new(Kind::Usage, "a yes is recorded with roj ledger approve").next(format!(
                "roj ledger approve {} --rev {}",
                led.id, led.revision
            )),
        );
    }
    if !led.state.next().contains(&to) {
        let legal: Vec<&str> = led.state.next().iter().map(|s| s.name()).collect();
        let legal = if legal.is_empty() {
            "none: the run has ended".to_string()
        } else {
            legal.join(", ")
        };
        return Err(Error::new(
            Kind::State,
            format!(
                "a {} run cannot move to {}; it can move to {legal}",
                led.state.name(),
                to.name()
            ),
        ));
    }
    let unfinished = |only_without_checks: bool| {
        led.steps
            .iter()
            .position(|s| !s.state.finished() && (!only_without_checks || s.checks.is_empty()))
    };
    match to {
        RunState::Checking => {
            if let Some(i) = unfinished(true) {
                return Err(unfinished_step(led, i));
            }
        }
        RunState::Done => {
            if let Some(i) = unfinished(false) {
                return Err(unfinished_step(led, i));
            }
        }
        _ => {}
    }
    led.state = to;
    led.push_event(to.name(), reason);
    Ok(())
}

/// Ends the ledger a run shares its id with, the way `roj done` says the run ended: `done`
/// moves it to done, `partial` and `dropped` stop it. A run with no ledger passes, and a
/// ledger already at that end is left alone, so `roj done` can be run again after it was cut
/// short between the ledger and the journal.
pub(crate) fn end_run_ledger(ctx: &Ctx, id: &str, outcome: &str, note: Option<&str>) -> Result<()> {
    let Some(found) = ledger::find_ledger(ctx, id)? else {
        return Ok(());
    };
    let to = if outcome == "done" {
        RunState::Done
    } else {
        RunState::Stopped
    };
    Ledger::update(&found.path, |led| {
        if led.state == to {
            Ok(())
        } else {
            move_state(led, to, note)
        }
    })?;
    Ok(())
}

pub struct LedgerApproveArgs {
    pub id: String,
    /// A step that acts outside the machine, which needs a yes of its own.
    pub step: Option<usize>,
    /// Record that the settings need no yes instead of the user's.
    pub by_setting: bool,
    /// The plan revision the user said yes to. A yes for revision N is refused when the
    /// plan has since moved on, so a plan revised between the showing and the yes is never
    /// approved unseen.
    pub rev: Option<u32>,
}

/// Stands in for the terminal once the person has answered it, so the second pass over the
/// same plan, made under the ledger's lock, does not ask again.
struct Answered;

impl Ask for Answered {
    fn confirm(&mut self, _summary: &str, _question: &str) -> bool {
        true
    }

    fn choose(&mut self, _question: &str, _options: &[String]) -> Option<usize> {
        None
    }
}

pub fn ledger_approve(
    ctx: &Ctx,
    args: &LedgerApproveArgs,
    ask: &mut dyn Ask,
) -> Result<LedgerResult> {
    let path = ledger::find(ctx, &args.id)?;
    // The terminal question is put to the person on a copy, outside the lock, so a slow
    // answer never holds up the commands that save this ledger. The same rules then run
    // again under the lock on what is saved by then, and refuse a plan that moved on.
    let mut seen = Ledger::load(&path)?;
    let revision = args.rev.unwrap_or(seen.revision);
    apply_approval(ctx, &mut seen, args, revision, ask)?;
    let (led, changed, ()) = Ledger::update(&path, |led| {
        apply_approval(ctx, led, args, revision, &mut Answered)
    })?;
    Ok(LedgerResult::of(&led, changed, false))
}

fn apply_approval(
    ctx: &Ctx,
    led: &mut Ledger,
    args: &LedgerApproveArgs,
    revision: u32,
    ask: &mut dyn Ask,
) -> Result<()> {
    if led.state.closed() {
        return Err(closed(led));
    }
    if led.revision != revision {
        return Err(Error::new(
            Kind::State,
            format!(
                "the yes is for revision {revision} but the plan is at revision {}",
                led.revision
            ),
        )
        .next(format!(
            "roj ledger show {}, show the plan again and ask again",
            led.id
        )));
    }
    if let Some(n) = args.step {
        if n == 0 || n > led.steps.len() || !led.steps[n - 1].outside {
            return Err(Error::new(
                Kind::Usage,
                format!(
                    "step {n} does not act outside this machine, so it needs no yes of its own"
                ),
            ));
        }
        if args.by_setting {
            return Err(Error::new(
                Kind::Refused,
                "no setting stands in for the yes of a step that acts outside this machine",
            ));
        }
        if led.step_approved(n) {
            return Ok(());
        }
        confirm(
            ctx,
            led,
            ask,
            &format!(
                "Step {n} ({}) acts outside this machine.",
                led.steps[n - 1].job
            ),
        )?;
        led.approvals.push(Approval {
            by: "user".into(),
            step: Some(n),
            t: clock::now(),
            rev: led.revision,
        });
        led.push_event(&format!("step {n} approved"), None);
    } else {
        let renewing = led.run_approved() && led.step_without_yes().is_some();
        if led.run_approved() && !renewing {
            return Ok(());
        }
        if led.state != RunState::Planned && !renewing {
            return Err(Error::new(
                Kind::State,
                format!("a {} run has no plan left to approve", led.state.name()),
            ));
        }
        if args.by_setting {
            check_setting_allows(ctx, led)?;
        } else {
            confirm(ctx, led, ask, "Run this plan?")?;
        }
        led.approvals.push(Approval {
            by: if args.by_setting { "setting" } else { "user" }.into(),
            step: None,
            t: clock::now(),
            rev: led.revision,
        });
        if renewing {
            led.push_event(
                "plan revision approved",
                Some(&format!("revision {}", led.revision)),
            );
        } else {
            led.state = RunState::Approved;
            led.push_event(RunState::Approved.name(), None);
        }
    }
    Ok(())
}

/// The settings may stand in for the user's yes only for a plan that stays on the machine,
/// and for a chain only when the person turned asking off.
fn check_setting_allows(ctx: &Ctx, led: &Ledger) -> Result<()> {
    let ask = strictest(ctx, Manifest::ask, ask_strictness)?.unwrap_or_else(|| "chains".into());
    let why = if led.mode != "playbook" || led.steps.iter().any(|s| s.crew) {
        Some("a crew or handoff plan waits for the user's own yes")
    } else if led.outside() {
        Some("a step acts outside this machine, so the user's own yes is needed")
    } else if ask == "always" {
        Some("ask is always, so every plan waits for a yes")
    } else if ask != "never" && led.steps.len() > 1 {
        Some("a chain waits for a yes unless ask is never")
    } else {
        None
    };
    match why {
        Some(w) => Err(Error::new(Kind::Refused, w).next("show the plan and wait for a yes")),
        None => Ok(()),
    }
}

/// With `[safety] approve = "tty"` the program asks on the terminal, so a yes in the chat
/// cannot stand in for the person; with no terminal that is a refusal.
fn confirm(ctx: &Ctx, led: &Ledger, ask: &mut dyn Ask, what: &str) -> Result<()> {
    let mode = strictest(
        ctx,
        |m| m.string_in("safety", "approve"),
        |v| u8::from(v == "tty"),
    )?;
    if mode.as_deref() != Some("tty") {
        return Ok(());
    }
    let mut summary = format!("ledger {}: {}\n", led.id, led.words);
    for (i, s) in led.steps.iter().enumerate() {
        let _ = writeln!(summary, "  {} {}  {}", i + 1, s.job, s.target());
    }
    if ask.confirm(summary.trim_end(), what) {
        Ok(())
    } else {
        Err(Error::new(
            Kind::Refused,
            "[safety] approve is tty and no yes was given on the terminal",
        ))
    }
}

pub struct LedgerListArgs {
    pub open: bool,
}

pub fn ledger_list(ctx: &Ctx, args: &LedgerListArgs) -> Result<LedgerListResult> {
    let rows = ledger::project_ledgers(ctx)?
        .into_iter()
        .filter(|l| !args.open || !l.state.closed())
        .map(|l| LedgerRow {
            id: l.id,
            state: l.state.name(),
            kind: l.kind,
            words: l.words.lines().next().unwrap_or_default().to_string(),
            path: display(&l.path),
        })
        .collect();
    Ok(LedgerListResult { ledgers: rows })
}

fn closed(led: &Ledger) -> Error {
    Error::new(
        Kind::State,
        format!("ledger {} has ended ({})", led.id, led.state.name()),
    )
}

fn unfinished_step(led: &Ledger, i: usize) -> Error {
    Error::new(
        Kind::State,
        format!(
            "step {} ({}) is {}, so the run cannot move on",
            i + 1,
            led.steps[i].job,
            led.steps[i].state.name()
        ),
    )
}

#[derive(Debug, Serialize)]
pub struct StepRow {
    pub n: usize,
    pub job: String,
    pub target: String,
    pub state: &'static str,
    pub crew: bool,
    pub outside: bool,
    pub approved: bool,
    /// What shows the step is done; only `roj ledger show` carries it.
    pub proof: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LedgerResult {
    pub id: String,
    pub path: String,
    pub state: &'static str,
    pub project: String,
    pub profile: String,
    pub kind: String,
    pub mode: String,
    pub revision: u32,
    pub outside: bool,
    pub steps: Vec<StepRow>,
    pub next_step: Option<usize>,
    /// Whether this call changed the file.
    pub changed: bool,
    /// Only `roj ledger show` carries the user's words and the design.
    pub words: Option<String>,
    pub design: Option<String>,
    /// What the person asked for, for the text view's answer line; `words` is only for `show`.
    #[serde(skip)]
    need: String,
}

impl LedgerResult {
    fn of(led: &Ledger, changed: bool, full: bool) -> LedgerResult {
        LedgerResult {
            id: led.id.clone(),
            path: display(&led.path),
            state: led.state.name(),
            project: led.project.clone(),
            profile: led.profile.clone(),
            kind: led.kind.clone(),
            mode: led.mode.clone(),
            revision: led.revision,
            outside: led.outside(),
            steps: led
                .steps
                .iter()
                .enumerate()
                .map(|(i, s)| StepRow {
                    n: i + 1,
                    job: s.job.clone(),
                    target: s.target(),
                    state: s.state.name(),
                    crew: s.crew,
                    outside: s.outside,
                    approved: led.step_approved(i + 1),
                    proof: full
                        .then(|| led.proofs.get(i).cloned())
                        .flatten()
                        .filter(|p| !p.is_empty()),
                })
                .collect(),
            next_step: led.next_step(),
            changed,
            words: full.then(|| led.words.clone()),
            design: full.then(|| led.design.clone()).filter(|d| !d.is_empty()),
            need: led.words.lines().next().unwrap_or_default().to_string(),
        }
    }
}

impl LedgerResult {
    fn answer(&self) -> (Mark, String) {
        let lead = if self.changed { "Plan saved" } else { "Plan" };
        let about = if self.need.is_empty() {
            self.kind.clone()
        } else {
            format!("{} \"{}\"", self.kind, self.need)
        };
        match self.state {
            "planned" => (
                Mark::Ok,
                format!(
                    "{lead}: {about} · revision {} · waits for a yes",
                    self.revision
                ),
            ),
            "approved" => (
                Mark::Ok,
                format!(
                    "Plan approved: {about} · revision {} · ready to run",
                    self.revision
                ),
            ),
            "running" => (
                Mark::Plain,
                format!("Running: {about} · revision {}", self.revision),
            ),
            "checking" => (Mark::Plain, format!("Checking: {about}")),
            "done" => (Mark::Ok, format!("Done: {about}")),
            _ => (Mark::Nothing, format!("Stopped: {about}")),
        }
    }
}

impl Report for LedgerResult {
    fn view(&self, v: &mut View) {
        let (mark, text) = self.answer();
        v.answer(mark, text);
        // The answer line already quotes a one-line need.
        if let Some(w) = self.words.as_ref().filter(|w| w.trim() != self.need) {
            v.paragraph(w.clone());
        }
        v.table(
            self.steps
                .iter()
                .map(|s| {
                    let mut notes: Vec<String> = Vec::new();
                    if s.state != "planned" && s.state != "done" {
                        notes.push(s.state.to_string());
                    }
                    if s.crew {
                        notes.push("subagent".into());
                    }
                    if s.outside {
                        notes.push(
                            if s.approved {
                                "acts outside, yes given"
                            } else {
                                "acts outside, asks first"
                            }
                            .into(),
                        );
                    }
                    let mark = match s.state {
                        "done" => Mark::Ok,
                        "failed" => Mark::Fail,
                        _ => Mark::Plain,
                    };
                    let mut row = Row::new(vec![
                        Cell::Mark(mark),
                        Cell::name(s.n.to_string()),
                        Cell::name(s.job.clone()),
                        Cell::dim(s.target.clone()),
                        Cell::dim(notes.join(", ")),
                    ]);
                    if let Some(p) = &s.proof {
                        row = row.detail(vec![format!("proof: {p}")]);
                    }
                    row
                })
                .collect(),
        );
        let mut pairs = vec![
            ("Ledger", self.id.clone()),
            ("File", friendly_path(&self.path)),
        ];
        if self.outside {
            pairs.push(("Outside", "a step acts outside this machine".to_string()));
        }
        if let Some(d) = &self.design {
            pairs.push((
                "Design",
                format!(
                    "{} {} saved",
                    d.lines().count(),
                    plural(d.lines().count(), "line", "lines")
                ),
            ));
        }
        v.pairs(pairs);
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "ledger: {}  state: {}  revision: {}  path: {}",
            self.id, self.state, self.revision, self.path
        )];
        if let Some(w) = &self.words {
            lines.push(format!("words: {w}"));
        }
        if let Some(d) = &self.design {
            lines.push(format!("design: {} lines saved", d.lines().count()));
        }
        for s in &self.steps {
            let mut line = format!("  {} {}  {}  {}", s.n, s.job, s.target, s.state);
            if s.crew {
                line.push_str("  subagent");
            }
            if s.outside {
                let _ = write!(
                    line,
                    "  outside: {}",
                    if s.approved {
                        "yes given"
                    } else {
                        "asks first"
                    }
                );
            }
            lines.push(line);
        }
        lines.push(format!("outside: {}", yes_no(self.outside)));
        if let Some(n) = self.next_step {
            let s = &self.steps[n - 1];
            lines.push(format!(
                "next-step: {n} {}  {}  {}",
                s.job, s.target, s.state
            ));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        match self.state {
            "planned" => Some(format!(
                "roj ledger approve {} --rev {}",
                self.id, self.revision
            )),
            "approved" => Some(format!("roj ledger state {} --to running", self.id)),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LedgerRow {
    pub id: String,
    pub state: &'static str,
    pub kind: String,
    pub words: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct LedgerListResult {
    pub ledgers: Vec<LedgerRow>,
}

impl Report for LedgerListResult {
    fn view(&self, v: &mut View) {
        if self.ledgers.is_empty() {
            v.answer(Mark::Nothing, "No ledgers in this project");
            return;
        }
        v.answer(
            Mark::Plain,
            format!(
                "{} {} in this project",
                self.ledgers.len(),
                plural(self.ledgers.len(), "ledger", "ledgers")
            ),
        );
        v.table(
            self.ledgers
                .iter()
                .map(|l| {
                    Row::new(vec![
                        Cell::name(l.id.clone()),
                        Cell::dim(l.state),
                        Cell::dim(l.kind.clone()),
                        Cell::prose(l.words.clone()),
                    ])
                })
                .collect(),
        );
    }

    fn lines(&self) -> Vec<String> {
        if self.ledgers.is_empty() {
            return vec!["no ledgers in this project".into()];
        }
        self.ledgers
            .iter()
            .map(|l| format!("{}  {}  {}  {}", l.id, l.state, l.kind, l.words))
            .collect()
    }
}
