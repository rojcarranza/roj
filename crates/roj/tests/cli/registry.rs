//! Intent: the engine core's checks from the owner's ask: add, list, remove with
//! undo, doctor, skill names that carry their source, an untouched copy beside the
//! edited one, and a fetch pinned to one commit. Each test names its source.
//! Layer: end to end, because each fact is about files the real program writes.

use super::support::*;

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

/// Source: `roj add` of a folder cloned with `--depth 1` stopped on an empty `FETCH_HEAD`.
#[test]
fn a_local_clone_made_with_depth_one_registers_at_its_commit() {
    let h = Home::new();
    let origin = collection(h.dir.path(), "origin", &[("tdd", "Tests first.")]);
    write(
        &origin,
        "skills/debug/SKILL.md",
        &skill_md("debug", "Bisect."),
    );
    git(&origin, &["add", "-A"]);
    git(&origin, &["commit", "-qm", "second skill"]);
    let clone = shallow_clone(&origin, "pack");

    let added = ok_json(h.roj().args(["add", &path_arg(&clone), "--yes"]));
    assert_eq!(added["registered"], 2, "{added}");
    assert_eq!(added["commit"], head(&origin), "{added}");
    assert_eq!(
        std::fs::read_to_string(h.work_copy("pack", "debug").join("SKILL.md")).unwrap(),
        skill_md("debug", "Bisect.")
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

/// Source: issue #13, an edited skill whose source moved to another ref lists as drifted,
/// and `remove` and `remove --undo` said its edit was not there.
#[test]
fn removing_an_edited_drifted_skill_says_it_was_edited() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let first = git(&c, &["branch", "--show-current"]);
    git(&c, &["branch", "next"]);
    h.roj()
        .args(["add", &path_arg(&c), "--ref", &first, "--yes"])
        .assert()
        .success();
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("\nMy own rule: name the failing assertion.\n");
    std::fs::write(&file, &text).unwrap();
    replace(
        &h.config().join("roj.toml"),
        &format!("ref = \"{first}\""),
        "ref = \"next\"",
    );
    let listed = json(&h.roj().arg("list").assert().success().get_output().stdout);
    assert_eq!(listed["skills"][0]["state"], "drifted");

    let removed = json(
        &h.roj()
            .args(["remove", "pack/tdd"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(removed["edited"], true);
    let restored = json(
        &h.roj()
            .args(["remove", "--undo"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(restored["edited"], true);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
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

/// Source: the bug "a document named skill.md registers its folder as a skill": the macOS and
/// Windows file systems answer yes for `SKILL.md` there, so this can only fail on those two.
/// The folders are those of rojcarranza/dod, where it was found.
#[test]
fn a_folder_of_documents_with_a_skill_md_is_no_skill() {
    let h = Home::new();
    let c = collection(h.dir.path(), "dod", &[("dod", "Take a change to done.")]);
    write(&c, "trials/attack.md", "# Attack\n");
    write(&c, "trials/skill.md", "# Trying the skill\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "trials"]);
    let out = json(
        &h.roj()
            .args(["add", &path_arg(&c), "--yes"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(out["skills"], serde_json::json!(["dod/dod"]));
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
    assert_ne!(out["commit"].as_str().unwrap(), "");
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

/// Source: the approved plan, "IO errors will name the path they failed on".
#[test]
fn an_unreadable_lock_file_names_its_path_in_the_error() {
    let h = Home::new();
    let lock = h.config().join("roj.lock");
    std::fs::create_dir_all(&lock).unwrap();
    let out = h
        .roj()
        .arg("list")
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let error = json(&out)["error"].clone();
    assert_eq!(error["kind"], "io");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with(&path_arg(&lock)),
        "message does not start with the lock path: {message}"
    );
}

/// Source: manifest.rs promises the person's own content survives; a `source` that is not
/// `[[source]]` tables is theirs and must never be overwritten.
#[test]
fn add_refuses_a_manifest_whose_source_is_not_a_list_of_tables_and_changes_nothing() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("debug", "Find the cause.")]);
    let manifest = h.config().join("roj.toml");
    write(
        &h.config(),
        "roj.toml",
        "version = 1\nsource = [{ name = \"mine\", repo = \"owner/repo\", skills = [\"*\"] }]\n",
    );
    let home = h.dir.path().join("roj-home");
    let before = snapshot(&home);
    let out = h
        .roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let error = json(&out)["error"].clone();
    assert_eq!(error["kind"], "parse");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .starts_with(&path_arg(&manifest))
    );
    assert_unchanged(&before, &snapshot(&home));
}
