//! Intent: the owner's asks about conflicts between skills: add names an overlap and records
//! the preferred skill, doctor lists a job with several candidates and no preference, remove
//! stops naming the file when a preference or a playbook names the skill, and list shows a
//! skill held at two commits in two scopes. Layer: end to end, against the real program.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::Path;

fn stdout(cmd: &mut assert_cmd::Command, code: i32) -> Value {
    json(&cmd.assert().code(code).get_output().stdout)
}

fn add(h: &Home, c: &Path, extra: &[&str]) -> Value {
    stdout(h.roj().args(["add", &path_arg(c), "--yes"]).args(extra), 0)
}

fn manifest(h: &Home) -> String {
    std::fs::read_to_string(h.config().join("roj.toml")).unwrap()
}

/// Source: the owner's ask "assess if there's a conflict of skills": add reports the overlap
/// and records which skill to prefer; doctor lists a job with no preference.
#[test]
fn add_names_an_overlap_and_doctor_lists_the_job_until_a_preference_is_recorded() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("tdd", "Tests first."), ("debug", "Bisect.")],
    );
    let other = collection(h.dir.path(), "other", &[("tdd", "Tests first.")]);
    add(&h, &pack, &[]);

    let out = add(&h, &other, &[]);
    assert_eq!(
        out["overlaps"],
        json!([{"skill": "tdd", "also_in": "pack/tdd", "job": "tdd", "preferred": null}])
    );
    assert_eq!(out["next"], "roj add --prefer tdd=other/tdd");
    let out = stdout(h.roj().arg("doctor"), 0);
    assert_eq!(
        out["warnings"],
        json!(["job tdd has 2 candidates and no preference: other/tdd, pack/tdd"])
    );
    assert_eq!(out["next"], "roj add --prefer tdd=other/tdd");

    let before = manifest(&h);
    let err = stdout(h.roj().args(["add", "--prefer", "tdd=nope/tdd"]), 3);
    assert_eq!(
        err["error"]["message"],
        "nope/tdd is not registered, so it cannot do tdd"
    );
    assert_eq!(manifest(&h), before);

    let out = stdout(h.roj().args(["add", "--prefer", "tdd=pack/tdd"]), 0);
    assert_eq!(
        out["preferred"],
        json!([{"job": "tdd", "skill": "pack/tdd"}])
    );
    assert!(
        out["file"]
            .as_str()
            .unwrap()
            .ends_with("/roj-home/config/roj.toml"),
        "{out}"
    );
    assert!(
        manifest(&h).contains("[prefer]\ntdd = \"pack/tdd\"\n"),
        "{}",
        manifest(&h)
    );
    let out = stdout(h.roj().arg("doctor"), 0);
    assert_eq!(out["warnings"], json!([]));

    // A third skill for the same job shows the pick already made.
    let third = collection(h.dir.path(), "third", &[("tdd", "Tests first.")]);
    let out = add(&h, &third, &[]);
    assert_eq!(
        out["overlaps"],
        json!([
            {"skill": "tdd", "also_in": "other/tdd", "job": "tdd", "preferred": "pack/tdd"},
            {"skill": "tdd", "also_in": "pack/tdd", "job": "tdd", "preferred": "pack/tdd"},
        ])
    );
    assert_eq!(out["next"], "roj list");

    // --prefer beside a source records the pick with the registration, under a job name of
    // its own, and add names the job as doctor then reads it.
    let fourth = collection(h.dir.path(), "fourth", &[("debug", "Bisect.")]);
    let out = add(&h, &fourth, &["--prefer", "bisect=fourth/debug"]);
    assert_eq!(
        out["preferred"],
        json!([{"job": "bisect", "skill": "fourth/debug"}])
    );
    assert_eq!(
        out["overlaps"],
        json!([{"skill": "debug", "also_in": "pack/debug", "job": "bisect", "preferred": "fourth/debug"}])
    );
    assert_eq!(out["next"], "roj list");
    assert!(
        manifest(&h).contains("bisect = \"fourth/debug\"\n"),
        "{}",
        manifest(&h)
    );
    let out = stdout(h.roj().arg("doctor"), 0);
    assert_eq!(out["warnings"], json!([]));
}

/// Source: the owner's ask "removing skill also need to add here": remove stops and names
/// the file when a preference or a playbook names the skill, unless --force.
#[test]
fn remove_stops_naming_the_file_that_names_the_skill() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[
            ("tdd", "Tests first."),
            ("debug", "Bisect."),
            ("lint", "Lint."),
        ],
    );
    add(&h, &pack, &[]);
    h.roj()
        .args(["add", "--prefer", "tdd=pack/tdd"])
        .assert()
        .success();
    write(
        &h.config(),
        "playbooks/review.toml",
        "name = \"review\"\n[[step]]\njob = \"debug\"\nskill = \"pack/debug\"\n",
    );

    let err = stdout(h.roj().args(["remove", "pack/tdd"]), 3);
    assert_eq!(err["error"]["kind"], "refused");
    let message = err["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("pack/tdd is named in "), "{message}");
    assert!(
        message.ends_with("/roj-home/config/roj.toml ([prefer] tdd)"),
        "{message}"
    );
    assert_eq!(
        err["error"]["next"],
        "change that line, or run it again with --force"
    );
    let err = stdout(h.roj().args(["remove", "pack/debug"]), 3);
    let message = err["error"]["message"].as_str().unwrap();
    assert!(
        message.ends_with("/roj-home/config/playbooks/review.toml (playbook review)"),
        "{message}"
    );
    let err = stdout(h.roj().args(["remove", "pack"]), 3);
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("pack/"),
        "{err}"
    );
    assert!(h.work_copy("pack", "tdd").is_dir());
    assert!(h.work_copy("pack", "debug").is_dir());

    let out = stdout(h.roj().args(["remove", "pack/lint"]), 0);
    assert_eq!(out["removed"], json!(["pack/lint"]));
    let out = stdout(h.roj().args(["remove", "pack/tdd", "--force"]), 0);
    assert_eq!(out["removed"], json!(["pack/tdd"]));
    assert!(!h.work_copy("pack", "tdd").exists());
}

/// Source: the owner's ask "assess if there's a conflict of skills": list shows a skill
/// held at two commits in two scopes, on each of its rows.
#[test]
fn list_shows_a_skill_held_at_two_commits_in_two_scopes() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("tdd", "Tests first."), ("debug", "Bisect.")],
    );
    let c1 = head(&pack);
    add(&h, &pack, &[]);
    replace(
        &pack.join("skills/tdd/SKILL.md"),
        "Read the failing test first.",
        "Run it red.",
    );
    git(&pack, &["commit", "-qam", "two"]);
    let c2 = head(&pack);
    let project = h.dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "-q"]);
    let root = path_arg(&project);
    h.roj()
        .args([
            "--root",
            &root,
            "add",
            &path_arg(&pack),
            "--project",
            "--skill",
            "tdd",
            "--yes",
        ])
        .assert()
        .success();

    let out = stdout(h.roj().args(["--root", &root, "list"]), 0);
    let rows: Vec<(String, String, String, Value)> = out["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["name"].as_str().unwrap().to_string(),
                r["scope"].as_str().unwrap().to_string(),
                r["commit"].as_str().unwrap().to_string(),
                r["held_elsewhere"].clone(),
            )
        })
        .collect();
    let row = |name: &str, scope: &str, commit: &str, held: Value| {
        (
            name.to_string(),
            scope.to_string(),
            commit.to_string(),
            held,
        )
    };
    // The project's rows come first, as list always orders the scopes.
    assert_eq!(
        rows,
        [
            row(
                "pack/tdd",
                "project",
                &c2,
                json!({"scope": "machine", "commit": c1})
            ),
            row("pack/debug", "machine", &c1, json!(null)),
            row(
                "pack/tdd",
                "machine",
                &c1,
                json!({"scope": "project", "commit": c2})
            ),
        ]
    );
}
