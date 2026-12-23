//! The steps of `roj add` that check, copy and save; the caller's `Rollback` undoes them all
//! on a failure.

use super::adopt::Adopt;
use crate::atomic_file::{self, Rollback};
use crate::error::{Error, Kind, Result};
use crate::index::Target;
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::paths::{Scope, ScopeKind};
use crate::registry::Ctx;
use crate::skill::{self, Found};
use crate::store::Meta;
use crate::tool::{self, Brought};
use std::path::{Path, PathBuf};

pub(super) struct Stage(pub(super) PathBuf);

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = atomic_file::remove_dir_all(&self.0);
    }
}

pub(super) fn stage_dir(ctx: &Ctx) -> Result<Stage> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = ctx
        .dirs
        .data
        .join("tmp")
        .join(format!("add-{}-{nanos}", std::process::id()));
    atomic_file::create_dir_all(&dir)?;
    Ok(Stage(dir))
}

/// An existing source of this name must be the same repository and follow the same ref.
pub(super) fn check_same_source(
    e: &Source,
    target: &Target,
    git_ref: Option<&String>,
) -> Result<()> {
    if e.repo != target.repo {
        return Err(Error::new(
            Kind::Conflict,
            format!("source {} is already registered as {}", e.name, e.repo),
        )
        .next(format!("roj remove {} first", e.name)));
    }
    if git_ref.is_some() && git_ref != e.git_ref.as_ref() {
        return Err(Error::new(
            Kind::Conflict,
            format!("source {} already follows another ref", e.name),
        )
        .next(format!(
            "change the ref of {} in roj.toml, then run roj update {}",
            e.name, e.name
        )));
    }
    Ok(())
}

/// The skills in the fetched repository; none, or two with one name, is an error.
pub(super) fn scan_clean(repo_dir: &Path, local: bool, target: &Target) -> Result<Vec<Found>> {
    let found = skill::scan(repo_dir, local)?;
    if found.is_empty() {
        return Err(Error::new(
            Kind::NotFound,
            format!("no skills found in {}", target.repo),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for f in &found {
        skill::ensure_clean_name(&f.name)?;
        if !seen.insert(f.name.clone()) {
            return Err(Error::new(
                Kind::Conflict,
                format!(
                    "{} has two skills named {} (second at {})",
                    target.name, f.name, f.rel
                ),
            ));
        }
    }
    Ok(found)
}

pub(super) fn check_wanted(found: &[Found], wanted: &[String], target: &Target) -> Result<()> {
    for w in wanted {
        if !found.iter().any(|f| &f.name == w) {
            let neighbours: Vec<_> = found.iter().take(8).map(|f| f.name.as_str()).collect();
            return Err(Error::new(
                Kind::NotFound,
                format!("{} has no skill named {w}", target.name),
            )
            .next(format!("skills there include: {}", neighbours.join(", "))));
        }
    }
    Ok(())
}

/// The skills this call registers: the ones asked for, else the ones the source already
/// lists, else all; minus those already in the lock, except the adopted skill, whose lock
/// line no manifest line asks for (`adopt::check_not_registered`).
pub(super) fn pick_fresh<'a>(
    found: &'a [Found],
    wanted: &[String],
    existing: Option<&Source>,
    lock: &Lock,
    source: &str,
    adopting: Option<&str>,
) -> Vec<&'a Found> {
    let selected: Vec<&Found> = match (existing, !wanted.is_empty()) {
        (_, true) => found.iter().filter(|f| wanted.contains(&f.name)).collect(),
        (Some(e), false) if !e.skills.iter().any(|s| s == "*") => found
            .iter()
            .filter(|f| e.skills.contains(&f.name))
            .collect(),
        _ => found.iter().collect(),
    };
    selected
        .into_iter()
        .filter(|f| {
            adopting == Some(f.name.as_str())
                || lock.find(&format!("{source}/{}", f.name)).is_none()
        })
        .collect()
}

/// A working copy this call did not make may hold edits, so it is never written over: it is
/// adopted where it is, or the call stops and names how to adopt or remove it. The adopt it
/// names keeps the call's scope and ref, so it registers the copy where the copy is.
pub(super) fn check_no_stray_copies(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    git_ref: Option<&str>,
    fresh: &[&Found],
    adopt: Option<&Adopt>,
) -> Result<()> {
    for f in fresh {
        let work = ctx.store().work(&scope.id, &target.name, &f.name);
        let adopted_here = adopt.is_some_and(|a| a.skill == f.name && a.is_in_place(&work));
        if work.exists() && !adopted_here {
            return Err(Error::new(
                Kind::State,
                format!(
                    "{}/{} already has a working copy, which this add would write over",
                    target.name, f.name
                ),
            )
            .next(format!(
                "roj add {}{}{} --skill {} --adopt {} keeps it, or roj doctor --fix removes it after a backup",
                target.repo,
                if scope.kind == ScopeKind::Project {
                    " --project"
                } else {
                    ""
                },
                git_ref.map(|r| format!(" --ref {r}")).unwrap_or_default(),
                f.name,
                crate::paths::display(&work)
            )));
        }
    }
    Ok(())
}

/// Where a source was fetched: the commit, the ref it follows and the checkout each
/// skill's licence is read from.
#[derive(Clone, Copy)]
pub(super) struct Pinned<'a> {
    pub(super) commit: &'a str,
    pub(super) git_ref: Option<&'a str>,
    pub(super) repo: &'a Path,
}

/// Copies each fresh skill into the store, writing each path made into the intent first so a
/// later failure, or a kill, takes it away again. Returns the lock entries to write.
pub(super) fn install_copies(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    fresh: &[&Found],
    pinned: &Pinned<'_>,
    rollback: &mut Rollback,
) -> Result<Vec<Entry>> {
    let Pinned {
        commit,
        git_ref,
        repo,
    } = *pinned;
    let store = ctx.store();
    let mut new_entries = Vec::new();
    for f in fresh {
        let hash = skill::hash_dir(&f.dir)?;
        // Another scope may already use this untouched copy; a failed add must not delete it.
        let pristine = store.pristine(&target.name, &f.name, commit);
        if !pristine.exists() {
            rollback.will_write(&pristine)?;
        }
        rollback.will_write(&store.work(&scope.id, &target.name, &f.name))?;
        rollback.will_write(&store.meta_file(&scope.id, &target.name, &f.name))?;
        let meta = Meta {
            commit: commit.to_string(),
            hash: hash.clone(),
            licence: Some(skill::licence(repo, &f.dir)),
        };
        store.install(&scope.id, &target.name, &f.name, &f.dir, &meta)?;
        new_entries.push(Entry {
            name: format!("{}/{}", target.name, f.name),
            repo: target.repo.clone(),
            git_ref: git_ref.map(str::to_string),
            commit: commit.to_string(),
            path: f.rel.clone(),
            hash,
            copied: Some(crate::clock::today()),
        });
    }
    Ok(new_entries)
}

/// Stores the tools a source brings, entries and scripts, at the fetched commit, and writes
/// the folder into the intent so a later failure takes it away again. Nothing is run.
pub(super) fn install_tools(
    ctx: &Ctx,
    scope: &Scope,
    repo_dir: &Path,
    source: &str,
    brought: &[Brought],
    rollback: &mut Rollback,
) -> Result<()> {
    if brought.is_empty() {
        return Ok(());
    }
    let dir = ctx.store().tools(&scope.id, source);
    // A folder left by a source removed outside Roj has no lock line that needs it.
    if dir.exists() {
        atomic_file::remove_dir_all(&dir)?;
    }
    rollback.will_write(&dir)?;
    tool::stage(repo_dir, brought, &dir)
}

/// Puts the source and its new lines into the manifest and lock held in memory.
pub(super) fn register(
    manifest: &mut Manifest,
    lock: &mut Lock,
    source: &Source,
    entries: Vec<Entry>,
    tools: Option<Vec<crate::lock::ToolEntry>>,
) -> Result<()> {
    manifest.put_source(source)?;
    for e in entries {
        lock.put(e);
    }
    if let Some(lines) = tools {
        lock.set_tools(&source.name, lines);
    }
    Ok(())
}

/// Writes the lock, then the manifest; the caller undoes everything if either fails.
pub(super) fn save(
    scope: &Scope,
    lock: &mut Lock,
    manifest: &Manifest,
    rollback: &mut Rollback,
) -> Result<()> {
    rollback.will_save(&scope.lock)?;
    rollback.will_save(&scope.manifest)?;
    lock.save(&scope.lock)?;
    manifest.save()
}
