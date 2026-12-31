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
  {"job":"debug","skill":"pack/systematic-debugging"},
  {"job":"tdd","skill":"pack/test-driven-development","crew":true},
  {"job":"verify","checks":["test"]}]}"#;

fn setup() -> (Home, std::path::PathBuf) {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project_with_checks(&h, "app", &[("test", "git --version")]);
    (h, dir)
}

/// Sets `ask` for the machine. It goes above the registered sources, because below them it would be
/// a key of the last one.
fn ask(h: &Home, value: &str) {
    let to = format!("version = 1\nask = \"{value}\"\n");
    replace(&h.config().join("roj.toml"), "version = 1\n", &to);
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
        format!("roj ledger approve {} --rev 1", out["id"].as_str().unwrap())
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
            ("debug", "pack/systematic-debugging"),
            ("tdd", "pack/test-driven-development"),
            ("verify", "checks: test"),
        ]
    );
    let text = std::fs::read_to_string(ledger_file(&h, out["id"].as_str().unwrap())).unwrap();
    assert!(text.contains("the login test fails only on CI"));
    assert!(text.contains("1. debug   pack/systematic-debugging   state: planned"));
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

/// Source: issue #303, "`roj ledger new` refuses a step whose skill is not registered, naming the
/// right form". The first plan is one Copilot Chat wrote from what `roj route` printed; its step
/// failed only at `roj load`, after the person's yes.
#[test]
fn a_plan_with_a_skill_nobody_registered_is_refused_and_told_the_right_form() {
    let (h, dir) = setup();
    let bare = project(&h, "bare");
    let new = |dir: &std::path::Path, plan: &str| {
        let mut cmd = roj_in(&h, dir, "work");
        cmd.args(["ledger", "new", "--need", "n", "--kind", "review"])
            .write_stdin(plan);
        cmd
    };
    let copied = r#"{"steps":[
      {"job":"checks","skill":"project own commands","checks":["project-configured checks"]},
      {"job":"review","skill":"pack/requesting-code-review"}]}"#;
    let short = r#"{"steps":[{"job":"checks","checks":["test"]},{"job":"review","skill":"requesting-code-review"}]}"#;
    let copied_says = "step 1 (checks): skill project own commands is not registered";
    let short_says = "step 2 (review): skill requesting-code-review is not registered";
    for (dir, plan, message, next) in [
        (
            &dir,
            copied,
            copied_says,
            r#"a checks step has no skill, roj check runs it: {"job":"checks","checks":["test"]}"#,
        ),
        (
            &bare,
            copied,
            copied_says,
            r#"a checks step has no skill, run the project's own tests: {"job":"checks"}"#,
        ),
        (
            &dir,
            short,
            short_says,
            "registered: pack/requesting-code-review",
        ),
    ] {
        let (code, err) = fails(&mut new(dir, plan));
        assert_eq!(code, 3, "{err}");
        assert_eq!(err["error"]["kind"], "not-registered");
        assert_eq!(err["error"]["message"], message);
        assert_eq!(err["error"]["next"], next);
        assert!(!h.data().join("ledgers").exists());
        // The form it was told is one that `roj ledger new` takes.
        if let Some((_, form)) = next.split_once(": {") {
            ok_json(&mut new(dir, &format!(r#"{{"steps":[{{{form}]}}"#)));
            std::fs::remove_dir_all(h.data().join("ledgers")).unwrap();
        }
    }
    let (_, err) = fails(&mut new(
        &dir,
        r#"{"steps":[{"job":"checks","checks":["project-configured checks"]}]}"#,
    ));
    assert_eq!(err["error"]["next"], "the checks are test");
}

/// Source: the same issue, for a changed plan; and the tech spec's `revise`, "steps that have
/// started stay as they were": such a step stays in the plan after its skill was removed.
#[test]
fn a_changed_plan_takes_no_unregistered_skill_and_keeps_a_started_step_whose_skill_is_gone() {
    let (h, dir) = setup();
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    ok_json(h.roj().args(["remove", "pack/systematic-debugging"]));
    let revise = |second: &str| {
        let mut cmd = roj_in(&h, &dir, "work");
        cmd.args(["ledger", "revise", &id]).write_stdin(format!(
            r#"{{"steps":[{{"job":"debug","skill":"pack/systematic-debugging"}},{{"job":"tdd","skill":"{second}"}}]}}"#
        ));
        cmd
    };
    let before = std::fs::read(ledger_file(&h, &id)).unwrap();
    let (code, err) = fails(&mut revise("test-driven-development"));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "step 2 (tdd): skill test-driven-development is not registered"
    );
    assert_eq!(std::fs::read(ledger_file(&h, &id)).unwrap(), before);

    let out = ok_json(&mut revise("pack/test-driven-development"));
    assert_eq!(out["steps"][0]["state"], "running");
    assert_eq!(out["steps"][1]["target"], "pack/test-driven-development");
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
    let plan = r#"{"steps":[{"job":"open"},{"job":"signin","tool":"git"}]}"#;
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
    let one =
        r#"{"mode":"playbook","steps":[{"job":"review","skill":"pack/requesting-code-review"}]}"#;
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
    let two = r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"},{"job":"tdd","skill":"pack/test-driven-development"}]}"#;
    let chain = ledger_new(&h, &dir, "bug", "n", two)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let crew = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &chain, "--by-setting"]));
    assert_eq!(
        err["error"]["message"],
        "a chain waits for a yes unless ask is never"
    );
    ask(&h, "never");
    assert_eq!(
        ledger(&h, &dir, &["approve", &chain, "--by-setting"])["state"],
        "approved"
    );

    // A plan with a crew step, or a crew or handoff plan, waits for the user's yes whatever
    // the setting says (the brief: "wait for your yes on a chain or crew").
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &crew, "--by-setting"]));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "a crew or handoff plan waits for the user's own yes"
    );
    let handoff = r#"{"mode":"handoff","steps":[{"job":"send"}]}"#;
    let handoff = ledger_new(&h, &dir, "act", "n", handoff)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, _) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &handoff, "--by-setting"]));
    assert_eq!(code, 3);
}

/// Source: rule R7, "Nothing is handed to Infinitary without your yes": the order the spec check
/// prints for a yes from the setting, on a handoff whose step nobody marked as acting outside.
#[test]
fn a_handoff_starts_only_after_the_persons_own_yes_whatever_the_setting() {
    let (h, dir) = setup();
    ask(&h, "never");
    let plan = r#"{"mode":"handoff","steps":[{"job":"send"}]}"#;
    let id = ledger_new(&h, &dir, "act", "ask the first mate", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let start = ["ledger", "step", &id, "1", "--state", "running"];
    for tried in [
        vec!["ledger", "approve", &id, "--by-setting"],
        vec!["ledger", "state", &id, "--to", "running"],
        start.to_vec(),
    ] {
        let (code, err) = fails(roj_in(&h, &dir, "work").args(&tried));
        assert_eq!(code, 3, "{tried:?} {err}");
    }
    let shown = ledger(&h, &dir, &["show", &id]);
    assert_eq!(shown["state"], "planned");
    assert_eq!(shown["steps"][0]["state"], "planned");

    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    let started = ok_json(roj_in(&h, &dir, "work").args(start));
    assert_eq!(started["steps"][0]["state"], "running");
}

/// Source: the brief, "always before a handoff or a step whose tool acts outside the machine":
/// an outside step cannot be marked done, by a step move or by `roj check`, without its yes.
#[test]
fn an_outside_step_cannot_reach_done_without_its_own_yes() {
    let (h, dir) = setup();
    ok_json(
        h.roj()
            .args(["tool", "add", "git", "--use", "sign in", "--outside"]),
    );
    let plan = r#"{"steps":[{"job":"signin","tool":"git"},{"job":"verify","checks":["test"]}]}"#;
    let id = ledger_new(&h, &dir, "act", "n", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "step", &id, "1", "--state", "done"]));
    assert_eq!(code, 3);
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("has no yes")
    );
    assert_eq!(
        ledger(&h, &dir, &["show", &id])["steps"][0]["state"],
        "planned"
    );
    // `roj check` moves a step to done too, so it asks for the same yes.
    let (code, _) = fails(roj_in(&h, &dir, "work").args(["check", "--run", &id, "--step", "1"]));
    assert_eq!(code, 3);
    assert_eq!(
        ledger(&h, &dir, &["show", &id])["steps"][0]["state"],
        "planned"
    );
}

/// Source: the brief, "waits for the captain's yes": the yes guards acting outside, so leaving
/// an outside step out acts on nothing and needs none.
#[test]
fn an_outside_step_can_be_skipped_without_its_yes() {
    let (h, dir) = setup();
    ok_json(
        h.roj()
            .args(["tool", "add", "git", "--use", "sign in", "--outside"]),
    );
    let plan = r#"{"steps":[{"job":"signin","tool":"git"},{"job":"verify","checks":["test"]}]}"#;
    let id = ledger_new(&h, &dir, "act", "n", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "skipped"]);
    assert_eq!(
        ledger(&h, &dir, &["show", &id])["steps"][0]["state"],
        "skipped"
    );
}

/// Source: the brief, "waits for the captain's yes", and `[safety] approve = "tty"`: a project's
/// `roj.toml`, which can arrive in a cloned repository, never loosens a setting of the machine.
#[test]
fn a_project_file_cannot_loosen_a_safety_setting_of_the_machine() {
    let (h, dir) = setup();
    ask(&h, "always");
    append_machine_config(&h, "[safety]\napprove = \"tty\"\n");
    write(
        &dir,
        "roj.toml",
        "version = 1\nask = \"never\"\n[safety]\napprove = \"record\"\n[checks]\ntest = \"git --version\"\n",
    );
    let one =
        r#"{"mode":"playbook","steps":[{"job":"review","skill":"pack/requesting-code-review"}]}"#;
    let id = ledger_new(&h, &dir, "review", "n", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, _) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &id, "--by-setting"]));
    assert_eq!(code, 3, "ask = always on the machine still holds");
    let (code, err) = fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &id]));
    assert_eq!(code, 3, "approve = tty on the machine still holds: {err}");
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
    let idea = r#"{"mode":"playbook","steps":[{"job":"brainstorm","skill":"pack/brainstorming"},{"job":"plan","skill":"pack/writing-plans"}]}"#;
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
      {"job":"debug","skill":"pack/systematic-debugging"},
      {"job":"tdd","skill":"pack/test-driven-development"},
      {"job":"review","skill":"pack/requesting-code-review"},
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
    let other = r#"{"steps":[{"job":"other","skill":"pack/refactoring"}]}"#;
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

    // The same first step in a longer plan keeps the state it had reached.
    ledger(
        &h,
        &dir,
        &["step", &id, "1", "--state", "done", "--proof", "found it"],
    );
    let out = ok_json(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(revised),
    );
    assert_eq!(out["steps"][0]["state"], "done");
    assert_eq!(out["steps"].as_array().unwrap().len(), 4);
}

/// Source: the saved design and proof come back as written: the ledger's own section markers
/// inside them never start or end a section.
#[test]
fn a_design_or_proof_that_shows_ledger_markers_comes_back_whole() {
    let (h, dir) = setup();
    let words = "to change <!-- roj:design -->\nthe header <!-- roj:proofs -->\n";
    let id = ledger_new(&h, &dir, "bug", words, PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let design = "How the ledger is laid out:\n<!-- roj:proofs -->\nstep 1\n<!-- /roj:proofs -->\n<!-- roj:design -->\nx\n";
    write(&dir, "design.md", design);
    ledger(&h, &dir, &["design", &id, "--file", "design.md"]);
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    let proof = "output:\n<!-- roj:words -->\nnot the words\n";
    ledger(
        &h,
        &dir,
        &["step", &id, "1", "--state", "done", "--proof", proof],
    );
    let shown = ledger(&h, &dir, &["show", &id]);
    assert_eq!(shown["design"], design);
    assert_eq!(shown["words"], words);
    assert_eq!(shown["steps"][0]["proof"], proof);
}

/// Source: the approved tech spec's `roj done`: a run and its ledger share one id, and a run
/// cannot be recorded done while its ledger cannot end that way.
#[test]
fn done_ends_the_ledger_that_shares_its_id_and_refuses_a_stopped_one() {
    let (h, dir) = setup();
    let one =
        r#"{"mode":"playbook","steps":[{"job":"review","skill":"pack/systematic-debugging"}]}"#;
    let id = ledger_new(&h, &dir, "review", "look it over", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "done"]);
    ledger(&h, &dir, &["state", &id, "--to", "checking"]);
    let loaded =
        ok_json(roj_in(&h, &dir, "work").args(["load", "pack/systematic-debugging", "--run", &id]));
    assert_eq!(loaded["run"], id.as_str(), "the ledger id is the run id");
    ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &id, "--outcome", "done"]));
    assert_eq!(ledger(&h, &dir, &["show", &id])["state"], "done");

    let id2 = ledger_new(&h, &dir, "review", "again", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(
        &h,
        &dir,
        &["state", &id2, "--to", "stopped", "--reason", "no"],
    );
    ok_json(roj_in(&h, &dir, "work").args(["load", "pack/systematic-debugging", "--run", &id2]));
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["done", "--run", &id2, "--outcome", "done"]));
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "state");
}

/// Source: issue #215, "a playbook ledger whose steps are manual ... `roj done --run` cannot":
/// the skill's Record step ends such a run, and its outcome reaches `roj history` and `roj stats`.
#[test]
fn done_records_a_run_that_loaded_no_skill_and_ends_its_ledger() {
    let (h, dir) = setup();
    let plan = r#"{"mode":"playbook","touches":["x"],"steps":[{"job":"a"},{"job":"b"}]}"#;
    for (outcome, ended) in [
        ("done", "done"),
        ("partial", "stopped"),
        ("dropped", "stopped"),
    ] {
        let made = ledger_new(&h, &dir, "bug", "rotate the signing key", plan);
        let id = made["id"].as_str().unwrap();
        ledger(&h, &dir, &["approve", id, "--rev", "1"]);
        ledger(&h, &dir, &["state", id, "--to", "running"]);
        for step in ["1", "2"] {
            ledger(&h, &dir, &["step", id, step, "--state", "running"]);
            ledger(&h, &dir, &["step", id, step, "--state", "done"]);
        }
        ledger(&h, &dir, &["state", id, "--to", "checking"]);
        ok_json(roj_in(&h, &dir, "work").args([
            "done",
            "--run",
            id,
            "--outcome",
            outcome,
            "--note",
            "as planned",
        ]));
        assert_eq!(ledger(&h, &dir, &["show", id])["state"], ended);
        let lines = journal_lines(&h.data().join("journal/work.jsonl"));
        let line = lines.iter().find(|l| l["id"] == id).unwrap();
        for (field, value) in [
            ("outcome", outcome),
            ("need", "rotate the signing key"),
            ("kind", "bug"),
            ("mode", "playbook"),
            ("note", "as planned"),
        ] {
            assert_eq!(line[field], value, "{line}");
        }
    }
    let history = ok_json(roj_in(&h, &dir, "work").arg("history"));
    assert_eq!(history["profiles"][0]["runs"], 3, "{history}");
    let stats = ok_json(roj_in(&h, &dir, "work").arg("stats"));
    assert_eq!(
        stats["runs"],
        serde_json::json!({"done": 1, "partial": 1, "dropped": 1, "started": 0})
    );
}

/// Source: the brief, "the captain can ask for a page ... one HTML file, opens it with the tool
/// named under [plan] review; without that tool the plan stays in the chat".
#[test]
fn the_page_is_one_escaped_html_file_and_names_a_review_tool_only_when_it_is_there() {
    let (h, dir) = setup();
    let plan = r#"{"touches":["a/<script>alert(1)</script>"],"steps":[{"job":"debug"}]}"#;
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

    // A program on the path that was never registered is not offered (ADR-0010); a registered
    // one is, with its path quoted, and its outside flag is passed on.
    write(&dir, "roj.toml", "version = 1\n[plan]\nreview = \"git\"\n");
    assert_eq!(ledger(&h, &dir, &["page", &id])["review_tool"], Value::Null);
    ok_json(
        h.roj()
            .args(["tool", "add", "git", "--use", "review a page", "--outside"]),
    );
    let git = ledger(&h, &dir, &["page", &id]);
    assert_eq!(git["review_tool"], "git");
    assert_eq!(git["review_outside"], true);
    assert_eq!(
        git["next"],
        format!("git \"{}\"", git["path"].as_str().unwrap())
    );
    write(
        &dir,
        "roj.toml",
        "version = 1\n[plan]\nreview = \"no-such-review-tool-here\"\n",
    );
    assert_eq!(ledger(&h, &dir, &["page", &id])["review_tool"], Value::Null);
    ok_json(
        h.roj()
            .args(["tool", "add", "no-such-review-tool-here", "--use", "review"]),
    );
    assert_eq!(
        ledger(&h, &dir, &["page", &id])["review_tool"],
        Value::Null,
        "a registered tool that is not installed is not offered"
    );
}

/// Source: the captain's choice on the review ("tie each yes to its plan version, so changed
/// steps ask again"): a step added or changed after the yes cannot start until the new plan
/// has its own yes, while the steps already covered keep going.
#[test]
fn a_step_added_after_the_yes_waits_for_a_yes_to_the_new_plan() {
    let (h, dir) = setup();
    let two = r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"},{"job":"tdd","skill":"pack/test-driven-development"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "n", two)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    let longer = r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"},{"job":"tdd","skill":"pack/test-driven-development"},{"job":"land","skill":"pack/refactoring"}]}"#;
    ok_json(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(longer),
    );
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "done"]);
    ledger(&h, &dir, &["step", &id, "2", "--state", "running"]);
    ledger(&h, &dir, &["step", &id, "2", "--state", "done"]);
    let (code, err) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "step", &id, "3", "--state", "running"]));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "step 3 (land) was added or changed after the yes"
    );
    ledger(&h, &dir, &["approve", &id]);
    assert_eq!(
        ledger(&h, &dir, &["step", &id, "3", "--state", "running"])["steps"][2]["state"],
        "running"
    );
}

/// Source: the same choice, before the run starts: a plan revised after the yes but while the
/// run is only approved gets its new yes at the next approve, not a second one later.
#[test]
fn a_plan_revised_before_the_run_starts_renews_its_yes_at_approve() {
    let (h, dir) = setup();
    let one =
        r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "n", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    let two = r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"},{"job":"tdd","skill":"pack/test-driven-development"}]}"#;
    ok_json(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(two),
    );
    let renewed = ledger(&h, &dir, &["approve", &id]);
    assert_eq!(renewed["changed"], true, "the revised plan got a new yes");
    assert_eq!(renewed["state"], "approved");
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "done"]);
    assert_eq!(
        ledger(&h, &dir, &["step", &id, "2", "--state", "running"])["steps"][1]["state"],
        "running"
    );
}

/// Source: the same choice with `[safety] approve = "tty"`: the renewed yes asks on the
/// terminal too, so with none it is refused and the new step never starts.
#[test]
fn with_approve_tty_a_changed_plan_cannot_get_its_new_yes_without_a_terminal() {
    let (h, dir) = setup();
    let one =
        r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "n", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    append_machine_config(&h, "[safety]\napprove = \"tty\"\n");
    let two = r#"{"mode":"playbook","steps":[{"job":"debug","skill":"pack/systematic-debugging"},{"job":"tdd","skill":"pack/test-driven-development"}]}"#;
    ok_json(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(two),
    );
    let (code, _) = fails(roj_in(&h, &dir, "work").args(["ledger", "approve", &id]));
    assert_eq!(code, 3);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "done"]);
    let (code, _) =
        fails(roj_in(&h, &dir, "work").args(["ledger", "step", &id, "2", "--state", "running"]));
    assert_eq!(code, 3);
}
