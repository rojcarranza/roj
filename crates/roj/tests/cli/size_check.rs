//! Intent: "No code file over 1,000 lines" (AGENTS.md) is refused by the gate. A test file of
//! 1,001 lines reached `main` because nothing counted.
//! The gate runs the script on its Linux and Windows runners; its logic is the same on both, so
//! the test runs on Linux.
#![cfg(target_os = "linux")]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::support::{NO_GIT_SETTINGS, git};

#[test]
fn a_code_file_over_1000_lines_is_refused_and_named() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    let lines = |count| "x\n".repeat(count);
    fs::write(dir.path().join("full.rs"), lines(1000)).unwrap();
    fs::write(dir.path().join("long.md"), lines(1001)).unwrap();
    let check = || {
        git(dir.path(), &["add", "-A"]);
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-size.sh");
        let out = Command::new("bash")
            .arg(script)
            .envs(NO_GIT_SETTINGS)
            .current_dir(dir.path())
            .output()
            .unwrap();
        (out.status.success(), String::from_utf8(out.stderr).unwrap())
    };
    assert_eq!(check(), (true, String::new()));

    // The last line counts without a newline after it.
    fs::write(dir.path().join("over.sh"), lines(1000) + "x").unwrap();
    let said = "over.sh: 1001 lines, and a code file has at most 1,000\n";
    assert_eq!(check(), (false, said.into()));
}
