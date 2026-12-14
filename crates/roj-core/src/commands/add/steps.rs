//! The steps of `roj add` that check, copy and save, each undoing its own writes on failure.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::index::Target;
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::paths::Scope;
use crate::registry::Ctx;
use crate::skill::{self, Found};
use crate::store::Meta;
use crate::tool::{self, Brought};
use std::path::{Path, PathBuf};

/// Undoes the copies of a failed add, so a failure writes nothing.
pub(super) fn remove_installed(paths: &[PathBuf]) {
    for p in paths {
        let _ = if p.is_dir() {
            atomic_file::remove_dir_all(p)
        } else {
            atomic_file::remove_file(p)
        };
    }
}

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
/// lists, else all; minus those already in the lock.
pub(super) fn pick_fresh<'a>(
    found: &'a [Found],
    wanted: &[String],
    existing: Option<&Source>,
    lock: &Lock,
    source: &str,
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
        .filter(|f| lock.find(&format!("{source}/{}", f.name)).is_none())
        .collect()
}

/// A working copy with no lock line is an unmanaged skill and may hold edits.
pub(super) fn check_no_stray_copies(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    fresh: &[&Found],
) -> Result<()> {
    for f in fresh {
        if ctx.store().work(&scope.id, &target.name, &f.name).exists() {
            return Err(Error::new(
                Kind::State,
                format!(
                    "{}/{} already has a working copy but no lock line",
                    target.name, f.name
                ),
            )
            .next("roj doctor --fix removes it after a backup, then add it again"));
        }
    }
    Ok(())
}

/// Copies each fresh skill into the store. Returns every path made, for undoing a later
/// failure, and the lock entries to write. A failure here undoes its own copies.
pub(super) fn install_copies(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    fresh: &[&Found],
    commit: &str,
    git_ref: Option<&str>,
    licence: &str,
) -> Result<(Vec<PathBuf>, Vec<Entry>)> {
    let store = ctx.store();
    let mut installed: Vec<PathBuf> = Vec::new();
    let mut new_entries = Vec::new();
    for f in fresh {
        let hash = skill::hash_dir(&f.dir)?;
        // Another scope may already use this untouched copy; a failed add must not delete it.
        let pristine = store.pristine(&target.name, &f.name, commit);
        if !pristine.exists() {
            installed.push(pristine);
        }
        installed.push(store.work(&scope.id, &target.name, &f.name));
        installed.push(store.meta_file(&scope.id, &target.name, &f.name));
        let meta = Meta {
            commit: commit.to_string(),
            hash: hash.clone(),
            licence: Some(licence.to_string()),
        };
        if let Err(e) = store.install(&scope.id, &target.name, &f.name, &f.dir, &meta) {
            remove_installed(&installed);
            return Err(e);
        }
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
    Ok((installed, new_entries))
}

/// Stores the tools a source brings, entries and scripts, at the fetched commit, and adds
/// the folder to `installed` so a later failure takes it away again. Nothing is run.
pub(super) fn install_tools(
    ctx: &Ctx,
    scope: &Scope,
    repo_dir: &Path,
    source: &str,
    brought: &[Brought],
    installed: &mut Vec<PathBuf>,
) -> Result<()> {
    if brought.is_empty() {
        return Ok(());
    }
    let dir = ctx.store().tools(&scope.id, source);
    // A folder left by a source removed outside Roj has no lock line that needs it.
    if dir.exists() {
        atomic_file::remove_dir_all(&dir)?;
    }
    installed.push(dir.clone());
    if let Err(e) = tool::stage(repo_dir, brought, &dir) {
        remove_installed(installed);
        return Err(e);
    }
    Ok(())
}

/// Writes the lock, then the manifest; if either fails the copies and the old lock come back.
pub(super) fn save_or_undo(
    scope: &Scope,
    lock: &mut Lock,
    manifest: &Manifest,
    installed: &[PathBuf],
) -> Result<()> {
    let old_lock = atomic_file::read_to_string(&scope.lock).ok();
    let saved = lock.save(&scope.lock).and_then(|()| manifest.save());
    if let Err(e) = saved {
        remove_installed(installed);
        match old_lock {
            Some(text) => {
                let _ = atomic_file::write(&scope.lock, text);
            }
            None => {
                let _ = atomic_file::remove_file(&scope.lock);
            }
        }
        return Err(e);
    }
    Ok(())
}
