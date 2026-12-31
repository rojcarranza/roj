//! `roj doctor`: reports what is wrong and the way out; `--fix` repairs what
//! has one safe fix, after a backup.

use crate::again;
use crate::atomic_file;
use crate::clock;
use crate::error::Result;
use crate::fetch::{self, Rev};
use crate::follow;
use crate::job_skills::{self, JobSkills, MissingJob};
use crate::jobs;
use crate::lock::Lock;
use crate::lookup;
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::{Scope, ScopeKind, display};
use crate::playbook;
use crate::profile::{self, StoreKind};
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::skill;
use crate::state::State;
use crate::store::Meta;
use crate::tickets;
use crate::tool::{self, ToolInfo, ToolKind};
use crate::view::{Cell, Mark, Row, View, friendly_date, friendly_path, plural};
use crate::wiki::{self, Wiki, WikiOffer};
use crate::wiki_copy::{self, Source};
use serde::Serialize;
use std::path::PathBuf;

pub struct DoctorArgs {
    pub fix: bool,
}

pub fn doctor(ctx: &Ctx, args: &DoctorArgs) -> Result<DoctorResult> {
    // A fix moves files and rewrites the lock, so it waits for any registry command.
    let _registry = args.fix.then(|| ctx.registry_lock()).transpose()?;
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut fixed: Vec<String> = Vec::new();
    let mut fixable = false;
    let mut all_skills: Vec<SkillInfo> = Vec::new();
    let mut all_read = true;

    let git = fetch::git_version();
    if git.is_none() {
        errors
            .push("git is not installed or not on the path (install: Git for your system)".into());
    }

    for scope in ctx.scopes() {
        match Manifest::load(&scope.manifest) {
            Err(e) => {
                errors.push(e.message);
                all_read = false;
                continue;
            }
            Ok(m) => {
                for key in m.unknown_keys() {
                    warnings.push(format!(
                        "{}: unknown key {key}, kept",
                        display(&scope.manifest)
                    ));
                }
            }
        }
        if let Err(e) = Lock::load(&scope.lock) {
            errors.push(e.message);
            all_read = false;
            continue;
        }
        let infos = skills_in(ctx, &scope)?;
        all_skills.extend(infos.iter().cloned());
        for info in infos {
            if info.state == State::Current || info.state == State::Edited {
                continue;
            }
            let handled = args.fix && git.is_some() && fix_one(ctx, &scope, &info, &mut fixed)?;
            if !handled {
                fixable = true;
                // Without a line in roj.lock there is no locked version for --fix to refetch.
                let way_out = if info.state == State::Missing && info.commit.is_none() {
                    "roj update <skill>"
                } else {
                    info.state.way_out()
                };
                warnings.push(format!(
                    "{} is {}; way out: {way_out}",
                    info.name,
                    info.state.name(),
                ));
            }
        }
    }

    // Tools and jobs are read from every scope's files, so they wait until each one reads.
    let (more, next_step) = if all_read {
        tools_and_jobs(ctx, &all_skills)?
    } else {
        (Vec::new(), None)
    };
    warnings.extend(more);
    let missing = if all_read {
        missing_jobs(ctx, all_skills, !fixed.is_empty(), &mut errors)?
    } else {
        Vec::new()
    };
    let memory = if all_read {
        memory_rows(ctx, &mut warnings)?
    } else {
        Vec::new()
    };

    let followed = if all_read {
        followed_rows(ctx, &mut warnings)?
    } else {
        Vec::new()
    };

    Ok(DoctorResult {
        followed,
        system: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        git,
        hosts: host_folders().iter().map(|h| display(h)).collect(),
        config: display(&ctx.dirs.config),
        data: display(&ctx.dirs.data),
        errors,
        warnings,
        fixed,
        memory,
        next_step: if fixable && !args.fix {
            Some("roj doctor --fix".into())
        } else {
            next_step.or_else(|| job_skills::first_command(&missing))
        },
        missing,
    })
}

/// The jobs of every playbook that no registered skill of their own does. A playbook that cannot
/// be read is an error, since `roj route` stops at it.
fn missing_jobs(
    ctx: &Ctx,
    mut skills: Vec<SkillInfo>,
    repaired: bool,
    errors: &mut Vec<String>,
) -> Result<Vec<MissingJob>> {
    if repaired {
        skills.clear();
        for scope in ctx.scopes() {
            skills.extend(skills_in(ctx, &scope)?);
        }
    }
    match playbook::all(ctx) {
        Ok(books) => Ok(JobSkills::of(ctx, skills)?.missing_in(&books)),
        Err(e) => {
            errors.push(e.message);
            Ok(Vec::new())
        }
    }
}

/// The followed sources, and a warning for a `follow` line that does nothing.
fn followed_rows(ctx: &Ctx, warnings: &mut Vec<String>) -> Result<Vec<String>> {
    for scope in ctx.scopes() {
        for s in Manifest::load(&scope.manifest)?.sources() {
            if !s.follow {
                continue;
            }
            if scope.kind == ScopeKind::Project {
                warnings.push(format!(
                    "follow on {} in {} is ignored: only the computer's own roj.toml can follow a source",
                    s.name,
                    display(&scope.manifest)
                ));
            } else if !s.whole() {
                warnings.push(format!(
                    "{} is not followed: following needs the whole collection. To follow it: {}",
                    s.name,
                    follow::again(ctx, &s)
                ));
            }
        }
    }
    Ok(follow::sources(ctx)?.into_iter().map(|s| s.name).collect())
}

/// Lookups whose tool cannot search, and a project's own, which is not read. A tool that is
/// registered but not installed is named by its lookup alone, not a second time as a tool.
fn lookup_warnings(ctx: &Ctx, tools: &[ToolInfo]) -> Result<Vec<(String, Option<String>)>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        for (label, l) in Manifest::load(&scope.manifest)?.lookups() {
            if scope.kind == ScopeKind::Project {
                out.push((
                    format!(
                        "[{label}] in {} is ignored: only the computer's own roj.toml sets a lookup",
                        display(&scope.manifest)
                    ),
                    None,
                ));
            } else if let Some(p) = lookup::problem(&l.tool, lookup::SEARCHES, tools) {
                out.push((format!("[{label}] {}", p.said()), p.way_out));
            }
        }
    }
    Ok(out)
}

/// The same of the settings that name the tool for tickets.
fn ticket_warnings(ctx: &Ctx, tools: &[ToolInfo]) -> Result<Vec<(String, Option<String>)>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        for (label, t) in Manifest::load(&scope.manifest)?.all_tickets() {
            if scope.kind == ScopeKind::Project {
                out.push((
                    format!(
                        "[{label}] in {} is ignored: only the computer's own roj.toml says what reads tickets",
                        display(&scope.manifest)
                    ),
                    None,
                ));
            } else if let Some(p) = tickets::problem(&t, tools) {
                out.push((format!("[{label}] {}", p.said()), p.way_out));
            }
        }
    }
    Ok(out)
}

/// Wikis whose folder is gone or whose copy is old, and a project's own, which are not read.
fn wiki_warnings(ctx: &Ctx) -> Result<Vec<(String, Option<String>)>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        let manifest = Manifest::load(&scope.manifest)?;
        for profile in manifest.wiki_profiles() {
            for w in manifest.wikis(&profile) {
                let label = format!("[profiles.{profile}.wikis.{}]", w.name);
                let folder = std::path::Path::new(&w.folder);
                if scope.kind == ScopeKind::Project {
                    out.push((
                        format!(
                            "{label} in {} is ignored: only the computer's own roj.toml names a wiki",
                            display(&scope.manifest)
                        ),
                        None,
                    ));
                } else if let Some(source) = &w.copy {
                    out.extend(copy_warnings(ctx, &profile, &w, source, &label));
                } else if !folder.is_absolute() || !folder.is_dir() {
                    out.push((
                        format!("{label} {} is not a folder on this computer", w.folder),
                        Some(format!("roj wiki remove {} --profile {profile}", w.name)),
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// What stands between a space and a copy of it that a search reads.
fn copy_warnings(
    ctx: &Ctx,
    profile: &str,
    w: &Wiki,
    source: &Source,
    label: &str,
) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let again = format!("roj wiki update {} --profile {profile}", w.name);
    if tool::find_program(wiki_copy::SCANNER).is_none() {
        out.push((
            format!(
                "{label} cannot be copied: {} is not on the path",
                wiki_copy::SCANNER
            ),
            Some(wiki_copy::INSTALL_SCANNER.into()),
        ));
    }
    if let Err(e) = wiki_copy::wiki_tool(ctx, &source.tool) {
        out.push((format!("{label} {}", e.message), e.next));
    }
    if let Some(why) = wiki_copy::last_failure(ctx, profile, &w.name) {
        out.push((format!("{label} its last update failed: {why}"), None));
    }
    if let Some(offer) = WikiOffer::of(w, wiki::held(ctx, profile, w).as_ref()) {
        out.push((format!("{label} {}", offer.said()), Some(again)));
    }
    out
}

/// Tools that cannot start, jobs with several candidates and no preference, and preferences
/// that name a skill not registered here. The way out is the first open job's preference
/// when a job is open, as the tech spec's doctor example shows, else the first problem's.
fn tools_and_jobs(ctx: &Ctx, skills: &[SkillInfo]) -> Result<(Vec<String>, Option<String>)> {
    let mut warnings = Vec::new();
    let mut next: Option<String> = None;
    let tools = tool::all_tools(ctx)?;
    let settings = lookup_warnings(ctx, &tools)?
        .into_iter()
        .chain(ticket_warnings(ctx, &tools)?)
        .chain(wiki_warnings(ctx)?);
    for (warning, way_out) in settings {
        warnings.push(warning);
        next = next.or(way_out);
    }
    let mut in_settings = lookup::tools(ctx)?;
    in_settings.extend(tickets::tools(ctx)?);
    for t in tools {
        let named = in_settings.iter().any(|s| *s == t.name || *s == t.short());
        // A script's interpreter is read from its stored copy, so a copy that is missing or
        // changed names no interpreter worth looking for; the line below reports the copy.
        if t.found.is_none() && t.stored && !named {
            let what = match t.kind {
                ToolKind::Program => format!("tool {} missing", t.name),
                ToolKind::Script => format!(
                    "tool {} missing: its interpreter {} is not on the path",
                    t.name, t.program
                ),
            };
            match &t.install {
                Some(i) => {
                    warnings.push(format!("{what}  install: {i}"));
                    next.get_or_insert_with(|| i.clone());
                }
                None => warnings.push(format!("{what}; install it, then run roj doctor again")),
            }
        }
        if let (false, Some(source)) = (t.stored, &t.registered) {
            warnings.push(format!(
                "tool {}: its stored copy is missing or changed; {}",
                t.name,
                again::for_tool(ctx, t.scope, source)
            ));
        }
    }
    let prefs = jobs::preferences(ctx)?;
    let mut job_next: Option<String> = None;
    for job in jobs::shared_jobs(skills, &prefs) {
        if job.preferred.is_none() {
            warnings.push(format!(
                "job {} has {} candidates and no preference: {}",
                job.name,
                job.candidates.len(),
                job.candidates.join(", ")
            ));
            job_next.get_or_insert_with(|| {
                format!("roj add --prefer {}={}", job.name, job.candidates[0])
            });
        }
    }
    for p in &prefs {
        if !skills.iter().any(|s| s.name == p.line.skill) {
            warnings.push(format!(
                "{} {} names {}, which is not registered here ({})",
                p.line.table,
                p.line.job,
                p.line.skill,
                display(&p.file)
            ));
            next.get_or_insert_with(|| format!("roj add {}", p.line.skill));
        }
    }
    Ok((warnings, job_next.or(next)))
}

#[derive(Debug, Serialize)]
pub struct DoctorResult {
    pub system: String,
    /// The installed Git's version line, `None` when Git is not found.
    pub git: Option<String>,
    pub hosts: Vec<String>,
    pub config: String,
    pub data: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// The jobs of the playbooks that no registered skill of their own does; both views list them
    /// among the problems.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<MissingJob>,
    pub fixed: Vec<String>,
    /// The sources `roj route --refresh` keeps current.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub followed: Vec<String>,
    /// Each profile's journal store and, for one that syncs, when it last did.
    pub memory: Vec<MemoryRow>,
    /// The way out of the first problem: `--fix` when it can repair one and did not run.
    #[serde(skip)]
    next_step: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MemoryRow {
    pub profile: String,
    pub store: StoreKind,
    pub remote: Option<String>,
    /// For a profile that syncs: the time of its last sync, or `None` when it never did.
    pub last_synced: Option<String>,
}

/// One row per profile this machine knows, and a warning for a profile that syncs but names
/// no repository.
fn memory_rows(ctx: &Ctx, warnings: &mut Vec<String>) -> Result<Vec<MemoryRow>> {
    let mut names = profile::known(ctx)?;
    let current = profile::current(ctx)?;
    if !names.contains(&current) {
        names.push(current);
        names.sort();
    }
    let mut rows = Vec::new();
    for name in names {
        let m = profile::memory(ctx, &name)?;
        if m.kind == StoreKind::Sync && m.remote.is_none() {
            warnings.push(format!(
                "profile {name} syncs but names no remote repository; roj setup --profile {name} --memory sync --remote github.com/<you>/roj-memory"
            ));
        }
        rows.push(MemoryRow {
            last_synced: (m.kind == StoreKind::Sync)
                .then(|| crate::sync::last_synced(ctx, &name).map(clock::rfc3339))
                .flatten(),
            profile: name,
            store: m.kind,
            remote: m.remote,
        });
    }
    Ok(rows)
}

impl DoctorResult {
    /// Nothing is wrong but that some jobs have no skill of their own.
    pub(crate) fn only_misses_skills(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty() && !self.missing.is_empty()
    }

    /// The warnings as both views list them, a missing skill among them.
    fn all_warnings(&self) -> Vec<String> {
        let missing = self.missing.iter().map(MissingJob::line);
        self.warnings.iter().cloned().chain(missing).collect()
    }
}

impl Report for DoctorResult {
    fn view(&self, v: &mut View) {
        let warnings = self.all_warnings();
        let problems = self.errors.len() + warnings.len();
        if !self.errors.is_empty() {
            v.answer(
                Mark::Fail,
                format!(
                    "{problems} {} found",
                    plural(problems, "problem", "problems")
                ),
            );
        } else if problems > 0 {
            v.answer(
                Mark::Attention,
                format!(
                    "{problems} {} found",
                    plural(problems, "warning", "warnings")
                ),
            );
        } else if !self.fixed.is_empty() {
            v.answer(Mark::Ok, format!("Fixed {}", self.fixed.len()));
        } else {
            v.answer(Mark::Ok, "No problems found");
        }
        let rows = |items: &[String], mark: Mark| -> Vec<Row> {
            items
                .iter()
                .map(|t| {
                    // An unreadable file's error quotes the line at fault under its first line.
                    let mut parts = t.trim_end().splitn(2, '\n').map(str::to_string);
                    let first = parts.next().unwrap_or_default();
                    Row::new(vec![Cell::Mark(mark), Cell::name(first)]).detail(parts.collect())
                })
                .collect()
        };
        let mut found = rows(&self.errors, Mark::Fail);
        found.extend(rows(&warnings, Mark::Attention));
        if !found.is_empty() {
            v.section("Problems").table(found);
        }
        if !self.fixed.is_empty() {
            v.section("Fixed").table(rows(&self.fixed, Mark::Ok));
        }
        let system = match &self.git {
            Some(g) => format!(
                "{} · {}",
                self.system,
                g.strip_prefix("git version ")
                    .map_or_else(|| g.clone(), |n| format!("git {n}"))
            ),
            None => format!("{} · git missing", self.system),
        };
        let mut pairs = vec![
            ("System", system),
            (
                "Hosts",
                if self.hosts.is_empty() {
                    "none found".to_string()
                } else {
                    self.hosts
                        .iter()
                        .map(|h| friendly_path(h))
                        .collect::<Vec<_>>()
                        .join(" · ")
                },
            ),
            ("Config", friendly_path(&self.config)),
            ("Data", friendly_path(&self.data)),
        ];
        for (n, m) in self.memory.iter().enumerate() {
            let text = match (m.store, &m.last_synced) {
                (StoreKind::Sync, Some(t)) => {
                    format!("{}: synced, last {}", m.profile, friendly_date(t))
                }
                (StoreKind::Sync, None) => format!("{}: synced, never yet", m.profile),
                (StoreKind::Local, _) => format!("{}: kept on this computer only", m.profile),
                (StoreKind::Project, _) => format!("{}: kept in the project", m.profile),
            };
            pairs.push((if n == 0 { "Memory" } else { "" }, text));
        }
        if !self.followed.is_empty() {
            pairs.push(("Followed", self.followed.join(", ")));
        }
        v.pairs(pairs);
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "system: {}  hosts[{}]: {}",
            self.system,
            self.hosts.len(),
            self.hosts.join(", ")
        )];
        lines.push(format!("git: {}", self.git.as_deref().unwrap_or("missing")));
        lines.push(format!("config: {}  data: {}", self.config, self.data));
        let memory: Vec<String> = self
            .memory
            .iter()
            .map(|m| match (m.store, &m.last_synced) {
                (StoreKind::Sync, Some(t)) => format!("{} sync last-synced {t}", m.profile),
                (StoreKind::Sync, None) => format!("{} sync never synced", m.profile),
                (store, _) => format!("{} {}", m.profile, store.name()),
            })
            .collect();
        lines.push(format!("memory[{}]: {}", memory.len(), memory.join(", ")));
        if !self.followed.is_empty() {
            lines.push(format!("followed: {}", self.followed.join(", ")));
        }
        if !self.fixed.is_empty() {
            lines.push(format!("fixed[{}]:", self.fixed.len()));
            lines.extend(self.fixed.iter().map(|f| format!("  {f}")));
        }
        let problems: Vec<String> = self
            .errors
            .iter()
            .map(|e| format!("error: {e}"))
            .chain(self.all_warnings())
            .collect();
        lines.push(format!("problems[{}]:", problems.len()));
        for p in &problems {
            lines.extend(format!("  {p}").split('\n').map(str::to_string));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        self.next_step.clone()
    }

    fn exit(&self) -> u8 {
        u8::from(!self.errors.is_empty())
    }
}

fn host_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    [".claude/skills", ".agents/skills"]
        .iter()
        .map(|p| home.join(p))
        .filter(|p| p.is_dir())
        .collect()
}

/// Returns whether the state had a safe fix that ran.
fn fix_one(ctx: &Ctx, scope: &Scope, info: &SkillInfo, fixed: &mut Vec<String>) -> Result<bool> {
    let store = ctx.store();
    match info.state {
        State::Unmanaged => {
            let backup = ctx.dirs.data.join("undo").join(format!(
                "doctor-{}-{}",
                scope.id,
                info.name.replace('/', "-")
            ));
            if backup.exists() {
                atomic_file::remove_dir_all(&backup)?;
            }
            if let Some(p) = backup.parent() {
                atomic_file::create_dir_all(p)?;
            }
            atomic_file::rename(&info.work_dir, &backup)?;
            store.remove_meta(&scope.id, &info.source, &info.skill);
            drop_lock_line(scope, &info.name)?;
            fixed.push(format!(
                "{} removed after a backup at {}",
                info.name,
                display(&backup)
            ));
            Ok(true)
        }
        State::Missing | State::Behind => {
            let covered = Manifest::load(&scope.manifest)?
                .source(&info.source)
                .is_some_and(|s| s.covers(&info.skill));
            if !covered {
                // Nothing asks for this skill any more: fetching it again would only
                // make it unmanaged on the next run.
                drop_lock_line(scope, &info.name)?;
                fixed.push(format!(
                    "{} dropped from roj.lock: no manifest line asks for it",
                    info.name
                ));
                return Ok(true);
            }
            let lock = Lock::load(&scope.lock)?;
            let Some(entry) = lock.find(&info.name) else {
                return Ok(false);
            };
            let pristine = store.pristine(&info.source, &info.skill, &entry.commit);
            let (from, tmp_dir);
            if pristine.is_dir() {
                from = pristine;
                tmp_dir = None;
            } else {
                let tmp = ctx
                    .dirs
                    .data
                    .join("tmp")
                    .join(format!("fix-{}", std::process::id()));
                let _ = atomic_file::remove_dir_all(&tmp);
                let (url, local) = fetch::address(&entry.repo);
                fetch::fetch(&url, Rev::Commit(&entry.commit), &tmp.join("repo"), local)?;
                from = tmp.join("repo").join(&entry.path);
                tmp_dir = Some(tmp);
            }
            let hash = skill::hash_dir(&from)?;
            if info.work_dir.is_dir() {
                atomic_file::remove_dir_all(&info.work_dir)?;
            }
            let licence = store
                .meta(&scope.id, &info.source, &info.skill)
                .and_then(|m| m.licence);
            store.install(
                &scope.id,
                &info.source,
                &info.skill,
                &from,
                &Meta {
                    commit: entry.commit.clone(),
                    hash,
                    licence,
                },
            )?;
            if let Some(t) = tmp_dir {
                let _ = atomic_file::remove_dir_all(t);
            }
            fixed.push(format!(
                "{} restored at {}",
                info.name,
                crate::registry::short(&entry.commit)
            ));
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn drop_lock_line(scope: &Scope, name: &str) -> Result<()> {
    let mut lock = Lock::load(&scope.lock)?;
    if lock.remove(name).is_some() {
        lock.save(&scope.lock)?;
    }
    Ok(())
}
