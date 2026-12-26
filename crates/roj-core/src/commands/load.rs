//! `roj load`: where a registered skill's files are, so the host reads them by path, and one
//! journal line for the choice. `--step` arrives with the ledger.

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
pub(crate) const KINDS: [&str; 9] = [
    "idea", "feature", "bug", "refactor", "review", "research", "docs", "other", "act",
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

/// The registered skill behind each name, or the error that says what is wrong with one.
fn pick<'a>(all: &'a [SkillInfo], names: &[String]) -> Result<Vec<&'a SkillInfo>> {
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

pub fn load(ctx: &Ctx, args: &LoadArgs) -> Result<LoadResult> {
    if let Some(k) = &args.kind {
        one_of(k, &KINDS, "--kind")?;
    }
    if let Some(m) = &args.mode {
        one_of(m, &MODES, "--mode")?;
    }
    let mut all: Vec<SkillInfo> = Vec::new();
    // Project first: inside a project, the project's pin is the one that loads.
    for scope in ctx.scopes() {
        if args.scope.is_some_and(|k| k != scope.kind) {
            continue;
        }
        all.extend(skills_in(ctx, &scope)?);
    }

    let chosen = pick(&all, &args.names)?;

    let mut loaded = Vec::new();
    for info in &chosen {
        loaded.push(LoadedSkill {
            name: info.name.clone(),
            state: info.state,
            scope: info.scope,
            commit: info.commit.clone(),
            description: info.description.clone(),
            path: display(&info.work_dir),
            files: skill::file_list(&info.work_dir)?,
        });
    }
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let journal = Journal::open(ctx, &memory)?;
    let names: Vec<String> = loaded.iter().map(|l| l.name.clone()).collect();
    let seeded = match args.run.as_deref() {
        Some(id) => ledger::find_ledger(ctx, id)?,
        None => None,
    };
    let line = journal.append(args.run.as_deref(), |previous| {
        match (&args.run, previous) {
            // A ledger's id is also its run's id: the run opens on its first load.
            (Some(id), None) if seeded.is_some() => seeded.as_ref().map_or_else(
                || Err(Error::new(Kind::NotFound, format!("no run {id}"))),
                |led| {
                    let mut line = started(ctx, args, &memory.profile, &names);
                    line.id.clone_from(id);
                    line.kind.clone_from(&led.kind);
                    line.need.clone_from(&led.words);
                    if args.mode.is_none() {
                        line.mode.clone_from(&led.mode);
                    }
                    Ok(line)
                },
            ),
            (Some(id), None) => Err(Error::new(
                Kind::NotFound,
                format!(
                    "no run {id} in the {} journal of this machine",
                    memory.profile
                ),
            )
            .next("roj load <skill> starts a run and prints its id")),
            (_, Some(prev)) => {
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
                    next.host = infinitary::resolve_host(args.host.as_deref());
                }
                Ok(next)
            }
            (None, None) => Ok(started(ctx, args, &memory.profile, &names)),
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
            if args.playbook.is_some() || names.len() > 1 {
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
            .filter(|s| !matches!(s.state, State::Current | State::Edited))
            .map(|s| {
                Row::new(vec![
                    Cell::Mark(Mark::Attention),
                    Cell::name(format!("{} is {}", s.name, s.state.name())),
                    Cell::dim(format!("way out: {}", s.state.way_out())),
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
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for s in &self.loaded {
            lines.push(format!(
                "loaded: {}  state: {}  scope: {}",
                s.name,
                s.state.name(),
                s.scope.name()
            ));
            if !matches!(s.state, State::Current | State::Edited) {
                lines.push(format!(
                    "warning: {} is {}; way out: {}",
                    s.name,
                    s.state.name(),
                    s.state.way_out()
                ));
            }
            lines.push(format!("path: {}", s.path));
            lines.push(format!("files[{}]: {}", s.files.len(), s.files.join(", ")));
        }
        lines.push(format!("run: {}  journal: {}", self.run, self.journal));
        lines
    }

    fn next(&self) -> Option<String> {
        Some("read SKILL.md at path".into())
    }
}
