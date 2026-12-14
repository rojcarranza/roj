//! Folders on a machine and the scope a command works in (tech spec, chapter 1).

use crate::error::{Error, Kind, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Config and data folders. `ROJ_HOME` replaces both so tests use a scratch home.
#[derive(Debug, Clone)]
pub(crate) struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl Dirs {
    pub(crate) fn discover() -> Result<Dirs> {
        if let Some(home) = std::env::var_os("ROJ_HOME").filter(|v| !v.is_empty()) {
            let home = PathBuf::from(home);
            return Ok(Dirs {
                config: home.join("config"),
                data: home.join("data"),
            });
        }
        if cfg!(windows) {
            let roaming = env_path("APPDATA")?;
            let local = env_path("LOCALAPPDATA")?;
            return Ok(Dirs {
                config: roaming.join("roj"),
                data: local.join("roj"),
            });
        }
        let home = env_path("HOME")?;
        Ok(Dirs {
            config: home.join(".config/roj"),
            data: home.join(".local/share/roj"),
        })
    }
}

/// Prints a path with forward slashes on every system, so agents in Git Bash can use it.
pub(crate) fn display(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScopeKind {
    Machine,
    Project,
}

impl ScopeKind {
    pub fn name(self) -> &'static str {
        match self {
            ScopeKind::Machine => "machine",
            ScopeKind::Project => "project",
        }
    }
}

/// Where a manifest and its lock live, and the folder name of its working copies.
#[derive(Debug, Clone)]
pub(crate) struct Scope {
    pub kind: ScopeKind,
    pub manifest: PathBuf,
    pub lock: PathBuf,
    /// `machine`, or a short hash of the project path.
    pub id: String,
}

impl Scope {
    pub(crate) fn machine(dirs: &Dirs) -> Scope {
        Scope {
            kind: ScopeKind::Machine,
            manifest: dirs.config.join("roj.toml"),
            lock: dirs.config.join("roj.lock"),
            id: "machine".into(),
        }
    }

    pub(crate) fn project(root: &Path) -> Scope {
        let digest = Sha256::digest(display(root).as_bytes());
        let id: String = crate::skill::hex(&digest[..4]);
        Scope {
            kind: ScopeKind::Project,
            manifest: root.join("roj.toml"),
            lock: root.join("roj.lock"),
            id,
        }
    }
}

/// The nearest ancestor holding `roj.toml` or `.git`.
pub(crate) fn find_project_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join("roj.toml").is_file() || dir.join(".git").exists())
        .map(Path::to_path_buf)
}

fn env_path(name: &str) -> Result<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| Error::new(Kind::Io, format!("{name} is not set; set ROJ_HOME instead")))
}

#[cfg(test)]
mod tests {
    //! Intent: the owner's ask "on Windows, roj prints paths with forward slashes".
    //! Layer: unit; a backslash is an ordinary character on Linux and macOS, so this can fail there.
    use super::*;

    #[test]
    fn display_turns_backslashes_into_forward_slashes() {
        assert_eq!(
            display(Path::new("C:\\Users\\roj\\data")),
            "C:/Users/roj/data"
        );
    }
}
