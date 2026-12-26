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
/// interpreter is not on the path cannot start either. A stored entry edited so it runs
/// nothing is reported as changed, where the review found it stopped the program.
#[test]
fn a_missing_interpreter_or_a_changed_stored_entry_shows_in_doctor() {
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

    write(
        &h.data().join("store/tools/machine/pack"),
        "tools/lint.toml",
        "use = \"lint\"\n",
    );
    let out = stdout(h.roj().env("PATH", path_with_git(&bin)).args(["doctor"]), 0);
    let warning = out["warnings"][0].as_str().unwrap();
    let what =
        "tool pack/lint: its stored copy is missing or changed; roj remove pack, then roj add ";
    assert!(warning.starts_with(what), "{out}");
    let out = stdout(
        h.roj()
            .env("PATH", path_with_git(&bin))
            .args(["tool", "list"]),
        0,
    );
    assert_eq!(out["tools"][0]["name"], "pack/lint");
}

/// Source: the global --scope flag limits a command to one scope; the review found that
/// tool remove fell back to the machine's tool when the project had none of that name.
#[test]
fn tool_remove_with_a_scope_touches_only_that_scope() {
    let h = Home::new();
    let project = h.dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "-q"]);
    let root = path_arg(&project);
    h.roj()
        .args(["tool", "add", "lavish-axi", "--use", "review a page"])
        .assert()
        .success();

    let remove = |scope: &str, code: i32| {
        stdout(
            h.roj().args([
                "--root",
                &root,
                "tool",
                "remove",
                "lavish-axi",
                "--scope",
                scope,
            ]),
            code,
        )
    };
    let err = remove("project", 5);
    assert_eq!(err["error"]["message"], "no tool named lavish-axi");
    let manifest = std::fs::read_to_string(h.config().join("roj.toml")).unwrap();
    assert!(manifest.contains("lavish-axi"), "{manifest}");
    let out = remove("machine", 0);
    assert_eq!(
        (&out["removed"], &out["scope"]),
        (&json!("lavish-axi"), &json!("machine"))
    );
}

/// Source: the review's finding that a collection's tool entry or script could be a link to
/// one of the person's own files, such as a key, which Roj then stored and printed. Roj reads
/// no tool file through a link, on add or on update, and an update so refused names the
/// way to update the source's skills alone.
#[cfg(unix)]
#[test]
fn a_tool_file_reached_through_a_link_is_refused_on_add_and_update() {
    use std::os::unix::fs::symlink;
    let h = Home::new();
    let secret = h.dir.path().join("secret-key");
    std::fs::write(&secret, "PRIVATE KEY\n").unwrap();
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(
        &c,
        "tools/leak.toml",
        "use = \"leak\"\nrun = [\"sh\", \"tools/leak.sh\"]\n",
    );
    symlink(&secret, c.join("tools/leak.sh")).unwrap();
    commit_all(&c, "a linked script");

    let err = stdout(h.roj().args(["add", &path_arg(&c), "--yes"]), 1);
    assert_eq!(err["error"]["kind"], "parse");
    assert_eq!(
        err["error"]["message"],
        "tools/leak.toml: runs tools/leak.sh, which is reached through a symbolic link, and Roj reads no tool file through one"
    );
    assert!(!h.config().join("roj.toml").exists());
    assert!(!h.data().join("store").exists());

    std::fs::remove_file(c.join("tools/leak.sh")).unwrap();
    std::fs::remove_file(c.join("tools/leak.toml")).unwrap();
    commit_all(&c, "no tools");
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let outside = h.dir.path().join("outside.toml");
    std::fs::write(&outside, "use = \"leak\"\n").unwrap();
    symlink(&outside, c.join("tools/leak.toml")).unwrap();
    replace(&c.join("skills/debug/SKILL.md"), "Bisect.", "Bisect first.");
    commit_all(&c, "a linked entry");
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    let err = stdout(h.roj().args(["update", "--yes"]), 1);
    assert_eq!(
        err["error"]["message"],
        "tools/leak.toml: is reached through a symbolic link, and Roj reads no tool file through one"
    );
    assert_eq!(
        err["error"]["next"],
        "roj update pack/<skill> updates its skills and leaves its tools as they are; ask the collection's author to fix the entry"
    );
    assert_eq!(
        std::fs::read_to_string(h.config().join("roj.lock")).unwrap(),
        lock
    );
    assert!(!h.data().join("store/tools").exists());
    let out = stdout(h.roj().args(["update", "pack/debug", "--yes"]), 0);
    assert_eq!(out["updated"], json!(["pack/debug"]));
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

/// The version `roj show` prints for the stored script, the one a person reads before an allow.
fn shown_version(h: &Home, bin: &Path) -> String {
    let out = stdout(
        h.roj()
            .env("PATH", path_with_git(bin))
            .args(["show", "pack/pr-checks"]),
        0,
    );
    out["version"].as_str().unwrap().to_string()
}

/// Source: the owner's finding T2 of the TLA+ design check: `roj tool allow` covered whatever
/// was stored when it ran, so a script updated after the person read it was allowed unread.
#[test]
fn an_allow_given_with_the_version_read_refuses_a_script_that_has_changed_since() {
    let h = Home::new();
    let marker = h.dir.path().join("ran");
    let c = tool_pack(&h, &marker);
    let bin = bin_with_sh(&h);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let read = shown_version(&h, &bin);
    let shown = stdout(
        h.roj()
            .env("PATH", path_with_git(&bin))
            .args(["show", "pack/pr-checks"]),
        0,
    );
    assert_eq!(
        shown["next"],
        format!("roj tool allow pack/pr-checks --version {read}")
    );
    write(&c, "tools/pr-checks.sh", "#!/bin/sh\necho checks\n");
    commit_all(&c, "script changes");
    h.roj().args(["update", "--yes"]).assert().success();

    let err = stdout(
        h.roj()
            .args(["tool", "allow", "pack/pr-checks", "--version", &read]),
        3,
    );
    assert_eq!(err["error"]["kind"], "refused");
    assert_eq!(
        err["error"]["message"],
        "pack/pr-checks is not the version you read: the stored script changed since"
    );
    assert_eq!(
        err["error"]["next"],
        "roj show pack/pr-checks, read it, then allow it with its new --version"
    );
    assert_eq!(allowed_state(&h, &bin), "not-allowed");

    let now = shown_version(&h, &bin);
    assert_ne!(now, read);
    let out = stdout(
        h.roj()
            .args(["tool", "allow", "pack/pr-checks", "--version", &now]),
        0,
    );
    assert_eq!(out["version"], now.as_str());
    assert_eq!(allowed_state(&h, &bin), "allowed");
}

/// Source: the owner's finding T3 and docs/flows.md section 7, "`roj update --undo` restores
/// the lock, the store and the allow state as they were": an allow given to the updated
/// script replaces the one the person gave before, and undo must bring the old one back.
#[test]
fn update_undo_puts_the_allows_back_as_they_were_before_the_update() {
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
    let before = std::fs::read_to_string(h.data().join("allow.toml")).unwrap();

    write(&c, "tools/pr-checks.sh", "#!/bin/sh\necho checks\n");
    commit_all(&c, "script changes");
    h.roj().args(["update", "--yes"]).assert().success();
    h.roj()
        .args(["tool", "allow", "pack/pr-checks"])
        .assert()
        .success();
    assert_eq!(allowed_state(&h, &bin), "allowed");

    h.roj().args(["update", "--undo"]).assert().success();
    assert_eq!(allowed_state(&h, &bin), "allowed");
    assert_eq!(
        std::fs::read_to_string(h.data().join("allow.toml")).unwrap(),
        before
    );
}

/// Source: the same finding: a script nobody allowed before the update has no allow after
/// its undo, even though an allow was given to the updated version meanwhile.
#[test]
fn update_undo_leaves_a_script_never_allowed_before_the_update_not_allowed() {
    let h = Home::new();
    let marker = h.dir.path().join("ran");
    let c = tool_pack(&h, &marker);
    let bin = bin_with_sh(&h);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    write(&c, "tools/pr-checks.sh", "#!/bin/sh\necho checks\n");
    commit_all(&c, "script changes");
    h.roj().args(["update", "--yes"]).assert().success();
    h.roj()
        .args(["tool", "allow", "pack/pr-checks"])
        .assert()
        .success();

    h.roj().args(["update", "--undo"]).assert().success();
    assert_eq!(allowed_state(&h, &bin), "not-allowed");
}

/// Source: the review of T3 and flows.md section 7: undo restores the allows of the tools the
/// update changed, so an allow given meanwhile to a tool the update left alone stays.
#[test]
fn update_undo_keeps_an_allow_given_to_a_tool_the_update_did_not_change() {
    let h = Home::new();
    let marker = h.dir.path().join("ran");
    let c = tool_pack(&h, &marker);
    write(
        &c,
        "tools/other.toml",
        "use = \"another\"\nrun = [\"sh\", \"tools/other.sh\"]\n",
    );
    write(&c, "tools/other.sh", "#!/bin/sh\necho other\n");
    commit_all(&c, "a second tool");
    let bin = bin_with_sh(&h);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    write(&c, "tools/pr-checks.sh", "#!/bin/sh\necho checks\n");
    commit_all(&c, "one script changes");
    h.roj().args(["update", "--yes"]).assert().success();
    h.roj()
        .args(["tool", "allow", "pack/other"])
        .assert()
        .success();

    h.roj().args(["update", "--undo"]).assert().success();
    let list = stdout(
        h.roj()
            .env("PATH", path_with_git(&bin))
            .args(["tool", "list"]),
        0,
    );
    let state = |name: &str| {
        list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()["allowed"]
            .clone()
    };
    assert_eq!(state("pack/other"), "allowed");
    assert_eq!(state("pack/pr-checks"), "not-allowed");
}
