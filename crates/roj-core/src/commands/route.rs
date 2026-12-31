//! `roj route`: a short list of the skills and tools that fit a need, with reasons, the
//! playbook that fits, and the honest answer that nothing fits (tech spec, `roj route`).
//!
//! It calls no model, and reads only this machine unless asked to refresh the followed sources
//! first (ADR-0045). A skill's text match is lifted by what ended well in this project and
//! profile, and by the preferences that apply. A skill the ask names is the whole plan.

use crate::error::{Error, Kind, Result};
use crate::feedback;
use crate::follow;
use crate::infinitary;
use crate::jobs::{self, Preference};
use crate::journal::{self, Journal};
use crate::lookup::{self, KnownFix, Lookup};
use crate::manifest::Manifest;
use crate::naming::{self, Named};
use crate::output::Report;
use crate::paths::ScopeKind;
use crate::playbook::{self, Playbook};
use crate::profile;
use crate::rank::{self, rank, words_of_name};
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::starter;
use crate::state::State;
use crate::tickets::TicketStep;
use crate::tool;
use crate::view::{Cell, Mark, Row, View};
use crate::wiki::{self, WikiPages};
use crate::wiki_ask;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::check;
use super::ledger::{ask_strictness, strictest};
use super::load::KINDS;

pub struct RouteArgs {
    pub need: String,
    pub kind: Option<String>,
    pub limit: usize,
    pub host: Option<String>,
    /// Update the followed sources before routing.
    pub refresh: bool,
    /// The host has no terminal, so a search for a known fix cannot run there.
    pub no_terminal: bool,
    /// Up to three short lines of search words for the person's own wikis; with no wiki set they
    /// change nothing.
    pub words: Vec<String>,
}

/// How a skill's past runs in this project move its place: a run that ended `done` lifts
/// most, `partial` less, a run still open a little, `dropped` lowers.
const LIFT_DONE: f64 = 0.30;
const LIFT_PARTIAL: f64 = 0.15;
const LIFT_OPEN: f64 = 0.05;
const LOWER_DROPPED: f64 = 0.30;
/// A skill the preferences name for a job rises by this share of its text match.
const LIFT_PREFERRED: f64 = 0.25;

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct Uses {
    pub runs: u32,
    pub done: u32,
    pub partial: u32,
    pub dropped: u32,
}

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub name: String,
    pub state: State,
    pub scope: ScopeKind,
    /// The text match after the history and preference lifts; only its order means anything.
    pub score: f64,
    /// The share of the need's words the skill's text has, from 0 to 1.
    pub text_match: f64,
    pub used_here: Uses,
    pub preferred_for: Option<String>,
    pub in_playbook: bool,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct StepPick {
    pub n: usize,
    pub job: String,
    pub skill: Option<String>,
    /// `preferred`, `named like the job`, `starter pack` or `text match`; with no skill, who does
    /// the step instead, or null when nothing registered fits.
    pub why: Option<String>,
    pub used_here: u32,
    pub crew: bool,
    pub gate: Option<String>,
    pub optional: bool,
}

impl StepPick {
    /// What both views print where a step has no skill.
    fn who_instead(&self) -> &str {
        self.why.as_deref().unwrap_or("no skill registered")
    }
}

#[derive(Debug, Serialize)]
pub struct PlaybookPick {
    pub name: String,
    pub when: String,
    pub steps: Vec<StepPick>,
}

#[derive(Debug, Serialize)]
pub struct ToolCandidate {
    pub name: String,
    pub use_line: String,
    /// The tool acts outside the machine, so a run waits for a yes.
    pub asks_first: bool,
    pub ready: bool,
    pub text_match: f64,
}

#[derive(Debug, Serialize)]
pub struct RouteResult {
    pub need: String,
    pub kind: String,
    pub project: String,
    pub host: String,
    pub profile: String,
    /// What the refresh did or could not do, when there is something to say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// The registered skills the ask names; they are the plan, so no playbook is offered.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<String>,
    /// Named skills that share a name across sources, one of which the person must pick.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ask_which: Vec<String>,
    /// The sections of the person's own wikis that fit a problem, already searched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wiki: Option<WikiPages>,
    /// The read of the tickets the request names, which comes first in the plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket: Option<TicketStep>,
    /// The search for a known fix, which comes before the playbook's steps when the profile sets
    /// a lookup that covers this request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_fix: Option<KnownFix>,
    pub playbook: Option<PlaybookPick>,
    pub candidates: Vec<Candidate>,
    pub tools: Vec<ToolCandidate>,
    pub none_fits: bool,
    /// How much the settings make Roj wait for a yes: `never`, `chains` or `always`.
    pub ask: String,
    #[serde(skip)]
    next_step: String,
}

pub fn route(ctx: &Ctx, args: &RouteArgs) -> Result<RouteResult> {
    if args.need.trim().is_empty() {
        return Err(Error::new(Kind::Usage, "say what you need")
            .next("roj route \"fix the failing login test\""));
    }
    if let Some(k) = &args.kind
        && !KINDS.contains(&k.as_str())
    {
        return Err(Error::new(
            Kind::Usage,
            format!("--kind must be one of {}, not {k}", KINDS.join(", ")),
        ));
    }
    let limit = args.limit.clamp(1, 5);
    let profile = profile::current(ctx)?;
    let memory = profile::memory(ctx, &profile)?;
    let project = journal::project_id(ctx);
    let refresh = if args.refresh {
        follow::refresh(ctx)
    } else {
        None
    };

    let skills = registered_skills(ctx)?;
    let prefs = jobs::preferences(ctx)?;
    let uses = history(ctx, &memory, &project)?;

    let mut candidates = ranked_skills(&skills, &args.need, &prefs, &uses);
    candidates.truncate(limit);
    let Named {
        skills: named,
        ask_which,
    } = naming::named(&args.need, &skills, &prefs);
    if !named.is_empty() {
        candidates = named_candidates(&named, &skills, &args.need, &prefs, &uses);
    }

    // Playbook and kind
    let books = playbook::all(ctx)?;
    let book = pick_playbook(&books, args.kind.as_deref(), &args.need).filter(|_| named.is_empty());
    let kind = args
        .kind
        .clone()
        .or_else(|| {
            book.map(|b| b.name.clone())
                .filter(|n| KINDS.contains(&n.as_str()))
        })
        .unwrap_or_else(|| "other".into());
    let names_a_skill = !(named.is_empty() && ask_which.is_empty());
    let wikis = wiki::of_profile(ctx, &profile)?;
    let asked = wiki_ask::asked(&args.need, &wikis);
    let ticket = TicketStep::of(ctx, &profile, &args.need, args.no_terminal)?;
    let mut known_fix = known_fix(ctx, &profile, args, |lookup| {
        let named = asked.as_ref().and_then(|a| a.live(lookup, &wikis));
        let covered = !names_a_skill && lookup.kinds.contains(&kind);
        named.or_else(|| covered.then(|| lookup.clone()))
    })?;
    let is_a_problem = kind == "bug" && !names_a_skill;
    let wiki = wiki::for_plan(ctx, &profile, args, wikis, asked, is_a_problem)?;
    let followed: BTreeSet<String> = follow::sources(ctx)?.into_iter().map(|s| s.name).collect();
    let checks = checks_step(&check::of_project(ctx)?);
    let playbook = book.map(|b| playbook_pick(b, &skills, &followed, &prefs, &uses, &checks));
    let mut playbook = playbook.filter(|p| p.steps.iter().any(|s| s.skill.is_some()));
    number_steps(ticket.as_ref(), known_fix.as_mut(), playbook.as_mut());
    if let Some(p) = &playbook {
        for c in &mut candidates {
            c.in_playbook = p.steps.iter().any(|s| s.skill.as_deref() == Some(&c.name));
        }
    }

    // Tools
    let tools = candidate_tools(ctx, &args.need, limit)?;

    let none_fits = candidates.is_empty()
        && tools.is_empty()
        && playbook.is_none()
        && !ticket.as_ref().is_some_and(|t| t.ready)
        && !known_fix.as_ref().is_some_and(|k| k.ready)
        && !wiki.as_ref().is_some_and(WikiPages::any);
    let next_step = next_step(
        &ask_which,
        &named,
        playbook.as_ref(),
        &candidates,
        &tools,
        skills.is_empty(),
    );
    Ok(RouteResult {
        need: args.need.clone(),
        kind,
        project,
        host: infinitary::resolve_host(args.host.as_deref()),
        profile,
        refresh,
        named,
        ask_which,
        wiki,
        ticket,
        known_fix,
        playbook,
        candidates,
        tools,
        none_fits,
        ask: strictest(ctx, Manifest::ask, ask_strictness)?.unwrap_or_else(|| "chains".into()),
        next_step,
    })
}

/// The ticket comes first, then the search, then the playbook's steps.
fn number_steps(
    ticket: Option<&TicketStep>,
    known_fix: Option<&mut KnownFix>,
    playbook: Option<&mut PlaybookPick>,
) {
    let mut before = usize::from(ticket.is_some());
    if let Some(k) = known_fix {
        before += 1;
        k.n = before;
    }
    for s in playbook.into_iter().flat_map(|p| &mut p.steps) {
        s.n += before;
    }
}

/// The search this request starts with: the profile's lookup covers its kind, or the words ask
/// for a wiki it can search, which then says in what spaces. A named skill is the whole plan
/// (ADR-0045), so then only the words count.
fn known_fix(
    ctx: &Ctx,
    profile: &str,
    args: &RouteArgs,
    wanted: impl Fn(&Lookup) -> Option<Lookup>,
) -> Result<Option<KnownFix>> {
    let Some(l) = lookup::of_profile(ctx, profile)?.and_then(|l| wanted(&l)) else {
        return Ok(None);
    };
    Ok(Some(KnownFix::new(
        &l,
        &tool::all_tools(ctx)?,
        args.no_terminal,
    )))
}

/// The one command to run after this answer.
fn next_step(
    ask_which: &[String],
    named: &[String],
    playbook: Option<&PlaybookPick>,
    candidates: &[Candidate],
    tools: &[ToolCandidate],
    nothing_registered: bool,
) -> String {
    if !ask_which.is_empty() {
        format!("ask which one to run: {}", ask_which.join(" or "))
    } else if !named.is_empty() {
        format!("roj load {}", named.join(" "))
    } else if let Some(first) = playbook
        .and_then(|p| p.steps.iter().find_map(|s| s.skill.clone()))
        .or_else(|| candidates.first().map(|c| c.name.clone()))
    {
        format!("roj load {first}")
    } else if let Some(t) = tools.first() {
        format!("roj show {}", t.name)
    } else if nothing_registered {
        "roj add <source>".into()
    } else {
        "answer without a skill, and say that none fits".into()
    }
}

/// Every skill whose text has words of the need, best first.
fn ranked_skills(
    skills: &[SkillInfo],
    need: &str,
    prefs: &[Preference],
    uses: &BTreeMap<String, Uses>,
) -> Vec<Candidate> {
    let texts: Vec<String> = skills
        .iter()
        .map(|s| {
            format!(
                "{} {} {}",
                words_of_name(&s.name),
                s.description,
                words_of_name(&jobs::job_of(prefs, &s.name))
            )
        })
        .collect();
    let mut candidates: Vec<Candidate> = rank(&texts, need)
        .into_iter()
        .map(|r| candidate(&skills[r.index], &r, prefs, uses))
        .collect();
    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.name.cmp(&b.name))
    });
    candidates
}

/// The named skills as candidates, in the order the ask names them, however their text matches.
fn named_candidates(
    named: &[String],
    skills: &[SkillInfo],
    need: &str,
    prefs: &[Preference],
    uses: &BTreeMap<String, Uses>,
) -> Vec<Candidate> {
    named
        .iter()
        .filter_map(|name| skills.iter().find(|s| s.name == *name))
        .map(|s| {
            let text = format!("{} {}", words_of_name(&s.name), s.description);
            let ranked = rank(&[text], need)
                .into_iter()
                .next()
                .unwrap_or(rank::Ranked {
                    index: 0,
                    score: 0.0,
                    share: 0.0,
                });
            candidate(s, &ranked, prefs, uses)
        })
        .collect()
}

/// Every registered skill whose files can be read, the project's copy first.
fn registered_skills(ctx: &Ctx) -> Result<Vec<SkillInfo>> {
    let mut out: Vec<SkillInfo> = Vec::new();
    for scope in ctx.scopes() {
        for info in skills_in(ctx, &scope)? {
            if info.state.loadable() && !out.iter().any(|s| s.name == info.name) {
                out.push(info);
            }
        }
    }
    Ok(out)
}

/// What each skill's runs in this project and profile ended as, from the latest snapshots.
fn history(ctx: &Ctx, memory: &profile::Memory, project: &str) -> Result<BTreeMap<String, Uses>> {
    let journal = Journal::open(ctx, memory)?;
    let mut uses: BTreeMap<String, Uses> = BTreeMap::new();
    for run in journal.read()?.runs {
        if run.latest.project != project {
            continue;
        }
        for name in &run.latest.skills {
            let u = uses.entry(name.clone()).or_default();
            u.runs += 1;
            match run.latest.outcome.as_str() {
                "done" => u.done += 1,
                "partial" => u.partial += 1,
                "dropped" => u.dropped += 1,
                _ => {}
            }
        }
    }
    Ok(uses)
}

fn candidate(
    skill: &SkillInfo,
    r: &rank::Ranked,
    prefs: &[Preference],
    uses: &BTreeMap<String, Uses>,
) -> Candidate {
    let seen = uses.get(&skill.name).copied().unwrap_or_default();
    let open = seen.runs - seen.done - seen.partial - seen.dropped;
    let history = LIFT_DONE * f64::from(seen.done)
        + LIFT_PARTIAL * f64::from(seen.partial)
        + LIFT_OPEN * f64::from(open)
        - LOWER_DROPPED * f64::from(seen.dropped);
    // Only the line that wins its job counts: a general pick that a project or profile line
    // overrides is not the preference.
    let preferred_for = prefs
        .iter()
        .find(|p| {
            p.line.skill == skill.name
                && jobs::preferred(prefs, &p.line.job).is_some_and(|w| w.line.skill == skill.name)
        })
        .map(|p| p.line.job.clone());
    let lift = 1.0
        + history.clamp(-0.6, 1.5)
        + if preferred_for.is_some() {
            LIFT_PREFERRED
        } else {
            0.0
        };
    let score = f64::from(r.score) * lift.max(0.1);
    let mut reason = format!("text match {:.2}", r.share);
    if seen.runs == 0 {
        reason.push_str(", never used here");
    } else {
        let _ = write!(reason, ", used here {}x", seen.runs);
        let mut ended = Vec::new();
        if seen.done > 0 {
            ended.push(format!("{} done", seen.done));
        }
        if seen.partial > 0 {
            ended.push(format!("{} partial", seen.partial));
        }
        if seen.dropped > 0 {
            ended.push(format!("{} dropped", seen.dropped));
        }
        if !ended.is_empty() {
            let _ = write!(reason, " ({})", ended.join(", "));
        }
    }
    if let Some(job) = &preferred_for {
        let _ = write!(reason, ", preferred for {job}");
    }
    Candidate {
        name: skill.name.clone(),
        state: skill.state,
        scope: skill.scope,
        score: (score * 100.0).round() / 100.0,
        text_match: (r.share * 100.0).round() / 100.0,
        used_here: seen,
        preferred_for,
        in_playbook: false,
        reason,
    }
}

/// The playbook named by `--kind`, else the one for comments received when the words say so, else
/// the one whose `when` text fits the need best. That text cannot choose the one for comments: its
/// words stand as often in a request to give a review.
fn pick_playbook<'a>(
    books: &'a [Playbook],
    kind: Option<&str>,
    need: &str,
) -> Option<&'a Playbook> {
    if let Some(k) = kind.or_else(|| feedback::received(need).then_some(feedback::KIND)) {
        return books.iter().find(|b| b.name == k);
    }
    let books: Vec<&Playbook> = books.iter().filter(|b| b.name != feedback::KIND).collect();
    let texts: Vec<String> = books
        .iter()
        .map(|b| format!("{} {}", b.name, b.when))
        .collect();
    rank(&texts, need).first().map(|r| books[r.index])
}

fn playbook_pick(
    book: &Playbook,
    skills: &[SkillInfo],
    followed: &BTreeSet<String>,
    prefs: &[Preference],
    uses: &BTreeMap<String, Uses>,
    checks: &str,
) -> PlaybookPick {
    let steps = book
        .steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let pick = skill_for_job(&step.job, skills, followed, prefs, checks);
            StepPick {
                n: i + 1,
                job: step.job.clone(),
                used_here: pick
                    .as_ref()
                    .and_then(|(name, _)| uses.get(name.as_ref()?))
                    .map_or(0, |u| u.runs),
                skill: pick.as_ref().and_then(|(n, _)| n.clone()),
                why: pick.map(|(_, why)| why),
                crew: step.crew,
                gate: step.gate.clone(),
                optional: step.optional,
            }
        })
        .collect();
    PlaybookPick {
        name: book.name.clone(),
        when: book.when.clone(),
        steps,
    }
}

/// What a `checks` step prints where another step has its skill. An agent copies that text into its
/// plan, so it has the form of a plan's step, with the only names a plan's `checks` takes, and says
/// what runs them (issue #303).
fn checks_step(checks: &[(String, String)]) -> String {
    if checks.is_empty() {
        return "no skill and no [checks] in roj.toml: run the project's own tests".into();
    }
    let names: Vec<&str> = checks.iter().map(|(name, _)| name.as_str()).collect();
    format!("checks: {} (no skill: run roj check)", names.join(", "))
}

/// The skill that does a job: the preference order first (the project's file, the profile,
/// the general pick), else a registered skill named like the job, else the starter pack's skill
/// for it when that is registered, else the best text match for what the job is. A followed
/// skill is never picked in the last two ways (ADR-0045): the person's own skills are asked for
/// by name, and a playbook step must not take one on a likeness of words.
/// A pick with no skill names who does the job instead; no pick means nothing registered fits.
fn skill_for_job(
    job: &str,
    skills: &[SkillInfo],
    followed: &BTreeSet<String>,
    prefs: &[Preference],
    checks: &str,
) -> Option<(Option<String>, String)> {
    if let Some(p) = jobs::preferred(prefs, job)
        && skills.iter().any(|s| s.name == p.line.skill)
    {
        return Some((Some(p.line.skill.clone()), "preferred".into()));
    }
    // ADR-0011: checks are commands, because a skill is advice a model may skip. A skill whose
    // name or text says "check" must not take their place unasked.
    if job == "checks" {
        return Some((None, checks.into()));
    }
    if let Some(s) = skills.iter().find(|s| s.skill == job) {
        return Some((Some(s.name.clone()), "named like the job".into()));
    }
    let skills: Vec<&SkillInfo> = skills
        .iter()
        .filter(|s| !(s.scope == ScopeKind::Machine && followed.contains(&s.source)))
        .collect();
    if let Some(pick) = starter::pick(job)
        && skills.iter().any(|s| s.name == pick)
    {
        return Some((Some(pick.into()), "starter pack".into()));
    }
    let texts: Vec<String> = skills
        .iter()
        .map(|s| format!("{} {}", words_of_name(&s.name), s.description))
        .collect();
    // A skill must carry the job's own words in its name or description to stand in for it.
    rank(&texts, &playbook::job_words(job))
        .into_iter()
        .find(|r| r.share >= 0.25)
        .map(|r| (Some(skills[r.index].name.clone()), "text match".into()))
}

fn candidate_tools(ctx: &Ctx, need: &str, limit: usize) -> Result<Vec<ToolCandidate>> {
    let all = tool::all_tools(ctx)?;
    let texts: Vec<String> = all
        .iter()
        .map(|t| format!("{} {}", words_of_name(&t.name), t.use_line))
        .collect();
    Ok(rank(&texts, need)
        .into_iter()
        .take(limit)
        .map(|r| {
            let t = &all[r.index];
            ToolCandidate {
                name: t.name.clone(),
                use_line: t.use_line.clone(),
                asks_first: t.outside,
                ready: t.ready(),
                text_match: (r.share * 100.0).round() / 100.0,
            }
        })
        .collect())
}

/// A candidate's reason as a person reads it: the share of words matched stays in the JSON.
fn reason_words(reason: &str) -> String {
    reason
        .split(", ")
        .map(|part| match part.strip_prefix("text match ") {
            Some(n) if n.parse::<f64>().is_ok() => "text match".to_string(),
            _ => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn step_rows(p: &PlaybookPick) -> Vec<Row> {
    p.steps
        .iter()
        .map(|s| {
            let mut notes: Vec<String> = Vec::new();
            if s.used_here > 0 {
                notes.push(format!("used here {}x", s.used_here));
            }
            if s.crew {
                notes.push("by a subagent".into());
            }
            if let Some(g) = &s.gate {
                notes.push(format!("gate: {g}"));
            }
            if s.optional {
                notes.push("optional".into());
            }
            Row::new(vec![
                Cell::dim(s.n.to_string()),
                Cell::name(s.job.clone()),
                match &s.skill {
                    Some(name) => Cell::name(name.clone()),
                    None => Cell::dim(s.who_instead().to_string()),
                },
                Cell::dim(notes.join(" · ")),
            ])
        })
        .collect()
}

fn tool_rows(tools: &[ToolCandidate]) -> Vec<Row> {
    tools
        .iter()
        .map(|t| {
            let mut notes: Vec<&str> = Vec::new();
            if t.asks_first {
                notes.push("asks first");
            }
            if !t.ready {
                notes.push("not found");
            }
            Row::new(vec![
                Cell::name(t.name.clone()),
                Cell::dim(notes.join(", ")),
                Cell::prose(t.use_line.clone()),
            ])
        })
        .collect()
}

impl RouteResult {
    /// The search found something to open in the person's own wikis, those the request names when
    /// it names any.
    fn has_pages(&self) -> bool {
        self.wiki.as_ref().is_some_and(|w| !w.hits.is_empty())
    }

    /// The steps that come before the playbook's, and what the plan says of them.
    fn first_rows(&self) -> Vec<Row> {
        let ticket = self.ticket.iter().map(TicketStep::row);
        ticket
            .chain(self.known_fix.iter().map(KnownFix::row))
            .collect()
    }

    fn first_words(&self) -> &'static str {
        match (&self.ticket, &self.known_fix) {
            (Some(_), Some(_)) => "the ticket, then a known fix, then ",
            (Some(_), None) => "the ticket first, then ",
            (None, Some(_)) => "a known fix first, then ",
            (None, None) => "",
        }
    }

    /// The skills a small job needs: for a bug or a feature tests first and then the one that keeps
    /// the code small, and for review comments first the one that judges them. Where one that follows
    /// is only a guess from text, a small change does not pay for it. A smaller model takes the last
    /// line of this answer as its order: where it names only the playbook's first skill, a small fix
    /// gets a playbook, and where it leaves out that nothing goes outside, "fix it and push" goes on
    /// without a yes.
    fn small_job(&self) -> Option<String> {
        let (first, then): (&str, &[&str]) = match self.kind.as_str() {
            "bug" | "feature" => ("tdd", &["simplify"]),
            feedback::KIND => ("receive-review", &["tdd", "simplify"]),
            _ => return None,
        };
        let steps = &self.playbook.as_ref()?.steps;
        let step = |job: &str| steps.iter().find(|s| s.job == job);
        let mut skills = step(first)?.skill.clone()?;
        for job in then {
            if let Some(s) = step(job).filter(|s| s.why.as_deref() != Some("text match"))
                && let Some(name) = &s.skill
            {
                let _ = write!(skills, " {name}");
            }
        }
        let yes = if self.ask == "always" {
            "after a yes"
        } else {
            "without asking"
        };
        Some(format!(
            "small job in this project (at most two source files and their tests, nothing sent outside): go on {yes}, roj load {skills} --kind {} --mode direct; larger: plan the playbook",
            self.kind
        ))
    }
}

impl Report for RouteResult {
    fn view(&self, v: &mut View) {
        let also: Vec<&Candidate> = self.candidates.iter().filter(|c| !c.in_playbook).collect();
        match &self.playbook {
            None if !self.named.is_empty() => {
                v.answer(
                    Mark::Plain,
                    if self.ask_which.is_empty() {
                        format!("You named {}", self.named.join(", "))
                    } else {
                        format!("Which one: {}", self.ask_which.join(" or "))
                    },
                );
            }
            Some(p) => {
                v.answer(
                    Mark::Plain,
                    format!(
                        "{} · {}the {} playbook, {} steps",
                        capitalised(&self.kind),
                        self.first_words(),
                        p.name,
                        p.steps.len()
                    ),
                );
                let mut rows = self.first_rows();
                rows.extend(step_rows(p));
                v.table(rows);
            }
            None if self.none_fits => {
                v.answer(
                    Mark::Nothing,
                    format!("Nothing registered fits \"{}\"", self.need),
                );
            }
            None => {
                v.answer(Mark::Plain, format!("Best fits for \"{}\"", self.need));
            }
        }
        if let Some(w) = &self.wiki {
            v.section("In your wiki");
            w.show(v);
        }
        let first = self.first_rows();
        if self.playbook.is_none() && !first.is_empty() {
            v.section("First").table(first);
        }
        if !also.is_empty() {
            let heading = if self.playbook.is_some() {
                "Also fits"
            } else {
                "Skills"
            };
            v.section(heading).table(
                also.iter()
                    .map(|c| {
                        Row::new(vec![
                            Cell::name(c.name.clone()),
                            Cell::dim(reason_words(&c.reason)),
                        ])
                    })
                    .collect(),
            );
        }
        if !self.tools.is_empty() {
            v.section("Tools").table(tool_rows(&self.tools));
        }
        let ask = match self.ask.as_str() {
            "chains" => Some("asks first for a chain"),
            "always" => Some("asks first every time"),
            _ => None,
        };
        let mut context: Vec<String> = [&self.project, &self.host]
            .into_iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect();
        context.push(format!("profile {}", self.profile));
        context.extend(ask.map(str::to_string));
        v.context(context.join(" · "));
        if let Some(line) = &self.refresh {
            v.context(line.clone());
        }
        // "Answer without a skill" and a search that starts inside /roj are the agent's to do;
        // a person has nothing to run.
        let agent_first = self.ticket.is_some()
            || self.known_fix.is_some()
            || self.wiki.as_ref().is_some_and(WikiPages::any);
        if !self.none_fits && !agent_first {
            v.next(self.next_step.clone(), None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "kind: {}  project: {}  host: {}  profile: {}  ask: {}",
            self.kind, self.project, self.host, self.profile, self.ask
        )];
        if let Some(line) = &self.refresh {
            lines.push(format!("refresh: {line}"));
        }
        if !self.named.is_empty() {
            lines.push(format!("named: {}", self.named.join(" ")));
        }
        if !self.ask_which.is_empty() {
            lines.push(format!("ask_which: {}", self.ask_which.join(" ")));
        }
        if let Some(w) = &self.wiki {
            lines.extend(w.lines());
        }
        lines.extend(self.ticket.iter().map(TicketStep::line));
        lines.extend(self.known_fix.iter().map(KnownFix::line));
        if let Some(p) = &self.playbook {
            lines.push(format!("playbook: {} ({} steps)", p.name, p.steps.len()));
            for s in &p.steps {
                let mut line = format!("  {} {}", s.n, s.job);
                match &s.skill {
                    Some(name) => {
                        let _ = write!(line, "  {name}");
                        if s.used_here > 0 {
                            let _ = write!(line, "  used here {}x", s.used_here);
                        }
                    }
                    None => {
                        let _ = write!(line, "  {}", s.who_instead());
                    }
                }
                if s.crew {
                    line.push_str("  crew");
                }
                if let Some(g) = &s.gate {
                    let _ = write!(line, "  gate: {g}");
                }
                if s.optional {
                    line.push_str("  optional");
                }
                lines.push(line);
            }
        }
        let also: Vec<&Candidate> = self.candidates.iter().filter(|c| !c.in_playbook).collect();
        lines.push(format!("also[{}]:", also.len()));
        for c in also {
            lines.push(format!("  {}  {}", c.name, c.reason));
        }
        lines.push(format!("tools[{}]:", self.tools.len()));
        for t in &self.tools {
            lines.push(format!(
                "  {}  {}{}{}",
                t.name,
                t.use_line,
                if t.asks_first { "  asks first" } else { "" },
                if t.ready { "" } else { "  not found" },
            ));
        }
        lines.push(format!("none_fits: {}", self.none_fits));
        lines
    }

    fn next(&self) -> Option<String> {
        // Whether a page or a search fits is judged by the ticket's text, so its read comes before
        // both; ticket.md says how they go together.
        if let Some(next) = self.ticket.as_ref().and_then(|t| t.next)
            && self.ask_which.is_empty()
        {
            return Some(next.into());
        }
        // The pages cost nothing to have been searched, so they come before any other search.
        if self.has_pages() && self.ask_which.is_empty() {
            return Some(
                "read wiki.md beside the skill, then open the pages that fit, at most three".into(),
            );
        }
        // Loading a skill comes after the search, so the agent is not sent there first.
        if self.known_fix.as_ref().is_some_and(|k| !k.no_terminal) && self.ask_which.is_empty() {
            return Some(
                "read known-fix.md beside the skill, show the plan with its step 1 and wait for a yes"
                    .into(),
            );
        }
        if self.wiki.as_ref().is_some_and(WikiPages::any) && self.ask_which.is_empty() {
            return Some(
                "read wiki.md beside the skill: the wiki that was named has no page, another has"
                    .into(),
            );
        }
        Some(self.small_job().unwrap_or_else(|| self.next_step.clone()))
    }
}

#[cfg(test)]
mod tests;
