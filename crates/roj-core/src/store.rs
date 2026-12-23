//! The skill store: an untouched copy of each skill as installed, and the
//! working copy that is read and edited (tech spec, chapter 1).

use crate::atomic_file;
use crate::error::Result;
use crate::paths::Dirs;
use crate::skill;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The version a working copy was written from, recorded beside it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Meta {
    pub commit: String,
    pub hash: String,
    /// The skill's licence at `commit`, from the licence file nearest its folder, for
    /// `roj show`; none for a copy written before Roj recorded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
}

pub(crate) struct Store {
    pub root: PathBuf,
}

impl Store {
    pub(crate) fn new(dirs: &Dirs) -> Store {
        Store {
            root: dirs.data.join("store"),
        }
    }

    pub(crate) fn pristine(&self, source: &str, skill: &str, commit: &str) -> PathBuf {
        self.root
            .join("pristine")
            .join(source)
            .join(format!("{skill}@{commit}"))
    }

    pub(crate) fn work(&self, scope: &str, source: &str, skill: &str) -> PathBuf {
        self.root.join("work").join(scope).join(source).join(skill)
    }

    /// A collection's tool entries and the scripts they run, at the commit the scope's lock
    /// names, laid out as in the repository. One per scope, so removing a source from one
    /// scope never touches a copy another scope uses.
    pub(crate) fn tools(&self, scope: &str, source: &str) -> PathBuf {
        self.root.join("tools").join(scope).join(source)
    }

    fn meta_path(&self, scope: &str, source: &str, skill: &str) -> PathBuf {
        self.root
            .join("work")
            .join(scope)
            .join(source)
            .join(".meta")
            .join(format!("{skill}.toml"))
    }

    pub(crate) fn meta(&self, scope: &str, source: &str, skill: &str) -> Option<Meta> {
        let text = atomic_file::read_to_string(self.meta_path(scope, source, skill)).ok()?;
        toml::from_str(&text).ok()
    }

    pub(crate) fn write_meta(
        &self,
        scope: &str,
        source: &str,
        skill: &str,
        meta: &Meta,
    ) -> Result<()> {
        let path = self.meta_path(scope, source, skill);
        if let Some(parent) = path.parent() {
            atomic_file::create_dir_all(parent)?;
        }
        let text = toml::to_string(meta).map_err(|e| {
            crate::error::Error::new(crate::error::Kind::Internal, format!("meta: {e}"))
        })?;
        atomic_file::write(path, text)?;
        Ok(())
    }

    /// Copies a fetched skill into both places and records its version.
    pub(crate) fn install(
        &self,
        scope: &str,
        source: &str,
        name: &str,
        from: &Path,
        meta: &Meta,
    ) -> Result<()> {
        let pristine = self.pristine(source, name, &meta.commit);
        let work = self.work(scope, source, name);
        // A repair copies from the untouched copy itself; replacing it first would empty both.
        if from != pristine {
            replace_dir(from, &pristine)?;
        }
        replace_dir(from, &work)?;
        self.write_meta(scope, source, name, meta)
    }

    /// Copies a fetched skill into its untouched copy only, for a working copy that comes
    /// from a folder of the person's own (`roj add --adopt`).
    pub(crate) fn install_pristine(
        &self,
        source: &str,
        name: &str,
        commit: &str,
        from: &Path,
    ) -> Result<()> {
        replace_dir(from, &self.pristine(source, name, commit))
    }

    /// The commits of every untouched copy of one skill the store holds, whichever scope
    /// installed it.
    pub(crate) fn pristine_commits(&self, source: &str, skill: &str) -> Vec<String> {
        let prefix = format!("{skill}@");
        let Ok(entries) = atomic_file::read_dir(self.root.join("pristine").join(source)) else {
            return Vec::new();
        };
        let mut out: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_prefix(&prefix)
                    .filter(|c| crate::fetch::is_full_commit(c))
                    .map(str::to_string)
            })
            .collect();
        out.sort();
        out
    }

    /// Names of the working copies in a scope as `source/skill`.
    pub(crate) fn working_copies(&self, scope: &str) -> Vec<String> {
        let base = self.root.join("work").join(scope);
        let mut out = Vec::new();
        let Ok(sources) = atomic_file::read_dir(&base) else {
            return out;
        };
        for source in sources.flatten() {
            let sname = source.file_name().to_string_lossy().into_owned();
            let Ok(skills) = atomic_file::read_dir(source.path()) else {
                continue;
            };
            for sk in skills.flatten() {
                let kname = sk.file_name().to_string_lossy().into_owned();
                if kname != ".meta" && sk.path().is_dir() {
                    out.push(format!("{sname}/{kname}"));
                }
            }
        }
        out.sort();
        out
    }

    /// Whether a working copy in any scope but `skip` was written from this untouched copy.
    /// A scope's lock may be in a project this computer no longer opens, so the store's own
    /// records are the only list of every user of a copy.
    pub(crate) fn used_outside(&self, skip: &str, source: &str, skill: &str, commit: &str) -> bool {
        let Ok(scopes) = atomic_file::read_dir(self.root.join("work")) else {
            return false;
        };
        scopes.flatten().any(|d| {
            let id = d.file_name().to_string_lossy().into_owned();
            id != skip
                && self
                    .meta(&id, source, skill)
                    .is_some_and(|m| m.commit == commit)
        })
    }

    pub(crate) fn remove_meta(&self, scope: &str, source: &str, skill: &str) {
        let _ = atomic_file::remove_file(self.meta_path(scope, source, skill));
    }

    pub(crate) fn meta_file(&self, scope: &str, source: &str, skill: &str) -> PathBuf {
        self.meta_path(scope, source, skill)
    }
}

fn replace_dir(from: &Path, to: &Path) -> Result<()> {
    if from == to {
        return Ok(());
    }
    if to.exists() {
        atomic_file::remove_dir_all(to)?;
    }
    skill::copy_dir(from, to)
}
