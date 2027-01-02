//! Intent: the package check runs the packaged program's setup in a scratch home, and writes
//! nothing in a folder that the caller's variables name (issue #327). Layer: integration, because
//! the script and the program have to agree on those variables.
//! Stand-ins take the place of cargo, which would build each crate from its package, and of the
//! tools that name the version and the commit.

use std::process::Command;
use tempfile::TempDir;

use crate::support::{SCRIPTS, put};

#[test]
fn the_package_check_leaves_the_callers_moved_app_folders_alone() {
    let roj = env!("CARGO_BIN_EXE_roj");
    let said = Command::new(roj).arg("--version").output().unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    let commit = said.split_once("commit: ").unwrap().1;
    let commit = commit.split_whitespace().next().unwrap();

    let dir = TempDir::new().unwrap();
    let program = |path: &str, body: &str| {
        put(&dir.path().join(path), &format!("#!/bin/sh\n{body}\n")).unwrap();
    };
    program(
        "bin/cargo",
        "[ \"$1\" = package ] || exit 0\n\
         mkdir -p \"$CARGO_TARGET_DIR/debug\" && cp \"$ROJ_BUILT\" \"$CARGO_TARGET_DIR/debug/roj\"",
    );
    program("bin/jq", &format!("echo {}", env!("CARGO_PKG_VERSION")));
    program("bin/git", &format!("echo {commit}"));
    program("scripts/check-held-tests.sh", "");
    let moved = dir.path().join("moved");
    std::fs::create_dir(&moved).unwrap();

    let path = std::env::var_os("PATH").unwrap();
    let path = [dir.path().join("bin")]
        .into_iter()
        .chain(std::env::split_paths(&path));
    let ran = Command::new("bash")
        .arg(format!("{SCRIPTS}/package-check.sh"))
        .current_dir(dir.path())
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("TMPDIR", dir.path())
        .env("ROJ_BUILT", roj)
        .envs(["CLAUDE_CONFIG_DIR", "COPILOT_HOME", "GEMINI_CLI_HOME"].map(|name| (name, &moved)))
        .output()
        .unwrap();
    let printed = String::from_utf8([ran.stdout, ran.stderr].concat()).unwrap();
    assert!(ran.status.success(), "{printed}");
    assert!(printed.contains("claude-code  skill: "), "{printed}");
    let written: Vec<_> = std::fs::read_dir(&moved).unwrap().collect();
    assert!(written.is_empty(), "{written:?}");
}
