//! Intent: the owner's choice that a change without program code skips the Windows and Mac runs
//! before merge, and that a change touching any other file runs everything.
//! The gate asks the script on its Linux runner, so the test runs there.
#![cfg(target_os = "linux")]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

use crate::support::{NO_GIT_SETTINGS, git};

/// The owner's list: whole files, and `docs/` but for the page the install test reads.
fn on_the_list(file: &str) -> bool {
    [
        "AGENTS.md",
        "CLAUDE.md",
        "README.md",
        "VISION.md",
        "scripts/plan-first.sh",
        "scripts/proofs.sh",
        ".github/workflows/plan-first.yml",
    ]
    .contains(&file)
        || (file.starts_with("docs/") && file != "docs/install.md")
}

/// One change: the files it writes, and one it moves, from and to.
struct Change<'a> {
    writes: Vec<&'a str>,
    moves: Option<(&'a str, &'a str)>,
}

/// A repository that starts with every file of this one, and then has one commit per change.
/// Git reads them all as one stream: a program per file and commit takes minutes on a busy
/// computer.
fn project(files: &[String], changes: &[Change<'_>]) -> TempDir {
    let start = Change {
        writes: files.iter().map(String::as_str).collect(),
        moves: None,
    };
    let mut stream = String::new();
    for (number, change) in std::iter::once(&start).chain(changes).enumerate() {
        stream.push_str(
            "commit refs/heads/main\ncommitter Test <test@example.com> 0 +0000\ndata 0\n",
        );
        if let Some((from, to)) = change.moves {
            writeln!(stream, "R {from} {to}").unwrap();
        }
        for file in &change.writes {
            let text = number.to_string();
            writeln!(
                stream,
                "M 100644 inline {file}\ndata {}\n{text}",
                text.len()
            )
            .unwrap();
        }
    }
    let dir = TempDir::new().unwrap();
    git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
    let input = dir.path().join("stream");
    fs::write(&input, stream).unwrap();
    let status = Command::new("git")
        .args(["fast-import", "--quiet"])
        .envs(NO_GIT_SETTINGS)
        .current_dir(dir.path())
        .stdin(File::open(input).unwrap())
        .status()
        .unwrap();
    assert!(status.success());
    dir
}

/// Whether each change may skip the Windows and Mac runs, in order.
fn skips(files: &[String], changes: &[Change<'_>]) -> Vec<bool> {
    let project = project(files, changes);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/linux-only-change.sh");
    let commits = git(project.path(), &["rev-list", "--reverse", "main"]);
    let commits: Vec<&str> = commits.lines().collect();
    assert_eq!(commits.len(), changes.len() + 1);
    commits
        .windows(2)
        .map(|pair| {
            let output = Command::new("bash")
                .arg(&script)
                .args(pair)
                .envs(NO_GIT_SETTINGS)
                .current_dir(project.path())
                .output()
                .unwrap();
            // Without this line a script that cannot run would look like a full run chosen.
            assert!(output.stderr.is_empty(), "{output:?}");
            output.status.success()
        })
        .collect()
}

fn files() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = git(&root, &["ls-files"]);
    files.lines().map(str::to_owned).collect()
}

/// Rule: a change skips the Windows and Mac runs only when every file it touches is on the list.
/// Checked for every file of this repository: a listed one alone, and any other beside a listed
/// one.
#[test]
fn one_file_off_the_list_makes_a_change_run_everything() {
    let files = files();
    let changes: Vec<Change<'_>> = files
        .iter()
        .map(|file| Change {
            writes: if on_the_list(file) {
                vec![file]
            } else {
                vec!["AGENTS.md", file]
            },
            moves: None,
        })
        .collect();
    let wrong: Vec<&String> = files
        .iter()
        .zip(skips(&files, &changes))
        .filter(|(file, skipped)| on_the_list(file) != *skipped)
        .map(|(file, _)| file)
        .collect();
    assert!(wrong.is_empty(), "judged wrongly: {wrong:?}");
}

/// Same rule, for a move: the place a file leaves counts too.
#[test]
fn code_moved_into_docs_still_runs_everything() {
    let moved = Change {
        writes: vec![],
        moves: Some(("crates/roj/src/main.rs", "docs/main.rs")),
    };
    assert_eq!(skips(&files(), &[moved]), [false]);
}
