//! `roj.lock`: the exact commit and hash of every registered skill.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::fetch::is_full_commit;
use crate::paths::display;
use crate::skill::ensure_clean_name;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    /// `source/skill`
    pub name: String,
    pub repo: String,
    /// What the source followed when locked; lets `drifted` see a changed ref.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    /// 40 hex characters.
    pub commit: String,
    /// Folder of the skill inside the repository, forward slashes.
    pub path: String,
    /// `sha256:` of the skill's files, line endings made equal.
    pub hash: String,
    /// The day this commit was copied to this machine; a lock written before Roj recorded it
    /// has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<String>,
}

impl Entry {
    /// A lock arrives with a cloned repository, so every value is untrusted: names
    /// become folder names, the commit and repo reach `git`, the path joins a folder.
    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        let bad = |what: &str| Err(format!("{}: {what} is not safe", self.name));
        let Some((source, skill)) = self.name.split_once('/') else {
            return bad("name");
        };
        if ensure_clean_name(source).is_err() || ensure_clean_name(skill).is_err() {
            return bad("name");
        }
        if !is_full_commit(&self.commit) {
            return bad("commit");
        }
        if !safe_address(&self.repo) || self.git_ref.as_deref().is_some_and(|r| r.starts_with('-'))
        {
            return bad("repo or ref");
        }
        if !safe_rel_path(&self.path) {
            return bad("path");
        }
        Ok(())
    }

    pub(crate) fn source(&self) -> &str {
        self.name.split_once('/').map_or(&self.name, |(s, _)| s)
    }

    pub(crate) fn skill(&self) -> &str {
        self.name.split_once('/').map_or("", |(_, k)| k)
    }
}

/// A tool a registered collection brings, from its `tools/<name>.toml` (tech spec, tool entries).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolEntry {
    /// `source/tool`
    pub name: String,
    pub repo: String,
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    /// 40 hex characters: the commit the tool's files were read at.
    pub commit: String,
    /// The tool's entry inside the repository, such as `tools/pr-checks.toml`.
    pub path: String,
    /// The script the tool runs, inside the repository; none for a program the collection
    /// asks for, which is started by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// `sha256:` of the entry and the script it runs, line endings made equal: the version
    /// an allow is given to.
    pub hash: String,
}

impl ToolEntry {
    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        let bad = |what: &str| Err(format!("tool {}: {what} is not safe", self.name));
        let Some((source, tool)) = self.name.split_once('/') else {
            return bad("name");
        };
        if ensure_clean_name(source).is_err() || ensure_clean_name(tool).is_err() {
            return bad("name");
        }
        if !is_full_commit(&self.commit) {
            return bad("commit");
        }
        if !safe_address(&self.repo) || self.git_ref.as_deref().is_some_and(|r| r.starts_with('-'))
        {
            return bad("repo or ref");
        }
        if !safe_rel_path(&self.path) || self.script.as_deref().is_some_and(|s| !safe_rel_path(s)) {
            return bad("path");
        }
        Ok(())
    }

    pub(crate) fn source(&self) -> &str {
        self.name.split_once('/').map_or(&self.name, |(s, _)| s)
    }

    pub(crate) fn tool(&self) -> &str {
        self.name.split_once('/').map_or("", |(_, t)| t)
    }
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Lock {
    pub entries: Vec<Entry>,
    pub tools: Vec<ToolEntry>,
}

impl Lock {
    pub(crate) fn load(path: &Path) -> Result<Lock> {
        let Some(text) = atomic_file::read_to_string_if_exists(path)? else {
            return Ok(Lock::default());
        };
        let file: File = toml::from_str(&text)
            .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(path))))?;
        let parse = |m: String| Error::new(Kind::Parse, format!("{}: {m}", display(path)));
        for e in &file.skills {
            e.validate().map_err(parse)?;
        }
        for t in &file.tools {
            t.validate().map_err(parse)?;
        }
        Ok(Lock {
            entries: file.skills,
            tools: file.tools,
        })
    }

    pub(crate) fn save(&mut self, path: &Path) -> Result<()> {
        self.entries.sort_by(|a, b| a.name.cmp(&b.name));
        self.tools.sort_by(|a, b| a.name.cmp(&b.name));
        let file = File {
            version: 1,
            skills: self.entries.clone(),
            tools: self.tools.clone(),
        };
        let text =
            toml::to_string(&file).map_err(|e| Error::new(Kind::Internal, format!("lock: {e}")))?;
        crate::atomic_file::write_atomic(path, &text)
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub(crate) fn remove(&mut self, name: &str) -> Option<Entry> {
        let i = self.entries.iter().position(|e| e.name == name)?;
        Some(self.entries.remove(i))
    }

    pub(crate) fn put(&mut self, entry: Entry) {
        self.remove(&entry.name);
        self.entries.push(entry);
    }

    /// The tool lines of one source.
    pub(crate) fn tools_of(&self, source: &str) -> Vec<ToolEntry> {
        self.tools
            .iter()
            .filter(|t| t.source() == source)
            .cloned()
            .collect()
    }

    /// Replaces every tool line of `source` with `tools`.
    pub(crate) fn set_tools(&mut self, source: &str, tools: Vec<ToolEntry>) {
        self.tools.retain(|t| t.source() != source);
        self.tools.extend(tools);
    }
}

/// A repository address that cannot be read by `git` as an option.
pub(crate) fn safe_address(repo: &str) -> bool {
    !repo.is_empty() && !repo.starts_with('-')
}

/// A folder inside a repository: forward slashes, nothing absolute, no `..`.
pub(crate) fn safe_rel_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(default, rename = "skill")]
    skills: Vec<Entry>,
    #[serde(default, rename = "tool", skip_serializing_if = "Vec::is_empty")]
    tools: Vec<ToolEntry>,
}
