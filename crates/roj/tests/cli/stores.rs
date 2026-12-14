//! Intent: the three journal stores (ADR-0015, ADR-0016): `local` keeps lines on the machine,
//! `sync` keeps one profile's lines in a private Git repository that every machine of that
//! profile shares, `project` keeps them in the project. The captain's brief: two scratch homes
//! sync one profile and each ends with every line once; a local profile's lines never reach
//! that repository.
//! Layer: end to end, against a real bare Git repository in a scratch folder, never a hosted one.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn bare_remote(h: &Home) -> PathBuf {
    let dir = h.dir.path().join("memory.git");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "--bare", "-b", "main"]);
    dir
}

fn machine(h: &Home, remote: &Path, profile: &str) -> PathBuf {
    register(h, &real_pack(h));
    ok_json(h.roj().args([
        "setup",
        "--profile",
        profile,
        "--memory",
        "sync",
        "--remote",
        &path_arg(remote),
    ]));
    project(h, "app")
}

fn run_once(h: &Home, dir: &Path, profile: &str, need: &str) -> String {
    ok_json(roj_in(h, dir, profile).args(["load", "pack/refactoring", "--need", need]))["run"]
        .as_str()
        .unwrap()
        .to_string()
}

fn runs(h: &Home, dir: &Path, profile: &str) -> u64 {
    let out = ok_json(roj_in(h, dir, profile).arg("history"));
    out["profiles"][0]["runs"].as_u64().unwrap()
}

#[test]
fn two_machines_sync_one_profile_and_each_ends_with_every_line_once() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");

    let from_a: Vec<String> = (0..2)
        .map(|i| run_once(&a, &dir_a, "personal", &format!("a{i}")))
        .collect();
    let from_b: Vec<String> = (0..3)
        .map(|i| run_once(&b, &dir_b, "personal", &format!("b{i}")))
        .collect();

    for _ in 0..2 {
        for (h, dir) in [(&a, &dir_a), (&b, &dir_b)] {
            let out: Value = ok_json(roj_in(h, dir, "personal").arg("sync"));
            assert_eq!(out["profiles"][0]["profile"], "personal");
        }
    }

    for (h, dir) in [(&a, &dir_a), (&b, &dir_b)] {
        assert_eq!(runs(h, dir, "personal"), 5);
        let out = ok_json(roj_in(h, dir, "personal").arg("history"));
        // Each run counts once, so the skill's count is the run count, not lines times copies.
        assert_eq!(out["profiles"][0]["projects"][0]["skills"][0]["count"], 5);
    }
    let _ = (from_a, from_b);
}

#[test]
fn a_local_profiles_lines_never_reach_the_sync_repository() {
    let a = Home::new();
    let remote = bare_remote(&a);
    let dir = machine(&a, &remote, "personal");
    ok_json(
        a.roj()
            .args(["setup", "--profile", "work", "--memory", "local"]),
    );

    run_once(&a, &dir, "personal", "personal-need-marker");
    run_once(&a, &dir, "work", "work-need-marker");
    ok_json(roj_in(&a, &dir, "personal").arg("sync"));
    ok_json(roj_in(&a, &dir, "work").arg("sync"));

    let log = git(&remote, &["log", "--all", "-p"]);
    assert!(
        log.contains("personal-need-marker"),
        "personal line was not pushed"
    );
    assert!(
        !log.contains("work-need-marker"),
        "a local profile's line reached the repository"
    );
    assert!(!log.contains("\"profile\":\"work\""));
}

/// A refused connection is offline: the run is kept, sync says it skipped and exits 0.
#[test]
fn sync_skips_quietly_when_the_network_is_down() {
    let a = Home::new();
    let down = "http://127.0.0.1:9/me/roj-memory.git".to_string();
    let dir = machine(&a, Path::new(&down), "personal");
    run_once(&a, &dir, "personal", "offline");
    let out = ok_json(roj_in(&a, &dir, "personal").arg("sync"));
    assert_eq!(out["profiles"][0]["status"], "skipped");
    assert_eq!(runs(&a, &dir, "personal"), 1);
}

/// A repository that does not exist is not offline: sync says to create it first.
#[test]
fn sync_names_a_repository_that_does_not_exist() {
    let a = Home::new();
    let gone = a.dir.path().join("nowhere.git");
    let dir = machine(&a, &gone, "personal");
    let out = roj_in(&a, &dir, "personal").arg("sync").output().unwrap();
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(
        json(&out.stdout)["error"]["next"],
        "create the private repository first, then roj sync"
    );
}

#[test]
fn the_project_store_keeps_lines_in_the_project_and_merges_by_union() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    std::fs::write(dir.join("roj.toml"), "[memory]\nstore = \"project\"\n").unwrap();

    let run = run_once(&h, &dir, "work", "shared");
    let lines = journal_lines(&dir.join(".roj/journal.jsonl"));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], run.as_str());
    assert_eq!(lines[0]["profile"], "work");
    let attributes = std::fs::read_to_string(dir.join(".roj/.gitattributes")).unwrap();
    assert!(
        attributes.contains("journal.jsonl merge=union"),
        "{attributes}"
    );
    assert!(!h.data().join("journal").join("work.jsonl").exists());
}
