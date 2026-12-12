//! Intent: the engine core's checks from the owner's ask: add, list, remove with
//! undo, doctor, skill names that carry their source, an untouched copy beside the
//! edited one, and a fetch pinned to one commit. Each test names its source.
//! Layer: end to end, because each fact is about files the real program writes.

mod common;
use common::*;

/// Source: the old tool refused a second skill of the same name (spec chapter 10, gap 1).
#[test]
fn same_skill_name_in_two_collections_registers_side_by_side() {
    let h = Home::new();
    let a = collection(
        h.dir.path(),
        "alpha",
        &[("test-driven-development", "Tests first.")],
    );
    let b = collection(
        h.dir.path(),
        "beta",
        &[("test-driven-development", "Red green refactor.")],
    );
    h.roj()
        .args(["add", &path_arg(&a), "--yes"])
        .assert()
        .success();
    let out = h
        .roj()
        .args(["add", &path_arg(&b), "--yes"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let added = json(&out);
    assert_eq!(added["registered"], 1);
    assert_eq!(
        added["overlaps"][0]["also_in"],
        "alpha/test-driven-development"
    );

    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    let names: Vec<&str> = listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "alpha/test-driven-development",
            "beta/test-driven-development"
        ]
    );
}

/// Source: owner's check "a removed skill returns with its edits after remove --undo".
#[test]
fn removed_skill_returns_with_its_edits_after_undo() {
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
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("\nMy own rule: name the failing assertion.\n");
    std::fs::write(&file, &text).unwrap();

    let removed = json(
        &h.roj()
            .args(["remove", "pack/tdd"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(removed["edited"], true);
    assert!(!file.exists());
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    assert_eq!(listed["skills"].as_array().unwrap().len(), 1);

    h.roj().args(["remove", "--undo"]).assert().success();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    let tdd = listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "pack/tdd")
        .unwrap()
        .clone();
    assert_eq!(tdd["state"], "edited");
    let manifest = std::fs::read_to_string(h.config().join("roj.toml")).unwrap();
    assert!(
        manifest.contains(r#"skills = ["*"]"#),
        "wildcard restored: {manifest}"
    );
}

/// Source: owner's check; undo with nothing saved is `not-found` (spec, `roj remove`).
#[test]
fn undo_with_nothing_removed_says_not_found() {
    let h = Home::new();
    h.roj().args(["remove", "--undo"]).assert().code(5);
}

/// Source: spec `roj remove`: a failure removes nothing.
#[test]
fn removing_an_unknown_skill_changes_nothing() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let before = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    h.roj()
        .args(["remove", "pack/tdd", "pack/nope"])
        .assert()
        .code(5);
    assert_eq!(
        std::fs::read_to_string(h.config().join("roj.lock")).unwrap(),
        before
    );
    assert!(h.work_copy("pack", "tdd").is_dir());
}

/// Source: spec `roj remove`: a preference naming the skill stops the removal unless forced.
#[test]
fn removal_is_refused_while_a_preference_names_the_skill() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let manifest = h.config().join("roj.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text.push_str("\n[prefer]\ntdd = \"pack/tdd\"\n");
    std::fs::write(&manifest, text).unwrap();
    h.roj().args(["remove", "pack/tdd"]).assert().code(3);
    h.roj()
        .args(["remove", "pack/tdd", "--force"])
        .assert()
        .success();
}

/// Source: owner's ask "fetch with the installed git at a pinned commit".
#[test]
fn a_missing_copy_is_refetched_at_the_locked_commit_not_the_head() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let pinned = head(&c);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    write(
        &c,
        "skills/tdd/SKILL.md",
        &skill_md("tdd", "Changed upstream."),
    );
    git(&c, &["commit", "-qam", "upstream moves"]);
    assert_ne!(head(&c), pinned);

    std::fs::remove_dir_all(h.work_copy("pack", "tdd")).unwrap();
    std::fs::remove_dir_all(h.data().join("store/pristine")).unwrap();
    h.roj().args(["doctor", "--fix"]).assert().success();

    let text = std::fs::read_to_string(h.work_copy("pack", "tdd").join("SKILL.md")).unwrap();
    assert!(
        text.contains("Tests first."),
        "pinned content restored: {text}"
    );
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    assert!(lock.contains(&pinned));
}

/// Source: old tool fixture "two homes with the lock moved without the folder", issue #80.
#[test]
fn lock_moved_without_the_folder_reads_as_behind_or_edited_behind() {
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
    let lock_path = h.config().join("roj.lock");
    let lock = std::fs::read_to_string(&lock_path).unwrap();
    let old = head(&c);
    let moved = "0".repeat(40);
    std::fs::write(&lock_path, lock.replace(&old, &moved)).unwrap();
    std::fs::write(h.work_copy("pack", "debug").join("SKILL.md"), "mine\n").unwrap();

    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    let state = |n: &str| {
        listed["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == n)
            .unwrap()["state"]
            .clone()
    };
    assert_eq!(state("pack/tdd"), "behind");
    assert_eq!(state("pack/debug"), "edited-behind");
}

/// Source: old tool fixture "an unmanaged folder"; issue #85, one state for every command.
#[test]
fn a_working_copy_with_no_manifest_line_is_unmanaged_and_doctor_can_remove_it() {
    let h = Home::new();
    write(
        &h.data(),
        "store/work/machine/stray/loose/SKILL.md",
        &skill_md("loose", "x"),
    );
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    assert_eq!(listed["skills"][0]["state"], "unmanaged");
    h.roj().args(["remove", "stray/loose"]).assert().code(3);
    h.roj().args(["doctor", "--fix"]).assert().success();
    assert!(!h.work_copy("stray", "loose").exists());
    assert!(h.data().join("undo").is_dir(), "a backup is kept");
}

/// Source: spec `roj add`: a failure writes nothing.
#[test]
fn a_failed_fetch_writes_no_manifest_and_no_lock() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let out = h
        .roj()
        .args(["add", &path_arg(&c), "--ref", "no-such-branch", "--yes"])
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    assert_eq!(json(&out)["error"]["kind"], "git");
    assert!(!h.config().join("roj.toml").exists());
    assert!(!h.config().join("roj.lock").exists());
}

/// Source: spec `roj add`: scripts need a yes where no terminal can ask.
#[test]
fn a_collection_with_scripts_needs_yes_without_a_terminal() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    write(&c, "skills/tdd/run.sh", "echo hi\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "script"]);
    h.roj().args(["add", &path_arg(&c)]).assert().code(3);
    assert!(!h.config().join("roj.lock").exists());
    let ok = json(
        &h.roj()
            .args(["add", &path_arg(&c), "--yes"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(ok["scripts"], 1);
}

/// Source: old tool behaviour: a plugin repository names its skill folders, and the
/// rest (work in progress) is not registered; the four collections count 69 that way.
#[test]
fn a_plugin_repository_registers_only_the_skills_its_manifest_names() {
    let h = Home::new();
    let c = collection(h.dir.path(), "plug", &[("shipped", "Ready.")]);
    write(
        &c,
        "in-progress/draft/SKILL.md",
        &skill_md("draft", "Not ready."),
    );
    write(
        &c,
        ".claude-plugin/plugin.json",
        r#"{"name":"plug","skills":["./skills"]}"#,
    );
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "plugin"]);
    let out = json(
        &h.roj()
            .args(["add", &path_arg(&c), "--yes"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(out["skills"], serde_json::json!(["plug/shipped"]));
}

/// Source: owner's ask "on Windows, roj prints paths with forward slashes".
#[test]
fn printed_paths_never_hold_a_backslash() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    for args in [vec!["list"], vec!["doctor"]] {
        let out = h
            .roj()
            .args(&args)
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        assert!(!String::from_utf8_lossy(&out).contains('\\'), "{args:?}");
    }
}

/// Source: spec `roj doctor`: exit 1 when any error is found, with the file named.
#[test]
fn doctor_exits_one_for_an_unreadable_manifest_and_zero_when_clean() {
    let h = Home::new();
    h.roj().arg("doctor").assert().success();
    write(&h.config(), "roj.toml", "this is = = not toml\n");
    let out = h
        .roj()
        .arg("doctor")
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    assert!(
        json(&out)["errors"][0]
            .as_str()
            .unwrap()
            .contains("roj.toml")
    );
}

/// Source: spec `roj add`: a rerun registers nothing new and the manifest keeps the user's comments.
#[test]
fn adding_again_changes_nothing_and_keeps_manifest_comments() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let manifest = h.config().join("roj.toml");
    let text = format!(
        "# my skills\n{}",
        std::fs::read_to_string(&manifest).unwrap()
    );
    std::fs::write(&manifest, &text).unwrap();
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    let again = json(
        &h.roj()
            .args(["add", &path_arg(&c), "--yes"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(again["registered"], 0);
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), text);
    assert_eq!(
        std::fs::read_to_string(h.config().join("roj.lock")).unwrap(),
        lock
    );
}

/// Source: spec `roj version`: prints version, commit and target, exit 0.
#[test]
fn version_prints_version_commit_and_target() {
    let h = Home::new();
    let out = json(
        &h.roj()
            .arg("--version")
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(out["version"], env!("CARGO_PKG_VERSION"));
    assert!(out["target"].as_str().unwrap().contains('-'));
    assert!(!out["commit"].as_str().unwrap().is_empty());
}

/// Source: spec chapter 6 conventions: agent output is `key: value` lines ending in `next:`.
#[test]
fn agent_format_prints_key_value_lines_with_a_next_line() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let out = h
        .roj()
        .env("ROJ_FORMAT", "agent")
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.starts_with("registered: 1 skills  source: pack"),
        "{text}"
    );
    assert!(text.trim_end().ends_with("next: roj list"));
}

/// Source: review of piece 3, error 1: `doctor --fix` on a missing working copy whose
/// untouched copy is still stored must restore both copies, not empty them.
#[test]
fn doctor_fix_keeps_the_untouched_copy_when_it_restores_a_working_copy() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    std::fs::remove_dir_all(h.work_copy("pack", "tdd")).unwrap();
    h.roj().args(["doctor", "--fix"]).assert().success();
    let pristine = h
        .data()
        .join("store/pristine/pack")
        .join(format!("tdd@{}", head(&c)));
    assert!(
        std::fs::read_to_string(pristine.join("SKILL.md"))
            .unwrap()
            .contains("Tests first.")
    );
    assert!(
        std::fs::read_to_string(h.work_copy("pack", "tdd").join("SKILL.md"))
            .unwrap()
            .contains("Tests first.")
    );
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    assert_eq!(listed["skills"][0]["state"], "current");
}

/// Source: review of piece 3, error 2: a lock arrives with a cloned repository, so a
/// commit that git would read as an option, or a name or path that leaves the store, is refused.
#[test]
fn hostile_lock_values_are_refused_before_git_or_the_store_see_them() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    let lock_path = h.config().join("roj.lock");
    let good = std::fs::read_to_string(&lock_path).unwrap();
    let marker = h.dir.path().join("pwned");
    let cmd = format!("--upload-pack=touch {}", path_arg(&marker));
    for (from, to) in [
        (head(&c), cmd.clone()),
        ("pack/tdd".to_string(), "pack/../../../escape".to_string()),
        ("skills/tdd".to_string(), "../../outside".to_string()),
        (String::new(), "--upload-pack=x".to_string()),
    ] {
        let hostile = if from.is_empty() {
            let repo_line = good.lines().find(|l| l.starts_with("repo = ")).unwrap();
            good.replace(repo_line, &format!("repo = \"{to}\""))
        } else {
            good.replace(&from, &to)
        };
        std::fs::write(&lock_path, hostile).unwrap();
        let ran = h.roj().args(["doctor", "--fix"]).output().unwrap();
        assert_eq!(ran.status.code(), Some(1), "{to}");
        let out = ran.stdout;
        assert!(
            json(&out)["errors"][0]
                .as_str()
                .unwrap()
                .contains("roj.lock"),
            "{to}"
        );
    }
    assert!(!marker.exists());
    assert!(h.work_copy("pack", "tdd").is_dir());
}

/// Source: review of piece 3, error 2: a manifest source name that is a path is refused.
#[test]
fn a_manifest_source_name_that_leaves_the_store_is_refused() {
    let h = Home::new();
    write(
        &h.config(),
        "roj.toml",
        "version = 1\n[[source]]\nname = \"../evil\"\nrepo = \"o/r\"\nskills = [\"*\"]\n",
    );
    let out = h
        .roj()
        .arg("list")
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    assert_eq!(json(&out)["error"]["kind"], "parse");
}

/// Source: spec `roj remove`: "A failure removes nothing" (review of piece 3, remove not atomic).
#[cfg(unix)]
#[test]
fn a_removal_that_fails_part_way_leaves_the_skill_where_it_was() {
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
    // A read-only config folder lets the copies move but stops the lock and manifest writes,
    // so the removal fails after its first step and must undo it.
    let config = h.config();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o555)).unwrap();
    let ran = h.roj().args(["remove", "pack/tdd"]).output().unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!ran.status.success());
    assert_eq!(
        std::fs::read_to_string(h.work_copy("pack", "tdd").join("SKILL.md")).unwrap(),
        "my edit\n"
    );
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    assert!(lock.contains("pack/tdd") && lock.contains("pack/debug"));
}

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
