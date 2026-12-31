//! Intent: each command's whole JSON output holds exactly the fields its typed result names
//! in the tech spec (chapter 7): every field, value and the `next` line are compared on a
//! fixture, not spot-checked. Expected values are typed from the spec's
//! field lists and the fixture, with the machine's paths and commit ids named by placeholders.
//! Layer: end to end, because the facts are what the real program prints.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::Path;

/// Runs `roj` and returns its exit code and parsed JSON, with this machine's home folder
/// as `<home>` and each named commit as `<name>` (full) and `<name:short>` (seven characters).
fn run(h: &Home, args: &[&str], commits: &[(&str, &str)]) -> (i32, Value) {
    let out = h.roj().args(args).output().unwrap();
    let mut text = String::from_utf8(out.stdout).unwrap();
    let home = path_arg(h.dir.path());
    // On Windows `canonicalize` returns a `\\?\` verbatim path and the program prints the
    // plain one, so the prefix is dropped to match what is printed.
    let real = path_arg(&h.dir.path().canonicalize().unwrap());
    let real = real.trim_start_matches("//?/").to_string();
    for (name, sha) in commits {
        text = text.replace(sha, &format!("<{name}>"));
        text = text.replace(&sha[..7], &format!("<{name}:short>"));
    }
    for root in [real, home] {
        text = text.replace(&root, "<home>");
    }
    (out.status.code().unwrap(), json(text.as_bytes()))
}

fn pack(h: &Home, folder: &str, skills: &[&str]) -> std::path::PathBuf {
    let pairs: Vec<(&str, &str)> = skills.iter().map(|s| (*s, "Tests first.")).collect();
    collection(h.dir.path(), folder, &pairs)
}

fn add(h: &Home, c: &Path) {
    h.roj()
        .args(["add", &path_arg(c), "--yes"])
        .assert()
        .success();
}

/// Drops the two facts that depend on the machine running the test, after checking them.
fn without_machine_facts(out: &mut Value) {
    let map = out.as_object_mut().unwrap();
    let system = map.remove("system").unwrap();
    assert_eq!(
        system,
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    );
    let git = map.remove("git").unwrap();
    assert!(git.as_str().unwrap().starts_with("git version"), "{git}");
}

fn copy(skill: &str, source: &str) -> String {
    format!("<home>/roj-home/data/store/work/machine/{source}/{skill}")
}

fn row(name: &str, commit: &str, description: &str, state: &str) -> Value {
    let (source, skill) = name.split_once('/').unwrap();
    json!({
        "name": name,
        "source": source,
        "repo": format!("<home>/{source}"),
        "commit": commit,
        "scope": "machine",
        "state": state,
        "description": description,
        "path": copy(skill, source),
        "held_elsewhere": null,
    })
}

/// Source: the tech spec's `roj add`, `roj list` and `roj load` result fields.
#[test]
fn add_list_and_load_print_every_field_of_their_result() {
    let h = Home::new();
    let c = pack(&h, "pack", &["debug", "tdd"]);
    let o = pack(&h, "other", &["tdd"]);
    let (c1, o1) = (head(&c), head(&o));
    let commits = [("c1", c1.as_str()), ("o1", o1.as_str())];

    let (code, out) = run(&h, &["add", &path_arg(&c), "--yes"], &commits);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({
            "registered": 2, "source": "pack", "repo": "<home>/pack", "commit": "<c1>",
            "licence": "MIT", "scripts": 0, "size_bytes": 166,
            "skills": ["pack/debug", "pack/tdd"], "tools": [], "overlaps": [], "preferred": [],
            "next": "roj list",
        })
    );
    let (code, out) = run(&h, &["add", &path_arg(&o), "--yes"], &commits);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({
            "registered": 1, "source": "other", "repo": "<home>/other", "commit": "<o1>",
            "licence": "MIT", "scripts": 0, "size_bytes": 81, "skills": ["other/tdd"],
            "tools": [],
            "overlaps": [{"skill": "tdd", "also_in": "pack/tdd", "job": "tdd", "preferred": null}],
            "preferred": [],
            "next": "roj add --prefer tdd=other/tdd",
        })
    );

    let (code, out) = run(&h, &["list"], &commits);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({"skills": [
            row("other/tdd", "<o1>", "Tests first.", "current"),
            row("pack/debug", "<c1>", "Tests first.", "current"),
            row("pack/tdd", "<c1>", "Tests first.", "current"),
        ]})
    );

    let (code, mut out) = run(&h, &["load", "pack/tdd", "other/tdd"], &commits);
    assert_eq!(code, 0);
    // The run id is new each time; its shape is the journal's: 26 sortable characters.
    let run_id = out["run"].take();
    assert_eq!(run_id.as_str().map(str::len), Some(26));
    out.as_object_mut().unwrap().remove("run");
    assert_eq!(
        out,
        json!({
            "loaded": [
                {"name": "pack/tdd", "state": "current", "scope": "machine", "commit": "<c1>",
                 "description": "Tests first.", "path": copy("tdd", "pack"), "files": ["SKILL.md"],
                 "text": "\n# tdd\n\nRead the failing test first.\n"},
                {"name": "other/tdd", "state": "current", "scope": "machine", "commit": "<o1>",
                 "description": "Tests first.", "path": copy("tdd", "other"), "files": ["SKILL.md"],
                 "text": "\n# tdd\n\nRead the failing test first.\n"},
            ],
            "journal": "default",
            "next": "follow the text; open another file at path only when it names one",
        })
    );

    let (code, out) = run(&h, &["load", "nope/x"], &commits);
    assert_eq!(code, 3);
    assert_eq!(
        out,
        json!({"error": {
            "kind": "not-registered",
            "message": "nope/x is not registered",
            "next": "registered: other/tdd, pack/debug, pack/tdd",
        }})
    );
}

/// Source: the tech spec's `roj doctor` result fields and its exit code.
#[test]
fn doctor_prints_every_field_for_a_clean_machine_a_problem_a_fix_and_an_error() {
    let h = Home::new();
    let c = pack(&h, "pack", &["debug", "tdd"]);
    let c1 = head(&c);
    let commits = [("c1", c1.as_str())];
    // Nothing of the starter pack is registered. Issue #301: each job's own skill is named.
    let row = |job: &str, own: &str| {
        json!({"job": job, "own": own, "why": "not registered", "stand_in": null,
            "add": format!("roj add {own}")})
    };
    let missing = [
        row("brainstorm", "superpowers/brainstorming"),
        row("plan", "superpowers/writing-plans"),
        row("spec", "addy/spec-driven-development"),
        row("tdd", "superpowers/test-driven-development"),
        row("simplify", "ponytail/ponytail"),
        row("review", "ponytail/ponytail-review"),
        row("verify", "superpowers/verification-before-completion"),
        row("land", "superpowers/finishing-a-development-branch"),
        row("debug", "superpowers/systematic-debugging"),
        row("execute", "superpowers/executing-plans"),
        row("receive-review", "superpowers/receiving-code-review"),
    ];
    let add_all = "roj add superpowers --skill brainstorming --skill executing-plans --skill finishing-a-development-branch --skill receiving-code-review --skill systematic-debugging --skill test-driven-development --skill verification-before-completion --skill writing-plans";
    let base = |errors: Value, warnings: Value, fixed: Value| {
        json!({
            "hosts": [], "config": "<home>/roj-home/config", "data": "<home>/roj-home/data",
            "errors": errors, "warnings": warnings, "fixed": fixed,
            "memory": [{"profile": "default", "store": "local", "remote": null, "last_synced": null}],
        })
    };

    let (code, mut out) = run(&h, &["doctor"], &commits);
    without_machine_facts(&mut out);
    let mut want = base(json!([]), json!([]), json!([]));
    want["missing"] = json!(missing);
    want["next"] = json!(add_all);
    assert_eq!((code, out), (0, want));

    // `debug` and `tdd` are named like their jobs, so those two rows go. Without its files `tdd`
    // is still the job's own, and the repair is its way out.
    let but = |here: &[&str]| -> Vec<Value> {
        let left = missing.iter().cloned();
        left.filter(|m| !here.contains(&m["job"].as_str().unwrap()))
            .collect()
    };
    add(&h, &c);
    std::fs::remove_dir_all(h.work_copy("pack", "tdd")).unwrap();
    let (code, mut out) = run(&h, &["doctor"], &commits);
    without_machine_facts(&mut out);
    let mut want = base(
        json!([]),
        json!(["pack/tdd is missing; way out: roj doctor --fix refetches the locked version"]),
        json!([]),
    );
    let mut without_files = but(&["debug"]);
    without_files[3] = json!({"job": "tdd", "own": "pack/tdd",
        "why": "registered without its files", "stand_in": "pack/debug",
        "add": "roj doctor --fix", "keep": "roj add --prefer tdd=pack/debug"});
    want["missing"] = json!(without_files);
    want["next"] = json!("roj doctor --fix");
    assert_eq!((code, out), (0, want));

    let (code, mut out) = run(&h, &["doctor", "--fix"], &commits);
    without_machine_facts(&mut out);
    let mut want = base(
        json!([]),
        json!([]),
        json!(["pack/tdd restored at <c1:short>"]),
    );
    want["missing"] = json!(but(&["debug", "tdd"]));
    want["next"] = json!(
        add_all
            .replace(" --skill systematic-debugging", "")
            .replace(" --skill test-driven-development", "")
    );
    assert_eq!((code, out), (0, want));

    std::fs::write(h.config().join("roj.toml"), "not [ toml").unwrap();
    let (code, mut out) = run(&h, &["doctor"], &commits);
    without_machine_facts(&mut out);
    let error = out["errors"][0].as_str().unwrap().to_string();
    assert!(
        error.starts_with("<home>/roj-home/config/roj.toml: TOML parse error"),
        "{error}"
    );
    let mut want = base(json!([error]), json!([]), json!([]));
    // An unreadable machine file leaves no profile to describe.
    want["memory"] = json!([]);
    assert_eq!((code, out), (1, want));
}

/// Upstream moves: `tdd` conflicts with the edit made here, `lint` merges with it, `debug`
/// gains a script, `new` is added and `gone` is removed.
fn upstream_moves(h: &Home, c: &Path) {
    let f = |s: &str| h.work_copy("pack", s).join("SKILL.md");
    replace(&f("tdd"), "Read the failing test first.", "Mine.");
    replace(&f("lint"), "# lint", "# lint\n\nMy rule.");
    replace(
        &c.join("skills/tdd/SKILL.md"),
        "Read the failing test first.",
        "Theirs.",
    );
    replace(
        &c.join("skills/lint/SKILL.md"),
        "description: Tests first.",
        "description: Lint first.",
    );
    write(c, "skills/debug/notes.md", "Bisect.\n");
    write(c, "skills/debug/run.sh", "cargo test\n");
    write(c, "skills/new/SKILL.md", &skill_md("new", "New one."));
    std::fs::remove_dir_all(c.join("skills/gone")).unwrap();
    git(c, &["add", "-A"]);
    git(c, &["commit", "-qm", "two"]);
}

/// Source: the tech spec's `roj outdated` result fields; a missing source is one `failed`
/// row and does not hide the others.
#[test]
fn outdated_prints_every_field_of_its_result() {
    let h = Home::new();
    let c = pack(&h, "pack", &["debug", "tdd", "lint", "gone", "same"]);
    let o = pack(&h, "other", &["x"]);
    let c1 = head(&c);
    add(&h, &c);
    add(&h, &o);
    upstream_moves(&h, &c);
    let c2 = head(&c);
    std::fs::remove_dir_all(&o).unwrap();
    let commits = [("c1", c1.as_str()), ("c2", c2.as_str())];

    let (code, out) = run(&h, &["outdated"], &commits);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({
            "outdated": [{
                "source": "pack", "scope": "machine", "upstream": "<c2>",
                "upstream_short": "<c2:short>", "behind": 1,
                "changed": ["skills/debug/notes.md", "skills/debug/run.sh", "skills/gone/SKILL.md",
                            "skills/lint/SKILL.md", "skills/tdd/SKILL.md"],
                "edited_by_you": 2,
            }],
            "current": [],
            "failed": [{
                "source": "other", "kind": "git",
                "message": "fatal: '<home>/other' does not appear to be a git repository",
            }],
            "next": "roj update pack",
        })
    );
    let (code, out) = run(&h, &["outdated", "pack"], &commits);
    assert_eq!((code, out["failed"].clone()), (0, json!([])));
    let (code, out) = run(&h, &["outdated", "solo"], &commits);
    assert_eq!(
        (code, out),
        (
            5,
            json!({"error": {"kind": "not-found", "message": "no source named solo", "next": "roj list"}})
        )
    );
}

/// Source: the tech spec's `roj update` result fields: one skill updates, one merges, one
/// conflicts, one is new, one is gone and one unmanaged copy is skipped; then a resolved
/// conflict, and an undo that sets aside a copy edited after the update.
#[test]
fn update_prints_every_field_of_its_result() {
    let h = Home::new();
    let c = pack(&h, "pack", &["debug", "tdd", "lint", "gone", "same"]);
    let d = pack(&h, "solo", &["one"]);
    let c1 = head(&c);
    add(&h, &c);
    h.roj()
        .args(["add", &path_arg(&d), "--skill", "one", "--yes"])
        .assert()
        .success();
    write(
        &h.data(),
        "store/work/machine/solo/stray/SKILL.md",
        &skill_md("stray", "Stray."),
    );
    upstream_moves(&h, &c);
    let c2 = head(&c);
    let commits = [("c1", c1.as_str()), ("c2", c2.as_str())];

    let (code, out) = run(&h, &["update", "--yes"], &commits);
    assert_eq!(code, 4);
    assert_eq!(
        out,
        json!({
            "updated": ["pack/debug"],
            "merged": [{"skill": "pack/lint", "files": ["SKILL.md"]}],
            "unchanged": ["pack/same", "solo/one"],
            "added": ["pack/new"],
            "changed_upstream": [{"skill": "pack/debug", "files": ["notes.md", "run.sh"]},
                                 {"skill": "pack/lint", "files": ["SKILL.md"]}],
            "resolved": [],
            "conflicts": [{"skill": "pack/tdd",
                "files": [{"path": "SKILL.md", "why": "both sides changed the same lines"}]}],
            "scripts_changed": [{"skill": "pack/debug", "file": "run.sh"}],
            "gone": ["pack/gone"],
            "skipped": [{"skill": "solo/stray", "state": "unmanaged",
                "way_out": "roj add <source> --adopt <path> keeps it, or roj doctor --fix removes it after a backup"}],
            "tools_changed": [],
            "trust": "licence: MIT  scripts: 1  tools: 0  size: 1 KiB",
            "undo": "roj update --undo",
            "next": "roj update pack/tdd --resolve mine, or roj update pack/tdd --resolve theirs",
        })
    );

    let (code, out) = run(
        &h,
        &["update", "pack/tdd", "--resolve", "mine", "--yes"],
        &commits,
    );
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({
            "updated": [], "merged": [{"skill": "pack/tdd", "files": []}], "unchanged": [],
            "added": [], "changed_upstream": [{"skill": "pack/tdd", "files": ["SKILL.md"]}],
            "resolved": [{"skill": "pack/tdd", "files": ["SKILL.md"]}],
            "conflicts": [], "scripts_changed": [], "gone": [], "skipped": [], "tools_changed": [],
            "trust": "licence: MIT  scripts: 0  tools: 0  size: 1 KiB",
            "undo": "roj update --undo", "next": "roj list",
        })
    );

    let (code, out) = run(&h, &["update"], &commits);
    assert_eq!(code, 0);
    assert_eq!(out["trust"], json!(null), "{out}");
    assert_eq!(out["undo"], json!(null));
}

/// Source: the tech spec's `roj update --undo` result fields.
#[test]
fn update_undo_prints_what_it_restored_and_what_it_kept() {
    let h = Home::new();
    let c = pack(&h, "pack", &["tdd"]);
    add(&h, &c);
    replace(
        &c.join("skills/tdd/SKILL.md"),
        "description: Tests first.",
        "description: Later.",
    );
    git(&c, &["commit", "-qam", "two"]);
    h.roj().args(["update", "--yes"]).assert().success();
    let file = h.work_copy("pack", "tdd").join("SKILL.md");
    replace(&file, "# tdd", "# tdd\n\nEdited after.");

    let (code, mut out) = run(&h, &["update", "--undo"], &[]);
    assert_eq!(code, 0);
    let kept = out["kept"][0]["path"].as_str().unwrap().to_string();
    assert!(kept.starts_with("<home>/roj-home/data/undo/"), "{kept}");
    out["kept"][0]["path"] = json!("<kept>");
    assert_eq!(
        out,
        json!({"restored": ["pack/tdd"], "tools_of": [], "kept": [{"skill": "pack/tdd", "path": "<kept>"}],
               "next": "roj list"})
    );
    let (code, out) = run(&h, &["update", "--undo"], &[]);
    assert_eq!(
        (code, out),
        (
            5,
            json!({"error": {"kind": "not-found", "message": "no update to undo", "next": null}})
        )
    );
}

/// Source: the tech spec's `roj remove` and `roj remove --undo` result fields.
#[test]
fn remove_and_its_undo_print_every_field_of_their_result() {
    let h = Home::new();
    let c = pack(&h, "pack", &["debug", "tdd"]);
    add(&h, &c);
    replace(
        &h.work_copy("pack", "tdd").join("SKILL.md"),
        "# tdd",
        "# tdd\n\nMine.",
    );

    let (code, out) = run(&h, &["remove", "pack/debug", "pack/tdd"], &[]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({"removed": ["pack/debug", "pack/tdd"], "tools": [], "edited": true,
               "journal_kept": true, "undo": "roj remove --undo"})
    );
    let (code, out) = run(&h, &["remove", "--undo"], &[]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        json!({"restored": ["pack/debug", "pack/tdd"], "edited": true, "next": "roj list"})
    );
}

/// Source: the tech spec's `roj version` result fields.
#[test]
fn version_prints_the_version_commit_and_target() {
    let h = Home::new();
    let (code, out) = run(&h, &["version"], &[]);
    assert_eq!(code, 0);
    let mut fields: Vec<_> = out.as_object().unwrap().keys().cloned().collect();
    fields.sort();
    assert_eq!(fields, ["commit", "target", "version"]);
    assert_eq!(out["version"], env!("CARGO_PKG_VERSION"));
}
