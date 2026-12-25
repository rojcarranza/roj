//! Intent: `roj history`, `roj stats`, `roj forget` and `roj remove --unused` read and change
//! only the current profile's journal (PRD JRN-4 to JRN-8, tech spec chapter 7), and issue #111:
//! `--before` and `--since` refuse a date the calendar does not have, and issue #113: they take
//! a date only as `YYYY-MM-DD`.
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

/// A journal of four runs around the end of February 2026, in the shape `roj load` writes.
/// A run began when its id was made: the first ten characters of an id are its line's `t` in
/// milliseconds, in Crockford base32.
fn journal_around_the_end_of_february(h: &Home) -> std::path::PathBuf {
    let text: String = [
        ("01KJFTYV80TRKD377KM36AXBN1", "2026-02-27T15:20:00Z"),
        ("01KJMA9MK0TRKD377KM36AXBN2", "2026-03-01T09:05:00Z"),
        ("01KJQ24A00TRKD377KM36AXBN3", "2026-03-02T10:40:00Z"),
        ("01KJVYM7X0TRKD377KM36AXBN4", "2026-03-04T08:15:00Z"),
    ]
    .iter()
    .map(|(id, t)| {
        format!(
            r#"{{"id":"{id}","seq":1,"t":"{t}","project":"alpha","host":"claude-code","profile":"work","kind":"bug","need":"tidy the cart totals","playbook":null,"mode":"direct","skills":["pack/refactoring"],"tools":[],"outcome":"started"}}"#
        ) + "\n"
    })
    .collect();
    write(&h.data(), "journal/work.jsonl", &text);
    h.data().join("journal/work.jsonl")
}

/// Source: issue #111: `roj forget --before 2026-02-31 --yes` read the date as March 3 and
/// deleted the runs of March 1 and 2 with the one of February 27. Issue #113: `20260-3-02` was
/// read as the year 20260 and deleted every run; `2026-003-2` and `2026-+3-02` were March 2.
const REFUSED_DATES: [&str; 4] = ["2026-02-31", "20260-3-02", "2026-003-2", "2026-+3-02"];

#[test]
fn forget_before_a_date_it_refuses_deletes_nothing() {
    let h = Home::new();
    let dir = project(&h, "alpha");
    let journal = journal_around_the_end_of_february(&h);
    let before = std::fs::read(&journal).unwrap();

    for date in REFUSED_DATES {
        let (code, out) =
            fails(roj_in(&h, &dir, "work").args(["forget", "--before", date, "--yes"]));
        assert_eq!(code, 2, "{date}");
        assert_eq!(out["error"]["kind"], "usage", "{date}");
        assert_eq!(
            out["error"]["message"],
            format!("--before wants a date like 2026-12-01, not {date}")
        );
        assert_eq!(std::fs::read(&journal).unwrap(), before, "{date}");
    }

    let out = ok_json(roj_in(&h, &dir, "work").args(["forget", "--before", "2026-03-01", "--yes"]));
    assert_eq!(out["runs"], 1);
    let left: Vec<Value> = journal_lines(&journal)
        .iter()
        .map(|l| l["t"].clone())
        .collect();
    assert_eq!(
        left,
        [
            "2026-03-01T09:05:00Z",
            "2026-03-02T10:40:00Z",
            "2026-03-04T08:15:00Z"
        ]
    );
}

/// Source: issues #111 and #113: `roj history --since` reads its date as `roj forget --before`
/// does.
#[test]
fn history_since_a_date_it_refuses_is_a_usage_error() {
    let h = Home::new();
    let dir = project(&h, "alpha");
    journal_around_the_end_of_february(&h);

    for date in REFUSED_DATES {
        let (code, out) = fails(roj_in(&h, &dir, "work").args(["history", "--since", date]));
        assert_eq!(code, 2, "{date}");
        assert_eq!(out["error"]["kind"], "usage", "{date}");
        assert_eq!(
            out["error"]["message"],
            format!("--since wants a date like 2026-12-01, not {date}")
        );
    }

    let out = ok_json(roj_in(&h, &dir, "work").args(["history", "--since", "2026-03-01"]));
    assert_eq!(out["profiles"][0]["runs"], 3);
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
