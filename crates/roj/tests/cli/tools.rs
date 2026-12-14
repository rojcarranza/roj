//! Intent: the owner's checks for tools: adding or updating a collection runs none of its
//! scripts, a changed script loses its allow and the update shows the change, and a
//! missing tool shows in `roj doctor` with its install hint while Roj installs nothing
//! (tech spec `roj tool`). Layer: end to end, with marker files and a PATH the test sets.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn stdout(cmd: &mut assert_cmd::Command, code: i32) -> Value {
    json(&cmd.assert().code(code).get_output().stdout)
}

/// A script that leaves `marker` behind if anything ever runs it.
fn touching(marker: &Path) -> String {
    format!("#!/bin/sh\ntouch '{}'\n", path_arg(marker))
}

/// A collection whose skill script and tool script each write `marker` when run.
fn tool_pack(h: &Home, marker: &Path) -> PathBuf {
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(&c, "skills/debug/scripts/setup.sh", &touching(marker));
    write(
        &c,
        "tools/pr-checks.toml",
        "use = \"read a pull request's checks\"\nrun = [\"sh\", \"tools/pr-checks.sh\"]\n",
    );
    write(&c, "tools/pr-checks.sh", &touching(marker));
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "tools"]);
    c
}

fn commit_all(c: &Path, message: &str) {
    git(c, &["add", "-A"]);
    git(c, &["commit", "-qm", message]);
}

/// A folder for the test's PATH holding a stand-in `sh`, so a script's interpreter is found.
fn bin_with_sh(h: &Home) -> PathBuf {
    let bin = h.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    fake_program(&bin, "sh");
    bin
}

fn allowed_state(h: &Home, bin: &Path) -> Value {
    let out = stdout(
        h.roj()
            .env("PATH", path_with_git(bin))
            .args(["tool", "list"]),
        0,
    );
    out["tools"][0]["allowed"].clone()
}

/// Source: the owner's check "adding a collection runs nothing", and the goal that add and
/// update run no script.
#[test]
fn adding_and_updating_a_collection_runs_none_of_its_scripts() {
    let h = Home::new();
    let marker = h.dir.path().join("ran");
    let c = tool_pack(&h, &marker);
    let bin = bin_with_sh(&h);

    let err = stdout(h.roj().args(["add", &path_arg(&c)]), 3);
    let message = err["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("pack needs your yes (licence: MIT  scripts: 2  tools: 1  size: "),
        "{message}"
    );
    assert!(!h.config().join("roj.toml").exists());
    assert!(!h.data().join("store").exists());

    let out = stdout(h.roj().args(["add", &path_arg(&c), "--yes"]), 0);
    assert_eq!(
        out["tools"],
        json!([{"name": "pack/pr-checks", "kind": "script", "script": "tools/pr-checks.sh", "outside": false}])
    );
    assert_eq!(out["scripts"], 2);
    let stored = h.data().join("store/tools/machine/pack/tools/pr-checks.sh");
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), touching(&marker));
    let out = stdout(
        h.roj()
            .env("PATH", path_with_git(&bin))
            .args(["tool", "list"]),
        0,
    );
    assert_eq!(
        out["tools"],
        json!([{
            "name": "pack/pr-checks", "kind": "script", "scope": "machine", "source": "pack",
            "found": true, "outside": false, "allowed": "not-allowed",
            "use": "read a pull request's checks", "install": null,
        }])
    );

    write(
        &c,
        "tools/pr-checks.sh",
        &format!("{}echo again\n", touching(&marker)),
    );
    write(
        &c,
        "skills/debug/scripts/setup.sh",
        &format!("{}echo again\n", touching(&marker)),
    );
    commit_all(&c, "both scripts change");
    stdout(h.roj().args(["update", "--yes"]), 0);
    stdout(h.roj().args(["doctor"]).env("PATH", path_with_git(&bin)), 0);
    assert!(!marker.exists(), "a script ran");
}

/// Source: the owner's check "a changed script loses its allow", and the goal that the
/// update shows what changed in the script.
#[test]
fn a_changed_script_loses_its_allow_and_the_update_shows_its_diff() {
    let h = Home::new();
    let marker = h.dir.path().join("ran");
    let c = tool_pack(&h, &marker);
    let bin = bin_with_sh(&h);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let c1 = head(&c);
    let stored = h.data().join("store/tools/machine/pack/tools/pr-checks.sh");

    let out = stdout(h.roj().args(["tool", "allow", "pack/pr-checks"]), 0);
    assert_eq!(out["tool"], "pack/pr-checks");
    assert_eq!(out["commit"], c1.as_str());
    assert_eq!(out["run"], json!(["sh", "tools/pr-checks.sh"]));
    assert_eq!(
        out["script_lines"],
        json!(["#!/bin/sh", format!("touch '{}'", path_arg(&marker))])
    );
    assert_eq!(out["already"], false);
    let allow = std::fs::read_to_string(h.data().join("allow.toml")).unwrap();
    assert!(allow.contains("name = \"pack/pr-checks\""), "{allow}");
    assert!(allow.contains(&format!("commit = \"{c1}\"")), "{allow}");
    assert_eq!(allowed_state(&h, &bin), "allowed");

    // An update that leaves the script alone keeps its allow.
    replace(
        &c.join("skills/debug/SKILL.md"),
        "Read the failing test first.",
        "Bisect.",
    );
    commit_all(&c, "skill only");
    let out = stdout(h.roj().args(["update", "--yes"]), 0);
    assert_eq!(out["tools_changed"], json!([]));
    assert_eq!(allowed_state(&h, &bin), "allowed");

    write(&c, "tools/pr-checks.sh", "#!/bin/sh\necho checks\n");
    commit_all(&c, "script changes");
    let c3 = head(&c);
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    let err = stdout(h.roj().args(["update"]), 3);
    assert_eq!(err["error"]["kind"], "refused");
    assert_eq!(
        std::fs::read_to_string(h.config().join("roj.lock")).unwrap(),
        lock
    );
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), touching(&marker));

    let out = stdout(h.roj().args(["update", "--yes"]), 0);
    assert_eq!(
        out["tools_changed"],
        json!([{
            "tool": "pack/pr-checks", "change": "changed", "script": "tools/pr-checks.sh",
            "diff": [
                "tools/pr-checks.sh:",
                "@@ -2 +2 @@",
                format!("-touch '{}'", path_arg(&marker)),
                "+echo checks",
            ],
            "allow_lost": true,
        }])
    );
    assert_eq!(
        std::fs::read_to_string(&stored).unwrap(),
        "#!/bin/sh\necho checks\n"
    );
    assert_eq!(allowed_state(&h, &bin), "changed");

    let out = stdout(h.roj().args(["tool", "allow", "pack/pr-checks"]), 0);
    assert_eq!(
        (&out["commit"], &out["already"]),
        (&json!(c3), &json!(false))
    );
    assert_eq!(allowed_state(&h, &bin), "allowed");
    assert!(!marker.exists(), "a script ran");

    h.roj()
        .args(["tool", "add", "lavish-axi", "--use", "review a page"])
        .assert()
        .success();
    let err = stdout(h.roj().args(["tool", "allow", "lavish-axi"]), 3);
    assert_eq!(
        err["error"]["message"],
        "lavish-axi is a program on the path; only a collection's script needs an allow"
    );
    let err = stdout(h.roj().args(["tool", "remove", "pack/pr-checks"]), 3);
    assert_eq!(err["error"]["next"], "roj remove pack");
}

/// Source: the owner's check "a missing tool shows in doctor with its hint"; Roj records a
/// program and never installs it.
#[test]
fn a_missing_tool_shows_in_doctor_with_its_hint_and_nothing_is_installed() {
    let h = Home::new();
    let marker = h.dir.path().join("installed");
    let bin = h.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let hint = format!("touch {}", path_arg(&marker));
    let roj = || {
        let mut cmd = h.roj();
        cmd.env("PATH", path_with_git(&bin));
        cmd
    };

    let out = stdout(
        roj()
            .args([
                "tool",
                "add",
                "lavish-axi",
                "--use",
                "review a plan on a page",
            ])
            .args(["--install", &hint]),
        0,
    );
    assert_eq!(
        out,
        json!({
            "name": "lavish-axi", "scope": "machine", "found": null, "outside": false,
            "install": hint, "already": false, "help": "lavish-axi --help", "next": hint,
        })
    );
    let out = stdout(roj().args(["doctor"]), 0);
    assert_eq!(
        out["warnings"],
        json!([format!("tool lavish-axi missing  install: {hint}")])
    );
    assert_eq!(out["next"], hint);
    let out = stdout(roj().args(["tool", "list"]), 0);
    assert_eq!(out["tools"][0]["found"], false);
    assert!(!marker.exists(), "Roj ran the install hint");

    fake_program(&bin, "lavish-axi");
    fake_program(&bin, "chrome-devtools-axi");
    let out = stdout(
        roj().args([
            "tool",
            "add",
            "chrome-devtools-axi",
            "--use",
            "drive a browser",
        ]),
        0,
    );
    assert!(
        out["found"]
            .as_str()
            .unwrap()
            .contains("/bin/chrome-devtools-axi"),
        "{out}"
    );
    let out = stdout(roj().args(["doctor"]), 0);
    assert_eq!(out["warnings"], json!([]));
    let out = stdout(roj().args(["tool", "list"]), 0);
    let found: Vec<(&str, bool)> = out["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["name"].as_str().unwrap(), t["found"].as_bool().unwrap()))
        .collect();
    assert_eq!(found, [("chrome-devtools-axi", true), ("lavish-axi", true)]);

    let err = stdout(
        roj().args(["tool", "add", "lavish-axi", "--use", "something else"]),
        4,
    );
    assert_eq!(err["error"]["kind"], "conflict");
    let out = stdout(
        roj()
            .args([
                "tool",
                "add",
                "lavish-axi",
                "--use",
                "review a plan on a page",
            ])
            .args(["--install", &hint]),
        0,
    );
    assert_eq!(out["already"], true);
}

/// Source: the owner's check "a missing tool shows in doctor": a collection's script whose
/// interpreter is not on the path cannot start either.
#[test]
fn a_script_whose_interpreter_is_missing_shows_in_doctor() {
    let h = Home::new();
    let bin = h.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(
        &c,
        "tools/lint.toml",
        "use = \"lint\"\nrun = [\"no-such-interpreter\", \"tools/lint.txt\"]\n",
    );
    write(&c, "tools/lint.txt", "lint\n");
    commit_all(&c, "lint");
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let out = stdout(h.roj().env("PATH", path_with_git(&bin)).args(["doctor"]), 0);
    assert_eq!(
        out["warnings"],
        json!([
            "tool pack/lint missing: its interpreter no-such-interpreter is not on the path; install it, then run roj doctor again"
        ])
    );
}

fn tool_names(h: &Home, bin: &Path) -> Vec<String> {
    let out = stdout(
        h.roj()
            .env("PATH", path_with_git(bin))
            .args(["tool", "list"]),
        0,
    );
    out["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

/// Source: the tech spec's `roj remove` and `roj update --undo`: a collection's tools leave
/// with the source and come back with each undo, stored script and allow included.
#[test]
fn a_collections_tools_come_back_with_remove_undo_and_update_undo() {
    let h = Home::new();
    let marker = h.dir.path().join("ran");
    let c = tool_pack(&h, &marker);
    let bin = bin_with_sh(&h);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    h.roj()
        .args(["tool", "allow", "pack/pr-checks"])
        .assert()
        .success();
    let stored = h.data().join("store/tools/machine/pack/tools/pr-checks.sh");
    let lock_path = h.config().join("roj.lock");
    let lock = std::fs::read_to_string(&lock_path).unwrap();

    let out = stdout(h.roj().args(["remove", "pack"]), 0);
    assert_eq!(out["tools"], json!(["pack/pr-checks"]));
    assert!(!stored.exists());
    assert_eq!(tool_names(&h, &bin), Vec::<String>::new());
    h.roj().args(["remove", "--undo"]).assert().success();
    assert_eq!(std::fs::read_to_string(&lock_path).unwrap(), lock);
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), touching(&marker));
    assert_eq!(tool_names(&h, &bin), ["pack/pr-checks"]);
    assert_eq!(allowed_state(&h, &bin), "allowed");

    write(&c, "tools/pr-checks.sh", "#!/bin/sh\necho checks\n");
    commit_all(&c, "script changes");
    h.roj().args(["update", "--yes"]).assert().success();
    assert_eq!(allowed_state(&h, &bin), "changed");
    let out = stdout(h.roj().args(["update", "--undo"]), 0);
    assert_eq!(out["tools_of"], json!(["pack"]));
    assert_eq!(std::fs::read_to_string(&lock_path).unwrap(), lock);
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), touching(&marker));
    assert_eq!(allowed_state(&h, &bin), "allowed");
    assert!(!marker.exists(), "a script ran");
}
