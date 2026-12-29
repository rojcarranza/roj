//! Intent: the tech spec's `roj add --adopt <path>`: it registers an existing folder of skill
//! files as edited against the nearest stored copy, and it is the way out the state table
//! names for an unmanaged copy (old-tool fixture "an unmanaged folder is adopted"). Each
//! test names its source. Layer: end to end, because each fact is about the files the real
//! program reads and writes.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::Path;

fn run(h: &Home, args: &[&str]) -> serde_json::Value {
    json(&h.roj().args(args).assert().success().get_output().stdout)
}

/// The exit code and the JSON error of a command that fails.
fn refused(h: &Home, args: &[&str]) -> (i32, serde_json::Value) {
    let out = h.roj().args(args).output().unwrap();
    (
        out.status.code().unwrap(),
        json(&out.stdout)["error"].clone(),
    )
}

fn state(h: &Home, name: &str) -> String {
    let listed = run(h, &["list"]);
    let row = listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("{name} not listed: {listed}"));
    row["state"].as_str().unwrap().to_string()
}

fn names(h: &Home) -> Vec<String> {
    run(h, &["list"])["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect()
}

/// The path as Roj prints a folder it resolved: no Windows `\\?\` prefix, forward slashes.
fn canonical(p: &Path) -> String {
    let s = path_arg(&std::fs::canonicalize(p).unwrap());
    s.strip_prefix("//?/").map_or(s.clone(), str::to_string)
}

/// The registry files and the store, for "a refusal wrote nothing" checks.
fn registry(h: &Home) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    let mut all = snapshot(&h.config());
    all.extend(
        snapshot(&h.data())
            .into_iter()
            .filter(|(k, _)| !k.starts_with("tmp")),
    );
    all
}

/// A person's line, added at the end of a skill's text, far from the lines upstream changes.
const MINE: &str = "Mine: name the bug in the test.\n";

/// Source: tech spec `roj add --adopt`: an edited folder registers as edited, its files become
/// the working copy, and the folder itself is left as it was.
#[test]
fn an_edited_folder_is_adopted_as_edited_and_left_as_it_was() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("debug", "x"), ("tdd", "Tests first.")],
    );
    let folder = h.dir.path().join("mine/tdd");
    let text = skill_md("tdd", "Tests first.") + MINE;
    write(&folder, "SKILL.md", &text);
    write(&folder, "notes.md", "Where the person keeps examples.\n");
    let before = snapshot(&folder);

    let out = run(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--skill",
            "tdd",
            "--adopt",
            &path_arg(&folder),
            "--yes",
        ],
    );
    assert_eq!(out["registered"], 1);
    assert_eq!(
        out["adopted"],
        serde_json::json!({"skill": "pack/tdd", "from": canonical(&folder),
            "base": head(&pack), "state": "edited"})
    );
    assert_eq!(names(&h), ["pack/tdd"]);
    assert_eq!(state(&h, "pack/tdd"), "edited");
    let loaded = run(&h, &["load", "pack/tdd"]);
    let work = Path::new(loaded["loaded"][0]["path"].as_str().unwrap());
    assert_eq!(read(&work.join("SKILL.md")), text);
    assert_eq!(
        read(&work.join("notes.md")),
        "Where the person keeps examples.\n"
    );
    assert_unchanged(&before, &snapshot(&folder));
}

/// Source: tech spec `roj add --adopt` with the old-tool fixture "Windows line endings pass": a
/// folder equal to upstream but for its line endings is not edited. With no skill named, the
/// skill is the one named like the folder, and only it registers.
#[test]
fn a_folder_equal_to_upstream_but_for_line_endings_is_adopted_as_current() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("debug", "Find the cause."), ("tdd", "x")],
    );
    let folder = h.dir.path().join("mine/debug");
    write(
        &folder,
        "SKILL.md",
        &skill_md("debug", "Find the cause.").replace('\n', "\r\n"),
    );

    let out = run(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--adopt",
            &path_arg(&folder),
            "--yes",
        ],
    );
    assert_eq!(out["adopted"]["state"], "current");
    assert_eq!(out["adopted"]["skill"], "pack/debug");
    assert_eq!(names(&h), ["pack/debug"]);
    assert_eq!(state(&h, "pack/debug"), "current");
}

/// Source: tech spec chapter 3, the unmanaged way out `roj add --adopt <path>`, and the
/// old-tool fixture "an unmanaged folder is adopted": a working copy whose roj.toml line was
/// taken out by hand is adopted where it is, and a later update keeps the person's edit.
#[test]
fn an_unmanaged_copy_is_adopted_where_it_is_and_keeps_its_edit_through_an_update() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("debug", "x"), ("tdd", "Tests first.")],
    );
    run(&h, &["add", &path_arg(&pack), "--yes"]);
    let work = h.work_copy("pack", "tdd");
    let text = skill_md("tdd", "Tests first.") + MINE;
    write(&work, "SKILL.md", &text);
    std::fs::write(h.config().join("roj.toml"), "version = 1\n").unwrap();
    assert_eq!(state(&h, "pack/tdd"), "unmanaged");
    let doctor = run(&h, &["doctor"]);
    assert!(
        doctor["warnings"].as_array().unwrap().iter().any(|w| w
            == "pack/tdd is unmanaged; way out: roj add <source> --adopt <path> keeps it, or roj doctor --fix removes it after a backup"),
        "{doctor}"
    );

    let out = run(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--skill",
            "tdd",
            "--adopt",
            &path_arg(&work),
            "--yes",
        ],
    );
    assert_eq!(out["adopted"]["state"], "edited");
    assert_eq!(out["adopted"]["base"], head(&pack).as_str());
    assert_eq!(read(&work.join("SKILL.md")), text);
    assert_eq!(state(&h, "pack/tdd"), "edited");

    write(
        &pack,
        "skills/tdd/SKILL.md",
        &skill_md("tdd", "Tests first, always."),
    );
    git(&pack, &["commit", "-qam", "reword"]);
    let updated = run(&h, &["update", "pack/tdd", "--yes"]);
    assert_eq!(updated["merged"][0]["skill"], "pack/tdd");
    assert_eq!(
        read(&work.join("SKILL.md")),
        skill_md("tdd", "Tests first, always.") + MINE
    );
}

/// Source: tech spec `roj add --adopt`: the folder must hold a `SKILL.md`. A document named
/// skill.md is none, though the macOS and Windows file systems answer yes for that name, so
/// this can only fail on those two.
#[test]
fn a_folder_with_only_a_skill_md_document_is_not_adopted() {
    let h = Home::new();
    let pack = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let folder = h.dir.path().join("mine/tdd");
    write(&folder, "skill.md", "# Trying the skill\n");
    let before = registry(&h);

    let (code, error) = refused(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--adopt",
            &path_arg(&folder),
            "--yes",
        ],
    );
    assert_eq!((code, error["kind"].as_str()), (2, Some("usage")));
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("has no SKILL.md"),
        "{error}"
    );
    assert_unchanged(&before, &registry(&h));
}

/// Source: tech spec `roj add`, a working copy already in the store may hold edits: a plain add
/// stops and names the adopt that keeps it, and that command works as named.
#[test]
fn a_stray_copy_stops_a_plain_add_and_the_adopt_it_names_keeps_it() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("debug", "x"), ("tdd", "Tests first.")],
    );
    let work = h.work_copy("pack", "tdd");
    let text = skill_md("tdd", "Tests first.") + MINE;
    write(&work, "SKILL.md", &text);
    let before = registry(&h);

    let (code, error) = refused(&h, &["add", &path_arg(&pack), "--yes"]);
    assert_eq!((code, error["kind"].as_str()), (3, Some("state")));
    let named = format!(
        "roj add {} --skill tdd --adopt {} keeps it, or roj doctor --fix removes it after a backup",
        canonical(&pack),
        path_arg(&work)
    );
    assert_eq!(error["next"], named.as_str());
    assert_unchanged(&before, &registry(&h));

    run(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--skill",
            "tdd",
            "--adopt",
            &path_arg(&work),
            "--yes",
        ],
    );
    assert_eq!(state(&h, "pack/tdd"), "edited");
    assert_eq!(read(&work.join("SKILL.md")), text);
}

/// Source: tech spec `roj add`, the adopt a refused plain add names keeps the call's scope and
/// ref: a project's stray copy is adopted in the project at the ref it follows, not added to the
/// machine's list, which would copy it and leave the project's copy unmanaged.
#[test]
fn a_stray_project_copy_names_the_adopt_that_keeps_it_in_the_project() {
    let h = Home::new();
    let pack = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    git(&pack, &["tag", "v1"]);
    let root = path_arg(&project(&h, "app"));
    let add = ["add", &path_arg(&pack), "--project", "--ref", "v1", "--yes"];
    run(&h, &in_root(&root, &add));
    let loaded = run(&h, &in_root(&root, &["load", "pack/tdd"]));
    let work = Path::new(loaded["loaded"][0]["path"].as_str().unwrap()).to_path_buf();
    let text = skill_md("tdd", "Tests first.") + MINE;
    write(&work, "SKILL.md", &text);
    for file in ["roj.toml", "roj.lock"] {
        std::fs::remove_file(Path::new(&root).join(file)).unwrap();
    }

    let (code, error) = refused(&h, &in_root(&root, &add));
    assert_eq!((code, error["kind"].as_str()), (3, Some("state")));
    let named = format!(
        "roj add {} --project --ref v1 --skill tdd --adopt {} keeps it, or roj doctor --fix removes it after a backup",
        canonical(&pack),
        path_arg(&work)
    );
    assert_eq!(error["next"], named.as_str());

    let adopt = named.strip_suffix(" keeps it, or roj doctor --fix removes it after a backup");
    let words: Vec<&str> = adopt.unwrap().split(' ').skip(1).collect();
    run(&h, &in_root(&root, &[&words[..], &["--yes"]].concat()));
    let listed = run(&h, &in_root(&root, &["list"]));
    let rows: Vec<(&str, &str, &str)> = listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["name"].as_str().unwrap(),
                s["scope"].as_str().unwrap(),
                s["state"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(rows, [("pack/tdd", "project", "edited")]);
    assert!(read(&Path::new(&root).join("roj.toml")).contains("ref = \"v1\""));
    assert_eq!(read(&work.join("SKILL.md")), text);
}

/// Source: tech spec `roj add --adopt`, "edited against the nearest stored copy": a copy made
/// from an older version is recorded against that version's stored copy, so an update brings
/// upstream's newer change in and keeps the person's edit. Recorded against the newer commit,
/// the update would find nothing to bring and upstream's change would be lost.
#[test]
fn the_nearest_stored_copy_is_the_base_so_an_update_brings_upstreams_change() {
    let h = Home::new();
    let pack = collection(h.dir.path(), "pack", &[("tdd", "Tests first.")]);
    let older = head(&pack);
    run(&h, &["add", &path_arg(&pack), "--yes"]);
    let work = h.work_copy("pack", "tdd");
    write(&work, "SKILL.md", &(skill_md("tdd", "Tests first.") + MINE));
    // The registry files are lost, as after a reinstall; the store keeps both copies.
    std::fs::remove_file(h.config().join("roj.toml")).unwrap();
    std::fs::remove_file(h.config().join("roj.lock")).unwrap();
    write(
        &pack,
        "skills/tdd/SKILL.md",
        &skill_md("tdd", "Tests first, always."),
    );
    git(&pack, &["commit", "-qam", "reword"]);

    let out = run(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--skill",
            "tdd",
            "--adopt",
            &path_arg(&work),
            "--yes",
        ],
    );
    assert_eq!(out["adopted"]["base"], older.as_str());
    assert_eq!(out["adopted"]["state"], "edited-behind");
    assert_eq!(out["next"], "roj update pack/tdd");
    assert_eq!(state(&h, "pack/tdd"), "edited-behind");

    run(&h, &["update", "pack/tdd", "--yes"]);
    assert_eq!(
        read(&work.join("SKILL.md")),
        skill_md("tdd", "Tests first, always.") + MINE
    );
    assert_eq!(state(&h, "pack/tdd"), "edited");
}

/// Source: tech spec `roj add`, a failure writes nothing: each refused adopt leaves the
/// registry, the store, a working copy already there and the folder as they were.
#[test]
fn a_refused_adopt_writes_nothing_and_leaves_the_folder() {
    let h = Home::new();
    let pack = collection(h.dir.path(), "pack", &[("debug", "x"), ("tdd", "x")]);
    run(&h, &["add", &path_arg(&pack), "--skill", "debug", "--yes"]);
    let no_skill_md = h.dir.path().join("mine/tdd");
    write(&no_skill_md, "notes.md", "Not a skill yet.\n");
    let not_upstream = h.dir.path().join("mine/lint");
    write(&not_upstream, "SKILL.md", &skill_md("lint", "x"));
    let registered = h.dir.path().join("other/debug");
    write(&registered, "SKILL.md", &(skill_md("debug", "x") + MINE));
    let other_copy = h.dir.path().join("mine/copy/tdd");
    write(&other_copy, "SKILL.md", &(skill_md("tdd", "x") + MINE));
    write(
        &h.work_copy("pack", "tdd"),
        "SKILL.md",
        &skill_md("tdd", "Already here."),
    );
    let before = registry(&h);
    let folders = snapshot(&h.dir.path().join("mine"));
    let pack_arg = path_arg(&pack);

    let cases: [(&[&str], i32, &str); 5] = [
        (&["--adopt", &path_arg(&no_skill_md)], 2, "usage"),
        (&["--adopt", &path_arg(&not_upstream)], 5, "not-found"),
        (&["--adopt", &path_arg(&registered)], 4, "conflict"),
        (
            &[
                "--skill",
                "tdd",
                "--skill",
                "debug",
                "--adopt",
                &path_arg(&not_upstream),
            ],
            2,
            "usage",
        ),
        (&["--adopt", &path_arg(&other_copy)], 3, "state"),
    ];
    for (extra, code, kind) in cases {
        let mut args = vec!["add", pack_arg.as_str(), "--yes"];
        args.extend(extra);
        let (got, error) = refused(&h, &args);
        assert_eq!(
            (got, error["kind"].as_str()),
            (code, Some(kind)),
            "{args:?}"
        );
        assert!(error["next"].is_string() || kind == "usage", "{error}");
        assert_unchanged(&before, &registry(&h));
    }
    assert_unchanged(&folders, &snapshot(&h.dir.path().join("mine")));
    assert_eq!(
        read(&registered.join("SKILL.md")),
        skill_md("debug", "x") + MINE
    );
}

/// The arguments of a command run in the project at `root`.
fn in_root<'a>(root: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    [&["--root", root], args].concat()
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}
