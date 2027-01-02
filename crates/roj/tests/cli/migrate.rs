//! Intent: the move from the old tool (PRD MIG-1) and the starter pack (PRD BLT-1): the old
//! manifest and lock register the same skills at the same commits, and the pack lists its skills.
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

/// Source: the issue "roj import misses the old skill and start rule where a variable moved an
/// app's folder". The old tool wrote only to the usual folders, so those are still looked in.
#[test]
fn the_old_skill_and_start_rule_are_named_where_a_variable_moved_the_app() {
    let h = Home::new();
    let home = h.dir.path();
    let old = home.join("old");
    old_files(
        &old,
        "version: 1\nskills: {}\n",
        "{\"version\": 1, \"skills\": {}}\n",
    );
    let skills = [
        ".claude/skills/cali",
        "moved/claude/skills/cali",
        "moved/copilot/skills/cali",
        "moved/gemini/.agents/skills/cali",
    ];
    let rules = [
        ".claude/CLAUDE.md",
        "moved/claude/CLAUDE.md",
        "moved/copilot/copilot-instructions.md",
        "moved/gemini/.gemini/GEMINI.md",
    ];
    for folder in skills {
        let text = skill_md("cali", "The old tool.");
        write(home, &format!("{folder}/SKILL.md"), &text);
    }
    for file in rules {
        write(home, file, "Start every chat with using-superpowers.\n");
    }
    let before = snapshot(home);
    let out = ok_json(
        h.roj()
            .env("CLAUDE_CONFIG_DIR", home.join("moved/claude"))
            .env("COPILOT_HOME", home.join("moved/copilot"))
            .env("GEMINI_CLI_HOME", home.join("moved/gemini"))
            .args(["import", "--from-old", &path_arg(&old), "--dry-run"]),
    );
    for (field, all) in [("old_skill", skills), ("start_rule", rules)] {
        let named = out[field].as_array().unwrap();
        assert_eq!(named.len(), all.len(), "{field}: {out}");
        for path in all {
            let it = |n: &serde_json::Value| n.as_str().unwrap().ends_with(path);
            assert!(named.iter().any(it), "{path} is not named: {out}");
        }
    }
    assert_unchanged(&before, &snapshot(home));
}

/// Source: the bug "a document named skill.md registers its folder as a skill", for the import:
/// it neither registers such a folder the old manifest names nor calls one the old skill. The macOS and
/// Windows file systems answer yes for `SKILL.md` there, so this can only fail on those two.
#[test]
fn an_import_takes_no_folder_with_only_a_skill_md_document_for_a_skill() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let repo = collection(
        &gh,
        "rojcarranza/dod.git",
        &[("dod", "Take a change to done.")],
    );
    write(&repo, "trials/skill.md", "# Trying the skill\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "trials"]);
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nskills:\n  trials:\n    source: github:rojcarranza/dod//trials\n",
        "{\"version\": 1, \"skills\": {}}\n",
    );
    write(
        h.dir.path(),
        ".claude/skills/cali/skill.md",
        "# Notes on cali\n",
    );
    let ran = h
        .roj_github(&gh)
        .args(["import", "--from-old", &path_arg(&old), "--yes"])
        .output()
        .unwrap();
    let out = json(&ran.stdout);
    assert_eq!(out["registered"], 0, "{out}");
    assert_eq!(out["old_skill"], json!([]), "{out}");
}

/// Source: PRD BLT-1: twenty skills, one per job, the four that those call, and Roj's own
/// collection whole, whose skills a run that fetches nothing cannot name or count.
#[test]
fn the_dry_run_of_the_starter_pack_lists_its_sources_and_fetches_nothing() {
    let h = Home::new();
    let out = ok_json(h.roj().args(["starter", "--dry-run"]));
    assert_eq!(out["registered"], 24);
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
            "kun",
            "roj"
        ]
    );
    assert_eq!(out["rows"][6]["skills"], json!(["*"]));
    assert_eq!(out["rows"][6]["commit"], "newest");
    assert!(!h.config().join("roj.toml").exists());
}

/// Source: BLT-1 "at a pinned commit": the pack fetches the commit it carries, never the
/// branch head. A repository without that commit leaves its collection out with git's
/// reason, though it holds every skill of the pack's superpowers group.
#[test]
fn a_pinned_commit_that_cannot_be_fetched_leaves_the_collection_out() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let all = [
        "brainstorming",
        "writing-plans",
        "executing-plans",
        "subagent-driven-development",
        "test-driven-development",
        "systematic-debugging",
        "receiving-code-review",
        "verification-before-completion",
        "finishing-a-development-branch",
        "using-git-worktrees",
        "requesting-code-review",
    ];
    let skills: Vec<(&str, &str)> = all.iter().map(|n| (*n, "Skill.")).collect();
    collection(&gh, "obra/superpowers.git", &skills);
    let out = h
        .roj_github(&gh)
        .args(["starter", "--yes"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = json(&out.stdout);
    assert_eq!(out["registered"], 0);
    let why = out["rows"][0]["failed"].as_str().unwrap();
    assert!(
        why.contains("522986dabe61efd8bee711a6ffe30df679cf6195"),
        "{why}"
    );
    assert_eq!(ok_json(h.roj().arg("list"))["skills"], json!([]));
}

/// Fixture: an upstream with two skills at an older commit and a newer one on top, and the
/// branch the old tool's manifest followed.
fn upstream_with_newer(h: &Home) -> (std::path::PathBuf, std::path::PathBuf, String, String) {
    let gh = h.dir.path().join("github");
    let repo = collection(
        &gh,
        "obra/superpowers.git",
        &[("brainstorming", "Ask first."), ("writing-plans", "Plan.")],
    );
    let pinned = head(&repo);
    let branch = git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    write(
        &repo,
        "skills/writing-plans/SKILL.md",
        &skill_md("writing-plans", "Plan later."),
    );
    git(&repo, &["commit", "-q", "-am", "newer"]);
    (gh, repo, pinned, branch)
}

fn old_lock(commit: &str) -> String {
    format!(
        "{{\"version\": 1, \"skills\": {{\"brainstorming\": {{\"source\": \"x\", \"path\": \"skills/brainstorming\", \"ref\": \"\", \"commit\": \"{commit}\", \"tree\": \"t\"}}, \"writing-plans\": {{\"source\": \"x\", \"path\": \"skills/writing-plans\", \"ref\": \"\", \"commit\": \"{commit}\", \"tree\": \"t\"}}}}}}\n"
    )
}

/// Source: the starter pack and the move both promise newer commits arrive through
/// `roj update`: an imported source keeps the ref the old manifest followed, not its commit.
#[test]
fn an_imported_source_follows_its_old_ref_and_can_be_updated() {
    let h = Home::new();
    let (gh, _repo, pinned, branch) = upstream_with_newer(&h);
    let old = h.dir.path().join("old");
    old_files(
        &old,
        &format!(
            "version: 1\nskills:\n  brainstorming:\n    source: github:obra/superpowers//skills/brainstorming@{branch}\n  writing-plans:\n    source: github:obra/superpowers//skills/writing-plans@{branch}\n"
        ),
        &old_lock(&pinned),
    );
    ok_json(
        h.roj_github(&gh)
            .args(["import", "--from-old", &path_arg(&old), "--yes"]),
    );
    let toml = std::fs::read_to_string(h.config().join("roj.toml")).unwrap();
    assert!(toml.contains(&format!("ref = \"{branch}\"")), "{toml}");
    assert!(!toml.contains(&pinned), "{toml}");
    let out = ok_json(h.roj_github(&gh).arg("outdated"));
    assert_eq!(out["outdated"][0]["behind"], 1, "{out}");
}

/// Source: the spec's "same commits" when a source is already registered: the row names the
/// commit used, counts what was registered before and lists the skill held at another commit.
#[test]
fn an_already_registered_source_reports_the_commit_it_is_held_at() {
    let h = Home::new();
    let (gh, _repo, pinned, _branch) = upstream_with_newer(&h);
    ok_json(h.roj_github(&gh).args(["add", "superpowers", "--yes"]));
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nskills:\n  brainstorming:\n    source: github:obra/superpowers//skills/brainstorming\n  writing-plans:\n    source: github:obra/superpowers//skills/writing-plans\n",
        &old_lock(&pinned),
    );
    let out = ok_json(
        h.roj_github(&gh)
            .args(["import", "--from-old", &path_arg(&old), "--yes"]),
    );
    let row = &out["rows"][0];
    assert_ne!(row["commit"], pinned.as_str());
    assert_eq!(row["already"], 2);
    assert_eq!(out["registered"], 0);
    assert_eq!(out["moved_commits"].as_array().unwrap().len(), 2, "{out}");
}

/// Source: the old tool's own skill is retired by `/roj`; the old `sources:` repositories are
/// what its `cali load` searched, which `roj add` now registers (spec verdict on issue #77).
#[test]
fn the_old_tools_own_skill_and_sources_are_named_not_registered() {
    let h = Home::new();
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nsources:\n  - github:acme/team-skills\nskills:\n  cali:\n    source: github:rojcarranza/cali//skills/cali\n",
        "{\"version\": 1, \"skills\": {}}\n",
    );
    let out = ok_json(
        h.roj()
            .args(["import", "--from-old", &path_arg(&old), "--dry-run"]),
    );
    assert_eq!(out["rows"], json!([]));
    assert!(
        out["unmapped_skills"][0]
            .as_str()
            .unwrap()
            .starts_with("cali: the old tool's own skill")
    );
    assert_eq!(out["old_sources"], json!(["roj add acme/team-skills"]));
    assert_eq!(out["unmapped_fields"], json!([]));
}

/// Source: the old tool follows a symlinked or `CALI_MANIFEST`-named manifest and keeps its
/// lock beside the real file; without that the skills would register at branch heads.
#[cfg(unix)]
#[test]
fn a_linked_or_named_manifest_finds_the_lock_beside_the_real_file() {
    let h = Home::new();
    let (gh, _repo, pinned, _branch) = upstream_with_newer(&h);
    let real = h.dir.path().join("skills-repo");
    old_files(
        &real,
        "version: 1\nskills:\n  brainstorming:\n    source: github:obra/superpowers//skills/brainstorming\n  writing-plans:\n    source: github:obra/superpowers//skills/writing-plans\n",
        &old_lock(&pinned),
    );
    let linked = h.dir.path().join("linked");
    std::fs::create_dir_all(&linked).unwrap();
    std::os::unix::fs::symlink(real.join("cali.yaml"), linked.join("cali.yaml")).unwrap();
    let out =
        ok_json(
            h.roj_github(&gh)
                .args(["import", "--from-old", &path_arg(&linked), "--yes"]),
        );
    assert_eq!(out["rows"][0]["commit"], pinned.as_str());
    assert_eq!(out["no_lock"], json!([]));

    let h2 = Home::new();
    let (gh2, _r, pinned2, _b) = upstream_with_newer(&h2);
    let real2 = h2.dir.path().join("elsewhere");
    old_files(
        &real2,
        "version: 1\nskills:\n  brainstorming:\n    source: github:obra/superpowers//skills/brainstorming\n",
        &old_lock(&pinned2),
    );
    let out = ok_json(
        h2.roj_github(&gh2)
            .env("CALI_MANIFEST", path_arg(&real2.join("cali.yaml")))
            .args(["import", "--from-old", "--yes"]),
    );
    assert_eq!(out["rows"][0]["commit"], pinned2.as_str());
}

/// Source: a manifest with no lock must say so, not silently register at branch heads.
#[test]
fn a_manifest_without_its_lock_says_so() {
    let h = Home::new();
    let old = h.dir.path().join("old");
    write(
        &old,
        "cali.yaml",
        "version: 1\nskills:\n  grill-me:\n    source: github:mattpocock/skills//skills/grill-me\n",
    );
    let out = ok_json(
        h.roj()
            .args(["import", "--from-old", &path_arg(&old), "--dry-run"]),
    );
    assert!(
        out["no_lock"][0].as_str().unwrap().contains("not found"),
        "{out}"
    );
}

/// Source: a failed import row registered nothing, so its skills list is empty (as the
/// starter's is); the old names stay in the manifest, not in the result.
#[test]
fn a_failed_import_row_lists_no_skills() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    collection(&gh, "mattpocock/skills.git", &[("grill-me", "Ask.")]);
    let old = h.dir.path().join("old");
    old_files(
        &old,
        "version: 1\nskills:\n  grill-me:\n    source: github:mattpocock/skills//skills/grill-me\n",
        &format!(
            "{{\"version\": 1, \"skills\": {{\"grill-me\": {{\"source\": \"x\", \"path\": \"skills/grill-me\", \"ref\": \"\", \"commit\": \"{}\", \"tree\": \"t\"}}}}}}\n",
            "0123456789abcdef0123456789abcdef01234567"
        ),
    );
    let out = h
        .roj_github(&gh)
        .args(["import", "--from-old", &path_arg(&old), "--yes"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = json(&out.stdout);
    assert!(out["rows"][0]["failed"].is_string(), "{out}");
    assert_eq!(out["rows"][0]["skills"], json!([]));
    assert_eq!(out["registered"], 0);
}
