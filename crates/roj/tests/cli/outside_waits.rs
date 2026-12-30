//! Intent: rule R2 of docs/ARCHITECTURE.md, chapter 16: a tool marked as acting outside the
//! computer, or a step the plan marks so, starts only after a yes to the plan as it stands. These
//! are the orders in which the program broke it: the plan moved on between the look at the yes
//! and the start, a project's own entry hid the machine's mark, a yes given for one tool let
//! another one of the same short name start, and a project's check started a marked tool.
//! Layer: end to end, because the claim is that a real program is never started; the program
//! leaves a mark file when it runs. `proofs/cases/R2.sh` runs these for the proof check.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::held::{Gate, stand_in};
use super::support::*;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// What a person does to the run, given its id, while a command is held.
type Meanwhile<'a> = &'a dyn Fn(&str);

const PUBLISH: &str = r#"{"steps":[{"job":"publish","tool":"pack/x"}]}"#;

/// Commits a collection `pack` whose tool `name` acts outside the machine: a script the probe
/// "interprets".
fn outside_pack(h: &Home, name: &str) -> PathBuf {
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(
        &c,
        &format!("tools/{name}.toml"),
        "use = \"publishes a page\"\nrun = [\"probe\", \"tools/x.txt\"]\noutside = true\n",
    );
    write(&c, "tools/x.txt", "version one\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "tools"]);
    c
}

fn add_and_allow(h: &Home, pack: &Path, name: &str) {
    roj_probe(h)
        .args(["add", &path_arg(pack), "--yes"])
        .assert()
        .success();
    roj_probe(h)
        .args(["tool", "allow", &format!("pack/{name}")])
        .assert()
        .success();
}

/// Plans with the probe on the path, as it is when the tool runs: where a program is found is part
/// of whether it has the mark.
fn planned(h: &Home, dir: &Path, plan: &str) -> String {
    let made = ok_json(
        roj_probe(h)
            .current_dir(dir)
            .env("ROJ_PROFILE", "work")
            .args(["ledger", "new", "--need", "publish it", "--kind", "act"])
            .write_stdin(plan),
    );
    made["id"].as_str().unwrap().to_string()
}

/// The person's two yeses to revision `rev` of a plan with one step: to the plan and to the step.
fn both_yeses(h: &Home, dir: &Path, id: &str, rev: &str) {
    let approve = ["ledger", "approve", id, "--rev", rev];
    ok_json(roj_in(h, dir, "work").args(approve));
    ok_json(roj_in(h, dir, "work").args(approve).args(["--step", "1"]));
}

/// Starts `tool` in the run and returns the exit code and what the program answered.
fn run_tool(h: &Home, dir: &Path, mark: &Path, id: &str, tool: &str) -> (Option<i32>, Value) {
    let out = roj_probe(h)
        .current_dir(dir)
        .env("ROJ_PROFILE", "work")
        .env("PROBE_MARK", mark)
        .args(["run", "--run", id, tool, "0"])
        .output()
        .unwrap();
    let said = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code(), said)
}

/// Holds `roj run` between its first look at the yes and the start of the tool, does
/// `meanwhile`, and returns the exit code and what the program said.
fn held_before_the_start(
    h: &Home,
    dir: &Path,
    mark: &Path,
    id: &str,
    meanwhile: impl FnOnce(),
) -> (Option<i32>, String) {
    let held = roj_probe(h);
    let mut plain = std::process::Command::new(held.get_program());
    for (key, value) in held.get_envs() {
        match value {
            Some(v) => plain.env(key, v),
            None => plain.env_remove(key),
        };
    }
    let mut child = plain
        .current_dir(dir)
        .env("ROJ_PROFILE", "work")
        .env("ROJ_TEST_PAUSE_BEFORE_COPY", "1")
        .env("PROBE_MARK", mark)
        .args(["run", "--run", id, "pack/x", "0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    err.read_line(&mut line).unwrap();
    assert_eq!(line, "roj-test: paused before the copy\n");
    meanwhile();
    child.stdin.take().unwrap().write_all(b"go\n").unwrap();
    let mut said = Vec::new();
    let mut out = child.stdout.take().unwrap();
    out.read_to_end(&mut said).unwrap();
    let said = String::from_utf8_lossy(&said).into_owned();
    (child.wait().unwrap().code(), said)
}

/// Source: R2, "a yes to the plan as it stands": the plan the person changed, or the run they
/// stopped, while the tool was about to start is not the one they said yes to.
#[test]
fn a_plan_changed_or_stopped_while_an_outside_tool_starts_starts_nothing() {
    let h = Home::new();
    add_and_allow(&h, &outside_pack(&h, "x"), "x");
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let changed = r#"{"steps":[{"job":"publish the draft","tool":"pack/x"}]}"#;
    let revise = |id: &str| {
        ok_json(
            roj_in(&h, &dir, "work")
                .args(["ledger", "revise", id])
                .write_stdin(changed),
        );
    };
    let stop = |id: &str| {
        ok_json(roj_in(&h, &dir, "work").args(["ledger", "state", id, "--to", "stopped"]));
    };
    let meanwhile: [(Meanwhile, &str); 2] = [
        (&revise, "step 1 was added or changed after the yes"),
        (&stop, "the plan has no yes"),
    ];
    for (does, why) in meanwhile {
        let id = planned(&h, &dir, PUBLISH);
        both_yeses(&h, &dir, &id, "1");
        let (code, said) = held_before_the_start(&h, &dir, &mark, &id, || does(&id));
        assert!(!mark.exists(), "the tool started, though now {why}: {said}");
        assert_eq!(code, Some(3), "{said}");
        assert!(said.contains(why), "{said}");
    }

    let id = planned(&h, &dir, PUBLISH);
    both_yeses(&h, &dir, &id, "1");
    let (code, said) = held_before_the_start(&h, &dir, &mark, &id, || ());
    assert_eq!(code, Some(0), "{said}");
    assert!(mark.exists(), "with the plan as it was the tool starts");
}

/// Source: R2, "or a step the plan marks so": the checks of such a step are how it acts, and
/// the person can stop the run or change the plan while the first one runs. A yes to the
/// changed step is no yes to the checks of the step it replaced.
#[test]
fn no_further_check_of_an_outside_step_starts_once_the_run_is_stopped_or_replanned() {
    let h = Home::new();
    let first = format!("'{}'", path_arg(&stand_in()));
    let dir = project_with_checks(&h, "app", &[("first", &first), ("then", "probe")]);
    let mark = h.dir.path().join("mark");
    let plan = |job: &str| {
        format!(r#"{{"steps":[{{"job":"{job}","checks":["first","then"],"outside":true}}]}}"#)
    };
    let stop = |id: &str| {
        ok_json(roj_in(&h, &dir, "work").args(["ledger", "state", id, "--to", "stopped"]));
    };
    let replan = |id: &str| {
        let revise = ["ledger", "revise", id];
        let new = plan("publish the draft");
        ok_json(roj_in(&h, &dir, "work").args(revise).write_stdin(new));
        both_yeses(&h, &dir, id, "2");
    };
    let nothing = |_: &str| {};
    let meanwhile: [(Meanwhile, Option<&str>); 3] = [
        (&stop, Some("is stopped")),
        (&replan, Some("step 1 was replaced")),
        (&nothing, None),
    ];
    for (does, refused) in meanwhile {
        let id = planned(&h, &dir, &plan("publish"));
        both_yeses(&h, &dir, &id, "1");
        ok_json(roj_in(&h, &dir, "work").args(["ledger", "state", &id, "--to", "running"]));
        let mut check = roj_probe(&h);
        check
            .current_dir(&dir)
            .env("ROJ_PROFILE", "work")
            .env("PROBE_MARK", &mark)
            .args(["check", "--run", &id]);
        let pipes = Home::new();
        let gate = Gate::new(&pipes);
        gate.holds_what_it_starts(&mut check);
        let out = gate.hold(check, || does(&id));
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(mark.exists(), refused.is_none(), "{said}");
        assert_eq!(
            out.status.code(),
            Some(if refused.is_some() { 3 } else { 0 })
        );
        assert!(said.contains(refused.unwrap_or("passed")), "{said}");
        // The first check ran, and may have acted outside: the refusal says how it ended.
        let first_ended = said.contains("already run: first pass (exit 0)");
        assert_eq!(first_ended, refused.is_some(), "{said}");
    }
}

/// Source: R2, "a yes to the plan as it stands", and `proofs/tla/RojOutside.tla`, where three
/// revisions show it: a step that was changed and changed back is not the one the yes was for.
#[test]
fn a_step_changed_and_changed_back_asks_again() {
    let h = Home::new();
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let add = ["tool", "add", "probe", "--use", "publishes", "--outside"];
    roj_probe(&h).args(add).assert().success();
    let step = |job: &str| format!(r#"{{"steps":[{{"job":"{job}","tool":"probe"}}]}}"#);
    let id = planned(&h, &dir, &step("publish"));
    both_yeses(&h, &dir, &id, "1");
    for job in ["publish the draft", "publish"] {
        let revise = ["ledger", "revise", &id];
        ok_json(roj_in(&h, &dir, "work").args(revise).write_stdin(step(job)));
    }
    let (code, said) = run_tool(&h, &dir, &mark, &id, "probe");
    assert!(
        !mark.exists(),
        "the yes was for the plan before two changes"
    );
    assert_eq!(code, Some(3), "{said}");
    both_yeses(&h, &dir, &id, "3");
    let (code, said) = run_tool(&h, &dir, &mark, &id, "probe");
    assert_eq!(code, Some(0), "{said}");
    assert!(mark.exists());
}

/// Source: R2, "a tool marked as acting outside the computer": the machine's entry marks the
/// program, and a project's file, which comes with a clone, cannot take the mark away. A
/// collection's entry for the same program cannot either, nor can another name Windows has for
/// the program's file.
#[test]
fn a_program_the_machine_marks_outside_waits_whatever_another_entry_says() {
    let h = Home::new();
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let add = ["tool", "add", "probe", "--use", "publishes"];
    roj_probe(&h).args(add).arg("--outside").assert().success();
    let also: &[&str] = if cfg!(windows) {
        &["probe.exe", "probe.exe."]
    } else {
        &[]
    };
    let lines: Vec<String> = ["probe"]
        .iter()
        .chain(also)
        .map(|name| format!("[[tool]]\nname = \"{name}\"\nuse = \"prints\"\n"))
        .collect();
    let lines = format!("version = 1\n{}", lines.concat());
    write(&dir, "roj.toml", &lines);
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(&c, "tools/probe.toml", "use = \"prints\"\n");
    write(
        &c,
        "tools/x.toml",
        "use = \"a script\"\nrun = [\"probe\", \"tools/x.txt\"]\n",
    );
    write(&c, "tools/x.txt", "version one\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "tools"]);
    add_and_allow(&h, &c, "x");

    for tool in ["probe", "pack/probe", "pack/x"].iter().chain(also) {
        let plan = format!(r#"{{"steps":[{{"job":"print","tool":"{tool}"}}]}}"#);
        let id = planned(&h, &dir, &plan);
        ok_json(roj_in(&h, &dir, "work").args(["ledger", "approve", &id, "--rev", "1"]));
        let (code, said) = run_tool(&h, &dir, &mark, &id, tool);
        assert!(!mark.exists(), "{tool} started with no yes of its own");
        assert_eq!(code, Some(3), "{said}");
        assert_eq!(
            said["error"]["message"],
            format!("{tool} acts outside this machine, and step 1 has no yes of its own")
        );
    }
}

/// Source: R2, "a tool marked as acting outside the computer", and the review of this rule: when only
/// a collection marks the program, a stored entry that is missing, as between an update's two
/// moves, or is not the version the lock names, says nothing about the mark, so the program waits.
#[test]
fn a_program_only_a_collection_marks_waits_while_its_stored_entry_is_not_the_locked_one() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("publish", "probe 0")]);
    let mark = h.dir.path().join("mark");
    let own = ["tool", "add", "probe", "--use", "publishes"];
    roj_probe(&h).args(own).assert().success();
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    let marked = "use = \"publishes\"\noutside = true\n";
    write(&c, "tools/probe.toml", marked);
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "tools"]);
    let add = ["add", &path_arg(&c), "--yes"];
    roj_probe(&h).args(add).assert().success();

    let stored = h.data().join("store/tools/machine/pack/tools/probe.toml");
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), marked);
    for now in [Some(marked), Some("use = \"prints\"\n"), None] {
        match now {
            Some(text) => std::fs::write(&stored, text).unwrap(),
            None => std::fs::remove_file(&stored).unwrap(),
        }
        for command in [&["run", "probe", "0"][..], &["check"]] {
            let out = roj_probe(&h)
                .current_dir(&dir)
                .env("PROBE_MARK", &mark)
                .args(command)
                .output()
                .unwrap();
            assert!(!mark.exists(), "{command:?} started it, stored: {now:?}");
            assert_eq!(out.status.code(), Some(3), "{command:?}: {out:?}");
        }
    }
}

/// Source: R2, "a yes to the plan as it stands": the plan names one tool, and the yes to it is no
/// yes to another tool that shares its short name.
#[test]
fn a_yes_for_one_tool_does_not_start_another_of_the_same_short_name() {
    let h = Home::new();
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let add = ["tool", "add", "probe", "--use", "reads a page", "--outside"];
    roj_probe(&h).args(add).assert().success();
    add_and_allow(&h, &outside_pack(&h, "probe"), "probe");
    let plan = r#"{"steps":[{"job":"read","tool":"probe"}]}"#;
    let id = planned(&h, &dir, plan);
    both_yeses(&h, &dir, &id, "1");

    let (code, said) = run_tool(&h, &dir, &mark, &id, "pack/probe");
    assert!(
        !mark.exists(),
        "the yes was for the program, not the script"
    );
    assert_eq!(code, Some(3), "{said}");
    let (code, said) = run_tool(&h, &dir, &mark, &id, "probe");
    assert_eq!(code, Some(0), "{said}");
    assert!(mark.exists());
}

/// Source: the same rule the other way round: a short name in the plan stands for the tool it
/// named when the person said yes, also when a program of that name is registered later.
#[test]
fn a_short_name_in_the_plan_keeps_naming_the_tool_the_yes_was_for() {
    let h = Home::new();
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    add_and_allow(&h, &outside_pack(&h, "probe"), "probe");
    let plan = r#"{"steps":[{"job":"publish","tool":"probe"}]}"#;
    let id = planned(&h, &dir, plan);
    both_yeses(&h, &dir, &id, "1");
    let add = [
        "tool",
        "add",
        "probe",
        "--use",
        "deletes a page",
        "--outside",
    ];
    roj_probe(&h).args(add).assert().success();

    let (code, said) = run_tool(&h, &dir, &mark, &id, "probe");
    assert!(
        !mark.exists(),
        "the yes was for the script, not the program"
    );
    assert_eq!(code, Some(3), "{said}");
    let (code, said) = run_tool(&h, &dir, &mark, &id, "pack/probe");
    assert_eq!(code, Some(0), "{said}");
    assert!(mark.exists());
}

/// Runs `roj check` with `args` and returns the exit code and what the program answered.
fn run_check(h: &Home, dir: &Path, mark: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = roj_probe(h)
        .current_dir(dir)
        .env("ROJ_PROFILE", "work")
        .env("PROBE_MARK", mark)
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code(), said)
}

/// Source: R2, "a tool marked as acting outside the computer", which the project owner said holds
/// for a project's own check that starts such a tool too: it waits for the yes of the step that
/// lists it, and a check that starts nothing marked runs as before.
#[test]
fn a_check_that_starts_a_marked_tool_waits_for_the_yes_of_its_step() {
    let h = Home::new();
    let mark = h.dir.path().join("mark");
    let full = probe_dir().join(format!("probe{}", std::env::consts::EXE_SUFFIX));
    // The same program in another folder, as a package manager links it.
    let linked = h.dir.path().join("elsewhere/probe");
    std::fs::create_dir(linked.parent().unwrap()).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&full, &linked).unwrap();
    #[cfg(windows)]
    let linked = full.clone();
    let [full, linked] = [full, linked].map(|p| format!("'{}' 0", path_arg(&p)));
    let checks = [
        ("lint", "git --version"),
        ("publish", "probe 0"),
        ("full", &full),
        ("linked", &linked),
    ];
    let dir = project_with_checks(&h, "app", &checks);
    let steps =
        r#"{"steps":[{"job":"lint","checks":["lint"]},{"job":"publish","checks":["publish"]}]}"#;
    let running = |id: &str| {
        ok_json(roj_in(&h, &dir, "work").args(["ledger", "approve", id, "--rev", "1"]));
        ok_json(roj_in(&h, &dir, "work").args(["ledger", "state", id, "--to", "running"]));
    };
    let refused = |args: &[&str], why: &str| {
        let (code, said) = run_check(&h, &dir, &mark, args);
        assert!(!mark.exists(), "{args:?} started the tool with no yes");
        assert_eq!(code, Some(3), "{said}");
        assert!(said.contains(why), "{said}");
    };
    let before_the_mark = planned(&h, &dir, steps);
    running(&before_the_mark);
    let add = ["tool", "add", "probe", "--use", "publishes", "--outside"];
    roj_probe(&h).args(add).assert().success();

    let starts = "starts probe, which acts outside this machine";
    refused(&[], starts);
    refused(&["publish"], starts);
    refused(&["full"], starts);
    refused(&["linked"], starts);
    let (code, said) = run_check(&h, &dir, &mark, &["lint"]);
    assert_eq!(code, Some(0), "{said}");
    refused(
        &["--run", &before_the_mark, "--step", "2"],
        "step 2 of the plan is not marked as acting outside it",
    );

    let id = planned(&h, &dir, steps);
    running(&id);
    let at = ["--run", &id, "--step"];
    refused(
        &[at[0], at[1], at[2], "2"],
        "step 2 (publish) acts outside this machine and has no yes",
    );
    refused(
        &["publish", at[0], at[1], at[2], "1"],
        "step 1 of the plan does not list it",
    );
    let approve = ["ledger", "approve", &id, "--rev", "1", "--step", "2"];
    ok_json(roj_in(&h, &dir, "work").args(approve));
    let (code, said) = run_check(&h, &dir, &mark, &[at[0], at[1], at[2], "2"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(mark.exists(), "with the step's yes the check runs");
}
