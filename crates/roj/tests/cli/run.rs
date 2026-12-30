//! Intent: `roj run` starts a registered tool with the arguments as given and no shell, passes
//! its output and exit code through unchanged, keeps a capped copy in the run's ledger and one
//! counted tools entry per run in the journal, and refuses with a next step a name that is not
//! registered, a script not allowed at this version, and a tool that acts outside the machine
//! when the run's plan has no yes (brief for "Reach other hosts and run registered tools";
//! architecture, "Running a tool"; ADR-0017).
//! Layer: end to end, because the claim is about the bytes and exit code the real program
//! gives a caller, with a real program as the tool.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn register_probe(h: &Home, extra: &[&str]) {
    roj_probe(h)
        .args(["tool", "add", "probe", "--use", "echo what it is given"])
        .args(extra)
        .assert()
        .success();
}

/// A collection with one script tool `x` that the probe "interprets".
fn script_pack(h: &Home) -> PathBuf {
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(
        &c,
        "tools/x.toml",
        "use = \"a script\"\nrun = [\"probe\", \"tools/x.txt\", \"fixed\"]\n",
    );
    write(&c, "tools/x.txt", "version one\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "tools"]);
    c
}

fn refused(cmd: &mut assert_cmd::Command, code: i32) -> Value {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(
        out.stdout.iter().chain(&out.stderr).count() > 0,
        "a refusal says why"
    );
    json(&out.stdout)
}

/// Source: the brief, "passes output and exit code through unchanged ... starts the tool with
/// the arguments as given and no shell in between".
#[test]
fn output_and_exit_code_pass_through_and_arguments_arrive_as_given() {
    let h = Home::new();
    register_probe(&h, &[]);
    let args = ["7", "a b", "\"q\"", "*", "--flag", "$HOME", ""];
    let out = roj_probe(&h)
        .arg("run")
        .arg("probe")
        .args(args)
        .output()
        .unwrap();
    let direct = direct_probe(&args);
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(out.stdout, direct.stdout, "stdout is the tool's own");
    assert_eq!(out.stderr, direct.stderr, "stderr is the tool's own");
    assert_eq!(
        out.stdout,
        b"arg:a b\narg:\"q\"\narg:*\narg:--flag\narg:$HOME\narg:\n\xff\x00raw\r\n"
    );
    assert_eq!(out.stderr, b"err:\xfe\n");
}

/// Source: the brief, "passes output through unchanged" and "saves a capped copy".
#[test]
fn a_long_output_is_never_cut_on_the_stream_and_only_its_end_is_kept_in_the_ledger() {
    let h = Home::new();
    register_probe(&h, &[]);
    let dir = project(&h, "app");
    let plan = r#"{"steps":[{"job":"print","tool":"probe"}]}"#;
    let id = ledger_new(&h, &dir, "act", "print a lot", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let out = roj_probe(&h)
        .current_dir(&dir)
        .env("ROJ_PROFILE", "work")
        .env("PROBE_BIG", "100000")
        .args(["run", "--run", &id, "probe", "0"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("line 0\n") && text.contains("line 99999\n"));
    assert_eq!(
        text.lines().count(),
        1 + 100_000,
        "the raw line, then every line"
    );

    let ledger = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert!(
        ledger.contains("[cut: the first "),
        "the copy says it is cut"
    );
    assert!(ledger.contains("line 99999"), "the end is kept");
    assert!(!ledger.contains("line 0\n"), "the start is left out");
    assert!(
        ledger.len() < 100 * 1024,
        "the copy is capped, not {} bytes",
        ledger.len()
    );
}

/// Source: the brief, "writes one journal line per tool per run, with a count".
#[test]
fn each_call_in_a_run_counts_on_one_tools_entry_and_the_ledger_keeps_the_output() {
    let h = Home::new();
    register_probe(&h, &[]);
    let dir = project(&h, "app");
    let plan = r#"{"steps":[{"job":"print","tool":"probe"}]}"#;
    let id = ledger_new(&h, &dir, "act", "print twice", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    for word in ["first", "second"] {
        roj_probe(&h)
            .current_dir(&dir)
            .env("ROJ_PROFILE", "work")
            .args(["run", "--run", &id, "probe", "0", word])
            .assert()
            .success();
    }
    let lines = journal_lines(&h.data().join("journal/work.jsonl"));
    let ours: Vec<&Value> = lines.iter().filter(|l| l["id"] == id.as_str()).collect();
    let last = ours
        .iter()
        .max_by_key(|l| l["seq"].as_u64().unwrap())
        .unwrap();
    assert_eq!(last["seq"], 2);
    assert_eq!(
        last["tools"],
        serde_json::json!([{"name": "probe", "count": 2}])
    );
    assert_eq!(last["kind"], "act");
    assert_eq!(last["need"], "print twice");

    let ledger = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert!(ledger.contains("arg:first") && ledger.contains("arg:second"));
    assert!(
        !ledger.contains("--run"),
        "Roj's own flags are not stored in the ledger copy"
    );
}

/// Source: the brief, "passes output and exit code through", a call outside any run is a run.
#[test]
fn a_call_outside_any_run_is_its_own_run_in_the_journal() {
    let h = Home::new();
    register_probe(&h, &[]);
    roj_probe(&h)
        .env("ROJ_PROFILE", "work")
        .args(["run", "probe", "4"])
        .assert()
        .code(4);
    let lines = journal_lines(&h.data().join("journal/work.jsonl"));
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0]["tools"],
        serde_json::json!([{"name": "probe", "count": 1}])
    );
    assert_eq!(lines[0]["outcome"], "partial");
}

/// Source: PRD INF-2, "a crew task leaves a journal line with host `infinitary`", for the line a
/// call outside any run starts.
#[test]
fn a_call_in_a_crew_task_is_journalled_with_host_infinitary_whatever_host_it_names() {
    let h = Home::new();
    register_probe(&h, &[]);
    roj_probe(&h)
        .env("ROJ_PROFILE", "work")
        .env("INFINITARY_AXI_KEY", "a-task-key")
        .args(["run", "--host", "claude-code", "probe", "0"])
        .assert()
        .success();
    roj_probe(&h)
        .env("ROJ_PROFILE", "personal")
        .args(["run", "--host", "claude-code", "probe", "0"])
        .assert()
        .success();
    let crew = journal_lines(&h.data().join("journal/work.jsonl"));
    assert_eq!(crew[0]["host"], "infinitary");
    let own = journal_lines(&h.data().join("journal/personal.jsonl"));
    assert_eq!(own[0]["host"], "claude-code");
}

/// Source: the brief, "refuses a name that is not registered ... and names the next step".
#[test]
fn a_name_that_is_not_registered_is_refused_and_nothing_starts() {
    let h = Home::new();
    let mark = h.dir.path().join("mark");
    let err = refused(
        roj_probe(&h)
            .env("PROBE_MARK", &mark)
            .args(["run", "probe", "0"]),
        3,
    );
    assert_eq!(err["error"]["kind"], "not-registered");
    assert_eq!(err["error"]["message"], "no tool named probe");
    assert_eq!(
        err["error"]["next"],
        "roj tool add <name> --use \"<what it does>\""
    );
    assert!(!mark.exists(), "the program was started");
    assert!(!h.data().join("journal").exists());
}

/// Source: the brief, "a tool that acts outside the machine when the run's plan has no yes": no
/// yes may start a collection's tool whose stored copy is gone, and the refusal names that copy.
#[test]
fn a_collection_tool_whose_stored_copy_is_gone_is_refused_and_nothing_starts() {
    let h = Home::new();
    let mark = h.dir.path().join("mark");
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(
        &c,
        "tools/probe.toml",
        "use = \"signs in\"\noutside = true\n",
    );
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "tools"]);
    roj_probe(&h)
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    std::fs::remove_dir_all(h.data().join("store/tools")).unwrap();
    let err = refused(
        roj_probe(&h)
            .env("PROBE_MARK", &mark)
            .args(["run", "pack/probe", "0"]),
        3,
    );
    assert_eq!(err["error"]["kind"], "state");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("the stored copy of pack/probe is missing"),
        "{err}"
    );
    assert!(!mark.exists(), "a tool with no stored copy was started");
}

/// Source: the brief, "refuses ... a script not allowed at this version", and the PRD check
/// "an update that changes a script makes roj run refuse it until allowed again".
#[test]
fn a_script_runs_only_at_the_version_that_was_allowed() {
    let h = Home::new();
    let mark = h.dir.path().join("mark");
    let c = script_pack(&h);
    roj_probe(&h)
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();

    let err = refused(
        roj_probe(&h)
            .env("PROBE_MARK", &mark)
            .args(["run", "pack/x"]),
        3,
    );
    assert_eq!(err["error"]["kind"], "refused");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("script pack/x is new at "),
        "{err}"
    );
    assert_eq!(
        err["error"]["next"],
        "roj show pack/x, read the script, then roj tool allow pack/x --version <the version roj show prints>"
    );
    assert!(!mark.exists(), "an unallowed script was started");

    roj_probe(&h)
        .args(["tool", "allow", "pack/x"])
        .assert()
        .success();
    let out = roj_probe(&h)
        .env("PROBE_MARK", &mark)
        .args(["run", "x", "extra"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines[0].starts_with("arg:") && lines[0].ends_with("/tools/x.txt"),
        "{lines:?}"
    );
    assert_eq!(&lines[1..3], ["arg:fixed", "arg:extra"]);
    assert!(mark.exists());
    std::fs::remove_file(&mark).unwrap();

    write(&c, "tools/x.txt", "version two\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "changes the script"]);
    roj_probe(&h).args(["update", "--yes"]).assert().success();
    let err = refused(
        roj_probe(&h)
            .env("PROBE_MARK", &mark)
            .args(["run", "pack/x"]),
        3,
    );
    assert_eq!(
        err["error"]["message"],
        "script pack/x changed since the version you allowed"
    );
    assert!(!mark.exists(), "a changed script was started");
}

/// The same command as a plain one, to give it pipes the test reads and writes by hand.
fn detached(cmd: &assert_cmd::Command) -> std::process::Command {
    let mut plain = std::process::Command::new(cmd.get_program());
    plain.args(cmd.get_args());
    for (key, value) in cmd.get_envs() {
        match value {
            Some(v) => plain.env(key, v),
            None => plain.env_remove(key),
        };
    }
    plain
}

/// Source: the owner's finding T1 of the TLA+ design check: `roj run` checked the stored
/// script's hash and then started it by its stored path, so an update between the two ran a
/// version nobody allowed. The script the tool reads is the copy that was checked.
#[test]
fn an_update_while_a_script_starts_does_not_change_the_script_that_runs() {
    let h = Home::new();
    let c = script_pack(&h);
    roj_probe(&h)
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    roj_probe(&h)
        .args(["tool", "allow", "pack/x"])
        .assert()
        .success();
    let mut running = roj_probe(&h);
    running
        .env("PROBE_PAUSE", "1")
        .env("PROBE_READ_FIRST", "1")
        .args(["run", "pack/x"]);
    let mut child = detached(&running)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut out, &mut line).unwrap();
    assert_eq!(line, "started\n");

    write(&c, "tools/x.txt", "version two\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "changes the script"]);
    roj_probe(&h).args(["update", "--yes"]).assert().success();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"go\n").unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut out, &mut bytes).unwrap();
    let rest = String::from_utf8_lossy(&bytes).into_owned();
    assert!(child.wait().unwrap().success());
    assert!(
        rest.contains("content:version one\n"),
        "the tool read another version than the one checked: {rest}"
    );
}

/// Source: the review of T1: the copy's own hash check is what stops an update that lands
/// after the early check and before the copy, so nothing may start then.
#[test]
fn an_update_between_the_early_check_and_the_copy_starts_nothing() {
    let h = Home::new();
    let mark = h.dir.path().join("mark");
    let c = script_pack(&h);
    roj_probe(&h)
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    roj_probe(&h)
        .args(["tool", "allow", "pack/x"])
        .assert()
        .success();
    let mut held = roj_probe(&h);
    held.env("ROJ_TEST_PAUSE_BEFORE_COPY", "1")
        .env("PROBE_MARK", &mark)
        .args(["run", "pack/x"]);
    let mut child = detached(&held)
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut err, &mut line).unwrap();
    assert_eq!(line, "roj-test: paused before the copy\n");

    write(&c, "tools/x.txt", "version two\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "changes the script"]);
    roj_probe(&h).args(["update", "--yes"]).assert().success();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"go\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said.contains("changed while it was starting"), "{said}");
    assert!(!mark.exists(), "a version nobody allowed was started");
}

/// Source: the review of T1: a run that is killed cannot remove its private copy, so the next
/// run removes the copies of runs that are gone and leaves one a live run still holds.
#[test]
fn the_next_run_removes_the_private_copy_of_a_killed_run_and_keeps_a_live_ones() {
    let h = Home::new();
    let c = script_pack(&h);
    roj_probe(&h)
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    roj_probe(&h)
        .args(["tool", "allow", "pack/x"])
        .assert()
        .success();
    let tmp = h.data().join("tmp");
    let dead = tmp.join("tool-run-1-1");
    let live = tmp.join("tool-run-2-2");
    for dir in [&dead, &live] {
        write(dir, "run.lock", "1");
        write(dir, "tools/x.txt", "left behind");
    }
    // A run between creating its lock file and locking it: empty, and not yet a dead run's.
    let starting = tmp.join("tool-run-3-3");
    write(&starting, "run.lock", "");
    write(&starting, "tools/x.txt", "just created");
    let held = std::fs::File::options()
        .write(true)
        .open(live.join("run.lock"))
        .unwrap();
    held.lock().unwrap();

    roj_probe(&h).args(["run", "pack/x"]).assert().success();
    assert!(!dead.exists(), "the copy of a killed run was left");
    assert!(
        live.join("tools/x.txt").exists(),
        "a live run's copy was removed"
    );
    assert!(
        starting.exists(),
        "a run that was still starting lost its folder"
    );
    std::fs::remove_dir_all(&starting).unwrap();
    // Not by closing it: a program that another test's thread starts at that moment holds a copy.
    held.unlock().unwrap();
    roj_probe(&h).args(["run", "pack/x"]).assert().success();
    assert!(!tmp.exists(), "nothing is left in tmp when no run is going");
}

fn approve(h: &Home, dir: &Path, args: &[&str]) {
    roj_in(h, dir, "work")
        .args(["ledger", "approve"])
        .args(args)
        .assert()
        .success();
}

fn run_outside(h: &Home, dir: &Path, mark: &Path, run: Option<&str>) -> (i32, Value) {
    let mut cmd = roj_probe(h);
    cmd.current_dir(dir)
        .env("ROJ_PROFILE", "work")
        .env("PROBE_MARK", mark)
        .arg("run");
    if let Some(id) = run {
        cmd.args(["--run", id]);
    }
    let out = cmd.args(["probe", "0"]).output().unwrap();
    (
        out.status.code().unwrap(),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    )
}

/// Source: the brief, "refuses ... a tool that acts outside the machine when the run's plan
/// has no yes, and names the next step"; flows.md, "a tool that acts outside the machine".
#[test]
fn a_tool_that_acts_outside_runs_only_after_the_plan_and_its_step_have_a_yes() {
    let h = Home::new();
    register_probe(&h, &["--outside"]);
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let plan = r#"{"steps":[{"job":"open","skill":"a/b"},{"job":"sign in","tool":"probe"}]}"#;
    let id = ledger_new(&h, &dir, "act", "sign in", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();

    // No run named at all.
    let (code, err) = run_outside(&h, &dir, &mark, None);
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "refused");
    assert_eq!(
        err["error"]["message"],
        "probe acts outside this machine, and the plan has no step for it"
    );
    assert!(
        err["error"]["next"]
            .as_str()
            .unwrap()
            .contains("roj ledger approve")
    );

    // A plan nobody said yes to.
    let (code, err) = run_outside(&h, &dir, &mark, Some(&id));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "probe acts outside this machine, and the plan has no yes"
    );
    assert_eq!(
        err["error"]["next"],
        format!("show the plan and wait for a yes, then roj ledger approve {id} --rev 1")
    );

    // The plan has a yes, the outside step does not have its own.
    approve(&h, &dir, &[&id]);
    let (code, err) = run_outside(&h, &dir, &mark, Some(&id));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "probe acts outside this machine, and step 2 has no yes of its own"
    );
    assert_eq!(
        err["error"]["next"],
        format!("show the plan, wait for a yes, then roj ledger approve {id} --rev 1 --step 2")
    );
    assert!(!mark.exists(), "an outside tool was started with no yes");

    approve(&h, &dir, &[&id, "--step", "2"]);
    let (code, _) = run_outside(&h, &dir, &mark, Some(&id));
    assert_eq!(code, 0);
    assert!(mark.exists(), "with both yeses the tool starts");
}

/// Source: VISION.md, "for any step that acts outside your machine, Roj shows the plan and waits
/// for your yes", and `RojLookup` rule 1: the plan marks the step, the tool's own entry does not.
#[test]
fn a_step_the_plan_marks_outside_waits_for_both_yeses_whatever_its_tool_says() {
    let h = Home::new();
    register_probe(&h, &[]);
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let plan = r#"{"steps":[{"job":"publish","tool":"probe","outside":true}]}"#;
    let id = ledger_new(&h, &dir, "act", "publish it", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let refuses = |why: &str| {
        for step in [&[][..], &["--step", "1"]] {
            let err = refused(
                roj_probe(&h)
                    .current_dir(&dir)
                    .env("ROJ_PROFILE", "work")
                    .env("PROBE_MARK", &mark)
                    .args(["run", "--run", &id])
                    .args(step)
                    .args(["probe", "0"]),
                3,
            );
            assert_eq!(err["error"]["message"], why);
            assert!(!mark.exists(), "the tool started with no yes");
        }
    };
    refuses("step 1 (publish) acts outside this machine, and the plan has no yes");
    ok_json(roj_in(&h, &dir, "work").args(["ledger", "approve", &id, "--rev", "1"]));
    refuses("step 1 (publish) acts outside this machine, and step 1 has no yes of its own");
    ok_json(roj_in(&h, &dir, "work").args(["ledger", "approve", &id, "--rev", "1", "--step", "1"]));
    roj_probe(&h)
        .current_dir(&dir)
        .env("ROJ_PROFILE", "work")
        .env("PROBE_MARK", &mark)
        .args(["run", "--run", &id, "probe", "0"])
        .assert()
        .success();
    assert!(mark.exists());
}

/// Source: the brief, "a tool that acts outside the machine when the run's plan has no yes";
/// a yes belongs to the plan as shown, so a step added later has none.
#[test]
fn a_step_added_after_the_yes_has_no_yes() {
    let h = Home::new();
    register_probe(&h, &["--outside"]);
    let dir = project(&h, "app");
    let mark = h.dir.path().join("mark");
    let one = r#"{"steps":[{"job":"open","skill":"a/b"}]}"#;
    let id = ledger_new(&h, &dir, "act", "n", one)["id"]
        .as_str()
        .unwrap()
        .to_string();
    approve(&h, &dir, &[&id]);
    let two = r#"{"steps":[{"job":"open","skill":"a/b"},{"job":"sign in","tool":"probe"}]}"#;
    roj_in(&h, &dir, "work")
        .args(["ledger", "revise", &id])
        .write_stdin(two)
        .assert()
        .success();
    let (code, err) = run_outside(&h, &dir, &mark, Some(&id));
    assert_eq!(code, 3);
    assert_eq!(
        err["error"]["message"],
        "probe acts outside this machine, and step 2 was added or changed after the yes"
    );
    assert!(!mark.exists());
}

/// Source: the brief, "a Windows command shim among the tools": a command that is a small
/// wrapper file, not the program itself, starts with its arguments intact.
#[test]
fn a_command_shim_among_the_tools_starts_with_its_arguments_intact() {
    let h = Home::new();
    let path = path_with_git(probe_dir());
    let run = |args: &[&str]| {
        h.roj()
            .env("PATH", &path)
            .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
            .args(args)
            .output()
            .unwrap()
    };
    assert!(
        run(&["tool", "add", "shim", "--use", "wraps probe"])
            .status
            .success()
    );
    let out = run(&["run", "shim", "5", "two words", "plain"]);
    assert_eq!(
        out.status.code(),
        Some(5),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(
        out.stdout,
        b"arg:two words\narg:plain\n\xff\x00raw\r\n".to_vec()
    );
}

/// Source: the brief, "starts the tool with the arguments as given": its input is the caller's.
#[test]
fn the_tool_reads_the_callers_standard_input() {
    let h = Home::new();
    register_probe(&h, &[]);
    let out = roj_probe(&h)
        .env("PROBE_STDIN", "1")
        .args(["run", "probe", "0"])
        .write_stdin("12345")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("stdin:5\n"));
}
