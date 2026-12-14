//! Shared fixtures: a real Git repository of real-shaped skills, and a scratch home.
#![allow(dead_code)]
// Each test crate includes this file as a private module, so `pub` here reaches no one else.
#![allow(unreachable_pub)]
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use std::process::Command as Std;
use tempfile::TempDir;

pub struct Home {
    pub dir: TempDir,
}

impl Home {
    pub fn new() -> Home {
        Home {
            dir: TempDir::new().unwrap(),
        }
    }

    pub fn roj(&self) -> Command {
        let mut cmd = Command::cargo_bin("roj").unwrap();
        cmd.env("ROJ_HOME", self.dir.path().join("roj-home"))
            .env("HOME", self.dir.path())
            .env("USERPROFILE", self.dir.path())
            .env("ROJ_FORMAT", "json")
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(self.dir.path());
        cmd
    }

    pub fn data(&self) -> PathBuf {
        self.dir.path().join("roj-home").join("data")
    }

    pub fn config(&self) -> PathBuf {
        self.dir.path().join("roj-home").join("config")
    }

    pub fn work_copy(&self, source: &str, skill: &str) -> PathBuf {
        self.data()
            .join("store/work/machine")
            .join(source)
            .join(skill)
    }
}

pub fn json(out: &[u8]) -> serde_json::Value {
    serde_json::from_slice(out)
        .unwrap_or_else(|e| panic!("not json ({e}): {}", String::from_utf8_lossy(out)))
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Std::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn skill_md(name: &str, description: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nRead the failing test first.\n"
    )
}

/// A collection with the given skill folders, committed. Returns its folder.
pub fn collection(base: &Path, folder: &str, skills: &[(&str, &str)]) -> PathBuf {
    let dir = base.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    for (name, desc) in skills {
        write(
            &dir,
            &format!("skills/{name}/SKILL.md"),
            &skill_md(name, desc),
        );
    }
    write(&dir, "LICENSE", "MIT License\n\nCopyright (c) 2026 Test\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir
}

pub fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

pub fn path_arg(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Every folder and file under `dir`, with each file's bytes, for "nothing changed" checks.
pub fn snapshot(dir: &Path) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut std::collections::BTreeMap<String, Option<Vec<u8>>>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let rel = path_arg(path.strip_prefix(root).unwrap());
            if path.is_dir() {
                out.insert(rel, None);
                walk(root, &path, out);
            } else {
                out.insert(rel, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// Replaces the one place `from` appears in the file, so an edit cannot silently miss.
pub fn replace(file: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(
        text.matches(from).count(),
        1,
        "{from:?} in {}",
        file.display()
    );
    std::fs::write(file, text.replace(from, to)).unwrap();
}

/// Fails naming each folder or file that appeared, went or changed between two snapshots.
pub fn assert_unchanged(
    before: &std::collections::BTreeMap<String, Option<Vec<u8>>>,
    after: &std::collections::BTreeMap<String, Option<Vec<u8>>>,
) {
    let mut diff = Vec::new();
    for (k, v) in after {
        match before.get(k) {
            None => diff.push(format!("added {k}")),
            Some(old) if old != v => diff.push(format!("changed {k}")),
            _ => {}
        }
    }
    diff.extend(
        before
            .keys()
            .filter(|k| !after.contains_key(*k))
            .map(|k| format!("removed {k}")),
    );
    assert!(diff.is_empty(), "{}", diff.join("\n"));
}
