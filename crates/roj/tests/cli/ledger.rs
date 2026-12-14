//! Intent: `roj ledger` keeps the plan of a run in a file before any step runs and refuses to
//! start a run, or a step that acts outside the machine, without the user's yes (brief: "Before
//! any step runs, the skill shows a plan ... and writes it into the run ledger. It waits for
//! the captain's yes ... always before a handoff or a step whose tool acts outside the
//! machine"; flows.md run states).
//! Layer: end to end, because the refusal is what the real program prints and the file is
//! what a subagent reads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;

const PLAN: &str = r#"{"mode":"playbook","touches":["src/auth","tests/auth"],"steps":[
  {"job":"debug","skill":"superpowers/systematic-debugging"},
  {"job":"tdd","skill":"superpowers/test-driven-development","crew":true},
  {"job":"verify","checks":["test"]}]}"#;

fn setup() -> (Home, std::path::PathBuf) {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("test", "git --version")]);
    (h, dir)
}

fn ledger(h: &Home, dir: &std::path::Path, args: &[&str]) -> Value {
    ok_json(roj_in(h, dir, "work").arg("ledger").args(args))
}

/// Source: the brief, "the plan listing the jobs, the skill for each, the tools and the
/// checks, and writes it into the run ledger".
#[test]
fn a_new_ledger_lists_every_job_skill_and_check_and_waits_as_planned() {
    let (h, dir) = setup();
    let out = ledger_new(&h, &dir, "bug", "the login test fails only on CI", PLAN);
    assert_eq!(out["state"], "planned");
    assert_eq!(
        out["next"],
        format!("roj ledger approve {}", out["id"].as_str().unwrap())
    );
    let jobs: Vec<(&str, &str)> = out["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["job"].as_str().unwrap(), s["target"].as_str().unwrap()))
        .collect();
    assert_eq!(
        jobs,
        [
            ("debug", "superpowers/systematic-debugging"),
            ("tdd", "superpowers/test-driven-development"),
            ("verify", "checks: test"),
        ]
    );
    let text = std::fs::read_to_string(ledger_file(&h, out["id"].as_str().unwrap())).unwrap();
    assert!(text.contains("the login test fails only on CI"));
    assert!(text.contains("1. debug   superpowers/systematic-debugging   state: planned"));
    assert!(text.contains("touches: src/auth, tests/auth"));
    assert!(text.contains("- planned "));
}

/// Source: the brief's adverse case for the plan: a plan the program cannot read writes nothing.
#[test]
fn a_malformed_plan_or_an_unknown_check_writes_no_ledger() {
    let (h, dir) = setup();
    for (plan, kind) in [
        ("not json", "parse"),
        (r#"{"steps":[]}"#, "parse"),
        (
            r#"{"steps":[{"job":"verify","checks":["lint"]}]}"#,
            "not-found",
        ),
        (
            r#"{"steps":[{"job":"x","tool":"never-registered"}]}"#,
            "not-found",
        ),
    ] {
        let (_, err) = fails(
            roj_in(&h, &dir, "work")
                .args(["ledger", "new", "--need", "n", "--kind", "bug"])
                .write_stdin(plan),
        );
        assert_eq!(err["error"]["kind"], kind, "{plan}");
    }
    assert!(!h.data().join("ledgers").exists());
}

/// Source: the brief, "waits for the captain's yes"; flows.md run states: planned must be
/// approved before it runs, and an illegal move lists the legal ones.
#[test]
fn a_run_cannot_start_until_the_plan_has_a_yes() {
    let (h, dir) = setup();
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let before = std::fs::read(ledger_file(&h, &id)).unwrap();

    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "state", &id, "--to", "running"]));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "a planned run cannot move to running; it can move to approved, stopped"
    );
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "step", &id, "1", "--state", "running"]));
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "state");
    assert_eq!(
        std::fs::read(ledger_file(&h, &id)).unwrap(),
        before,
        "a refusal changes nothing"
    );

    assert_eq!(ledger(&h, &dir, &["approve", &id])["state"], "approved");
    assert_eq!(
        ledger(&h, &dir, &["state", &id, "--to", "running"])["state"],
        "running"
    );
    let text = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert!(text.contains("- approved ") && text.contains("- running "));
}

/// Source: the brief, "always before a handoff or a step whose tool acts outside the machine"
/// and "a step that signs in waits for a yes".
#[test]
fn a_step_that_acts_outside_the_machine_waits_for_its_own_yes_even_after_the_plan_is_approved() {
    let (h, dir) = setup();
    // `git` stands for a browser tool that signs in: registered as acting outside the machine.
    ok_json(h.roj().args([
        "tool",
        "add",
        "git",
        "--use",
        "sign in to a page",
        "--outside",
    ]));
    let plan = r#"{"steps":[{"job":"open","skill":"a/b"},{"job":"signin","tool":"git"}]}"#;
    let out = ledger_new(&h, &dir, "act", "sign in to staging", plan);
    assert_eq!(
        out["steps"][1]["outside"], true,
        "a registered outside tool marks its step"
    );
    assert_eq!(out["steps"][0]["outside"], false);
    let id = out["id"].as_str().unwrap();

    // The setting cannot stand in for the yes of a plan with such a step.
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "approve", id, "--by-setting"]));
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "refused");

    ledger(&h, &dir, &["approve", id]);
    ledger(&h, &dir, &["state", id, "--to", "running"]);
    ledger(&h, &dir, &["step", id, "1", "--state", "running"]);
    ledger(&h, &dir, &["step", id, "1", "--state", "done"]);
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "step", id, "2", "--state", "running"]));
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "refused");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("acts outside this machine and has no yes")
    );

    let out = ledger(&h, &dir, &["approve", id, "--step", "2"]);
    assert_eq!(out["steps"][1]["approved"], true);
    assert_eq!(
        ledger(&h, &dir, &["step", id, "2", "--state", "running"])["steps"][1]["state"],
        "running"
    );
    let text = std::fs::read_to_string(ledger_file(&h, id)).unwrap();
    assert!(text.contains("- step 2 approved "));
}

/// Source: flows.md, "planned to approved: the user's yes, or the setting that needs none".
#[test]
fn the_setting_stands_in_for_a_yes_only_for_a_plan_that_stays_on_the_machine() {
    let (h, dir) = setup();
    let one = r#"{"mode":"playbook","steps":[{"job":"review","skill":"a/b"}]}"#;
    let id = ledger_new(&h, &dir, "review", "n", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        ledger(&h, &dir, &["approve", &id, "--by-setting"])["state"],
        "approved"
    );
    let text = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert!(text.contains(r#""by":"setting""#));

    // A chain needs the user's yes while `ask` is the default, and none once it is never.
    let chain = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &chain, "--by-setting"]));
    assert_eq!(
        err["error"]["message"],
        "a chain waits for a yes unless ask is never"
    );
    append_machine_config(&h, "ask = \"never\"\n");
    assert_eq!(
        ledger(&h, &dir, &["approve", &chain, "--by-setting"])["state"],
        "approved"
    );
}

/// Source: tech spec, `[safety] approve = "tty"`: where there is no terminal the yes cannot be given.
#[test]
fn with_approve_tty_and_no_terminal_the_yes_is_refused() {
    let (h, dir) = setup();
    append_machine_config(&h, "[safety]\napprove = \"tty\"\n");
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, err) = fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &id]));
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "refused");
    assert_eq!(ledger(&h, &dir, &["show", &id])["state"], "planned");
}

/// Source: flows.md, "checking to done: every check passes"; a run is never done with a step open.
#[test]
fn a_run_cannot_be_done_or_checked_with_steps_still_open() {
    let (h, dir) = setup();
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    let (_, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "state", &id, "--to", "checking"]));
    assert_eq!(
        err["error"]["message"],
        "step 1 (debug) is planned, so the run cannot move on"
    );
    for n in ["1", "2"] {
        ledger(&h, &dir, &["step", &id, n, "--state", "running"]);
        ledger(
            &h,
            &dir,
            &["step", &id, n, "--state", "done", "--proof", "ok"],
        );
    }
    ledger(&h, &dir, &["state", &id, "--to", "checking"]);
    let (_, err) = fails(roj_in(&h, &dir, "work").args(["ledger", "state", &id, "--to", "done"]));
    assert_eq!(
        err["error"]["message"],
        "step 3 (verify) is planned, so the run cannot move on"
    );
}

/// Source: the brief, "a design saved in the ledger for the plan step": the design comes back
/// through `show`, and a design with Markdown headings does not break the file.
#[test]
fn a_saved_design_comes_back_from_show_with_its_own_headings_intact() {
    let (h, dir) = setup();
    let idea = r#"{"mode":"playbook","steps":[{"job":"brainstorm","skill":"a/brainstorming"},{"job":"plan","skill":"a/writing-plans"}]}"#;
    let id = ledger_new(&h, &dir, "idea", "a weekly digest of what we shipped", idea)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let design = "# Design\n\n## Plan\nStart with a CI script that posts merged titles.\n\nSmallest first version: titles only.\n";
    write(&dir, "design.md", design);
    ledger(&h, &dir, &["design", &id, "--file", "design.md"]);
    let shown = ledger(&h, &dir, &["show", &id]);
    assert_eq!(
        shown["design"],
        design.trim_end_matches('\n').to_string() + "\n"
    );
    assert_eq!(shown["words"], "a weekly digest of what we shipped");
    assert_eq!(shown["steps"].as_array().unwrap().len(), 2);
}

/// Source: the brief, "applies the notes that come back and asks again": revising replaces
/// the steps that have not started and never rewrites one that has.
#[test]
fn revising_changes_unstarted_steps_and_refuses_to_rewrite_a_started_one() {
    let (h, dir) = setup();
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let revised = r#"{"mode":"playbook","touches":["src/auth"],"steps":[
      {"job":"debug","skill":"superpowers/systematic-debugging"},
      {"job":"tdd","skill":"superpowers/test-driven-development"},
      {"job":"review","skill":"a/review"},
      {"job":"verify","checks":["test"]}]}"#;
    let out = ok_json(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(revised),
    );
    assert_eq!(out["revision"], 2);
    assert_eq!(out["steps"].as_array().unwrap().len(), 4);
    assert_eq!(out["steps"][1]["crew"], false);
    assert!(
        std::fs::read_to_string(ledger_file(&h, &id))
            .unwrap()
            .contains("- plan revised ")
    );

    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    let other = r#"{"steps":[{"job":"other","skill":"a/b"}]}"#;
    let (code, err) = fails(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(other),
    );
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "steps 1 to 1 have started and cannot change"
    );
}

/// Source: the brief, "the captain can ask for a page ... one HTML file, opens it with the tool
/// named under [plan] review; without that tool the plan stays in the chat".
#[test]
fn the_page_is_one_escaped_html_file_and_names_a_review_tool_only_when_it_is_there() {
    let (h, dir) = setup();
    let plan = r#"{"steps":[{"job":"debug","skill":"a/<script>alert(1)</script>"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "make <b>bold</b> & more", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();

    let none = ledger(&h, &dir, &["page", &id]);
    assert_eq!(none["review_tool"], Value::Null, "no [plan] review is set");
    let page = std::fs::read_to_string(none["path"].as_str().unwrap()).unwrap();
    assert!(page.contains("make &lt;b&gt;bold&lt;/b&gt; &amp; more"));
    assert!(page.contains("a/&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!page.contains("<script>alert"));
    assert_eq!(page.matches("<html").count(), 1);

    // `git` is on the path; a tool that is not, is not offered.
    write(&dir, "roj.toml", "version = 1\n[plan]\nreview = \"git\"\n");
    let git = ledger(&h, &dir, &["page", &id]);
    assert_eq!(git["review_tool"], "git");
    assert_eq!(
        git["next"],
        format!("git {}", git["path"].as_str().unwrap())
    );
    write(
        &dir,
        "roj.toml",
        "version = 1\n[plan]\nreview = \"no-such-review-tool-here\"\n",
    );
    assert_eq!(ledger(&h, &dir, &["page", &id])["review_tool"], Value::Null);
}
