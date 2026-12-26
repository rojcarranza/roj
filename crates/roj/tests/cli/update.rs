//! Intent: the owner's checks for updates that keep local edits: an edited skill survives an
//! update, a conflict leaves the old pin and every file untouched, Windows line endings pass,
//! plus `--strict`, `--resolve`, changed scripts, `--undo`, `outdated` and the state table's
//! update column (tech spec, `roj update` and `roj outdated`). Each test names its source.
//! Layer: end to end, because each fact is about files the real program writes.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::{Path, PathBuf};

/// A skill long enough that edits to its description, its steps and its notes sit apart.
fn long_skill(name: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: Tests first.\n---\n\n# {name}\n\n## When to use\n\n\
         Use it before writing new code.\n\n## Steps\n\n1. Read the failing test first.\n\
         2. Write the smallest change that passes.\n3. Run the whole suite.\n\n## Notes\n\n\
         Keep each change small.\n"
    )
}

const DESCRIPTION: (&str, &str) = (
    "description: Tests first.",
    "description: Tests first, then code.",
);
const NOTE: (&str, &str) = (
    "Keep each change small.\n",
    "Keep each change small.\nMy own rule: name the failing assertion.\n",
);
const STEP_MINE: (&str, &str) = (
    "1. Read the failing test first.",
    "1. Read the failing test twice.",
);
const STEP_THEIRS: (&str, &str) = (
    "1. Read the failing test first.",
    "1. Read the error message first.",
);

/// A registered collection of long skills; returns its folder.
fn registered(h: &Home, folder: &str, skills: &[&str]) -> PathBuf {
    let pairs: Vec<(&str, &str)> = skills.iter().map(|s| (*s, "x")).collect();
    let c = collection(h.dir.path(), folder, &pairs);
    for s in skills {
        write(&c, &format!("skills/{s}/SKILL.md"), &long_skill(s));
    }
    git(&c, &["commit", "-qam", "long skills"]);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    c
}

fn upstream(c: &Path, rel: &str, edit: (&str, &str)) {
    replace(&c.join(rel), edit.0, edit.1);
}

fn commit(c: &Path, message: &str) -> String {
    git(c, &["add", "-A"]);
    git(c, &["commit", "-qm", message]);
    head(c)
}

fn edit(text: &str, edits: &[(&str, &str)]) -> String {
    edits
        .iter()
        .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn state(listed: &serde_json::Value, name: &str) -> String {
    listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("{name} not listed: {listed}"))["state"]
        .as_str()
        .unwrap()
        .to_string()
}

fn run(h: &Home, args: &[&str], code: i32) -> serde_json::Value {
    json(&h.roj().args(args).assert().code(code).get_output().stdout)
}

/// Source: owner's check "an edited skill survives an update".
#[test]
fn an_edited_skill_keeps_its_edit_and_takes_the_upstream_change() {
    let h = Home::new();
    let c = registered(&h, "pack", &["tdd"]);
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    replace(&file, NOTE.0, NOTE.1);
    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    write(
        &c,
        "skills/tdd/references/checklist.md",
        "- name the test\n",
    );
    let new = commit(&c, "upstream moves");

    let out = run(&h, &["update"], 0);
    assert_eq!(out["merged"][0]["skill"], "pack/tdd");
    assert_eq!(out["updated"], serde_json::json!([]));
    assert_eq!(read(&file), edit(&long_skill("tdd"), &[DESCRIPTION, NOTE]));
    assert_eq!(
        read(&h.work_copy("pack", "tdd").join("references/checklist.md")),
        "- name the test\n"
    );
    assert!(read(&h.config().join("roj.lock")).contains(&new));
    let listed = run(&h, &["list"], 0);
    assert_eq!(state(&listed, "pack/tdd"), "edited");
    assert_eq!(listed["skills"][0]["commit"], new.as_str());
}

/// Source: owner's check "a conflict leaves the old pin and every file untouched".
#[test]
fn a_conflict_writes_nothing_and_keeps_the_old_pin() {
    let h = Home::new();
    let c = registered(&h, "pack", &["tdd"]);
    let old = head(&c);
    replace(
        &h.work_copy("pack", "tdd").join("SKILL.md"),
        STEP_MINE.0,
        STEP_MINE.1,
    );
    upstream(&c, "skills/tdd/SKILL.md", STEP_THEIRS);
    commit(&c, "upstream rewrites step one");
    let home = h.dir.path().join("roj-home");
    let before = snapshot(&home);

    let out = run(&h, &["update"], 4);
    assert_eq!(out["error"]["kind"], "conflict");
    let message = out["error"]["message"].as_str().unwrap();
    assert!(message.contains("pack/tdd: SKILL.md"), "{message}");
    assert_unchanged(&before, &snapshot(&home));
    let listed = run(&h, &["list"], 0);
    assert_eq!(listed["skills"][0]["commit"], old.as_str());
    assert_eq!(state(&listed, "pack/tdd"), "edited");
}

/// A collection where `tdd` conflicts with upstream and `debug` updates cleanly.
fn one_conflict_one_clean(h: &Home) -> (PathBuf, String) {
    let c = registered(h, "pack", &["debug", "tdd"]);
    let old = head(&c);
    replace(
        &h.work_copy("pack", "tdd").join("SKILL.md"),
        STEP_MINE.0,
        STEP_MINE.1,
    );
    upstream(&c, "skills/tdd/SKILL.md", STEP_THEIRS);
    upstream(&c, "skills/debug/SKILL.md", DESCRIPTION);
    commit(&c, "upstream moves");
    (c, old)
}

/// Source: tech spec `roj update`: a conflicting skill is not written; the others update.
#[test]
fn a_conflict_in_one_skill_still_updates_the_others() {
    let h = Home::new();
    let (c, old) = one_conflict_one_clean(&h);
    let mine = read(&h.work_copy("pack", "tdd").join("SKILL.md"));

    let out = run(&h, &["update"], 4);
    assert_eq!(out["updated"], serde_json::json!(["pack/debug"]));
    assert_eq!(out["conflicts"][0]["skill"], "pack/tdd");
    assert_eq!(out["conflicts"][0]["files"][0]["path"], "SKILL.md");
    assert_eq!(read(&h.work_copy("pack", "tdd").join("SKILL.md")), mine);
    assert_eq!(
        read(&h.work_copy("pack", "debug").join("SKILL.md")),
        edit(&long_skill("debug"), &[DESCRIPTION])
    );
    let listed = run(&h, &["list"], 0);
    let commit_of = |n: &str| {
        listed["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == n)
            .unwrap()["commit"]
            .clone()
    };
    assert_eq!(commit_of("pack/tdd"), old.as_str());
    assert_eq!(commit_of("pack/debug"), head(&c).as_str());
}

/// Source: tech spec `roj update --strict`: any conflict stops the whole update.
#[test]
fn strict_stops_the_whole_update_on_one_conflict() {
    let h = Home::new();
    one_conflict_one_clean(&h);
    let home = h.dir.path().join("roj-home");
    let before = snapshot(&home);

    let out = run(&h, &["update", "--strict"], 4);
    assert_eq!(out["error"]["kind"], "conflict");
    assert_unchanged(&before, &snapshot(&home));
}

/// Source: owner's check "Windows line endings pass"; ADR-0007, line endings are made equal
/// before a merge or a content hash.
#[test]
fn a_crlf_only_copy_is_current_and_an_edited_crlf_copy_keeps_crlf() {
    let h = Home::new();
    let c = registered(&h, "pack", &["debug", "tdd"]);
    let crlf = |t: &str| t.replace('\n', "\r\n");
    let tdd = h.work_copy("pack", "tdd").join("SKILL.md");
    let debug = h.work_copy("pack", "debug").join("SKILL.md");
    std::fs::write(&tdd, crlf(&long_skill("tdd"))).unwrap();
    std::fs::write(&debug, crlf(&edit(&long_skill("debug"), &[NOTE]))).unwrap();
    let listed = run(&h, &["list"], 0);
    assert_eq!(state(&listed, "pack/tdd"), "current");
    assert_eq!(state(&listed, "pack/debug"), "edited");

    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    upstream(&c, "skills/debug/SKILL.md", DESCRIPTION);
    commit(&c, "upstream moves");
    let out = run(&h, &["update"], 0);
    assert_eq!(out["updated"], serde_json::json!(["pack/tdd"]));
    assert_eq!(out["merged"][0]["skill"], "pack/debug");
    assert_eq!(read(&tdd), crlf(&edit(&long_skill("tdd"), &[DESCRIPTION])));
    assert_eq!(
        read(&debug),
        crlf(&edit(&long_skill("debug"), &[DESCRIPTION, NOTE]))
    );
    let listed = run(&h, &["list"], 0);
    assert_eq!(state(&listed, "pack/tdd"), "current");
    assert_eq!(state(&listed, "pack/debug"), "edited");
}

/// Source: tech spec manifest, `skills = ["*"]` means all: a skill new upstream arrives with an
/// update, and one upstream removed is named and keeps its copy and lock line.
#[test]
fn a_whole_collection_gains_new_skills_and_names_removed_ones() {
    let h = Home::new();
    let c = registered(&h, "pack", &["debug", "tdd"]);
    std::fs::remove_dir_all(c.join("skills/debug")).unwrap();
    write(&c, "skills/lint/SKILL.md", &long_skill("lint"));
    commit(&c, "upstream adds lint and drops debug");

    let out = run(&h, &["update"], 0);
    assert_eq!(out["added"], serde_json::json!(["pack/lint"]));
    assert_eq!(out["gone"], serde_json::json!(["pack/debug"]));
    assert_eq!(
        read(&h.work_copy("pack", "lint").join("SKILL.md")),
        long_skill("lint")
    );
    assert_eq!(
        read(&h.work_copy("pack", "debug").join("SKILL.md")),
        long_skill("debug")
    );
    assert!(read(&h.config().join("roj.lock")).contains("name = \"pack/debug\""));
}

type Snap = std::collections::BTreeMap<String, Option<Vec<u8>>>;

/// Source: tech spec `roj update --undo`: restore the state saved before the last update.
#[test]
fn undo_puts_back_every_lock_line_copy_and_version_from_before_the_update() {
    let h = Home::new();
    let c = registered(&h, "pack", &["debug", "tdd"]);
    replace(&h.work_copy("pack", "tdd").join("SKILL.md"), NOTE.0, NOTE.1);
    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    upstream(&c, "skills/debug/SKILL.md", DESCRIPTION);
    commit(&c, "upstream moves");
    let home = h.dir.path().join("roj-home");
    // The undo folder itself may stay behind, empty.
    let without_undo = |s: Snap| -> Snap {
        s.into_iter()
            .filter(|(k, _)| !k.starts_with("data/undo"))
            .collect()
    };
    let before = without_undo(snapshot(&home));

    let out = run(&h, &["update"], 0);
    assert_eq!(out["updated"], serde_json::json!(["pack/debug"]));
    assert_eq!(out["merged"][0]["skill"], "pack/tdd");
    let out = run(&h, &["update", "--undo"], 0);
    assert_eq!(
        out["restored"],
        serde_json::json!(["pack/debug", "pack/tdd"])
    );
    assert_unchanged(&before, &without_undo(snapshot(&home)));

    let out = run(&h, &["update", "--undo"], 5);
    assert_eq!(out["error"]["kind"], "not-found");
}

/// Source: tech spec `roj update --undo`; a copy edited after the update is never lost.
#[test]
fn undo_keeps_a_copy_edited_after_the_update_aside() {
    let h = Home::new();
    let c = registered(&h, "pack", &["tdd"]);
    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    commit(&c, "upstream moves");
    run(&h, &["update"], 0);
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    replace(&file, NOTE.0, NOTE.1);

    let out = run(&h, &["update", "--undo"], 0);
    assert_eq!(out["kept"][0]["skill"], "pack/tdd");
    let kept = PathBuf::from(out["kept"][0]["path"].as_str().unwrap()).join("SKILL.md");
    assert_eq!(read(&kept), edit(&long_skill("tdd"), &[DESCRIPTION, NOTE]));
    assert_eq!(read(&file), long_skill("tdd"));
}

/// A collection where step one conflicts and each side also made one clean change.
fn conflict_with_clean_changes(h: &Home, c: &Path) {
    h.roj()
        .args(["add", &path_arg(c), "--yes"])
        .assert()
        .success();
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    replace(&file, STEP_MINE.0, STEP_MINE.1);
    replace(&file, NOTE.0, NOTE.1);
}

/// Source: tech spec `roj update --resolve mine|theirs`: settles a conflict for one skill.
#[test]
fn resolve_mine_and_theirs_settle_the_conflict_and_keep_both_clean_changes() {
    let a = Home::new();
    let c = collection(a.dir.path(), "pack", &[("tdd", "x")]);
    write(&c, "skills/tdd/SKILL.md", &long_skill("tdd"));
    commit(&c, "long skill");
    let b = Home::new();
    conflict_with_clean_changes(&a, &c);
    conflict_with_clean_changes(&b, &c);
    upstream(&c, "skills/tdd/SKILL.md", STEP_THEIRS);
    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    let new = commit(&c, "upstream moves");
    run(&a, &["update"], 4);

    let out = run(&a, &["update", "pack/tdd", "--resolve", "mine"], 0);
    assert_eq!(out["resolved"][0]["files"], serde_json::json!(["SKILL.md"]));
    assert_eq!(
        read(&a.work_copy("pack", "tdd").join("SKILL.md")),
        edit(&long_skill("tdd"), &[DESCRIPTION, STEP_MINE, NOTE])
    );
    run(&b, &["update", "pack/tdd", "--resolve", "theirs"], 0);
    assert_eq!(
        read(&b.work_copy("pack", "tdd").join("SKILL.md")),
        edit(&long_skill("tdd"), &[DESCRIPTION, STEP_THEIRS, NOTE])
    );
    assert!(read(&b.config().join("roj.lock")).contains(&new));
}

/// Source: tech spec `roj update --resolve`: it names one skill; anything else is a usage error.
#[test]
fn resolve_without_a_skill_is_a_usage_error() {
    let h = Home::new();
    registered(&h, "pack", &["tdd"]);
    let out = run(&h, &["update", "--resolve", "mine"], 2);
    assert_eq!(out["error"]["kind"], "usage");
    let out = run(&h, &["update", "pack", "--resolve", "theirs"], 2);
    assert_eq!(out["error"]["kind"], "usage");
}

/// Source: tech spec `roj update`: refused for changed scripts with no terminal, without --yes.
#[test]
fn changed_scripts_need_a_yes_without_a_terminal() {
    let h = Home::new();
    let c = registered(&h, "pack", &["tdd"]);
    write(&c, "skills/tdd/run.sh", "cargo test\n");
    commit(&c, "add a script");
    let home = h.dir.path().join("roj-home");
    let before = snapshot(&home);

    let out = run(&h, &["update"], 3);
    assert_eq!(out["error"]["kind"], "refused");
    // Without a terminal the refusal is the only place an agent learns which scripts
    // the yes is for.
    let why = out["error"]["message"].as_str().unwrap();
    assert!(why.contains("pack/tdd run.sh"), "{why}");
    assert_unchanged(&before, &snapshot(&home));
    let out = run(&h, &["update", "--yes"], 0);
    assert_eq!(
        out["scripts_changed"],
        serde_json::json!([{"skill": "pack/tdd", "file": "run.sh"}])
    );
    assert_eq!(
        read(&h.work_copy("pack", "tdd").join("run.sh")),
        "cargo test\n"
    );
}

/// Source: tech spec `roj outdated`: commits behind, files changed and skills edited per
/// source; it changes nothing, and one failing source does not hide the others.
#[test]
fn outdated_counts_commits_files_and_edits_and_changes_nothing() {
    let h = Home::new();
    let c = registered(&h, "pack", &["debug", "tdd"]);
    let other = registered(&h, "other", &["lint"]);
    replace(&h.work_copy("pack", "tdd").join("SKILL.md"), NOTE.0, NOTE.1);
    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    commit(&c, "first upstream change");
    write(&c, "skills/debug/notes.md", "Bisect first.\n");
    write(&c, "README.md", "Not part of any skill.\n");
    commit(&c, "second upstream change");
    std::fs::remove_dir_all(&other).unwrap();
    let home = h.dir.path().join("roj-home");
    let before = snapshot(&home);

    let out = run(&h, &["outdated"], 0);
    assert_eq!(out["outdated"][0]["source"], "pack");
    assert_eq!(out["outdated"][0]["behind"], 2);
    assert_eq!(
        out["outdated"][0]["changed"],
        serde_json::json!(["skills/debug/notes.md", "skills/tdd/SKILL.md"])
    );
    assert_eq!(out["outdated"][0]["edited_by_you"], 1);
    assert_eq!(out["failed"][0]["source"], "other");
    // A registered folder that is gone fails as a folder, never as a GitHub name.
    let why = out["failed"][0]["message"].as_str().unwrap();
    assert!(
        why.contains("does not appear to be a git repository"),
        "{why}"
    );
    assert_unchanged(&before, &snapshot(&home));

    let out = run(&h, &["outdated", "other"], 1);
    assert_eq!(out["error"]["kind"], "git");
    assert_unchanged(&before, &snapshot(&home));
}

/// Registers `address(clone)` for a `--depth 1` clone that then pulls one commit; `roj outdated`
/// must count that commit in one fetch and `roj update` take it. `ssh_variant` is Git's name for the
/// kind of ssh program: `simple` cannot ask the server for protocol 2, so it answers in protocol 0.
fn a_shallow_clone_that_pulls_is_outdated_and_updates(
    address: fn(&Path) -> String,
    ssh_variant: &str,
) {
    let h = Home::new();
    let ssh = ssh_to_this_machine(h.dir.path());
    let server = CountedServer::new(h.dir.path());
    let run = |args: &[&str]| {
        ok_json(
            h.roj()
                .envs(server.settings())
                .env_remove("GIT_NO_LAZY_FETCH")
                .env("GIT_SSH_COMMAND", &ssh)
                .env("GIT_SSH_VARIANT", ssh_variant)
                .args(args),
        )
    };
    let origin = collection(h.dir.path(), "origin", &[("tdd", "Tests first.")]);
    write(&origin, "skills/tdd/SKILL.md", &long_skill("tdd"));
    commit(&origin, "long skill");
    let clone = shallow_clone(&origin, "pack");
    run(&["add", &address(&clone), "--yes"]);
    upstream(&origin, "skills/tdd/SKILL.md", DESCRIPTION);
    let moved = commit(&origin, "upstream moves");
    git(&clone, &["pull", "-q", "--ff-only"]);

    let out = run(&["outdated"]);
    assert_eq!(server.starts(), 1, "the fetch started itself again: {out}");
    assert_eq!(out["outdated"][0]["upstream"], moved.as_str(), "{out}");
    assert_eq!(out["outdated"][0]["behind"], 1, "{out}");
    run(&["update"]);
    assert_eq!(
        read(&h.work_copy("pack", "tdd").join("SKILL.md")),
        edit(&long_skill("tdd"), &[DESCRIPTION])
    );
}

/// Source: a folder cloned with `--depth 1` is a source like any other, so the commits it
/// pulls after `roj add` are counted and taken.
#[test]
fn a_local_shallow_clone_that_pulled_a_change_is_outdated_and_updates() {
    a_shallow_clone_that_pulls_is_outdated_and_updates(path_arg, "ssh");
}

/// Source: `roj outdated` never ended on a `--depth 1` clone registered by its `file://` address.
#[test]
fn a_shallow_clone_registered_by_file_address_is_outdated_and_updates() {
    a_shallow_clone_that_pulls_is_outdated_and_updates(file_url, "ssh");
}

fn ssh_address(clone: &Path) -> String {
    format!("git@server.test:{}", path_arg(clone))
}

/// Source: `roj outdated` never ended on a `--depth 1` clone that a server hands out over ssh.
#[test]
fn a_shallow_clone_served_over_ssh_is_outdated_and_updates() {
    a_shallow_clone_that_pulls_is_outdated_and_updates(ssh_address, "ssh");
}

/// Source: `roj outdated` still never ended when that server answered in Git's protocol 0, as an
/// ssh server that does not accept `GIT_PROTOCOL` does.
#[test]
fn a_shallow_clone_served_over_ssh_in_protocol_0_is_outdated_and_updates() {
    a_shallow_clone_that_pulls_is_outdated_and_updates(ssh_address, "simple");
}

/// Source: tech spec `roj outdated`, whose `upstream` is the commit `roj update` would
/// lock; an annotated tag fetches as a tag object with an id of its own.
#[test]
fn outdated_names_the_commit_an_annotated_tag_points_to() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let tag = |message: &str| {
        git(
            &c,
            &[
                "-c",
                "tag.gpgsign=false",
                "tag",
                "-f",
                "-a",
                "v1",
                "-m",
                message,
            ],
        )
    };
    tag("first release");
    h.roj()
        .args(["add", &path_arg(&c), "--ref", "v1", "--yes"])
        .assert()
        .success();
    write(&c, "skills/tdd/notes.md", "Bisect first.\n");
    let moved = commit(&c, "upstream change");
    tag("moved release");

    let out = run(&h, &["outdated"], 0);
    assert_eq!(out["outdated"][0]["upstream"], moved.as_str());
    assert_eq!(out["outdated"][0]["behind"], 1);
}

/// Source: tech spec `roj outdated`, "skills edited by the user"; a skill whose source the
/// user moved to another ref lists as drifted, and its edit still counts.
#[test]
fn outdated_counts_an_edited_skill_whose_source_moved_to_another_ref() {
    let h = Home::new();
    let c = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let first = git(&c, &["branch", "--show-current"]);
    h.roj()
        .args(["add", &path_arg(&c), "--ref", &first, "--yes"])
        .assert()
        .success();
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    std::fs::write(&file, format!("{}My own rule.\n", read(&file))).unwrap();
    git(&c, &["checkout", "-qb", "next"]);
    write(&c, "skills/tdd/notes.md", "Bisect first.\n");
    commit(&c, "upstream change on next");
    replace(
        &h.config().join("roj.toml"),
        &format!("ref = \"{first}\""),
        "ref = \"next\"",
    );
    assert_eq!(state(&run(&h, &["list"], 0), "pack/tdd"), "drifted");

    let out = run(&h, &["outdated"], 0);
    assert_eq!(out["outdated"][0]["behind"], 1);
    assert_eq!(out["outdated"][0]["edited_by_you"], 1);
}

/// Source: tech spec chapter 3, update column: behind moves forward, edited-behind merges
/// against the version its copy was written from (old tool fixture, two homes, issue #80).
#[test]
fn behind_and_edited_behind_copies_merge_against_their_own_version() {
    let a = Home::new();
    let b = Home::new();
    let proj = a.dir.path().join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    git(&proj, &["init", "-q"]);
    let pairs = [("debug", "x"), ("tdd", "x")];
    let c = collection(a.dir.path(), "pack", &pairs);
    for (s, _) in pairs {
        write(&c, &format!("skills/{s}/SKILL.md"), &long_skill(s));
    }
    commit(&c, "long skills");
    a.roj()
        .current_dir(&proj)
        .args(["add", &path_arg(&c), "--project", "--yes"])
        .assert()
        .success();
    b.roj()
        .current_dir(&proj)
        .args(["doctor", "--fix"])
        .assert()
        .success();
    let in_b = |h: &Home| {
        json(
            &h.roj()
                .current_dir(&proj)
                .arg("list")
                .assert()
                .success()
                .get_output()
                .stdout,
        )
    };
    let path_in = |listed: &serde_json::Value, n: &str| -> PathBuf {
        let row = listed["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == n)
            .unwrap()
            .clone();
        PathBuf::from(row["path"].as_str().unwrap()).join("SKILL.md")
    };
    let listed = in_b(&b);
    let debug_b = path_in(&listed, "pack/debug");
    let tdd_b = path_in(&listed, "pack/tdd");
    replace(&debug_b, NOTE.0, NOTE.1);
    upstream(&c, "skills/tdd/SKILL.md", DESCRIPTION);
    upstream(&c, "skills/debug/SKILL.md", DESCRIPTION);
    commit(&c, "upstream moves");
    a.roj().current_dir(&proj).arg("update").assert().success();
    let listed = in_b(&b);
    assert_eq!(state(&listed, "pack/tdd"), "behind");
    assert_eq!(state(&listed, "pack/debug"), "edited-behind");

    let out = json(
        &b.roj()
            .current_dir(&proj)
            .arg("update")
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(out["updated"], serde_json::json!(["pack/tdd"]));
    assert_eq!(out["merged"][0]["skill"], "pack/debug");
    assert_eq!(read(&tdd_b), edit(&long_skill("tdd"), &[DESCRIPTION]));
    assert_eq!(
        read(&debug_b),
        edit(&long_skill("debug"), &[DESCRIPTION, NOTE])
    );
    let listed = in_b(&b);
    assert_eq!(state(&listed, "pack/tdd"), "current");
    assert_eq!(state(&listed, "pack/debug"), "edited");
}

/// Source: tech spec chapter 3, update column: drifted relocks to the manifest's ref,
/// missing gets the upstream copy, unmanaged is skipped and named with its way out.
#[test]
fn drifted_missing_and_unmanaged_skills_each_take_their_way_in_an_update() {
    let h = Home::new();
    let pairs = [("debug", "x"), ("tdd", "x")];
    let c = collection(h.dir.path(), "pack", &pairs);
    let branch = git(&c, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let d = collection(h.dir.path(), "solo", &[("lint", "x")]);
    h.roj()
        .args(["add", &path_arg(&c), "--ref", &branch, "--yes"])
        .assert()
        .success();
    h.roj()
        .args(["add", &path_arg(&d), "--skill", "lint", "--yes"])
        .assert()
        .success();
    git(&c, &["checkout", "-qb", "next"]);
    write(
        &c,
        "skills/tdd/SKILL.md",
        &skill_md("tdd", "From the next branch."),
    );
    write(
        &c,
        "skills/debug/SKILL.md",
        &skill_md("debug", "From the next branch."),
    );
    let next = commit(&c, "next");
    git(&c, &["checkout", "-q", &branch]);
    replace(
        &h.config().join("roj.toml"),
        &format!("ref = \"{branch}\""),
        "ref = \"next\"",
    );
    std::fs::remove_dir_all(h.work_copy("pack", "debug")).unwrap();
    write(
        &h.data(),
        "store/work/machine/solo/stray/SKILL.md",
        &skill_md("stray", "x"),
    );
    let listed = run(&h, &["list"], 0);
    assert_eq!(state(&listed, "pack/tdd"), "drifted");
    assert_eq!(state(&listed, "pack/debug"), "missing");
    assert_eq!(state(&listed, "solo/stray"), "unmanaged");

    let out = run(&h, &["update"], 0);
    assert_eq!(
        out["updated"],
        serde_json::json!(["pack/debug", "pack/tdd"])
    );
    assert_eq!(out["skipped"][0]["skill"], "solo/stray");
    assert_eq!(out["skipped"][0]["state"], "unmanaged");
    for s in ["tdd", "debug"] {
        assert_eq!(
            read(&h.work_copy("pack", s).join("SKILL.md")),
            skill_md(s, "From the next branch.")
        );
    }
    let listed = run(&h, &["list"], 0);
    assert_eq!(state(&listed, "pack/tdd"), "current");
    assert_eq!(state(&listed, "pack/debug"), "current");
    assert_eq!(listed["skills"][0]["commit"], next.as_str());
}
