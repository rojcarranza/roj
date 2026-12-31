//! Intent: what roj needs of `scripts/plan-first.sh` and `scripts/proofs.sh`, whether they hold the
//! `new-project` skill's text or fetch it. The plan check lets a change to them bring no test.
//! Source: dod's decision 0011 and piece 26 of its build plan, for roj as its first pilot.
//! They judge pull requests on GitHub's Linux, and `scripts/linux-only-change.sh` spares a change to
//! them the Mac and Windows runs, so the tests run on Linux.
#![cfg(target_os = "linux")]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::disallowed_methods)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts");
/// Stands in for curl: whatever it is asked for, it gives a script that says it ran.
const SWAP: &str = "\
#!/bin/sh
to=/dev/stdout
while [ $# -gt 0 ]; do
  [ \"$1\" != -o ] || to=$2
  shift
done
echo 'echo the swapped script ran' >\"$to\"
";

fn repository() -> TempDir {
    let root = TempDir::new().unwrap();
    let git = Command::new("git")
        .args(["init", "--quiet", "--initial-branch=main"])
        .current_dir(root.path())
        .status();
    assert!(git.unwrap().success());
    root
}

/// The script, started there. Bash runs it and not its own `sh`, since dod counts the lines of a
/// script only when Bash does.
fn script(name: &str, root: &Path) -> Command {
    let mut bash = Command::new("bash");
    bash.arg(format!("{SCRIPTS}/{name}")).current_dir(root);
    // GitHub's workflow names the commit it judges here, which this repository does not have.
    bash.env_remove("NEW_PROJECT_PLAN");
    bash
}

/// Whether it ended well, and all that it printed.
fn run(command: &mut Command) -> (bool, String) {
    let out = command.output().unwrap();
    let printed = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(printed).unwrap())
}

#[test]
fn the_plan_check_names_the_open_stage_of_an_empty_project() {
    let root = repository();
    let (passed, printed) = run(script("plan-first.sh", root.path()).arg("status"));
    assert!(passed, "{printed}");
    assert!(printed.contains("Stage 1 Idea: "), "{printed}");
    assert!(printed.contains("Build nothing yet."), "{printed}");
}

#[test]
fn the_proof_check_passes_a_project_that_has_no_rule_to_prove() {
    let root = repository();
    std::fs::create_dir(root.path().join("docs")).unwrap();
    std::fs::write(root.path().join("VISION.md"), "Size: medium\n").unwrap();
    let design = "## Rules to prove\n\nNone: it only prints a date.\n";
    std::fs::write(root.path().join("docs/ARCHITECTURE.md"), design).unwrap();
    let (passed, printed) = run(&mut script("proofs.sh", root.path()));
    assert!(passed, "{printed}");
    assert!(printed.contains("ok: no rule to prove."), "{printed}");
}

/// Scripts that fetch nothing here cannot fail this. It is for the ones that do.
#[test]
fn neither_plan_check_script_runs_a_download_that_it_does_not_name() {
    let root = repository();
    let bin = root.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::write(bin.join("curl"), SWAP).unwrap();
    std::fs::set_permissions(bin.join("curl"), PermissionsExt::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths([bin].into_iter().chain(std::env::split_paths(&path)));
    let path = path.unwrap();
    for name in ["plan-first.sh", "proofs.sh"] {
        let mut command = script(name, root.path());
        command.env("PATH", &path);
        command.env("NEW_PROJECT_TOOLS", root.path().join("kept"));
        let (_, printed) = run(&mut command);
        assert!(!printed.contains("the swapped script ran"), "{printed}");
    }
}
