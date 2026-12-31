//! Intent: the commands the `roj` skill tells an agent to run exist, take the flags the skill
//! uses, and walk a request through route, plan, load, run, check and record in direct,
//! playbook and crew modes, and an idea through questions, approaches, a saved design and a
//! plan changed by page notes (brief: "recorded sessions ... show route, plan, load, run,
//! check and record in all three modes"; "an idea session shows ... a saved design and a plan
//! changed by page notes"; "stays under 150 lines"; and the plan to shorten it, "the main text
//! stays under 9,000 bytes").
//! Layer: end to end with a scripted stand-in for the host model: it runs exactly the commands
//! the skill names, so the program's side of every step is real and the model's is not.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Source: PRD ORC-5, "under 150 lines and under 9,000 bytes": an agent sends the whole text again
/// with every request of the chat. Setup adds lines of its own, so the file it writes is measured,
/// with the program at a common place instead of this build's folder.
#[test]
fn the_skill_stays_under_150_lines_and_9000_bytes() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join(".claude")).unwrap();
    ok_json(h.roj().arg("setup"));
    let written = h.dir.path().join(".claude/skills/roj/SKILL.md");
    let text = std::fs::read_to_string(written).unwrap();
    let (_, rest) = text.split_once("program on this machine: `").unwrap();
    let (program, _) = rest.split_once('`').unwrap();
    let text = text.replace(program, r"C:\Users\firstname.lastname\.local\bin\roj.exe");
    let lines = text.lines().count();
    assert!(lines < 150, "{lines} lines");
    assert!(text.len() < 9_000, "{} bytes", text.len());
}

/// Every `roj ...` the skill writes inside backticks or a code block, as words.
fn commands_in(skill: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut fenced = false;
    for line in skill.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let spans: Vec<&str> = if fenced {
            vec![line]
        } else {
            line.split('`').skip(1).step_by(2).collect()
        };
        for span in spans {
            for (at, _) in span.match_indices("roj ") {
                let before_ok = at == 0 || span[..at].ends_with([' ', '|']);
                if !before_ok {
                    continue;
                }
                let mut words: Vec<String> = span[at..]
                    .split_whitespace()
                    .take_while(|w| !matches!(*w, "|" | "&&"))
                    .map(|w| w.trim_matches(['"', '.', ',', ';', '[', ']']).to_string())
                    .collect();
                if words.get(1).is_some_and(|w| w == "run") {
                    // Every flag of `roj run` takes a value; what follows the tool's name is the
                    // tool's own.
                    let mut tool = 2;
                    while words.get(tool).is_some_and(|w| w.starts_with("--")) {
                        tool += 2;
                    }
                    words.truncate(tool + 1);
                }
                if words.len() > 1 {
                    out.push(words);
                }
            }
        }
    }
    out
}

/// Source: the brief's "the skill ... runs direct, playbook and crew modes": a skill that names a
/// command or flag the program lacks would fail every real run, so each is looked up in `--help`.
/// The files beside the skill and the two agents' files name commands in the same way.
#[test]
fn every_command_and_flag_the_skill_names_exists_in_the_program() {
    let h = Home::new();
    let texts = ["skills/roj", "agents"].map(|folder| {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../roj-core/embedded")
            .join(folder);
        std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect::<String>()
    });
    let found = commands_in(&texts.concat());
    // Each stands in one text only: the skill, a file beside it and an agent's file.
    for known in [
        ["load", "--mode", "direct"],
        ["handoff", "begin", "--need"],
        ["load", "--mode", "crew"],
    ] {
        assert!(
            found
                .iter()
                .any(|words| known.iter().all(|w| words.iter().any(|x| x == w))),
            "the extraction missed {known:?}"
        );
    }
    for words in found {
        let mut help_args: Vec<&str> = vec![words[1].as_str()];
        if matches!(
            words[1].as_str(),
            "ledger" | "tool" | "handoff" | "wiki" | "ticket"
        ) && words.len() > 2
            && !words[2].starts_with('-')
            && !words[2].starts_with('<')
        {
            help_args.push(words[2].as_str());
        }
        let out = h
            .roj()
            .env("ROJ_FORMAT", "text")
            .args(&help_args)
            .arg("--help")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "roj {} is not a command: {}",
            help_args.join(" "),
            words.join(" ")
        );
        let help = String::from_utf8_lossy(&out.stdout);
        for flag in words.iter().filter(|w| w.starts_with("--")) {
            let flag = flag.split('=').next().unwrap();
            assert!(
                help.contains(flag),
                "roj {} has no {flag}",
                help_args.join(" ")
            );
        }
    }
}

struct Session {
    h: Home,
    dir: PathBuf,
}

fn session() -> Session {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let lean = "The smallest change that fully solves the task. Use on any coding task";
    register(
        &h,
        &collection(h.dir.path(), "ponytail", &[("ponytail", lean)]),
    );
    let dir = project_with_checks(
        &h,
        "app",
        &[("format", "git --version"), ("test", "git --version")],
    );
    Session { h, dir }
}

impl Session {
    fn roj(&self, args: &[&str]) -> Value {
        ok_json(roj_in(&self.h, &self.dir, "work").args(args))
    }

    fn ledger(&self, args: &[&str]) -> Value {
        let mut all = vec!["ledger"];
        all.extend(args);
        self.roj(&all)
    }

    /// Route a need, as the skill's first step does, and return the plan JSON the skill would
    /// write from the playbook's steps, with every `crew` step marked as asked.
    fn plan_from_route(&self, need: &str, kind: &str, crew: bool) -> (Value, String) {
        let route = self.roj(&["route", "--kind", kind, "--host", "claude-code", need]);
        let steps: Vec<Value> = route["playbook"]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["optional"] != true)
            .map(|s| {
                if s["gate"] == "evidence" {
                    serde_json::json!({"job": s["job"], "checks": ["format", "test"]})
                } else {
                    serde_json::json!({"job": s["job"], "skill": s["skill"], "crew": crew && s["crew"] == true})
                }
            })
            .collect();
        let plan = serde_json::json!({"mode": if crew {"crew"} else {"playbook"}, "touches": ["src"], "steps": steps});
        (route, plan.to_string())
    }

    /// Run every step the way the skill does and finish with the checks and the record.
    fn run_all(&self, id: &str, kind: &str, mode: &str, playbook: &str) -> Value {
        self.ledger(&["approve", id]);
        self.ledger(&["state", id, "--to", "running"]);
        let shown = self.ledger(&["show", id]);
        for step in shown["steps"].as_array().unwrap() {
            let n = step["n"].to_string();
            if step["target"].as_str().unwrap().starts_with("checks:") {
                continue;
            }
            self.ledger(&["step", id, &n, "--state", "running"]);
            let skill = step["target"].as_str().unwrap();
            let args = vec![
                "load",
                skill,
                "--need",
                "n",
                "--kind",
                kind,
                "--playbook",
                playbook,
                "--mode",
                mode,
                "--host",
                "claude-code",
                "--run",
                id,
            ];
            let loaded = self.roj(&args);
            assert_eq!(loaded["run"], id, "the ledger id is the run id");
            assert!(
                loaded["loaded"][0]["path"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!("/{}", skill.rsplit('/').next().unwrap()))
            );
            self.ledger(&["step", id, &n, "--state", "done", "--proof", "followed it"]);
        }
        self.ledger(&["state", id, "--to", "checking"]);
        let run = id.to_string();
        let out = roj_in(&self.h, &self.dir, "work")
            .args(["check", "--run", id])
            .output()
            .unwrap();
        let checked = json(&out.stdout);
        if checked["result"] == "passed" {
            self.roj(&[
                "done",
                "--run",
                &run,
                "--outcome",
                "done",
                "--note",
                "checks passed",
            ]);
        } else {
            self.roj(&[
                "done",
                "--run",
                &run,
                "--outcome",
                "dropped",
                "--note",
                "a check failed",
            ]);
        }
        serde_json::json!({"run": run, "check": checked})
    }

    fn journal_line(&self, run: &str) -> Value {
        let file = self.h.data().join("journal").join("work.jsonl");
        journal_lines(&file)
            .into_iter()
            .rev()
            .find(|l| l["id"] == run)
            .unwrap()
    }
}

/// Source: the brief, "recorded sessions ... route, plan, load, run, check and record" in playbook mode.
#[test]
fn a_playbook_session_routes_plans_loads_runs_checks_and_records() {
    let s = session();
    let (route, plan) = s.plan_from_route("the login test fails with a bug", "bug", false);
    assert_eq!(route["playbook"]["name"], "bug");
    assert_eq!(
        route["ask"], "chains",
        "route says when Roj waits, so direct mode can read it"
    );
    let id = ledger_new(&s.h, &s.dir, "bug", "the login test fails", &plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let end = s.run_all(&id, "bug", "playbook", "bug");
    assert_eq!(end["check"]["result"], "passed");

    let shown = s.ledger(&["show", &id]);
    assert_eq!(shown["state"], "done");
    assert!(
        shown["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|st| st["state"] == "done")
    );
    let line = s.journal_line(end["run"].as_str().unwrap());
    assert_eq!(line["outcome"], "done");
    assert_eq!(line["mode"], "playbook");
    assert_eq!(line["playbook"], "bug");
    assert_eq!(
        line["skills"],
        serde_json::json!([
            "pack/systematic-debugging",
            "pack/test-driven-development",
            "ponytail/ponytail"
        ])
    );
}

/// Source: issue #303, "a review request goes from the plan to the review skill with no failed
/// step". An agent plans from the printed lines, so this plan takes its checks from them, in the
/// form the skill's step 2 shows: `verify  checks: test` is `{"job":"verify","checks":["test"]}`.
#[test]
fn a_review_goes_from_the_printed_plan_through_roj_check_to_the_review_skill() {
    let s = session();
    let need = "review my uncommitted changes before I merge";
    let printed = roj_in(&s.h, &s.dir, "work")
        .env("ROJ_FORMAT", "agent")
        .args(["route", "--kind", "review", need])
        .output()
        .unwrap();
    let printed = String::from_utf8(printed.stdout).unwrap();
    let step = printed
        .lines()
        .find_map(|l| l.strip_prefix("  1 checks  checks: "));
    assert!(step.is_some(), "it names no checks: {printed}");
    let step = step.unwrap();
    let (names, how) = step.split_once(" (").unwrap();
    assert!(how.contains("roj check"), "{step}");
    let names: Vec<&str> = names.split(", ").collect();
    let plan = serde_json::json!({"steps": [
        {"job": "checks", "checks": names},
        {"job": "review", "skill": "pack/requesting-code-review"}]});
    let made = ledger_new(&s.h, &s.dir, "review", need, &plan.to_string());
    let id = made["id"].as_str().unwrap();

    s.ledger(&["approve", id, "--rev", "1"]);
    s.ledger(&["state", id, "--to", "running"]);
    s.ledger(&["step", id, "1", "--state", "running"]);
    assert_eq!(s.roj(&["check", "--run", id])["result"], "passed");
    let at_review = s.ledger(&["step", id, "2", "--state", "running"]);
    assert_eq!(at_review["steps"][0]["state"], "done");
    let loaded = s.roj(&["load", "pack/requesting-code-review", "--run", id]);
    assert_eq!(loaded["run"], id);
}

/// Source: the same brief line, crew mode: a subagent reads its step and the words from the ledger.
#[test]
fn a_crew_session_hands_each_step_to_a_subagent_that_reads_the_ledger_first() {
    let s = session();
    let (_, plan) = s.plan_from_route("add a feature to export reports", "feature", true);
    let id = ledger_new(&s.h, &s.dir, "feature", "export reports as CSV", &plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    // What the crew agent file tells a subagent to run first.
    let seen = s.ledger(&["show", &id]);
    assert_eq!(seen["words"], "export reports as CSV");
    assert_eq!(seen["mode"], "crew");
    assert!(
        seen["steps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|st| st["crew"] == true)
    );
    let end = s.run_all(&id, "feature", "crew", "feature");
    assert_eq!(end["check"]["result"], "passed");
    assert_eq!(s.journal_line(end["run"].as_str().unwrap())["mode"], "crew");
    assert_eq!(s.ledger(&["show", &id])["state"], "done");
}

/// Source: the same brief line, direct mode: one skill that stays in the project writes no ledger.
#[test]
fn a_direct_session_loads_one_skill_and_records_without_a_ledger() {
    let s = session();
    let route = s.roj(&[
        "route",
        "--kind",
        "review",
        "review my changes before I merge",
    ]);
    let skill = route["candidates"][0]["name"].as_str().unwrap().to_string();
    let loaded = s.roj(&[
        "load", &skill, "--need", "review", "--kind", "review", "--mode", "direct",
    ]);
    let run = loaded["run"].as_str().unwrap();
    s.roj(&[
        "done",
        "--run",
        run,
        "--outcome",
        "done",
        "--note",
        "no findings",
    ]);
    assert_eq!(s.journal_line(run)["mode"], "direct");
    assert_eq!(s.journal_line(run)["outcome"], "done");
    assert!(
        !s.h.data().join("ledgers").exists(),
        "a direct run writes no ledger"
    );
}

/// Source: the brief, "a failed check stops a run".
#[test]
fn a_failed_check_in_a_session_stops_the_run_and_the_record_says_dropped() {
    let s = session();
    write(
        &s.dir,
        "roj.toml",
        "version = 1\n[checks]\nformat = \"git --version\"\ntest = \"git rev-parse --verify no-such-ref\"\n",
    );
    let (_, plan) = s.plan_from_route("the login test fails with a bug", "bug", false);
    let id = ledger_new(&s.h, &s.dir, "bug", "n", &plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let end = s.run_all(&id, "bug", "playbook", "bug");
    assert_eq!(end["check"]["result"], "failed");
    assert_eq!(s.ledger(&["show", &id])["state"], "stopped");
    assert_eq!(
        s.journal_line(end["run"].as_str().unwrap())["outcome"],
        "dropped"
    );
    let (code, _) =
        fails(roj_in(&s.h, &s.dir, "work").args(["ledger", "state", &id, "--to", "done"]));
    assert_eq!(code, 3);
}

/// Source: the brief, "an idea session shows questions, approaches, a saved design and a plan
/// changed by page notes": the questions and approaches are the agent's talk; the design, the
/// page and the changed plan are the program's, and the plan step reads the saved design.
#[test]
fn an_idea_session_saves_the_design_and_changes_the_plan_from_page_notes() {
    let s = session();
    let route = s.roj(&[
        "route",
        "--kind",
        "idea",
        "explore an idea before building anything",
    ]);
    assert_eq!(route["playbook"]["name"], "idea");
    assert_eq!(route["playbook"]["steps"][0]["job"], "brainstorm");
    assert_eq!(route["playbook"]["steps"][0]["skill"], "pack/brainstorming");
    let plan = r#"{"mode":"playbook","steps":[{"job":"brainstorm","skill":"pack/brainstorming"},{"job":"plan","skill":"pack/writing-plans"}]}"#;
    let id = ledger_new(
        &s.h,
        &s.dir,
        "idea",
        "a weekly digest of what the team shipped",
        plan,
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    s.ledger(&["approve", &id]);
    s.ledger(&["state", &id, "--to", "running"]);
    s.ledger(&["step", &id, "1", "--state", "running"]);
    s.roj(&[
        "load",
        "pack/brainstorming",
        "--run",
        &id,
        "--need",
        "a weekly digest",
        "--kind",
        "idea",
        "--playbook",
        "idea",
    ]);
    // One question at a time and three approaches happen in the chat; the design is what is saved.
    let design = "## Approaches\n1 a CI script that posts merged titles\n2 an agent summary\n3 a grouped page\n\nPicked 1. Smallest first version: titles only.\n";
    write(&s.dir, "design.md", design);
    s.ledger(&["design", &id, "--file", "design.md"]);
    s.ledger(&[
        "step",
        &id,
        "1",
        "--state",
        "done",
        "--proof",
        "design saved",
    ]);
    let at_plan = s.ledger(&["show", &id]);
    assert_eq!(at_plan["design"], design);
    assert_eq!(
        at_plan["next_step"], 2,
        "the plan step is next and reads the design"
    );

    // The plan step drafts the build plan and the user asks for a page.
    let draft = r#"{"mode":"playbook","steps":[{"job":"brainstorm","skill":"pack/brainstorming"},{"job":"plan","skill":"pack/writing-plans"},
      {"job":"tdd","skill":"pack/test-driven-development"},{"job":"post","skill":"pack/requesting-code-review"}]}"#;
    ok_json(
        roj_in(&s.h, &s.dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(draft),
    );
    let page1 =
        std::fs::read_to_string(s.ledger(&["page", &id])["path"].as_str().unwrap()).unwrap();
    assert!(
        page1.contains("Smallest first version: titles only.") && page1.contains("<td>post</td>")
    );

    // A note on step 4 comes back from the review tool: "reuse the existing CI job".
    let changed = draft.replace(
        r#"{"job":"post","skill":"pack/requesting-code-review"}"#,
        r#"{"job":"reuse-ci","skill":"pack/refactoring"}"#,
    );
    let out = ok_json(
        roj_in(&s.h, &s.dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(changed),
    );
    assert_eq!(out["revision"], 3);
    assert_eq!(out["steps"][3]["job"], "reuse-ci");
    let page2 =
        std::fs::read_to_string(s.ledger(&["page", &id])["path"].as_str().unwrap()).unwrap();
    assert!(page2.contains("<td>reuse-ci</td>") && !page2.contains("<td>post</td>"));
}

/// Source: the brief, "roj add kun registers kunchenguid/kun at a pinned commit and copies none
/// of its text": the lock holds the full commit, and the notes are read by path from the store.
#[test]
fn kun_is_registered_at_a_pinned_commit_and_read_by_path() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let repo = collection(
        &gh,
        "kunchenguid/kun.git",
        &[("kun", "Kun Chen's opinions.")],
    );
    write(
        &repo,
        "skills/kun/OPINIONS.md",
        "# Opinions\n\n## Agent-facing interfaces deserve first-class design\n",
    );
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "notes"]);
    let pinned = head(&repo);
    let out = ok_json(h.roj_github(&gh).args(["add", "kun", "--yes"]));
    assert_eq!(out["commit"], pinned.as_str());
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    assert!(lock.contains(&format!("commit = \"{pinned}\"")), "{lock}");
    let dir = project(&h, "app");
    // The skill reads Kun's notes with `roj show kun/kun --files`, which opens no run.
    let shown = ok_json(roj_in(&h, &dir, "work").args(["show", "kun/kun", "--files"]));
    assert_eq!(shown["commit"], pinned.as_str());
    let copied = shown["copied"].as_str().unwrap();
    assert_eq!(copied.len(), 10, "the day of the copy: {copied}");
    assert!(
        shown["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "OPINIONS.md")
    );
    let path = shown["path"].as_str().unwrap();
    assert!(
        std::fs::read_to_string(Path::new(path).join("OPINIONS.md"))
            .unwrap()
            .contains("first-class design")
    );
}
