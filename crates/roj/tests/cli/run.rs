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

/// Source: the brief, "a tool that acts outside the machine when the run's plan has no yes": a
/// collection tool whose stored entry is gone would read as not outside, so it must not start.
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
        "roj show pack/x, read the script, then roj tool allow pack/x"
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
    let started = h.dir.path().join("started");
    let go = h.dir.path().join("go");
    let running = {
        let mut cmd = roj_probe(&h);
        cmd.env("PROBE_STARTED", &started)
            .env("PROBE_WAIT_FOR", &go)
            .env("PROBE_READ_FIRST", "1")
            .args(["run", "pack/x"])
            .timeout(std::time::Duration::from_secs(60));
        std::thread::spawn(move || cmd.output().unwrap())
    };
    while !started.exists() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    write(&c, "tools/x.txt", "version two\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "changes the script"]);
    roj_probe(&h).args(["update", "--yes"]).assert().success();
    write(h.dir.path(), "go", "go");
    let out = running.join().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        stdout.contains("content:version one\n"),
        "the tool read another version than the one checked: {stdout}"
    );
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
