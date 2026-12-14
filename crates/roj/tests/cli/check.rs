//! Intent: `roj check` runs the project's own format, lint and test commands from `[checks]`,
//! saves the output in the ledger and stops the run on a failure (brief: "Add roj check, which
//! runs the project's format, lint and test commands from [checks], saves the output in the
//! ledger and stops the run on a failure"; ADR-0011).
//! Layer: end to end, because the exit code, the ledger file and the real child process are
//! the facts. `git` stands in for a project's tools: it is always installed and fails with a
//! message on a bad argument.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;

const GOOD: &str = "git --version";
const BAD: &str = "git rev-parse --verify no-such-ref";

fn running_ledger(h: &Home, dir: &std::path::Path) -> String {
    let plan = r#"{"steps":[{"job":"build","skill":"a/b"},{"job":"verify","checks":["format","lint","test"]}]}"#;
    let id = ledger_new(h, dir, "bug", "n", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    for args in [
        vec!["approve", &id],
        vec!["state", &id, "--to", "running"],
        vec!["step", &id, "1", "--state", "running"],
        vec!["step", &id, "1", "--state", "done"],
        vec!["state", &id, "--to", "checking"],
    ] {
        ok_json(roj_in(h, dir, "work").arg("ledger").args(args));
    }
    id
}

/// Source: the brief, "runs the project's format, lint and test commands".
#[test]
fn every_check_runs_in_order_and_a_pass_exits_zero_with_proof_in_the_ledger() {
    let h = Home::new();
    let dir = project_with_checks(
        &h,
        "app",
        &[("format", GOOD), ("lint", GOOD), ("test", GOOD)],
    );
    let id = running_ledger(&h, &dir);
    let out = ok_json(roj_in(&h, &dir, "work").args(["check", "--run", &id]));
    assert_eq!(out["result"], "passed");
    let names: Vec<&str> = out["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["format", "lint", "test"]);
    assert!(
        out["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["status"] == "pass" && c["exit"] == 0)
    );
    assert_eq!(
        out["step"], 2,
        "the proof goes to the step that lists checks"
    );

    let shown = ok_json(roj_in(&h, &dir, "work").args(["ledger", "show", &id]));
    assert_eq!(shown["steps"][1]["state"], "done");
    let text = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert!(
        text.contains("$ git --version\npass: exit 0\ngit version "),
        "{text}"
    );
    ok_json(roj_in(&h, &dir, "work").args(["ledger", "state", &id, "--to", "done"]));
}

/// Source: the brief, "stops the run on a failure"; flows.md step 8, "the run stops with the
/// output; nothing is claimed done".
#[test]
fn a_failed_check_stops_the_run_keeps_its_output_and_blocks_done() {
    let h = Home::new();
    let dir = project_with_checks(
        &h,
        "app",
        &[("format", GOOD), ("lint", BAD), ("test", GOOD)],
    );
    let id = running_ledger(&h, &dir);
    let (code, out) = {
        let o = roj_in(&h, &dir, "work")
            .args(["check", "--run", &id])
            .output()
            .unwrap();
        (o.status.code().unwrap(), json(&o.stdout))
    };
    assert_eq!(code, 3);
    assert_eq!(out["result"], "failed");
    assert_eq!(out["failed_check"], "lint");
    assert_eq!(out["stopped_run"], id.as_str());
    let statuses: Vec<&str> = out["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["status"].as_str().unwrap())
        .collect();
    assert_eq!(
        statuses,
        ["pass", "fail", "skipped"],
        "the test check is not run after the failure"
    );
    assert_eq!(out["checks"][1]["exit"], 128);
    let tail = out["checks"][1]["tail"].as_array().unwrap();
    assert!(
        tail.iter()
            .any(|l| l.as_str().unwrap().contains("Needed a single revision")),
        "{tail:?}"
    );

    let shown = ok_json(roj_in(&h, &dir, "work").args(["ledger", "show", &id]));
    assert_eq!(shown["state"], "stopped");
    assert_eq!(shown["steps"][1]["state"], "failed");
    let text = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert!(text.contains("fail: exit 128"));
    assert!(text.contains("- stopped ") && text.contains("check lint failed in step 2 (verify)"));
    let (code, _) = fails(roj_in(&h, &dir, "work").args(["ledger", "state", &id, "--to", "done"]));
    assert_eq!(code, 3, "a stopped run cannot be claimed done");
}

/// Source: tech spec, `roj check`, `--keep-going`: the remaining checks run after a failure.
#[test]
fn keep_going_runs_the_checks_after_a_failure_and_still_fails() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("lint", BAD), ("test", GOOD)]);
    let o = roj_in(&h, &dir, "work")
        .args(["check", "--keep-going"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
    let out = json(&o.stdout);
    assert_eq!(out["checks"][1]["status"], "pass");
    assert_eq!(out["failed_check"], "lint");
    assert_eq!(
        out["stopped_run"],
        serde_json::Value::Null,
        "no ledger was named"
    );
}

/// Source: tech spec, `roj check`: "a timeout reports the check as failed" and a command that
/// cannot start is a failed check, not a crash.
#[test]
fn a_check_that_times_out_or_cannot_start_is_a_failed_check() {
    let h = Home::new();
    // A git alias that sleeps stands for a test that hangs.
    let slow = r#"git -c "alias.slow=!sleep 5" slow"#;
    let dir = project_with_checks(
        &h,
        "app",
        &[("slow", slow), ("missing", "no-such-program-here --x")],
    );
    let o = roj_in(&h, &dir, "work")
        .args(["check", "slow", "--timeout", "1", "--keep-going"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
    let out = json(&o.stdout);
    assert_eq!(out["checks"][0]["timed_out"], true);
    assert_eq!(out["checks"][0]["status"], "fail");

    let o = roj_in(&h, &dir, "work")
        .args(["check", "missing"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
    let out = json(&o.stdout);
    assert_eq!(out["checks"][0]["status"], "fail");
    assert!(
        out["checks"][0]["tail"][0]
            .as_str()
            .unwrap()
            .starts_with("cannot start:")
    );
}

/// Source: tech spec, `roj check` failures: no `[checks]` is `not-found` and says what proposes them.
#[test]
fn a_project_with_no_checks_or_an_unknown_check_name_is_refused_with_the_way_out() {
    let h = Home::new();
    let dir = project(&h, "bare");
    let (code, err) = fails(roj_in(&h, &dir, "work").arg("check"));
    assert_eq!(code, 5);
    assert_eq!(err["error"]["kind"], "not-found");
    assert_eq!(err["error"]["next"], "roj setup --checks");
    let dir = project_with_checks(&h, "app", &[("test", GOOD)]);
    let (_, err) = fails(roj_in(&h, &dir, "work").args(["check", "lint"]));
    assert_eq!(err["error"]["message"], "no check named lint");
    assert_eq!(err["error"]["next"], "the checks are test");
}

/// Source: the brief, "saves the output in the ledger": a step is marked done only on the proof
/// of every check it lists, and with a ledger the step's own checks are the default.
#[test]
fn with_a_ledger_the_steps_own_checks_run_and_a_subset_never_marks_it_done() {
    let h = Home::new();
    let dir = project_with_checks(
        &h,
        "app",
        &[
            ("format", GOOD),
            ("lint", GOOD),
            ("test", GOOD),
            ("extra", BAD),
        ],
    );
    let id = running_ledger(&h, &dir);
    let part = ok_json(roj_in(&h, &dir, "work").args(["check", "lint", "--run", &id]));
    assert_eq!(part["result"], "passed");
    let shown = ok_json(roj_in(&h, &dir, "work").args(["ledger", "show", &id]));
    assert_eq!(
        shown["steps"][1]["state"], "planned",
        "one passing check of three is not a done step"
    );
    let all = ok_json(roj_in(&h, &dir, "work").args(["check", "--run", &id]));
    let names: Vec<&str> = all["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["format", "lint", "test"],
        "the extra check is not the step's"
    );
    let shown = ok_json(roj_in(&h, &dir, "work").args(["ledger", "show", &id]));
    assert_eq!(shown["steps"][1]["state"], "done");
}

/// Source: the brief, "A check ... has a timeout": a check that times out leaves nothing
/// running behind it, because what it started would keep writing into the next check's output.
#[cfg(unix)]
#[test]
fn a_timed_out_check_takes_what_it_started_with_it() {
    let h = Home::new();
    let pid_file = h.dir.path().join("grandchild.pid");
    let command = format!("sh -c 'sleep 60 & echo $! > {}; wait'", pid_file.display());
    let dir = project_with_checks(&h, "app", &[("slow", &command)]);
    let out = roj_in(&h, &dir, "work")
        .args(["check", "--timeout", "1"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let pid = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .to_string();
    let alive = std::process::Command::new("kill")
        .args(["-0", &pid])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success();
    assert!(!alive, "the grandchild {pid} is still running");
}

/// Source: the brief, "a failed check stops a run": a command cancelled by a signal is not a
/// failed check, so the check it was running goes down with it, its output is kept, and the
/// step and run keep their states.
#[cfg(unix)]
#[test]
fn a_terminated_roj_stops_the_check_it_was_running_and_leaves_the_run_as_it_was() {
    let h = Home::new();
    // The check reports its pid through a named pipe, so the read returns only once the check
    // is running and needs no sleep. A helper thread does the read, because opening a pipe
    // blocks until a writer opens it: if roj refuses before starting the check, the test must
    // fail with roj's exit status instead of waiting for a writer that never comes.
    let pid_file = h.dir.path().join("child.pid");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&pid_file)
            .status()
            .unwrap()
            .success()
    );
    let command = format!("sh -c 'echo $$ > {}; sleep 60'", pid_file.display());
    let dir = project_with_checks(&h, "app", &[("slow", &command)]);
    let plan = r#"{"steps":[{"job":"verify","checks":["slow"]}]}"#;
    let id = ledger_new(&h, &dir, "bug", "n", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    for args in [
        vec!["approve", &id],
        vec!["state", &id, "--to", "running"],
        vec!["step", &id, "1", "--state", "running"],
    ] {
        ok_json(roj_in(&h, &dir, "work").arg("ledger").args(args));
    }
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("roj"))
        .env("ROJ_HOME", h.dir.path().join("roj-home"))
        .env("HOME", h.dir.path())
        .env("ROJ_FORMAT", "json")
        .env("ROJ_PROFILE", "work")
        .current_dir(&dir)
        .args(["check", "--run", &id, "--step", "1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let (sent, received) = std::sync::mpsc::channel();
    let reader_file = pid_file.clone();
    std::thread::spawn(move || {
        let _ = sent.send(std::fs::read_to_string(reader_file));
    });
    let Ok(read) = received.recv_timeout(std::time::Duration::from_secs(30)) else {
        let _ = child.kill();
        let status = child.wait().unwrap();
        panic!("the check never started; roj check ended with {status}");
    };
    let pid = read.unwrap().trim().to_string();
    let _ = std::process::Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(3), "roj ends non-zero");
    let alive = std::process::Command::new("kill")
        .args(["-0", &pid])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success();
    assert!(!alive, "the check {pid} is still running");
    let shown = ok_json(roj_in(&h, &dir, "work").args(["ledger", "show", &id]));
    assert_eq!(shown["state"], "running");
    assert_eq!(shown["steps"][0]["state"], "running");
}
