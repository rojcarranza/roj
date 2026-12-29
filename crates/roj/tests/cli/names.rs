//! Intent: the owner's checks that each known collection resolves by its short name and that
//! `roj try` leaves no registration, plus `roj search` and `roj show` as the tech spec names
//! them (PRD REG-3, REG-7, REG-9). Layer: end to end; GitHub addresses are sent to local
//! repositories with git's url.insteadOf, so the address Roj builds is the one fetched.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::Path;

/// The built-in short names and the repositories the documents name for them.
const KNOWN: [(&str, &str); 8] = [
    ("superpowers", "obra/superpowers"),
    ("addy", "addyosmani/agent-skills"),
    ("matt", "mattpocock/skills"),
    ("kun", "kunchenguid/kun"),
    ("ponytail", "DietrichGebert/ponytail"),
    ("anthropic", "anthropics/skills"),
    ("roj", "rojcarranza/skills"),
    ("awesome-copilot", "github/awesome-copilot"),
];

fn stdout(cmd: &mut assert_cmd::Command, code: i32) -> Value {
    json(&cmd.assert().code(code).get_output().stdout)
}

fn add(h: &Home, c: &Path) {
    h.roj()
        .args(["add", &path_arg(c), "--yes"])
        .assert()
        .success();
}

/// Source: the owner's check "each known collection resolves by short name".
#[test]
fn each_known_short_name_registers_from_its_github_repository() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    for (short, repo) in KNOWN {
        let skill = format!("{short}-skill");
        collection(&gh, &format!("{repo}.git"), &[(skill.as_str(), "Known.")]);
    }
    for (short, repo) in KNOWN {
        let out = stdout(h.roj_github(&gh).args(["add", short, "--yes"]), 0);
        assert_eq!(out["source"], short);
        assert_eq!(out["repo"], repo);
        assert_eq!(out["commit"], head(&gh.join(format!("{repo}.git"))));
        assert_eq!(out["skills"], json!([format!("{short}/{short}-skill")]));
        assert_eq!(out["licence"], "MIT");
    }

    let err = stdout(h.roj().args(["add", "nosuch"]), 2);
    assert_eq!(err["error"]["message"], "cannot tell what nosuch is");
    let next = err["error"]["next"].as_str().unwrap();
    for (short, _) in KNOWN {
        assert!(next.contains(short), "{next}");
    }
}

/// Source: the owner's check "try leaves no registration" (PRD REG-7).
#[test]
fn try_uses_one_skill_once_and_registers_nothing() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    collection(
        &gh,
        "mattpocock/skills.git",
        &[
            ("grill-me", "Ask until the plan is clear."),
            ("tdd", "Tests first."),
        ],
    );
    add(
        &h,
        &collection(h.dir.path(), "pack", &[("debug", "Bisect.")]),
    );
    let config = snapshot(&h.config());
    let store = snapshot(&h.data().join("store"));
    let listed = h.roj().arg("list").output().unwrap().stdout;

    let out = stdout(h.roj_github(&gh).args(["try", "matt/grill-me"]), 0);
    assert_eq!(out["name"], "matt/grill-me");
    assert_eq!(out["repo"], "mattpocock/skills");
    assert_eq!(out["description"], "Ask until the plan is clear.");
    assert_eq!(out["files"], json!(["SKILL.md"]));
    assert_eq!(out["recorded"], "nothing");
    let path = out["path"].as_str().unwrap();
    assert!(path.contains("/roj-home/data/try/"), "{path}");
    assert_eq!(
        std::fs::read_to_string(Path::new(path).join("SKILL.md")).unwrap(),
        skill_md("grill-me", "Ask until the plan is clear.")
    );

    let err = stdout(h.roj_github(&gh).args(["try", "matt/nope"]), 5);
    assert_eq!(err["error"]["message"], "matt has no skill named nope");
    assert_eq!(err["error"]["next"], "skills there include: grill-me, tdd");
    // The failed try leaves no folder; only the first try's is there.
    assert_eq!(std::fs::read_dir(h.data().join("try")).unwrap().count(), 1);

    assert_unchanged(&config, &snapshot(&h.config()));
    assert_unchanged(&store, &snapshot(&h.data().join("store")));
    assert_eq!(h.roj().arg("list").output().unwrap().stdout, listed);
}

/// Source: the tech spec's `roj search`: registered skills by text, `--known` adds the
/// built-in index, `--tools` the tools; a word in the name counts 1, in the text 0.6.
#[test]
fn search_ranks_registered_skills_known_collections_and_tools() {
    let h = Home::new();
    add(
        &h,
        &collection(
            h.dir.path(),
            "pack",
            &[
                ("test-driven-development", "Write the failing test first."),
                ("debug", "Find the root cause."),
            ],
        ),
    );
    h.roj()
        .args([
            "tool",
            "add",
            "lavish-axi",
            "--use",
            "review a plan on a page",
        ])
        .assert()
        .success();

    let out = stdout(h.roj().args(["search", "test", "first"]), 0);
    assert_eq!(
        out,
        json!({
            "text": "test first",
            "matches": [{
                "name": "pack/test-driven-development", "kind": "skill", "source": "pack",
                "registered": true, "state": "current", "score": 0.8,
                "about": "Write the failing test first.",
            }],
            "next": "roj show pack/test-driven-development",
        })
    );

    let out = stdout(h.roj().args(["search", "ponytail", "--known"]), 0);
    let m = &out["matches"];
    assert_eq!(m.as_array().unwrap().len(), 1, "{out}");
    assert_eq!(
        (&m[0]["name"], &m[0]["kind"], &m[0]["source"]),
        (
            &json!("ponytail"),
            &json!("collection"),
            &json!("DietrichGebert/ponytail")
        )
    );
    assert_eq!(
        (&m[0]["registered"], &m[0]["score"]),
        (&json!(false), &json!(1.0))
    );
    assert_eq!(out["next"], "roj add ponytail");

    let out = stdout(h.roj().args(["search", "review"]), 0);
    assert_eq!(out["matches"], json!([]));
    let out = stdout(h.roj().args(["search", "review", "--tools"]), 0);
    assert_eq!(
        out["matches"],
        json!([{
            "name": "lavish-axi", "kind": "tool", "source": null, "registered": true,
            "state": null, "score": 0.6, "about": "review a plan on a page",
        }])
    );

    let err = stdout(h.roj().args(["search", "--", "--"]), 2);
    assert_eq!(err["error"]["message"], "say what to search for");
}

/// Source: the tech spec's `roj show`: source, commit, licence, scripts, tools, requires,
/// state, job, what names it and whether it leans on the host's skill loader.
#[test]
fn show_prints_a_skill_and_a_tool_in_detail() {
    let h = Home::new();
    let c = collection(
        h.dir.path(),
        "pack",
        &[("debug", "Bisect."), ("tdd", "Tests first.")],
    );
    write(
        &c,
        "skills/debug/SKILL.md",
        "---\nname: debug\ndescription: Bisect.\n---\n\nWrite a failing test with pack/tdd first.\nLoad helpers with the Skill tool.\n",
    );
    write(&c, "skills/debug/scripts/run.sh", "cargo test\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "debug"]);
    add(&h, &c);
    write(
        &h.config(),
        "playbooks/review.toml",
        "steps = [\"pack/debug\"]\n",
    );

    let out = stdout(h.roj().args(["show", "pack/debug", "--files"]), 0);
    let mut fields = out.as_object().unwrap().clone();
    let named = fields.remove("named_by").unwrap();
    let path = fields.remove("path").unwrap();
    let copied = fields.remove("copied").unwrap();
    let copied = copied.as_str().unwrap();
    assert!(
        copied.len() == 10
            && copied.char_indices().all(|(i, c)| if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }),
        "the day of the copy: {copied}"
    );
    assert_eq!(named.as_array().unwrap().len(), 1);
    assert!(
        named[0]
            .as_str()
            .unwrap()
            .ends_with("/roj-home/config/playbooks/review.toml (playbook review)"),
        "{named}"
    );
    assert!(
        path.as_str()
            .unwrap()
            .ends_with("/roj-home/data/store/work/machine/pack/debug")
    );
    assert_eq!(
        Value::Object(fields),
        json!({
            "name": "pack/debug", "kind": "skill", "scope": "machine", "source": "pack",
            "repo": path_arg(&c.canonicalize().unwrap()).trim_start_matches("//?/"),
            "commit": head(&c), "state": "current", "licence": "MIT",
            "scripts": ["scripts/run.sh"], "tools": [], "requires": ["pack/tdd"],
            "job": "debug", "host_loader": true, "description": "Bisect.",
            "files": ["SKILL.md", "scripts/run.sh"], "next": "roj load pack/debug",
        })
    );

    let bin = h.dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    h.roj()
        .args([
            "tool",
            "add",
            "lavish-axi",
            "--use",
            "review a plan on a page",
        ])
        .args(["--install", "npm install -g lavish-axi"])
        .assert()
        .success();
    let out = stdout(
        h.roj()
            .env("PATH", path_with_git(&bin))
            .args(["show", "lavish-axi"]),
        0,
    );
    assert_eq!(
        out,
        json!({
            "name": "lavish-axi", "kind": "program", "scope": "machine", "source": null,
            "commit": null, "use": "review a plan on a page", "outside": false,
            "install": "npm install -g lavish-axi", "program": "lavish-axi", "found": null,
            "run": [], "script": null, "stored": true, "version": null, "allowed": null,
            "allowed_at": null, "script_lines": null, "next": "npm install -g lavish-axi",
        })
    );

    let err = stdout(h.roj().args(["show", "pack/nope"]), 5);
    assert_eq!(err["error"]["message"], "no skill or tool named pack/nope");
    assert_eq!(err["error"]["next"], "registered: pack/debug, pack/tdd");
}
