//! Intent: `roj history`, `roj stats`, `roj forget` and `roj remove --unused` read and change
//! only the current profile's journal (PRD JRN-4 to JRN-8, tech spec chapter 7).
//! Layer: end to end, because each answer is what the real program prints about real lines.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};

fn load(h: &Home, dir: &std::path::Path, profile: &str, skill: &str, outcome: &str) {
    let out = ok_json(roj_in(h, dir, profile).args(["load", skill, "--kind", "bug"]));
    ok_json(roj_in(h, dir, profile).args([
        "done",
        "--run",
        out["run"].as_str().unwrap(),
        "--outcome",
        outcome,
    ]));
}

#[test]
fn history_counts_each_run_once_by_project_with_its_skills_and_host() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let a = project(&h, "alpha");
    let b = project(&h, "beta");
    load(&h, &a, "work", "pack/refactoring", "done");
    load(&h, &a, "work", "pack/refactoring", "partial");
    load(&h, &b, "work", "pack/writing-plans", "dropped");

    let out = ok_json(roj_in(&h, &a, "work").arg("history"));
    assert_eq!(out["profiles"][0]["profile"], "work");
    assert_eq!(out["profiles"][0]["runs"], 3);
    let projects = out["profiles"][0]["projects"].as_array().unwrap();
    let alpha = projects.iter().find(|p| p["project"] == "alpha").unwrap();
    assert_eq!(alpha["runs"], 2);
    assert_eq!(
        alpha["skills"],
        json!([{"name": "pack/refactoring", "count": 2}])
    );
    assert_eq!(alpha["hosts"], json!([{"name": "unknown", "count": 2}]));

    let only = ok_json(roj_in(&h, &a, "work").args(["history", "--project", "."]));
    assert_eq!(only["profiles"][0]["runs"], 2);
}

#[test]
fn stats_lists_used_skills_and_unused_ones_with_their_cost() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "alpha");
    load(&h, &dir, "work", "pack/refactoring", "done");

    let out = ok_json(roj_in(&h, &dir, "work").args(["stats", "--unused"]));
    let used: Vec<&Value> = out["used"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["runs"] != 0)
        .collect();
    assert_eq!(used.len(), 1);
    assert_eq!(used[0]["name"], "pack/refactoring");
    assert_eq!(used[0]["runs"], 1);
    let unused: Vec<&str> = out["unused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(unused.len(), 5);
    assert!(!unused.contains(&"pack/refactoring"));
    assert!(out["unused"][0]["tokens"].as_u64().unwrap() > 0);
}

#[test]
fn forget_a_project_deletes_only_its_lines_and_needs_a_yes_without_a_terminal() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let a = project(&h, "alpha");
    let b = project(&h, "beta");
    load(&h, &a, "work", "pack/refactoring", "done");
    load(&h, &b, "work", "pack/writing-plans", "done");

    let refused = roj_in(&h, &a, "work")
        .args(["forget", "--project", "alpha"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert_eq!(
        ok_json(roj_in(&h, &a, "work").arg("history"))["profiles"][0]["runs"],
        2
    );

    let out = ok_json(roj_in(&h, &a, "work").args(["forget", "--project", "alpha", "--yes"]));
    assert_eq!(out["runs"], 1);
    assert_eq!(out["lines"], 2);
    let left = ok_json(roj_in(&h, &a, "work").arg("history"));
    assert_eq!(left["profiles"][0]["runs"], 1);
    assert_eq!(left["profiles"][0]["projects"][0]["project"], "beta");
}

/// Source: the tech spec's `roj remove --unused`: skills with no use in the window go, a
/// skill a preference names stays, and the journal stays.
#[test]
fn remove_unused_removes_what_this_profile_never_used_and_keeps_a_preferred_skill() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "alpha");
    load(&h, &dir, "work", "pack/refactoring", "done");
    append_machine_config(&h, "[prefer]\nplans = \"pack/writing-plans\"\n");

    let out = ok_json(roj_in(&h, &dir, "work").args(["remove", "--unused", "--yes"]));
    let mut removed: Vec<String> = out["removed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    removed.sort();
    assert_eq!(
        removed,
        [
            "pack/brainstorming",
            "pack/requesting-code-review",
            "pack/systematic-debugging",
            "pack/test-driven-development",
        ]
    );
    assert_eq!(out["kept"][0]["name"], "pack/writing-plans");
    let list = ok_json(roj_in(&h, &dir, "work").arg("list"));
    let names: Vec<&str> = list["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["pack/refactoring", "pack/writing-plans"]);
    assert_eq!(
        ok_json(roj_in(&h, &dir, "work").arg("history"))["profiles"][0]["runs"],
        1
    );
}
