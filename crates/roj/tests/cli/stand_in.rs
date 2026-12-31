//! Intent: issue #301: where a playbook's step, or a collection the request names, has no
//! registered skill of its own, `roj route` and `roj doctor` say so in the lines an agent reads
//! and name the command that adds it, so nobody takes a stand-in for the real skill.
//! Layer: end to end, because the promise is what the agent and the person are shown and that
//! the command shown works. GitHub is a local folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::route::starter_pack;
use super::support::*;
use serde_json::{Value, json};
use std::path::PathBuf;

const KINDS: [&str; 6] = ["idea", "feature", "bug", "refactor", "review", "feedback"];

/// The starter pack's collections on the local GitHub, each under the address Roj knows it by.
struct Computer {
    h: Home,
    github: PathBuf,
    dir: PathBuf,
}

impl Computer {
    fn with(registered: &[&str]) -> Computer {
        let h = Home::new();
        let github = h.dir.path().join("github");
        for (source, skills) in starter_pack() {
            let folder = match source {
                "superpowers" => "obra/superpowers.git",
                "addy" => "addyosmani/agent-skills.git",
                _ => "DietrichGebert/ponytail.git",
            };
            collection(&github, folder, &skills);
        }
        let matt = [
            (
                "grill-me",
                "A relentless interview to sharpen a plan or design.",
            ),
            ("retro", "\"Conduct a retrospective on a coding session.\""),
        ];
        collection(&github, "mattpocock/skills.git", &matt);
        let dir = project(&h, "app");
        let computer = Computer { h, github, dir };
        for source in registered {
            computer.run(&format!("roj add {source} --yes"));
        }
        computer
    }

    /// What `roj starter` leaves when the question about superpowers gets a no.
    fn without_superpowers() -> Computer {
        Computer::with(&[
            "addy",
            "matt",
            "ponytail/ponytail",
            "ponytail/ponytail-review",
        ])
    }

    /// What `roj starter` left before the pack had Ponytail's coding skill (issue #300).
    fn with_the_pack_of_nineteen() -> Computer {
        Computer::with(&["superpowers", "addy", "matt", "ponytail/ponytail-review"])
    }

    fn with_the_whole_pack() -> Computer {
        Computer::with(&[
            "superpowers",
            "addy",
            "matt",
            "ponytail/ponytail",
            "ponytail/ponytail-review",
        ])
    }

    fn roj(&self) -> assert_cmd::Command {
        let mut cmd = self.h.roj_github(&self.github);
        cmd.current_dir(&self.dir);
        cmd
    }

    /// Runs a command as Roj printed it.
    fn run(&self, line: &str) -> Value {
        let words = line.strip_prefix("roj ").unwrap().split(' ');
        ok_json(self.roj().args(words))
    }

    fn route(&self, kind: &str, need: &str) -> Value {
        ok_json(self.roj().args(["route", "--kind", kind, need]))
    }

    fn lines(&self, format: &str, args: &[&str]) -> Vec<String> {
        let out = self
            .roj()
            .env("ROJ_FORMAT", format)
            .args(args)
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        text.lines().map(str::to_string).collect()
    }
}

fn has(lines: &[String], line: &str) {
    assert!(lines.iter().any(|l| l == line), "{line}\n{lines:#?}");
}

fn jobs(missing: &Value) -> Vec<&str> {
    let all = missing.as_array().unwrap().iter();
    all.map(|m| m["job"].as_str().unwrap()).collect()
}

/// Source: issue #301, "says which skill is missing, what stands in, if anything, and the command
/// that adds it".
#[test]
fn a_step_with_no_skill_of_its_own_says_what_stands_in_and_what_adds_it() {
    let c = Computer::without_superpowers();
    let bug = ["route", "--kind", "bug", "the order total is wrong"];
    let agent = c.lines("agent", &bug);
    has(&agent, "  1 debug  no skill registered");
    has(&agent, "  2 tdd  addy/spec-driven-development  stand-in");
    has(
        &agent,
        "missing[3]: tell the user in your plan, or in your final answer to a small job",
    );
    has(
        &agent,
        "  job debug: superpowers/systematic-debugging is not registered and nothing stands in; to get it: roj add superpowers/systematic-debugging",
    );
    has(
        &agent,
        "  job tdd: superpowers/test-driven-development is not registered, so addy/spec-driven-development stands in; to get it: roj add superpowers/test-driven-development; or to keep the stand-in: roj add --prefer tdd=addy/spec-driven-development",
    );

    let idea = c.route("idea", "brainstorm how to show overdue invoices");
    assert_eq!(jobs(&idea["missing"]), ["brainstorm", "plan"], "{idea}");
    // Which skill has the closest words is the text match's to say; the notice names that one.
    let loaded = idea["playbook"]["steps"][0]["skill"].as_str().unwrap();
    assert_eq!(
        idea["missing"][0],
        json!({
            "job": "brainstorm", "own": "superpowers/brainstorming", "why": "not registered",
            "stand_in": loaded,
            "add": "roj add superpowers/brainstorming",
            "keep": format!("roj add --prefer brainstorm={loaded}"),
        })
    );

    let text = c.lines("text", &bug).join("\n");
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in [
        "addy/spec-driven-development stand-in",
        "superpowers/systematic-debugging is not registered and nothing stands in",
    ] {
        assert!(words.contains(part), "{part}\n{text}");
    }
}

/// Source: issue #301, "`next:` says it before it sends the agent to a stand-in": an agent takes
/// the last line as its order.
#[test]
fn the_next_line_says_it_before_a_stand_in_is_loaded() {
    let c = Computer::without_superpowers();
    let bug = c.route("bug", "the order total is wrong");
    let next = bug["next"].as_str().unwrap();
    assert!(
        next.starts_with(
            "tell the user in your plan, or in your final answer to a small job: addy/spec-driven-development stands in for superpowers/test-driven-development, which is not registered (to get it: roj add superpowers/test-driven-development); then small job in this project"
        ),
        "{next}"
    );
    let idea = c.route("idea", "brainstorm how to show overdue invoices");
    let loaded = idea["playbook"]["steps"][0]["skill"].as_str().unwrap();
    assert_eq!(
        idea["next"],
        format!(
            "tell the user in your plan, or in your final answer to a small job: {loaded} stands in for superpowers/brainstorming, which is not registered (to get it: roj add superpowers/brainstorming); then roj load {loaded}"
        )
    );
    // The review step has its own skill, and it is the one loaded.
    let review = c.route("review", "review my last commit");
    assert_eq!(review["next"], "roj load ponytail/ponytail-review");
}

/// Source: issue #301, "a collection the request names, of which nothing or only a part is
/// registered, is said with the command that adds it".
#[test]
fn a_named_collection_that_is_not_all_here_is_said_with_the_command_that_adds_it() {
    let c = Computer::with_the_pack_of_nineteen();
    let need = "use ponytail to add a discount field";
    let out = c.route("feature", need);
    assert_eq!(
        out["missing_collections"],
        json!([{"collection": "ponytail", "registered": ["ponytail-review"], "add": "roj add ponytail"}])
    );
    let agent = c.lines("agent", &["route", "--kind", "feature", need]);
    has(
        &agent,
        "missing[2]: tell the user in your plan, or in your final answer to a small job",
    );
    has(
        &agent,
        "  collection ponytail: the request names it, and only this of it is registered: ponytail-review; to get it: roj add ponytail",
    );
    let next = agent.last().unwrap();
    assert!(
        next.starts_with(
            "next: tell the user in your plan, or in your final answer to a small job: the request names ponytail, and only this of it is registered: ponytail-review (to get it: roj add ponytail); then small job"
        ),
        "{next}"
    );
    assert_eq!(jobs(&out["missing"]), ["simplify"], "{out}");
    assert_eq!(out["missing"][0]["add"], "roj add ponytail/ponytail");
    let none = c.route("feature", "add a discount field using awesome-copilot");
    assert_eq!(none["missing_collections"][0]["registered"], json!([]));
    assert_eq!(
        none["missing_collections"][0]["add"],
        "roj add awesome-copilot"
    );

    // The collection already does the work: its skill is the one loaded or the one named.
    for (kind, need) in [
        ("review", "use ponytail to review my last commit"),
        ("feature", "use superpowers to add a discount field"),
        ("other", "use ponytail-review on the ponytail change"),
    ] {
        let out = c.route(kind, need);
        assert_eq!(out.get("missing_collections"), None, "{need}: {out}");
    }

    // With the collection's own skill registered nothing is missing, whatever the plan loads.
    c.run("roj add ponytail/ponytail --yes");
    let out = c.route("feature", need);
    assert_eq!(out["named"], json!(["ponytail/ponytail"]));
    assert_eq!(out.get("missing_collections"), None, "{out}");
    for (kind, need) in [
        ("feature", "add a discount field with ponytail"),
        ("refactor", "tidy the order form with ponytail"),
        ("other", "ponytail: implement CSV export"),
    ] {
        let out = c.route(kind, need);
        assert_eq!(out.get("named"), None, "{need}: {out}");
        assert_eq!(out.get("missing_collections"), None, "{need}: {out}");
    }
}

/// Source: issue #301, "`roj doctor` lists the same jobs among its problems", and the tech spec,
/// chapter 4: a job with no registered skill is reported by `roj doctor`.
#[test]
fn doctor_lists_the_same_jobs_among_its_problems() {
    let c = Computer::without_superpowers();
    let doctor = c.run("roj doctor");
    let missing = &doctor["missing"];
    let mut routed: Vec<Value> = Vec::new();
    for kind in KINDS {
        let out = c.route(kind, "work on the order form");
        let of_kind = out["missing"].as_array();
        for m in of_kind.into_iter().flatten() {
            if !routed.contains(m) {
                routed.push(m.clone());
            }
        }
    }
    let mut listed = missing.as_array().unwrap().clone();
    let by_job = |a: &Value, b: &Value| a["job"].as_str().cmp(&b["job"].as_str());
    listed.sort_by(by_job);
    routed.sort_by(by_job);
    assert_eq!(listed, routed);
    assert_eq!(
        jobs(missing),
        [
            "brainstorm",
            "plan",
            "tdd",
            "verify",
            "land",
            "debug",
            "execute",
            "receive-review"
        ]
    );
    let next = "roj add superpowers --skill brainstorming --skill executing-plans --skill finishing-a-development-branch --skill receiving-code-review --skill systematic-debugging --skill test-driven-development --skill verification-before-completion --skill writing-plans";
    assert_eq!(doctor["next"], next);

    let agent = c.lines("agent", &["doctor"]);
    has(&agent, "problems[8]:");
    has(
        &agent,
        "  job verify: superpowers/verification-before-completion is not registered and nothing stands in; to get it: roj add superpowers/verification-before-completion",
    );
    let text = c.lines("text", &["doctor"]).join("\n");
    assert!(text.contains("8 warnings found"), "{text}");

    c.run(&format!("{next} --yes"));
    let doctor = c.run("roj doctor");
    assert_eq!(doctor.get("missing"), None, "{doctor}");
}

/// Source: issue #301, "`roj doctor` lists the same jobs": with a playbook no command can read it
/// cannot tell, so it names the file and still says everything else.
#[test]
fn a_playbook_that_cannot_be_read_is_an_error_and_does_not_stop_doctor() {
    let c = Computer::without_superpowers();
    write(
        &c.h.config(),
        "playbooks/ship.toml",
        "name = \"ship\"\n[[step",
    );
    let ran = c.roj().arg("doctor").output().unwrap();
    assert_eq!(ran.status.code(), Some(1), "{ran:?}");
    let out = json(&ran.stdout);
    let error = out["errors"][0].as_str().unwrap();
    assert!(error.contains("playbooks/ship.toml"), "{error}");
    assert_eq!(out["followed"], Value::Null);
    assert_eq!(out["memory"][0]["profile"], "default");
}

/// Source: issue #301, "the commands named do end the notice".
#[test]
fn the_commands_named_end_the_notice() {
    let c = Computer::without_superpowers();
    let need = "work on the order form";
    let feature = c.route("feature", need);
    assert_eq!(
        jobs(&feature["missing"]),
        ["plan", "tdd", "verify", "land"],
        "{feature}"
    );
    // One stand-in is kept, and the others get their own skill.
    for m in feature["missing"].as_array().unwrap() {
        let how = if m["job"] == "land" { "keep" } else { "add" };
        c.run(m[how].as_str().unwrap());
    }
    let feature = c.route("feature", need);
    assert_eq!(feature.get("missing"), None, "{feature}");
    let land = &feature["playbook"]["steps"][6];
    assert_eq!(land["skill"], "addy/git-workflow-and-versioning");
    assert_eq!(land["why"], "preferred");
}

/// Source: issue #301, "with every skill of the starter pack registered nothing is added to the
/// answer".
#[test]
fn with_a_skill_for_every_job_nothing_is_said() {
    let c = Computer::with_the_whole_pack();
    for kind in KINDS {
        let need = "work on the order form";
        for format in ["agent", "text"] {
            let lines = c.lines(format, &["route", "--kind", kind, need]).join("\n");
            for word in ["missing", "stand-in", "Missing", "tell the user"] {
                assert!(!lines.contains(word), "{kind}, {word}: {lines}");
            }
        }
    }
    has(&c.lines("agent", &["doctor"]), "problems[0]:");
}
