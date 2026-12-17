//! Intent: the move from the old tool (PRD MIG-1) and the starter pack (PRD BLT-1): the old
//! manifest and lock register the same skills at the same commits, and the pack lists nineteen.
//! Layer: end to end, because each fact is about files the real program reads and writes.

use super::support::*;
use serde_json::json;
use std::path::Path;

/// The old tool's files as it writes them: a manifest keyed by install name and a lock with
/// the commit and tree of each skill (see its `manifest` and `lock` packages).
fn old_files(dir: &Path, yaml: &str, lock: &str) {
    write(dir, "cali.yaml", yaml);
    write(dir, "cali.lock", lock);
}

/// Source: PRD MIG-1 "registers the same skills at the same commits".
#[test]
fn the_old_lock_commit_wins_over_the_newer_head() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let repo = collection(
        &gh,
        "obra/superpowers.git",
        &[("brainstorming", "Ask first."), ("writing-plans", "Plan.")],
    );
    let pinned = head(&repo);
    write(
        &repo,
        "skills/brainstorming/SKILL.md",
        &skill_md("brainstorming", "Ask later."),
    );
    git(&repo, &["commit", "-q", "-am", "newer"]);
    assert_ne!(pinned, head(&repo));

    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\ntargets:\n  - claude\nskills:\n  brainstorming:\n    source: github:obra/superpowers//skills/brainstorming\n    load: on-demand\n  writing-plans:\n    source: github:obra/superpowers//skills/writing-plans\n    requires: [brainstorming]\n",
        &format!(
            "{{\n  \"version\": 1,\n  \"skills\": {{\n    \"brainstorming\": {{\"source\": \"github:obra/superpowers//skills/brainstorming\", \"path\": \"skills/brainstorming\", \"ref\": \"\", \"commit\": \"{pinned}\", \"tree\": \"t1\"}},\n    \"writing-plans\": {{\"source\": \"github:obra/superpowers//skills/writing-plans\", \"path\": \"skills/writing-plans\", \"ref\": \"\", \"commit\": \"{pinned}\", \"tree\": \"t2\"}}\n  }}\n}}\n"
        ),
    );
    let out = ok_json(
        h.roj_github(&gh)
            .args(["import", "--from-old", &path_arg(&old), "--yes"]),
    );
    assert_eq!(out["registered"], 2);
    assert_eq!(out["rows"][0]["source"], "superpowers");
    assert_eq!(out["rows"][0]["commit"], pinned.as_str());
    assert_eq!(
        out["unmapped_fields"],
        json!(["skills.requires", "targets"])
    );

    let listed = ok_json(h.roj().arg("list"));
    for s in listed["skills"].as_array().unwrap() {
        assert_eq!(s["commit"], pinned.as_str(), "{s}");
    }
    let text =
        std::fs::read_to_string(h.work_copy("superpowers", "brainstorming").join("SKILL.md"))
            .unwrap();
    assert!(text.contains("Ask first."), "{text}");
}

/// Source: the spec's `--dry-run`: it shows what would register and changes nothing.
#[test]
fn dry_run_registers_nothing() {
    let h = Home::new();
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nskills:\n  grill-me:\n    source: github:mattpocock/skills//skills/productivity/grill-me\n",
        "{\"version\": 1, \"skills\": {}}\n",
    );
    let before = snapshot(h.dir.path().join("roj-home").as_path());
    let out = ok_json(
        h.roj()
            .args(["import", "--from-old", &path_arg(&old), "--dry-run"]),
    );
    assert_eq!(out["dry_run"], true);
    assert_eq!(out["rows"][0]["source"], "matt");
    assert_eq!(out["rows"][0]["skills"], json!(["grill-me"]));
    assert_eq!(out["rows"][0]["commit"], json!(null));
    assert_unchanged(&before, &snapshot(h.dir.path().join("roj-home").as_path()));
}

/// Source: the spec "reports old fields with no Roj meaning (never dropped silently)": a
/// skill Roj cannot register is named with its reason and the others still register.
#[test]
fn a_skill_roj_cannot_register_is_named_not_dropped() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let repo = collection(&gh, "mattpocock/skills.git", &[("grill-me", "Ask.")]);
    let commit = head(&repo);
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nskills:\n  grill-me:\n    source: github:mattpocock/skills//skills/grill-me\n  mine:\n    source: .//skills/mine\n  tdd:\n    source: github:mattpocock/skills//skills/grill-me\n",
        &format!(
            "{{\"version\": 1, \"skills\": {{\"grill-me\": {{\"source\": \"x\", \"path\": \"skills/grill-me\", \"ref\": \"\", \"commit\": \"{commit}\", \"tree\": \"t\"}}}}}}\n"
        ),
    );
    let out = ok_json(
        h.roj_github(&gh)
            .args(["import", "--from-old", &path_arg(&old), "--yes"]),
    );
    assert_eq!(out["registered"], 1);
    let skipped: Vec<&str> = out["unmapped_skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    assert!(
        skipped[0].starts_with("mine: a same-repository source"),
        "{skipped:?}"
    );
    assert!(
        skipped[1].starts_with("tdd: installed as tdd but the folder is grill-me"),
        "{skipped:?}"
    );
}

/// Source: the spec's failure `not-found` (no old manifest), exit code 5.
#[test]
fn no_old_manifest_is_not_found() {
    let h = Home::new();
    let missing = path_arg(&h.dir.path().join("nothing"));
    let out = h
        .roj()
        .args(["import", "--from-old", &missing])
        .assert()
        .code(5);
    let err = json(&out.get_output().stdout);
    assert_eq!(err["error"]["kind"], "not-found");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("no old manifest")
    );
}

/// Source: the spec's output "the old skill and start rule it found"; nothing is removed.
#[test]
fn the_old_skill_and_start_rule_are_named_and_left_alone() {
    let h = Home::new();
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nskills: {}\n",
        "{\"version\": 1, \"skills\": {}}\n",
    );
    write(
        h.dir.path(),
        ".claude/skills/cali/SKILL.md",
        &skill_md("cali", "The old tool."),
    );
    write(
        h.dir.path(),
        ".claude/CLAUDE.md",
        "Start every chat with using-superpowers.\n",
    );
    let out = ok_json(h.roj().args(["import", "--from-old", &path_arg(&old)]));
    assert_eq!(out["old_skill"].as_array().unwrap().len(), 1);
    assert_eq!(out["start_rule"].as_array().unwrap().len(), 1);
    assert!(h.dir.path().join(".claude/skills/cali/SKILL.md").is_file());
}

/// Source: the captain's answer to question 3 of the plan: nineteen skills, one per job.
#[test]
fn the_dry_run_of_the_starter_pack_lists_nineteen_skills_and_fetches_nothing() {
    let h = Home::new();
    let out = ok_json(h.roj().args(["starter", "--dry-run"]));
    assert_eq!(out["registered"], 19);
    let sources: Vec<&str> = out["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["source"].as_str().unwrap())
        .collect();
    assert_eq!(
        sources,
        [
            "superpowers",
            "matt",
            "addy",
            "ponytail",
            "anthropic",
            "kun"
        ]
    );
    assert!(!h.config().join("roj.toml").exists());
}

/// Source: BLT-1 "at a pinned commit": a pinned commit the repository does not hold is a
/// named failure per collection, and nothing is registered.
#[test]
fn a_pinned_commit_that_cannot_be_fetched_leaves_the_collection_out() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    collection(&gh, "obra/superpowers.git", &[("brainstorming", "Ask.")]);
    let out = h
        .roj_github(&gh)
        .args(["starter", "--yes"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = json(&out.stdout);
    assert_eq!(out["registered"], 0);
    assert!(
        out["rows"][0]["failed"].as_str().unwrap().len() > 5,
        "{out}"
    );
    let listed = ok_json(h.roj().arg("list"));
    assert_eq!(listed["skills"], json!([]));
}
