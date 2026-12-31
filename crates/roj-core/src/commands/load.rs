//! `roj load`: where a registered skill's files are and what its `SKILL.md` says, so the agent
//! follows it without opening the file, and one journal line for the choice.

use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::infinitary;
use crate::journal::{self, Journal, Line};
use crate::ledger;
use crate::output::Report;
use crate::paths::{ScopeKind, display};
use crate::profile;
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::skill;
use crate::state::State;
use crate::view::{Cell, Mark, Row, View, friendly_path, plural};
use serde::Serialize;
use std::collections::BTreeSet;

pub struct LoadArgs {
    pub names: Vec<String>,
    pub scope: Option<ScopeKind>,
    /// Add these skills to a run that `roj load` or an earlier call started.
    pub run: Option<String>,
    /// The need's words, its kind, the host and the playbook, as `roj route` gave them.
    pub need: Option<String>,
    pub kind: Option<String>,
    pub host: Option<String>,
    pub playbook: Option<String>,
    pub mode: Option<String>,
}

/// The kinds of need a journal line may carry (tech spec, the journal).
pub(crate) const KINDS: [&str; 10] = [
    "idea", "feature", "bug", "refactor", "review", "feedback", "research", "docs", "other", "act",
];
const MODES: [&str; 4] = ["direct", "playbook", "crew", "handoff"];

fn one_of(value: &str, allowed: &[&str], what: &str) -> Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(Error::new(
            Kind::Usage,
            format!("{what} must be one of {}, not {value}", allowed.join(", ")),
        ))
    }
}

/// The skills `roj load` finds, the project's first: inside a project, its pin is the one that loads.
pub(crate) fn registered(ctx: &Ctx, only: Option<ScopeKind>) -> Result<Vec<SkillInfo>> {
    let mut all = Vec::new();
    let wanted = |kind| only.is_none_or(|k| k == kind);
    for scope in ctx.scopes().iter().filter(|s| wanted(s.kind)) {
        all.extend(skills_in(ctx, scope)?);
    }
    Ok(all)
}

/// The registered skill behind each name, or the error that says what is wrong with one.
pub(crate) fn pick<'a>(all: &'a [SkillInfo], names: &[String]) -> Result<Vec<&'a SkillInfo>> {
    let mut chosen = Vec::new();
    for name in names {
        let hit = all.iter().find(|i| &i.name == name);
        let Some(info) = hit else {
            let tail = name.rsplit('/').next().unwrap_or(name);
            let mut near: Vec<&str> = all
                .iter()
                .filter(|i| i.skill == tail || i.name.contains(tail))
                .map(|i| i.name.as_str())
                .collect();
            if near.is_empty() {
                near = all.iter().take(8).map(|i| i.name.as_str()).collect();
            }
            let next = if near.is_empty() {
                "roj add <source>".to_string()
            } else {
                format!("registered: {}", near.join(", "))
            };
            return Err(
                Error::new(Kind::NotRegistered, format!("{name} is not registered")).next(next),
            );
        };
        if !info.state.loadable() {
            return Err(Error::new(
                Kind::State,
                format!(
                    "{name} is {}: its working copy cannot be read",
                    info.state.name()
                ),
            )
            .next(info.state.way_out()));
        }
        chosen.push(info);
    }
    Ok(chosen)
}

/// The skills asked for, then each one that a text among them only calls (ADR-0052), once. A longer
/// text keeps the skills it calls to itself: the agent hears how to load one when it gets there.
fn with_called(all: &[SkillInfo], asked: Vec<&SkillInfo>) -> Result<Vec<LoadedSkill>> {
    let mut loaded = asked
        .into_iter()
        .map(|info| LoadedSkill::read(info, None))
        .collect::<Result<Vec<_>>>()?;
    let mut at = 0;
    while at < loaded.len() {
        let by = loaded[at].name.clone();
        let source = by.split_once('/').map_or("", |(source, _)| source);
        let text = loaded[at].text.clone().unwrap_or_default();
        let says_more = text.trim().contains('\n');
        for called in skill::calls(&text) {
            let name = format!("{source}/{called}");
            if loaded.iter().any(|l| l.name == name) {
                continue;
            }
            let here = all.iter().find(|i| i.name == name);
            match here.filter(|i| i.state.loadable()) {
                Some(_) if says_more => {
                    loaded[at].calls.insert(name);
                }
                Some(info) => loaded.push(LoadedSkill::read(info, Some(by.clone()))?),
                // Among other words a quoted name may be no skill at all.
                None if says_more => {}
                None => loaded[at].calls_without.push(AbsentSkill::new(name, here)),
            }
        }
        at += 1;
    }
    Ok(loaded)
}

pub fn load(ctx: &Ctx, args: &LoadArgs) -> Result<LoadResult> {
    if let Some(k) = &args.kind {
        one_of(k, &KINDS, "--kind")?;
    }
    if let Some(m) = &args.mode {
        one_of(m, &MODES, "--mode")?;
    }
    let all = registered(ctx, args.scope)?;
    let loaded = with_called(&all, pick(&all, &args.names)?)?;
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let journal = Journal::open(ctx, &memory)?;
    let names: Vec<String> = loaded.iter().map(|l| l.name.clone()).collect();
    let host = args.host.as_deref();
    let planned = match args.run.as_deref() {
        Some(id) => ledger::find_ledger(ctx, id)?,
        None => None,
    };
    let first = planned
        .map(|led| led.first_line(ctx, &memory, host))
        .transpose()?;
    let line = journal.append(args.run.as_deref(), |previous| {
        match (&args.run, previous, first) {
            // A ledger's id is also its run's id: the run opens on its first load.
            (Some(_), None, Some(first)) => Ok(Line {
                playbook: args.playbook.clone(),
                mode: args.mode.clone().unwrap_or(first.mode),
                skills: names,
                ..first
            }),
            (Some(id), None, None) => Err(Error::new(
                Kind::NotFound,
                format!(
                    "no run {id} in the {} journal of this machine",
                    memory.profile
                ),
            )
            .next("roj load <skill> starts a run and prints its id")),
            (_, Some(prev), _) => {
                let mut next = prev.clone();
                next.seq += 1;
                next.t = clock::now();
                for n in &names {
                    if !next.skills.contains(n) {
                        next.skills.push(n.clone());
                    }
                }
                // A run that began with a search has a line before its first load, which is the
                // first command that knows the playbook and, after a skipped search, the host.
                if next.playbook.is_none() {
                    next.playbook.clone_from(&args.playbook);
                }
                if next.host == "unknown" {
                    next.host = infinitary::resolve_host(host);
                }
                Ok(next)
            }
            (None, None, _) => Ok(started(ctx, args, &memory.profile, &names)),
        }
    })?;
    Ok(LoadResult {
        loaded,
        run: line.id,
        journal: memory.profile,
    })
}

/// The first line of a run: what the person asked for and which skills it loaded.
fn started(ctx: &Ctx, args: &LoadArgs, profile: &str, names: &[String]) -> Line {
    Line {
        id: clock::new_id(),
        seq: 1,
        t: clock::now(),
        project: journal::project_id(ctx),
        host: infinitary::resolve_host(args.host.as_deref()),
        profile: profile.to_string(),
        kind: args.kind.clone().unwrap_or_else(|| "other".into()),
        need: args.need.clone().unwrap_or_default(),
        playbook: args.playbook.clone(),
        mode: args.mode.clone().unwrap_or_else(|| {
            // The names asked for: a skill that one of them calls makes no playbook.
            if args.playbook.is_some() || args.names.len() > 1 {
                "playbook"
            } else {
                "direct"
            }
            .into()
        }),
        skills: names.to_vec(),
        tools: Vec::new(),
        outcome: "started".into(),
        lookup: None,
        wiki: None,
        note: None,
    }
}

#[derive(Debug, Serialize)]
pub struct LoadResult {
    pub loaded: Vec<LoadedSkill>,
    /// The run this load belongs to; `roj done --run` ends it.
    pub run: String,
    /// The profile whose journal got the line.
    pub journal: String,
}

#[derive(Debug, Serialize)]
pub struct LoadedSkill {
    pub name: String,
    pub state: State,
    pub scope: ScopeKind,
    pub commit: Option<String>,
    pub description: String,
    pub path: String,
    pub files: Vec<String>,
    /// `SKILL.md` below its header.
    pub text: Option<String>,
    /// Why there is no `text`. The JSON leaves it out: `roj mcp` passes that on with a text of its
    /// own, beside which a reason would be untrue.
    #[serde(skip)]
    pub text_left_out: Option<String>,
    /// The skill whose text only calls this one, which nobody asked for by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub called_by: Option<String>,
    /// The registered skills this one's text calls at a step of its own.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub calls: BTreeSet<String>,
    /// The skills this one's text only calls that could not be loaded with it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calls_without: Vec<AbsentSkill>,
}

/// A called skill that is not here to load.
#[derive(Debug, Serialize)]
pub struct AbsentSkill {
    pub name: String,
    /// `not registered`, or the state of its working copy.
    pub is: String,
    pub way_out: String,
}

impl AbsentSkill {
    fn new(name: String, here: Option<&SkillInfo>) -> AbsentSkill {
        let (is, way_out) = match here {
            Some(info) => (info.state.name(), info.state.way_out().to_string()),
            None => ("not registered", format!("roj add {name}")),
        };
        AbsentSkill {
            is: is.into(),
            name,
            way_out,
        }
    }
}

impl LoadedSkill {
    fn read(info: &SkillInfo, called_by: Option<String>) -> Result<LoadedSkill> {
        let (text, text_left_out) = match skill::text(&info.work_dir) {
            Ok(text) => (Some(text), None),
            Err(why) => (None, Some(why)),
        };
        Ok(LoadedSkill {
            name: info.name.clone(),
            state: info.state,
            scope: info.scope,
            commit: info.commit.clone(),
            description: info.description.clone(),
            path: display(&info.work_dir),
            files: skill::file_list(&info.work_dir)?,
            text,
            text_left_out,
            called_by,
            calls: BTreeSet::new(),
            calls_without: Vec::new(),
        })
    }

    /// What the agent has to know before it follows the skill, each with its way out.
    fn warnings(&self) -> Vec<(String, String)> {
        let odd = !matches!(self.state, State::Current | State::Edited);
        let own = odd.then(|| {
            let what = format!("{} is {}", self.name, self.state.name());
            (what, self.state.way_out().to_string())
        });
        let absent = self.calls_without.iter().map(|a| {
            let what = format!("{} calls {}, which is {}", self.name, a.name, a.is);
            (what, a.way_out.clone())
        });
        own.into_iter().chain(absent).collect()
    }

    /// The line above the skill's text, or the one in its place, and the text's own lines.
    fn text_lines(&self) -> (String, Vec<String>) {
        let Some(text) = &self.text else {
            let why = self.text_left_out.as_deref().unwrap_or_default();
            return (format!("text of {} left out: {why}", self.name), Vec::new());
        };
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        // The count says where the skill's words end, whatever they look like.
        let why = match &self.called_by {
            Some(by) => format!(", which {by} calls"),
            None => String::new(),
        };
        let head = format!("text of {}{why} [{} lines]:", self.name, lines.len());
        (head, lines)
    }
}

impl Report for LoadResult {
    fn view(&self, v: &mut View) {
        match self.loaded.as_slice() {
            [one] => v.answer(Mark::Ok, format!("Loaded {}", one.name)),
            many => v.answer(
                Mark::Ok,
                format!(
                    "Loaded {} {}",
                    many.len(),
                    plural(many.len(), "skill", "skills")
                ),
            ),
        };
        let warnings: Vec<Row> = self
            .loaded
            .iter()
            .flat_map(LoadedSkill::warnings)
            .map(|(what, way_out)| {
                Row::new(vec![
                    Cell::Mark(Mark::Attention),
                    Cell::name(what),
                    Cell::dim(format!("way out: {way_out}")),
                ])
            })
            .collect();
        v.table(warnings);
        let many = self.loaded.len() > 1;
        for s in &self.loaded {
            if many {
                v.section(s.name.clone());
            }
            v.pairs(vec![
                ("Path", friendly_path(&s.path)),
                ("Files", s.files.join(", ")),
            ]);
        }
        v.context(format!("run {} · journal {}", self.run, self.journal));
        let mut texts = Vec::new();
        for s in &self.loaded {
            if !texts.is_empty() {
                texts.push(String::new());
            }
            let (head, text) = s.text_lines();
            texts.push(head);
            texts.extend(text);
        }
        v.raw(texts);
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for s in &self.loaded {
            let called_by = match &s.called_by {
                Some(by) => format!("  called by: {by}"),
                None => String::new(),
            };
            lines.push(format!(
                "loaded: {}  state: {}  scope: {}{called_by}",
                s.name,
                s.state.name(),
                s.scope.name()
            ));
            for (what, way_out) in s.warnings() {
                lines.push(format!("warning: {what}; way out: {way_out}"));
            }
            lines.push(format!("path: {}", s.path));
            lines.push(format!("files[{}]: {}", s.files.len(), s.files.join(", ")));
        }
        // Before the texts: an app that cuts a long output keeps its start, and the run id with it.
        lines.push(format!("run: {}  journal: {}", self.run, self.journal));
        for s in &self.loaded {
            let (head, text) = s.text_lines();
            lines.push(head);
            lines.extend(text);
        }
        lines
    }

    fn next(&self) -> Option<String> {
        let printed = self.loaded.iter().filter(|s| s.text.is_some()).count();
        let next = if printed == self.loaded.len() {
            "follow the text; open another file at path only when it names one"
        } else if printed == 0 {
            "read SKILL.md at path"
        } else {
            "follow each text; read SKILL.md at path for a skill whose text is left out"
        };
        let calls: BTreeSet<&str> = self
            .loaded
            .iter()
            .flat_map(|s| s.calls.iter().map(String::as_str))
            .collect();
        if calls.is_empty() {
            return Some(next.into());
        }
        let calls: Vec<&str> = calls.into_iter().collect();
        Some(format!(
            "{next}; where it calls the Skill tool, run roj load {} --run {}",
            calls.join(" "),
            self.run
        ))
    }
}
