//! `roj.lock`: the exact commit and hash of every registered skill.

use crate::error::{Error, Kind, Result};
use crate::paths::display;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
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
}

impl Entry {
    pub fn source(&self) -> &str {
        self.name.split_once('/').map_or(&self.name, |(s, _)| s)
    }

    pub fn skill(&self) -> &str {
        self.name.split_once('/').map_or("", |(_, k)| k)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(default, rename = "skill")]
    skills: Vec<Entry>,
}

#[derive(Debug, Default, Clone)]
pub struct Lock {
    pub entries: Vec<Entry>,
}

impl Lock {
    pub fn load(path: &Path) -> Result<Lock> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Lock::default()),
            Err(e) => return Err(e.into()),
        };
        let file: File = toml::from_str(&text)
            .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(path))))?;
        Ok(Lock {
            entries: file.skills,
        })
    }

    pub fn save(&mut self, path: &Path) -> Result<()> {
        self.entries.sort_by(|a, b| a.name.cmp(&b.name));
        let file = File {
            version: 1,
            skills: self.entries.clone(),
        };
        let text =
            toml::to_string(&file).map_err(|e| Error::new(Kind::Internal, format!("lock: {e}")))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn remove(&mut self, name: &str) -> Option<Entry> {
        let i = self.entries.iter().position(|e| e.name == name)?;
        Some(self.entries.remove(i))
    }

    pub fn put(&mut self, entry: Entry) {
        self.remove(&entry.name);
        self.entries.push(entry);
    }
}
