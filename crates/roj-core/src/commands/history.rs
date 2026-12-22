//! `roj history`: what the journal says was used, by project, for one profile or every one.

use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::journal::{self, Journal, Read};
use crate::output::Report;
use crate::profile::{self, StoreKind};
use crate::registry::Ctx;
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::collections::BTreeMap;

pub struct HistoryArgs {
    /// A project's name as the journal has it, or `.` for this one.
    pub project: Option<String>,
    /// Every profile, each under its own heading.
    pub all: bool,
    /// Only runs that began on or after this date, `YYYY-MM-DD`.
    pub since: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Count {
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Serialize)]
pub struct ProjectHistory {
    pub project: String,
    pub runs: u32,
    pub hosts: Vec<Count>,
    pub skills: Vec<Count>,
    pub tools: Vec<Count>,
}

#[derive(Debug, Serialize)]
pub struct ProfileHistory {
    pub profile: String,
    pub store: StoreKind,
    pub runs: u32,
    pub projects: Vec<ProjectHistory>,
}

#[derive(Debug, Serialize)]
pub struct HistoryResult {
    pub profiles: Vec<ProfileHistory>,
    /// Journal lines that could not be read, as `file:line`; they are skipped.
    pub unreadable: Vec<String>,
}

pub fn history(ctx: &Ctx, args: &HistoryArgs) -> Result<HistoryResult> {
    let since = match &args.since {
        Some(d) => Some(clock::parse(d).filter(|_| d.len() == 10).ok_or_else(|| {
            Error::new(
                Kind::Usage,
                format!("--since wants a date like 2026-12-01, not {d}"),
            )
        })?),
        None => None,
    };
    let names = if args.all {
        let mut all = profile::known(ctx)?;
        let current = profile::current(ctx)?;
        if !all.contains(&current) {
            all.push(current);
            all.sort();
        }
        all
    } else {
        let current = profile::current(ctx)?;
        if ctx.profile_override.is_some() && !profile::known(ctx)?.contains(&current) {
            return Err(Error::new(
                Kind::NotFound,
                format!("no profile named {current} on this machine"),
            )
            .next("roj history --all"));
        }
        vec![current]
    };
    let project = match args.project.as_deref() {
        Some(".") => Some(journal::project_id(ctx)),
        other => other.map(str::to_string),
    };
    let mut profiles = Vec::new();
    let mut unreadable = Vec::new();
    for name in names {
        let memory = profile::memory(ctx, &name)?;
        let read = Journal::open(ctx, &memory)?.read()?;
        unreadable.extend(read.bad.clone());
        profiles.push(summarize(
            &name,
            memory.kind,
            &read,
            project.as_deref(),
            since,
        ));
    }
    Ok(HistoryResult {
        profiles,
        unreadable,
    })
}

fn summarize(
    name: &str,
    store: StoreKind,
    read: &Read,
    project: Option<&str>,
    since: Option<i64>,
) -> ProfileHistory {
    #[derive(Default)]
    struct Acc {
        runs: u32,
        hosts: BTreeMap<String, u32>,
        skills: BTreeMap<String, u32>,
        tools: BTreeMap<String, u32>,
    }
    let mut by_project: BTreeMap<String, Acc> = BTreeMap::new();
    for run in &read.runs {
        let l = &run.latest;
        if project.is_some_and(|p| p != l.project)
            || since.is_some_and(|s| clock::parse(&run.started).unwrap_or(0) < s)
        {
            continue;
        }
        let acc = by_project.entry(l.project.clone()).or_default();
        acc.runs += 1;
        *acc.hosts.entry(l.host.clone()).or_default() += 1;
        for s in &l.skills {
            *acc.skills.entry(s.clone()).or_default() += 1;
        }
        for t in &l.tools {
            *acc.tools.entry(t.name.clone()).or_default() += 1;
        }
    }
    let ranked = |m: BTreeMap<String, u32>| {
        let mut v: Vec<Count> = m
            .into_iter()
            .map(|(name, count)| Count { name, count })
            .collect();
        v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
        v
    };
    let projects: Vec<ProjectHistory> = by_project
        .into_iter()
        .map(|(project, a)| ProjectHistory {
            project,
            runs: a.runs,
            hosts: ranked(a.hosts),
            skills: ranked(a.skills),
            tools: ranked(a.tools),
        })
        .collect();
    ProfileHistory {
        profile: name.into(),
        store,
        runs: projects.iter().map(|p| p.runs).sum(),
        projects,
    }
}

fn counts(items: &[Count]) -> String {
    items
        .iter()
        .map(|c| format!("{} {}", c.name, c.count))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Report for HistoryResult {
    fn view(&self, v: &mut View) {
        let runs: u32 = self.profiles.iter().map(|p| p.runs).sum();
        let one = self.profiles.len() == 1;
        if one {
            let p = &self.profiles[0];
            let projects = p.projects.len();
            v.answer(
                if runs == 0 {
                    Mark::Nothing
                } else {
                    Mark::Plain
                },
                format!(
                    "Profile {} · {} {} in {projects} {}",
                    p.profile,
                    p.runs,
                    plural(p.runs as usize, "run", "runs"),
                    plural(projects, "project", "projects")
                ),
            );
        } else {
            v.answer(
                if runs == 0 {
                    Mark::Nothing
                } else {
                    Mark::Plain
                },
                format!(
                    "{} profiles · {runs} {}",
                    self.profiles.len(),
                    plural(runs as usize, "run", "runs")
                ),
            );
        }
        for p in &self.profiles {
            if !one {
                v.section_noted(
                    format!("Profile {}", p.profile),
                    format!(
                        "{} · {} {}",
                        p.store.name(),
                        p.runs,
                        plural(p.runs as usize, "run", "runs")
                    ),
                );
            }
            for proj in &p.projects {
                v.section_noted(
                    proj.project.clone(),
                    format!(
                        "{} {} · {}",
                        proj.runs,
                        plural(proj.runs as usize, "run", "runs"),
                        counts(&proj.hosts)
                    ),
                );
                let mut rows: Vec<Row> = proj
                    .skills
                    .iter()
                    .map(|s| {
                        Row::new(vec![
                            Cell::name(s.name.clone()),
                            Cell::dim(format!("{}x", s.count)),
                        ])
                    })
                    .collect();
                rows.extend(proj.tools.iter().map(|t| {
                    Row::new(vec![
                        Cell::name(t.name.clone()),
                        Cell::dim(format!("{}x", t.count)),
                        Cell::dim("tool"),
                    ])
                }));
                v.table(rows);
            }
        }
        for u in &self.unreadable {
            v.context(format!("Skipped {u}: not a journal line"));
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for p in &self.profiles {
            lines.push(format!(
                "profile: {}  store: {}  projects: {}  runs: {}",
                p.profile,
                p.store.name(),
                p.projects.len(),
                p.runs
            ));
            for proj in &p.projects {
                lines.push(format!(
                    "  {}  runs: {}  hosts: {}",
                    proj.project,
                    proj.runs,
                    counts(&proj.hosts)
                ));
                for s in &proj.skills {
                    lines.push(format!("    {}  {}", s.name, s.count));
                }
                for t in &proj.tools {
                    lines.push(format!("    tool {}  {}", t.name, t.count));
                }
            }
        }
        for u in &self.unreadable {
            lines.push(format!("skipped: {u} is not a journal line"));
        }
        lines
    }
}
