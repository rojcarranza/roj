//! `roj ledger`: the plan of a multi-step run as a file that outlives the chat (tech spec,
//! `roj ledger`). The engine records the yes; it does not ask for it, except under
//! `[safety] approve = "tty"`, where it asks on the terminal itself.

mod page;
pub(crate) mod result;

use crate::ask::Ask;
use crate::atomic_file;
use crate::clock;
use crate::commands::check;
use crate::commands::load::{self, KINDS};
use crate::error::{Error, Kind, Result};
use crate::journal::{self, Journal, Line};
use crate::ledger::{self, Approval, Event, Ledger, RunState, Step, StepState};
use crate::lookup::{self, Verdict};
use crate::manifest::Manifest;
use crate::paths::display;
use crate::profile;
use crate::registry::{Ctx, SkillInfo};
use crate::skill::ensure_clean_name;
use crate::tickets::{self, TICKET};
use crate::tool::{self, ToolInfo};
use serde::Deserialize;
use std::fmt::Write as _;
use std::path::PathBuf;

pub use page::{LedgerPageResult, ledger_page};
use result::{LedgerListResult, LedgerResult, LedgerRow};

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

/// Refuses a step whose skill `roj load` would not take. Otherwise the plan fails at that step,
/// after the person said yes to it.
fn takes_skill(
    registered: &[SkillInfo],
    known: &[(String, String)],
    (n, step): (usize, &StepIn),
) -> Result<()> {
    let Some(skill) = &step.skill else {
        return Ok(());
    };
    load::pick(registered, std::slice::from_ref(skill))
        .map(|_| ())
        .map_err(|mut e| {
            e.message = format!("step {n} ({}): skill {}", step.job, e.message);
            if step.job == "checks" && e.kind == Kind::NotRegistered {
                e.next = Some(checks_form(known));
            }
            e
        })
}

/// How a plan writes its `checks` step in this project.
fn checks_form(known: &[(String, String)]) -> String {
    if known.is_empty() {
        return r#"a checks step has no skill, run the project's own tests: {"job":"checks"}"#
            .into();
    }
    let names: Vec<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    format!(
        "a checks step has no skill, roj check runs it: {}",
        serde_json::json!({"job": "checks", "checks": names})
    )
}

/// Whether one of a step's checks acts outside the machine; refuses a name the project has no
/// check for.
fn checks_act_outside(
    tools: &[ToolInfo],
    known: &[(String, String)],
    checks: &[String],
) -> Result<bool> {
    let mut outside = false;
    for c in checks {
        let Some((_, command)) = known.iter().find(|(name, _)| name == c) else {
            let names: Vec<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
            return Err(Error::new(
                Kind::NotFound,
                format!("this project has no check named {c}"),
            )
            .next(if names.is_empty() {
                "roj setup --checks".into()
            } else {
                format!("the checks are {}", names.join(", "))
            }));
        };
        outside |= check::starts_marked(tools, command).is_some();
    }
    Ok(outside)
}

/// Reads a plan. The skill of a step in `started`, the steps of this plan that have started, is not
/// looked up: that step stays in the plan whatever became of its skill.
fn parse_plan(
    ctx: &Ctx,
    text: &str,
    started: &[Step],
) -> Result<(Vec<Step>, Vec<String>, Option<String>)> {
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
    let known = check::of_project(ctx)?;
    let registered = load::registered(ctx, None)?;
    let mut steps = Vec::new();
    for (i, s) in plan.steps.into_iter().enumerate() {
        ensure_clean_name(&s.job)?;
        for text in [&s.skill, &s.tool].into_iter().flatten() {
            if text.is_empty() || text.chars().any(char::is_control) {
                return Err(Error::new(Kind::Parse, "a skill or tool name is not text"));
            }
        }
        if started.get(i).is_none_or(|old| old.skill != s.skill) {
            takes_skill(&registered, &known, (i + 1, &s))?;
        }
        // The words searched for leave the machine whichever tool carries them, so the search
        // waits for its own yes even when nobody marked the step or the tool.
        let search = s.job == lookup::KNOWN_FIX;
        if search && steps.iter().any(|s: &Step| s.job == lookup::KNOWN_FIX) {
            return Err(Error::new(
                Kind::Parse,
                format!("a plan has one {} step at most", lookup::KNOWN_FIX),
            ));
        }
        // A passed check would end the search with no verdict.
        if search && !s.checks.is_empty() {
            return Err(Error::new(
                Kind::Parse,
                format!(
                    "a {} step lists no checks: it ends with --lookup hit or miss",
                    lookup::KNOWN_FIX
                ),
            ));
        }
        // A read signs in, whoever marked the step or the tool.
        let ticket = s.job == TICKET;
        if ticket && !s.checks.is_empty() {
            return Err(Error::new(
                Kind::Parse,
                format!("a {TICKET} step lists no checks: it only reads tickets"),
            ));
        }
        let mut outside = s.outside || search || ticket;
        let mut named = None;
        if let Some(name) = &s.tool {
            // A tool Roj has not been told about cannot be judged safe, so the plan stops.
            let info = tool::find_tool(&tools, name)?;
            outside |= info.outside;
            // In full: what a short name stands for can change after the person's yes.
            named = Some(info.name.clone());
        }
        // Such a check is how the step acts, so the step waits as one that names the tool.
        outside |= checks_act_outside(&tools, &known, &s.checks)?;
        steps.push(Step {
            job: s.job,
            skill: s.skill,
            tool: named,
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
    let (steps, touches, mode) = parse_plan(ctx, &args.plan, &[])?;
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
        root: Some(display(&ctx.project_root())),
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

/// How many steps, counted from the first, a new plan leaves as they are.
fn started(led: &Ledger) -> usize {
    led.steps
        .iter()
        .rposition(|s| s.state != StepState::Planned)
        .map_or(0, |i| i + 1)
}

/// Replaces the steps that have not started. A step that has started or finished stays as it
/// was, so the record of what happened is never rewritten by a new plan.
pub fn ledger_revise(ctx: &Ctx, args: &LedgerReviseArgs) -> Result<LedgerResult> {
    let path = ledger::find(ctx, &args.id)?;
    let seen = Ledger::load(&path)?;
    let (steps, touches, _) = parse_plan(ctx, &args.plan, &seen.steps[..started(&seen)])?;
    let (led, _, ()) = Ledger::update(&path, |led| {
        if led.state.closed() {
            return Err(closed(led));
        }
        // Looked at again under the lock: a step can start while the plan is read.
        let started = started(led);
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
    /// How a search for a known fix ended: `hit`, `miss` or `skipped`.
    pub lookup: Option<String>,
}

pub fn ledger_step(ctx: &Ctx, args: &LedgerStepArgs) -> Result<LedgerResult> {
    let to = StepState::parse(&args.state).ok_or_else(|| {
        Error::new(
            Kind::Usage,
            "a step is planned, running, done, failed or skipped",
        )
    })?;
    let said = args
        .lookup
        .as_deref()
        .map(|v| {
            Verdict::parse(v).ok_or_else(|| {
                Error::new(
                    Kind::Usage,
                    format!("--lookup is hit, miss or skipped, not {v}"),
                )
            })
        })
        .transpose()?;
    let n = args.step;
    let (led, _, word) = Ledger::update(&ledger::find(ctx, &args.id)?, |led| {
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
        let mut verdict = None;
        if led.steps[n - 1].job == lookup::KNOWN_FIX {
            let end = lookup::ending(to, said, args.proof.as_deref())?;
            if led.steps[n - 1].state.finished() {
                let kept = led.search_word();
                if to != led.steps[n - 1].state || kept.is_some_and(|k| Some(k) != end.verdict) {
                    return Err(ended_search(led, n));
                }
                // The same word again, with no new proof: the reason kept with it stays.
                if kept.is_some() && args.proof.as_deref().is_none_or(|p| p.trim().is_empty()) {
                    return word_for(ctx, led, end.verdict);
                }
            }
            if let Some(p) = &end.proof {
                led.set_proof(n, p);
            }
            verdict = end.verdict;
        } else if said.is_some() {
            return Err(Error::new(
                Kind::Usage,
                format!(
                    "--lookup goes with a {} step, and step {n} is {}",
                    lookup::KNOWN_FIX,
                    led.steps[n - 1].job
                ),
            ));
        } else if let Some(p) = &args.proof {
            takes_proof(led, n, to)?;
            led.set_proof(n, &below_keys(led, n, p));
        }
        let word = word_for(ctx, led, verdict)?;
        led.steps[n - 1].state = to;
        led.push_event(&format!("step {n} {}", to.name()), None);
        Ok(word)
    })?;
    if let Some((journal, first, v)) = word {
        journal.record_lookup(first, v)?;
    }
    Ok(LedgerResult::of(&led, true, false))
}

/// What was read stays with the agent: a ticket step that ran keeps the keys Roj wrote there.
fn takes_proof(led: &Ledger, n: usize, to: StepState) -> Result<()> {
    if led.steps[n - 1].job != TICKET || matches!(to, StepState::Skipped | StepState::Failed) {
        return Ok(());
    }
    Err(Error::new(
        Kind::Usage,
        format!("a {TICKET} step keeps the keys it read, so it takes no --proof"),
    )
    .next(format!(
        "roj ledger step {} {n} --state {}",
        led.id,
        to.name()
    )))
}

/// A read that fails after others worked ends its ticket step with the reason, and the record still
/// says what was read: the keys stay above it. A new reason takes the place of the last one.
fn below_keys(led: &Ledger, n: usize, reason: &str) -> String {
    let kept = led.proofs.get(n - 1).map_or("", String::as_str);
    kept.lines()
        .filter(|line| led.steps[n - 1].job == TICKET && tickets::names_keys(line))
        .chain([reason])
        .collect::<Vec<_>>()
        .join("\n")
}

/// The journal a search's word goes to and the run's first line there, found before the step is
/// saved: a run that this journal does not take is refused with its ledger as it was.
fn word_for(
    ctx: &Ctx,
    led: &Ledger,
    verdict: Option<Verdict>,
) -> Result<Option<(Journal, Line, Verdict)>> {
    let Some(word) = verdict else {
        return Ok(None);
    };
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let first = led.first_line(ctx, &memory, None)?;
    Ok(Some((Journal::open(ctx, &memory)?, first, word)))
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
    led.enter(to, reason);
    Ok(())
}

/// Ends the ledger a run shares its id with, the way `roj done` says the run ended: `done`
/// moves it to done, `partial` and `dropped` stop it. A run with no ledger passes, and a
/// ledger already at that end is left alone, so `roj done` can be run again after it was cut
/// short between the ledger and the journal. Returns the ledger as it ended.
pub(crate) fn end_run_ledger(
    ctx: &Ctx,
    id: &str,
    outcome: &str,
    note: Option<&str>,
) -> Result<Option<Ledger>> {
    let Some(found) = ledger::find_ledger(ctx, id)? else {
        return Ok(None);
    };
    let to = if outcome == "done" {
        RunState::Done
    } else {
        RunState::Stopped
    };
    let (led, _, ()) = Ledger::update(&found.path, |led| {
        if led.state == to {
            Ok(())
        } else {
            move_state(led, to, note)
        }
    })?;
    Ok(Some(led))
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

/// A search that ended is not opened again and keeps its word: the journal may hold it already.
fn ended_search(led: &Ledger, n: usize) -> Error {
    let step = &led.steps[n - 1];
    Error::new(
        Kind::State,
        format!(
            "step {n} ({}) has ended ({}), and a search that ended keeps its word",
            step.job,
            led.search_word().map_or(step.state.name(), Verdict::name)
        ),
    )
    .next(format!(
        "roj ledger show {} names the next step; another search needs a new run",
        led.id
    ))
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

#[cfg(test)]
mod tests;
