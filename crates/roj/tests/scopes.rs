//! Intent: the engine core's checks across the machine and a project: undo order, shared
//! untouched copies, scope ids, `roj load`, and the failure paths the review rounds found.
//! Layer: end to end, because each fact is about files the real program writes.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;
use common::*;

fn project(h: &Home) -> std::path::PathBuf {
    let p = h.dir.path().join("proj");
    std::fs::create_dir_all(&p).unwrap();
    git(&p, &["init", "-q"]);
    p
}

/// Source: spec `roj remove`: `--undo` restores the last removal, in whichever scope it was,
/// and the one before that on the next undo (review of piece 3, undo order).
#[test]
fn undo_restores_the_newest_removal_whatever_its_scope() {
    let h = Home::new();
    let proj = project(&h);
    let a = collection(h.dir.path(), "machine-pack", &[("tdd", "Tests first.")]);
    let b = collection(h.dir.path(), "project-pack", &[("debug", "Root cause.")]);
    h.roj()
        .args(["add", &path_arg(&a), "--yes"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&b), "--project", "--yes"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["remove", "project-pack/debug"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["remove", "machine-pack/tdd"])
        .assert()
        .success();

    let first = json(
        &h.roj()
            .current_dir(&proj)
            .args(["remove", "--undo"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(first["restored"], serde_json::json!(["machine-pack/tdd"]));
    let second = json(
        &h.roj()
            .current_dir(&proj)
            .args(["remove", "--undo"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(
        second["restored"],
        serde_json::json!(["project-pack/debug"])
    );
}

/// Source: review of piece 3: the untouched copy is stored per commit, not per scope, so
/// removing a skill from one scope must keep the copy the other scope still locks.
#[test]
fn removing_from_one_scope_keeps_the_untouched_copy_the_other_scope_uses() {
    let h = Home::new();
    let proj = project(&h);
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["remove", "pack/tdd", "--scope", "project"])
        .assert()
        .success();
    let pristine = h
        .data()
        .join("store/pristine/pack")
        .join(format!("tdd@{}", head(&c)));
    assert!(pristine.join("SKILL.md").is_file());
}

/// Source: review of piece 3: one project is one scope however its root is spelled.
#[test]
fn a_project_root_spelled_two_ways_is_one_scope() {
    let h = Home::new();
    let proj = project(&h);
    std::fs::create_dir_all(proj.join("sub")).unwrap();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .assert()
        .success();
    let roundabout = format!("{}/sub/..", path_arg(&proj));
    let listed = json(
        &h.roj()
            .args(["list", "--root", &roundabout])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(listed["skills"][0]["state"], "current");
}

/// Source: review of piece 3: a lock line with no manifest line is dropped by `doctor --fix`
/// and stays gone, instead of flipping between unmanaged and missing.
#[test]
fn an_orphan_lock_line_is_dropped_once_and_stays_dropped() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    std::fs::write(h.config().join("roj.toml"), "version = 1\n").unwrap();
    std::fs::remove_dir_all(h.work_copy("pack", "tdd")).unwrap();
    h.roj().args(["doctor", "--fix"]).assert().success();
    // Fetching it again would only make it unmanaged for the next run to remove.
    assert!(!h.work_copy("pack", "tdd").exists());
    for _ in 0..2 {
        h.roj().args(["doctor", "--fix"]).assert().success();
    }
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    assert_eq!(listed["skills"].as_array().unwrap().len(), 0);
    assert!(
        !std::fs::read_to_string(h.config().join("roj.lock"))
            .unwrap()
            .contains("pack/tdd")
    );
}

/// Source: spec `roj add` failures: an unreachable source is kind git and names the network.
#[test]
fn an_unreachable_source_is_kind_git_and_says_network() {
    let h = Home::new();
    let out = h
        .roj()
        .args(["add", "http://127.0.0.1:9/none.git", "--yes"])
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let err = json(&out);
    assert_eq!(err["error"]["kind"], "git");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("network")
    );
}

/// Source: review of the repair round: a project this computer has not opened lately still
/// locks an untouched copy, so removing the skill elsewhere must keep it.
#[test]
fn a_third_scope_keeps_the_untouched_copy_when_the_others_remove_the_skill() {
    let h = Home::new();
    let proj_a = project(&h);
    let proj_b = h.dir.path().join("proj-b");
    std::fs::create_dir_all(&proj_b).unwrap();
    git(&proj_b, &["init", "-q"]);
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    for p in [&proj_a, &proj_b] {
        h.roj()
            .current_dir(p)
            .args(["add", &path_arg(&c), "--project", "--yes"])
            .assert()
            .success();
    }
    h.roj()
        .current_dir(&proj_b)
        .args(["remove", "pack/tdd", "--scope", "project"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj_b)
        .args(["remove", "pack/tdd"])
        .assert()
        .success();
    let pristine = h
        .data()
        .join("store/pristine/pack")
        .join(format!("tdd@{}", head(&c)));
    assert!(pristine.join("SKILL.md").is_file());
}

/// Source: review of the repair round: the same commit may be fetched again between a
/// removal and its undo, and the undo must still succeed.
#[test]
fn undo_succeeds_when_another_scope_stored_the_same_untouched_copy_meanwhile() {
    let h = Home::new();
    let proj = project(&h);
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    h.roj().args(["remove", "pack/tdd"]).assert().success();
    h.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["remove", "--undo"])
        .assert()
        .success();
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    assert_eq!(listed["skills"][0]["state"], "current");
}

/// Source: spec `roj remove`: "A failure removes nothing" (review of the repair round): a
/// removal that cannot park the older undo record must leave that record in place.
#[cfg(unix)]
#[test]
fn a_failed_removal_keeps_the_previous_undo_record() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new();
    let c = collection(
        h.dir.path(),
        "pack",
        &[("tdd", "Tests first."), ("debug", "Root cause.")],
    );
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    std::fs::write(h.work_copy("pack", "tdd").join("SKILL.md"), "my edit\n").unwrap();
    h.roj().args(["remove", "pack/tdd"]).assert().success();
    let undo = h.data().join("undo");
    std::fs::set_permissions(&undo, std::fs::Permissions::from_mode(0o555)).unwrap();
    let ran = h.roj().args(["remove", "pack/debug"]).output().unwrap();
    std::fs::set_permissions(&undo, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!ran.status.success());
    h.roj().args(["remove", "--undo"]).assert().success();
    assert_eq!(
        std::fs::read_to_string(h.work_copy("pack", "tdd").join("SKILL.md")).unwrap(),
        "my edit\n"
    );
}

/// Source: review of the repair round: add must refuse a skill whose working copy exists
/// without a lock line, as remove does, instead of replacing edits.
#[test]
fn add_refuses_a_skill_whose_working_copy_has_no_lock_line() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    std::fs::write(h.work_copy("pack", "tdd").join("SKILL.md"), "my edit\n").unwrap();
    std::fs::remove_file(h.config().join("roj.lock")).unwrap();
    std::fs::remove_file(h.config().join("roj.toml")).unwrap();
    let out = h
        .roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .code(3)
        .get_output()
        .stdout
        .clone();
    assert!(
        json(&out)["error"]["next"]
            .as_str()
            .unwrap()
            .contains("doctor --fix")
    );
    assert_eq!(
        std::fs::read_to_string(h.work_copy("pack", "tdd").join("SKILL.md")).unwrap(),
        "my edit\n"
    );
}

/// Source: review of the repair round: a failed add deletes only what it created, never an
/// untouched copy another scope locks.
#[cfg(unix)]
#[test]
fn a_failed_add_keeps_an_untouched_copy_another_scope_uses() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new();
    let proj = project(&h);
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    std::fs::set_permissions(&proj, std::fs::Permissions::from_mode(0o555)).unwrap();
    let ran = h
        .roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .output()
        .unwrap();
    std::fs::set_permissions(&proj, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!ran.status.success());
    let pristine = h
        .data()
        .join("store/pristine/pack")
        .join(format!("tdd@{}", head(&c)));
    assert!(pristine.join("SKILL.md").is_file());
}

/// Source: tech spec chapter 6: with `--format json` an argument error is one object on
/// standard output, kind `usage`, exit 2.
#[test]
fn an_unknown_command_is_a_json_usage_error_on_stdout() {
    let h = Home::new();
    let out = h
        .roj()
        .args(["--format", "json", "frobnicate"])
        .assert()
        .code(2)
        .get_output()
        .stdout
        .clone();
    assert_eq!(json(&out)["error"]["kind"], "usage");
}

/// Source: tech spec chapter 6: in agent format a failure is `error:`, `message:` and `next:`
/// lines, an argument error included, and `--agent` wins over `ROJ_FORMAT=json`.
#[test]
fn an_unknown_flag_is_an_agent_usage_error_even_when_the_environment_says_json() {
    let h = Home::new();
    let out = h
        .roj()
        .env("ROJ_FORMAT", "json")
        .args(["--agent", "--frobnicate"])
        .assert()
        .code(2)
        .get_output()
        .stderr
        .clone();
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("error: usage\nmessage: "), "{text}");
    assert!(text.trim_end().ends_with("next: roj --help"), "{text}");
}

/// Source: PRD REG-10 and REG-11: a project pins an older or newer commit than the machine,
/// and inside the project the project's copy loads; elsewhere the machine's does.
#[test]
fn load_prints_the_project_copy_inside_the_project_and_the_machine_copy_elsewhere() {
    let h = Home::new();
    let proj = project(&h);
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let machine_commit = head(&c);
    write(
        &c,
        "skills/tdd/SKILL.md",
        &skill_md("tdd", "Tests first, then refactor."),
    );
    git(&c, &["add", "-A"]);
    git(
        &c,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "second",
        ],
    );
    h.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .assert()
        .success();

    let inside = json(
        &h.roj()
            .current_dir(&proj)
            .args(["load", "pack/tdd"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    let row = &inside["loaded"][0];
    assert_eq!(row["scope"], "project");
    assert_eq!(row["commit"], head(&c));
    assert_eq!(row["files"], serde_json::json!(["SKILL.md"]));
    let path = std::path::PathBuf::from(row["path"].as_str().unwrap());
    assert!(
        std::fs::read_to_string(path.join("SKILL.md"))
            .unwrap()
            .contains("then refactor")
    );

    let elsewhere = json(
        &h.roj()
            .args(["load", "pack/tdd"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(elsewhere["loaded"][0]["scope"], "machine");
    assert_eq!(elsewhere["loaded"][0]["commit"], machine_commit);
}

/// Source: tech spec `roj load` failures: an unknown skill is `not-registered` and names its
/// neighbours; a skill whose working copy is gone is `state` and names the fix.
#[test]
fn load_refuses_an_unregistered_skill_and_a_missing_working_copy() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let out = h
        .roj()
        .args(["load", "pack/debug"])
        .assert()
        .code(3)
        .get_output()
        .stdout
        .clone();
    assert_eq!(json(&out)["error"]["kind"], "not-registered");
    std::fs::remove_dir_all(h.work_copy("pack", "tdd")).unwrap();
    let out = h
        .roj()
        .args(["load", "pack/tdd"])
        .assert()
        .code(3)
        .get_output()
        .stdout
        .clone();
    let err = &json(&out)["error"];
    assert_eq!(err["kind"], "state");
    assert!(err["next"].as_str().unwrap().contains("doctor --fix"));
}

/// Source: PRD REG-10 and the spec's `roj load` state failure: inside a project whose own
/// copy is missing, load refuses and names the fix; it does not load the machine's copy.
#[test]
fn load_does_not_fall_back_to_the_machine_copy_when_the_project_copy_is_missing() {
    let h = Home::new();
    let proj = project(&h);
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    h.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .assert()
        .success();
    let listed = json(
        &h.roj()
            .current_dir(&proj)
            .args(["list", "--scope", "project"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    std::fs::remove_dir_all(listed["skills"][0]["path"].as_str().unwrap()).unwrap();
    let out = h
        .roj()
        .current_dir(&proj)
        .args(["load", "pack/tdd"])
        .assert()
        .code(3)
        .get_output()
        .stdout
        .clone();
    let err = &json(&out)["error"];
    assert_eq!(err["kind"], "state");
    assert!(err["next"].as_str().unwrap().contains("doctor --fix"));
}
