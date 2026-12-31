//! `roj try`: fetch one skill into a folder of its own so an agent can use it once
//! (tech spec, `roj try`; PRD REG-7). It writes no manifest, lock, store or journal line;
//! the folder is deleted by the first command run a day later.

use crate::atomic_file::{self, batch_id};
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::index;
use crate::output::Report;
use crate::paths::{Dirs, display};
use crate::registry::{Ctx, short};
use crate::skill;
use crate::view::{Mark, View, friendly_path};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// How long a tried skill's folder is kept.
const KEEP_SECS: u64 = 24 * 60 * 60;

pub struct TryArgs {
    pub target: String,
    pub git_ref: Option<String>,
}

pub fn try_skill(ctx: &Ctx, args: &TryArgs) -> Result<TryResult> {
    let target = index::parse_target(ctx, &args.target)?;
    let Some(skill_name) = target.skill.clone() else {
        return Err(
            Error::new(Kind::Usage, format!("{} names no skill", args.target))
                .next("name one skill, such as roj try matt/grill-me"),
        );
    };
    if !crate::lock::safe_address(&target.repo) {
        return Err(Error::new(Kind::Usage, "an address may not start with '-'"));
    }
    let mut dir = Folder {
        path: try_root(&ctx.dirs).join(format!("{}-{}", now_secs(), batch_id())),
        keep: false,
    };
    let repo_dir = dir.path.join("repo");
    let (url, local) = fetch::address(&target.repo);
    let local = local || target.local;
    let rev = args.git_ref.as_deref().map_or(Rev::Default, Rev::Ref);
    let commit = ctx
        .progress
        .fetching(&target.name, || fetch::fetch(&url, rev, &repo_dir, local))?;
    let found = skill::scan(&repo_dir, local)?;
    let Some(hit) = found.iter().find(|f| f.name == skill_name) else {
        let words: Vec<&str> = skill_name.split('-').filter(|w| w.len() > 2).collect();
        let mut near: Vec<&str> = found
            .iter()
            .map(|f| f.name.as_str())
            .filter(|n| words.iter().any(|w| n.contains(w)))
            .collect();
        if near.is_empty() {
            near = found.iter().take(8).map(|f| f.name.as_str()).collect();
        }
        return Err(Error::new(
            Kind::NotFound,
            format!("{} has no skill named {skill_name}", target.name),
        )
        .next(format!("skills there include: {}", near.join(", "))));
    };
    let path = dir.path.join(&skill_name);
    skill::copy_dir(&hit.dir, &path)?;
    // Read before the repository goes: a name in the text that is no skill of it is left out.
    let calls = skill::calls(&skill::text(&path).unwrap_or_default())
        .into_iter()
        .filter(|called| found.iter().any(|f| f.name == *called))
        .map(|called| format!("{}/{called}", target.name))
        .collect();
    atomic_file::remove_dir_all(&repo_dir)?;
    let result = TryResult {
        name: format!("{}/{skill_name}", target.name),
        repo: target.repo.clone(),
        commit,
        description: skill::description(&path),
        files: skill::file_list(&path)?,
        path: display(&path),
        calls,
        recorded: "nothing".into(),
    };
    dir.keep = true;
    Ok(result)
}

#[derive(Debug, Serialize)]
pub struct TryResult {
    pub name: String,
    pub repo: String,
    pub commit: String,
    /// The folder to read; deleted by the first command run a day later.
    pub path: String,
    pub description: String,
    pub files: Vec<String>,
    /// The skills of the same source that its text calls, which this fetch does not bring.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub calls: BTreeSet<String>,
    /// What `roj try` wrote to the manifest, the lock, the store and the journal.
    pub recorded: String,
}

impl Report for TryResult {
    fn view(&self, v: &mut View) {
        v.answer(
            Mark::Ok,
            format!(
                "Fetched {} at {} to read; nothing was registered",
                self.name,
                short(&self.commit)
            ),
        )
        .paragraph(self.description.clone())
        .pairs(vec![
            ("Folder", friendly_path(&self.path)),
            ("Files", self.files.join(", ")),
        ])
        .context("The folder is deleted by the first command run a day later.")
        .next(
            format!("roj add {}", self.name),
            Some("keeps it and registers it"),
        );
    }

    fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "try: {}  commit: {}  path: {}",
                self.name,
                short(&self.commit),
                self.path
            ),
            format!("description: {}", self.description),
            format!("files: {}", self.files.join(", ")),
            format!("recorded: {}", self.recorded),
        ]
    }

    fn next(&self) -> Option<String> {
        let each: Vec<String> = self.calls.iter().map(|c| format!("roj try {c}")).collect();
        let calls = if each.is_empty() {
            String::new()
        } else {
            format!(
                "where it calls the Skill tool, run {}; ",
                each.join(" and ")
            )
        };
        Some(format!(
            "read the files at path; {calls}roj add {} keeps it",
            self.name
        ))
    }
}

fn try_root(dirs: &Dirs) -> PathBuf {
    dirs.data.join("try")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Deletes each tried skill's folder older than a day, by the time in its name, and the
/// `try` folder once it is empty. Failures are left for the next command.
pub(crate) fn sweep(dirs: &Dirs) {
    let root = try_root(dirs);
    let Ok(entries) = atomic_file::read_dir(&root) else {
        return;
    };
    let now = now_secs();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let made = name
            .split_once('-')
            .and_then(|(secs, _)| secs.parse::<u64>().ok());
        if made.is_some_and(|m| now.saturating_sub(m) >= KEEP_SECS) {
            let _ = atomic_file::remove_dir_all(entry.path());
        }
    }
    let _ = std::fs::remove_dir(&root);
}

/// A folder deleted on drop, so a failed try leaves nothing, unless the command finished.
struct Folder {
    path: PathBuf,
    keep: bool,
}

impl Drop for Folder {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        let _ = atomic_file::remove_dir_all(&self.path);
        if let Some(root) = self.path.parent() {
            let _ = std::fs::remove_dir(root);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Intent: tech spec `roj try`, the folder is removed after 24 hours by the next
    //! command. Layer: unit, folders named with fixed times around the limit.
    use super::*;

    #[test]
    fn sweep_deletes_only_folders_older_than_a_day() {
        let home = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let dirs = Dirs {
            config: home.path().join("config"),
            data: home.path().join("data"),
        };
        let root = try_root(&dirs);
        let now = now_secs();
        let old = root.join(format!("{}-1", now - KEEP_SECS - 60));
        let fresh = root.join(format!("{}-2", now - KEEP_SECS + 600));
        let other = root.join("notes");
        for d in [&old, &fresh, &other] {
            std::fs::create_dir_all(d.join("skill")).unwrap_or_else(|e| panic!("{e}"));
        }
        sweep(&dirs);
        assert!(!old.exists());
        assert!(fresh.exists());
        assert!(other.exists(), "a folder Roj did not name is left alone");
    }

    #[test]
    fn sweep_removes_the_empty_try_folder() {
        let home = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let dirs = Dirs {
            config: home.path().join("config"),
            data: home.path().join("data"),
        };
        let old = try_root(&dirs).join(format!("{}-1", now_secs() - KEEP_SECS - 1));
        std::fs::create_dir_all(&old).unwrap_or_else(|e| panic!("{e}"));
        sweep(&dirs);
        assert!(!try_root(&dirs).exists());
        assert!(std::path::Path::new(&dirs.data).exists());
    }
}
