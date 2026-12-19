//! `roj add --adopt <path>`: one skill's working copy comes from a folder the person already
//! has, recorded as written from the stored copy nearest to it (tech spec, `roj add`), so its
//! state shows only the person's edits and `roj update` merges from the right base.

use super::steps::Pinned;
use crate::atomic_file::{self, Rollback};
use crate::error::{Error, Kind, Result};
use crate::index::Target;
use crate::lock::{Entry, Lock};
use crate::manifest::Source;
use crate::merge::{self, Tree};
use crate::paths::{Scope, display};
use crate::registry::Ctx;
use crate::skill::{self, Found};
use crate::state::State;
use crate::store::Meta;
use crate::textdiff;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The folder to adopt and the skill it becomes.
pub(super) struct Adopt {
    pub(super) skill: String,
    /// Canonical, so the skill's own working copy is recognised however the path was typed.
    pub(super) from: PathBuf,
}

/// What `--adopt` registered, for the result.
#[derive(Debug, Serialize)]
pub struct Adopted {
    pub skill: String,
    /// The folder the working copy came from.
    pub from: String,
    /// The commit of the stored copy the working copy is recorded as written from.
    pub base: String,
    pub state: State,
}

/// Reads `--adopt <path>`. The skill is the one the call names when it names one, else the
/// one named like the folder; it joins `wanted`, so adopting registers like `--skill`.
pub(super) fn parse(ctx: &Ctx, path: &Path, wanted: &mut Vec<String>) -> Result<Adopt> {
    let joined = ctx.cwd.join(path);
    if !joined.is_dir() {
        return Err(Error::new(
            Kind::Usage,
            format!(
                "--adopt takes a skill's folder; {} is not a folder",
                display(&joined)
            ),
        ));
    }
    let from = atomic_file::canonicalize(&joined)?;
    if !from.join("SKILL.md").is_file() {
        return Err(Error::new(
            Kind::Usage,
            format!(
                "{} has no SKILL.md; --adopt takes one skill's folder",
                display(&from)
            ),
        ));
    }
    let folder = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let skill = match wanted.as_slice() {
        [one] => one.clone(),
        [] => {
            skill::ensure_clean_name(&folder)?;
            wanted.push(folder.clone());
            folder
        }
        many if many.contains(&folder) => folder,
        _ => {
            return Err(Error::new(
                Kind::Usage,
                format!("--adopt takes one skill, and {folder} is not one of the skills named"),
            )
            .next("name the skill once, as <source>/<skill> or with one --skill"));
        }
    };
    Ok(Adopt { skill, from })
}

/// A skill with a lock line that a manifest line asks for is registered already: its working
/// copy holds whatever the person has there, and adopting a folder over it would lose that.
pub(super) fn check_not_registered(
    adopt: &Adopt,
    target: &Target,
    existing: Option<&Source>,
    lock: &Lock,
) -> Result<()> {
    let name = format!("{}/{}", target.name, adopt.skill);
    if lock.find(&name).is_some() && existing.is_some_and(|s| s.covers(&adopt.skill)) {
        return Err(
            Error::new(Kind::Conflict, format!("{name} is already registered"))
                .next(format!("roj remove {name}, then adopt the folder")),
        );
    }
    Ok(())
}

impl Adopt {
    /// Whether the folder is the skill's own working copy, left unmanaged, so it is kept where
    /// it is instead of copied onto itself.
    pub(super) fn is_in_place(&self, work: &Path) -> bool {
        work.is_dir() && atomic_file::canonicalize(work).is_ok_and(|w| w == self.from)
    }
}

/// The untouched copy a working copy is recorded as written from.
struct Base {
    commit: String,
    hash: String,
}

/// Writes the adopted skill: upstream's copy as the untouched copy of the registered commit,
/// the folder's files as the working copy unless the folder already is it, and the base the
/// working copy is recorded as written from. The folder is never listed in the intent as a
/// path to delete, so a failure or a kill leaves it as it was. Returns the lock line.
pub(super) fn install(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    found: &Found,
    adopt: &Adopt,
    pinned: &Pinned<'_>,
    rollback: &mut Rollback,
) -> Result<(Entry, Adopted)> {
    let store = ctx.store();
    let work = store.work(&scope.id, &target.name, &adopt.skill);
    let in_place = adopt.is_in_place(&work);
    let folder = merge::read_tree(&adopt.from)?;
    let base = nearest(ctx, &target.name, found, pinned.commit, &folder)?;
    let pristine = store.pristine(&target.name, &adopt.skill, pinned.commit);
    // Another scope may already use this untouched copy; a failed add must not delete it.
    if !pristine.exists() {
        rollback.will_write(&pristine)?;
        store.install_pristine(&target.name, &adopt.skill, pinned.commit, &found.dir)?;
    }
    if !in_place {
        rollback.will_write(&work)?;
        skill::copy_dir(&adopt.from, &work)?;
    }
    rollback.will_save(&store.meta_file(&scope.id, &target.name, &adopt.skill))?;
    let meta = Meta {
        commit: base.commit.clone(),
        hash: base.hash.clone(),
        licence: Some(pinned.licence.to_string()),
    };
    store.write_meta(&scope.id, &target.name, &adopt.skill, &meta)?;
    let edited = skill::hash_dir(&work)? != base.hash;
    let state = match (base.commit == pinned.commit, edited) {
        (true, false) => State::Current,
        (true, true) => State::Edited,
        (false, false) => State::Behind,
        (false, true) => State::EditedBehind,
    };
    let name = format!("{}/{}", target.name, adopt.skill);
    let entry = Entry {
        name: name.clone(),
        repo: target.repo.clone(),
        git_ref: pinned.git_ref.map(str::to_string),
        commit: pinned.commit.to_string(),
        path: found.rel.clone(),
        hash: skill::hash_dir(&found.dir)?,
        copied: Some(crate::clock::today()),
    };
    let adopted = Adopted {
        skill: name,
        from: display(&adopt.from),
        base: base.commit,
        state,
    };
    Ok((entry, adopted))
}

/// The stored copy nearest the folder: the fewest changed lines among the store's untouched
/// copies of the skill, from any scope, and upstream's copy at the commit being registered.
/// Upstream's copy wins a tie, so an adopted copy is behind only when an older copy is
/// strictly nearer.
fn nearest(ctx: &Ctx, source: &str, found: &Found, commit: &str, folder: &Tree) -> Result<Base> {
    let store = ctx.store();
    let mut best = (
        distance(folder, &merge::read_tree(&found.dir)?),
        found.dir.clone(),
        commit.to_string(),
    );
    for c in store.pristine_commits(source, &found.name) {
        if c == commit {
            continue;
        }
        let dir = store.pristine(source, &found.name, &c);
        let d = distance(folder, &merge::read_tree(&dir)?);
        if d < best.0 {
            best = (d, dir, c);
        }
    }
    let (_, dir, commit) = best;
    Ok(Base {
        hash: skill::hash_dir(&dir)?,
        commit,
    })
}

/// Lines that differ between two copies of a skill, over all their files; a file on one side
/// only counts each of its lines, and at least one.
fn distance(a: &Tree, b: &Tree) -> usize {
    let text = |data: &[u8]| String::from_utf8_lossy(data).into_owned();
    let lines = |data: &[u8]| text(data).lines().count().max(1);
    let mut total = 0;
    for (path, fa) in a {
        total += match b.get(path) {
            Some(fb) if fa.data == fb.data => 0,
            Some(fb) => textdiff::changed_lines(&text(&fa.data), &text(&fb.data)),
            None => lines(&fa.data),
        };
    }
    for (path, fb) in b {
        if !a.contains_key(path) {
            total += lines(&fb.data);
        }
    }
    total
}
