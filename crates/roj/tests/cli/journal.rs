//! Intent: `roj load` writes one journal line per run and `roj done` closes it (PRD JRN-1 to
//! JRN-3, tech spec: the journal), and two writers at once leave only whole lines (the
//! captain's brief, "two writers leave whole lines").
//! Layer: end to end, because the facts are lines in the file the real program writes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::json;

fn local_journal(h: &Home, profile: &str) -> std::path::PathBuf {
    h.data().join("journal").join(format!("{profile}.jsonl"))
}

#[test]
fn a_load_starts_a_run_and_done_closes_it_with_its_outcome() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");

    let loaded = ok_json(roj_in(&h, &dir, "work").args([
        "load",
        "pack/systematic-debugging",
        "--kind",
        "bug",
        "--need",
        "login test fails",
        "--host",
        "claude-code",
    ]));
    let run = loaded["run"].as_str().unwrap().to_string();
    assert_eq!(run.len(), 26);

    let lines = journal_lines(&local_journal(&h, "work"));
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert_eq!(line["id"], run.as_str());
    assert_eq!(line["profile"], "work");
    assert_eq!(line["project"], "app");
    assert_eq!(line["kind"], "bug");
    assert_eq!(line["host"], "claude-code");
    assert_eq!(line["need"], "login test fails");
    assert_eq!(line["skills"], json!(["pack/systematic-debugging"]));
    assert_eq!(line["outcome"], "started");

    let done = ok_json(roj_in(&h, &dir, "work").args([
        "done",
        "--run",
        &run,
        "--outcome",
        "done",
        "--note",
        "fixed it",
    ]));
    assert_eq!(done["run"], run.as_str());
    assert_eq!(done["outcome"], "done");

    // A run's later line is a whole new snapshot of it; readers keep the newest.
    let lines = journal_lines(&local_journal(&h, "work"));
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1]["id"], run.as_str());
    assert_eq!(lines[1]["outcome"], "done");
    assert_eq!(lines[1]["note"], "fixed it");
    assert!(lines[1]["seq"].as_u64() > lines[0]["seq"].as_u64());
}

#[test]
fn a_second_load_with_the_run_id_adds_its_skills_to_the_same_run() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let first = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/systematic-debugging"]));
    let run = first["run"].as_str().unwrap();
    let second = ok_json(roj_in(&h, &dir, "work").args([
        "load",
        "pack/test-driven-development",
        "--run",
        run,
    ]));
    assert_eq!(second["run"], run);

    let history = ok_json(roj_in(&h, &dir, "work").arg("history"));
    assert_eq!(history["profiles"][0]["runs"], 1);
    let skills = &history["profiles"][0]["projects"][0]["skills"];
    assert_eq!(
        skills,
        &json!([
            {"name": "pack/systematic-debugging", "count": 1},
            {"name": "pack/test-driven-development", "count": 1},
        ])
    );
}

#[test]
fn done_names_a_wrong_run_or_outcome_and_writes_nothing() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let run = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring"]))["run"]
        .as_str()
        .unwrap()
        .to_string();
    let before = std::fs::read(local_journal(&h, "work")).unwrap();

    let unknown = roj_in(&h, &dir, "work")
        .args([
            "done",
            "--run",
            "01ZZZZZZZZZZZZZZZZZZZZZZZZ",
            "--outcome",
            "done",
        ])
        .output()
        .unwrap();
    assert_eq!(json(&unknown.stdout)["error"]["kind"], "not-found");
    let bad = roj_in(&h, &dir, "work")
        .args(["done", "--run", &run, "--outcome", "great"])
        .output()
        .unwrap();
    assert_eq!(json(&bad.stdout)["error"]["kind"], "usage");
    assert_eq!(std::fs::read(local_journal(&h, "work")).unwrap(), before);
}

/// Source: the captain's brief. Eight programs load at the same moment; every line they leave
/// is whole JSON, each run is there once, and no line is lost.
#[test]
fn eight_writers_at_once_leave_whole_lines_and_lose_none() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let out = roj_in(&h, &dir, "work")
                    .args(["load", "pack/refactoring"])
                    .output()
                    .unwrap();
                assert!(out.status.success());
            });
        }
    });
    let lines = journal_lines(&local_journal(&h, "work"));
    assert_eq!(lines.len(), 8);
    let mut ids: Vec<_> = lines.iter().map(|l| l["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 8);
}
