//! Intent: one ledger file is changed by several commands at once (a `roj check` that ends while
//! the user stops the run, a plan revised while a yes is on its way), and none of them may undo
//! what another saved; a yes names the plan revision it was given for; `roj done` ends the
//! ledger before the journal; and a run with a yes can still be stopped (ROJ-95 findings L1 to
//! L5: reproduced there with the real program, each by the steps below).
//! Layer: end to end, because the order of two real processes and the ledger file they share are
//! the facts. A check that holds itself open on two named pipes lets the test change the ledger
//! at a known moment without a sleep.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

const PLAN: &str = r#"{"steps":[
  {"job":"verify","checks":["hold"]},
  {"job":"debug","skill":"a/debug"},
  {"job":"post","skill":"a/post","outside":true}]}"#;

fn ledger(h: &Home, dir: &Path, args: &[&str]) -> Value {
    ok_json(roj_in(h, dir, "work").arg("ledger").args(args))
}

fn show(h: &Home, dir: &Path, id: &str) -> Value {
    ledger(h, dir, &["show", id])
}

/// A project whose only check, `hold`, runs until the test lets it go.
#[cfg(unix)]
struct Held {
    h: Home,
    dir: PathBuf,
    id: String,
    ready: PathBuf,
    release: PathBuf,
}

#[cfg(unix)]
fn held(plan: &str) -> Held {
    held_by(plan, "cat")
}

/// As [`held`], with `reader` as the program the check starts to wait on the release pipe.
#[cfg(unix)]
fn held_by(plan: &str, reader: &str) -> Held {
    let h = Home::new();
    let ready = h.dir.path().join("ready.fifo");
    let release = h.dir.path().join("release.fifo");
    for f in [&ready, &release] {
        assert!(
            std::process::Command::new("mkfifo")
                .arg(f)
                .status()
                .unwrap()
                .success()
        );
    }
    let command = format!(
        "sh -c 'echo up > {}; {reader} {}'",
        ready.display(),
        release.display()
    );
    let dir = project_with_checks(&h, "app", &[("hold", &command)]);
    let id = ledger_new(&h, &dir, "bug", "n", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    for args in [
        vec!["approve", &id],
        vec!["state", &id, "--to", "running"],
        vec!["step", &id, "1", "--state", "running"],
    ] {
        ledger(&h, &dir, &args);
    }
    Held {
        h,
        dir,
        id,
        ready,
        release,
    }
}

#[cfg(unix)]
impl Held {
    /// Runs `roj check` on step 1, calls `meanwhile` once the check command is running, then
    /// lets the check end and returns what `roj check` printed.
    fn check_while(&self, meanwhile: impl FnOnce()) -> Value {
        let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("roj"))
            .env("ROJ_HOME", self.h.dir.path().join("roj-home"))
            .env("HOME", self.h.dir.path())
            .env("ROJ_FORMAT", "json")
            .env("ROJ_PROFILE", "work")
            .current_dir(&self.dir)
            .args(["check", "--run", &self.id, "--step", "1"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // The read returns once the check runs; a thread keeps a roj that refused to start
        // from leaving the test waiting for a writer that never comes.
        let (sent, received) = std::sync::mpsc::channel();
        let ready = self.ready.clone();
        std::thread::spawn(move || {
            let _ = sent.send(std::fs::read_to_string(ready));
        });
        if received
            .recv_timeout(std::time::Duration::from_secs(30))
            .is_err()
        {
            let _ = child.kill();
            let out = child.wait_with_output().unwrap();
            panic!("the check never started: {:?}", out.status);
        }
        meanwhile();
        let release = let_go(self.release.clone());
        let out = child.wait_with_output().unwrap();
        assert!(
            release.was_read(),
            "the held check did not wait to be let go: {out:?}"
        );
        assert!(out.status.success(), "roj check exit {:?}", out.status);
        json(&out.stdout)
    }
}

/// Source: a bug in these tests: with `cat` unable to start, the check ended on its own and the
/// test waited forever to write the release pipe that nothing would read.
#[cfg(unix)]
#[test]
#[should_panic(expected = "the held check did not wait to be let go")]
fn a_check_that_ends_before_it_is_let_go_fails_the_test_instead_of_hanging_it() {
    held_by(PLAN, "/nonexistent/cat").check_while(|| {});
}

/// Source: ROJ-95 L1, reproduced: a stopped run came back to `running` when a check that began
/// before the stop ended and saved its older copy, and then moved on to `done`.
#[cfg(unix)]
#[test]
fn a_check_that_ends_after_the_user_stopped_the_run_leaves_it_stopped() {
    let t = held(PLAN);
    let out = t.check_while(|| {
        ledger(
            &t.h,
            &t.dir,
            &[
                "state",
                &t.id,
                "--to",
                "stopped",
                "--reason",
                "user said stop",
            ],
        );
    });
    assert_eq!(out["result"], "passed");
    assert!(
        out["not_recorded"].as_str().unwrap().contains("stopped"),
        "roj check says it wrote nothing: {out}"
    );
    let shown = show(&t.h, &t.dir, &t.id);
    assert_eq!(shown["state"], "stopped");
    assert_eq!(
        shown["steps"][0]["state"], "running",
        "a stopped run's steps stay as the stop left them"
    );
    let text = std::fs::read_to_string(ledger_file(&t.h, &t.id)).unwrap();
    assert!(!text.contains("step 1 done"));
}

/// Source: ROJ-95 L1, reproduced with `roj done --outcome dropped`: the journal said dropped
/// while the ledger said running.
#[cfg(unix)]
#[test]
fn a_run_dropped_while_its_check_runs_stays_stopped_in_the_ledger() {
    let t = held(PLAN);
    register(&t.h, &real_pack(&t.h));
    ok_json(roj_in(&t.h, &t.dir, "work").args([
        "load",
        "pack/systematic-debugging",
        "--run",
        &t.id,
    ]));
    t.check_while(|| {
        ok_json(roj_in(&t.h, &t.dir, "work").args([
            "done",
            "--run",
            &t.id,
            "--outcome",
            "dropped",
        ]));
    });
    assert_eq!(show(&t.h, &t.dir, &t.id)["state"], "stopped");
}

/// Source: ROJ-95 L1, reproduced: a plan revision made while a check ran, with the yes given
/// for it, was rolled back when the check saved.
#[cfg(unix)]
#[test]
fn a_plan_revised_while_a_check_runs_keeps_its_revision_and_gets_the_checks_proof() {
    let t = held(PLAN);
    let revised = r#"{"steps":[
      {"job":"verify","checks":["hold"]},
      {"job":"debug-ci","skill":"a/debug"},
      {"job":"post","skill":"a/post","outside":true}]}"#;
    t.check_while(|| {
        ok_json(
            roj_in(&t.h, &t.dir, "work")
                .args(["ledger", "revise", &t.id])
                .write_stdin(revised),
        );
    });
    let shown = show(&t.h, &t.dir, &t.id);
    assert_eq!(shown["revision"], 2);
    assert_eq!(shown["steps"][1]["job"], "debug-ci");
    assert_eq!(
        shown["steps"][0]["state"], "done",
        "the check's result is kept too"
    );
}

/// Source: ROJ-95 L2, from the model: any two saves of one ledger may lose one. Eight commands
/// that each add one history line, started together, must leave eight lines.
#[test]
fn commands_changing_one_ledger_at_once_each_keep_their_change() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("hold", "git --version")]);
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    let design = h.dir.path().join("design.md");
    std::fs::write(&design, "# design").unwrap();
    for _round in 0..3 {
        let children: Vec<_> = (0..8)
            .map(|_| {
                let mut c = std::process::Command::new(assert_cmd::cargo::cargo_bin("roj"));
                c.env("ROJ_HOME", h.dir.path().join("roj-home"))
                    .env("HOME", h.dir.path())
                    .env("ROJ_FORMAT", "json")
                    .env("ROJ_PROFILE", "work")
                    .current_dir(&dir)
                    .args(["ledger", "design", &id, "--file"])
                    .arg(&design)
                    .stdout(std::process::Stdio::null());
                c.spawn().unwrap()
            })
            .collect();
        for mut c in children {
            assert!(c.wait().unwrap().success());
        }
    }
    let text = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    assert_eq!(text.matches("- design saved ").count(), 24);
}

/// Source: ROJ-95 L3, reproduced: a yes given for revision 1 was recorded for revision 2 after
/// the plan changed, including the yes for an outside step that had changed into a deletion.
#[test]
fn a_yes_for_an_older_revision_is_refused_and_records_nothing() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("hold", "git --version")]);
    let id = ledger_new(&h, &dir, "bug", "n", PLAN)["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(show(&h, &dir, &id)["revision"], 1);
    let text = roj_in(&h, &dir, "work")
        .args(["--format", "text", "ledger", "show", &id])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&text.stdout).contains("· revision 1 ·"),
        "show prints the revision a yes must name"
    );
    let revised = r#"{"steps":[
      {"job":"verify","checks":["hold"]},
      {"job":"debug","skill":"a/debug"},
      {"job":"delete-branch","skill":"a/post","outside":true}]}"#;
    ok_json(
        roj_in(&h, &dir, "work")
            .args(["ledger", "revise", &id])
            .write_stdin(revised),
    );
    let before = std::fs::read(ledger_file(&h, &id)).unwrap();
    for args in [
        vec!["approve", &id, "--rev", "1"],
        vec!["approve", &id, "--rev", "1", "--step", "3"],
    ] {
        let (code, err) = fails(roj_in(&h, &dir, "work").arg("ledger").args(args));
        assert_eq!(code, 3);
        assert_eq!(err["error"]["kind"], "state");
        assert_eq!(
            err["error"]["message"],
            "the yes is for revision 1 but the plan is at revision 2"
        );
    }
    assert_eq!(std::fs::read(ledger_file(&h, &id)).unwrap(), before);

    let out = ledger(&h, &dir, &["approve", &id, "--rev", "2"]);
    assert_eq!(out["state"], "approved");
    let text = std::fs::read_to_string(ledger_file(&h, &id)).unwrap();
    let approvals = text
        .lines()
        .find(|l| l.starts_with("approvals: "))
        .unwrap()
        .to_string();
    assert!(approvals.contains(r#""rev":2"#), "{approvals}");
}

/// Source: ROJ-95 L5, reproduced: "a approved run cannot move to stopped", for the state
/// command and for `roj done --outcome dropped`, with no step started.
#[test]
fn a_run_with_a_yes_and_no_step_started_can_be_stopped_or_dropped() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("hold", "git --version")]);
    register(&h, &real_pack(&h));
    let plan = r#"{"steps":[{"job":"debug","skill":"a/debug"}]}"#;
    let new = |need: &str| {
        let id = ledger_new(&h, &dir, "bug", need, plan)["id"]
            .as_str()
            .unwrap()
            .to_string();
        ledger(&h, &dir, &["approve", &id]);
        id
    };
    let one = new("one");
    let out = ledger(
        &h,
        &dir,
        &["state", &one, "--to", "stopped", "--reason", "no"],
    );
    assert_eq!(out["state"], "stopped");

    let two = new("two");
    ok_json(roj_in(&h, &dir, "work").args(["load", "pack/systematic-debugging", "--run", &two]));
    ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &two, "--outcome", "dropped"]));
    assert_eq!(show(&h, &dir, &two)["state"], "stopped");
}

/// Source: ROJ-95 L4, from the model: `roj done` wrote the journal line before the ledger, so a
/// run cut short between them read as dropped in the journal while its ledger still ran. When
/// the ledger cannot be written, the journal must not have been.
#[cfg(unix)]
#[test]
fn a_done_that_cannot_write_the_ledger_leaves_the_journal_open() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("hold", "git --version")]);
    register(&h, &real_pack(&h));
    let plan = r#"{"steps":[{"job":"debug","skill":"a/debug"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "n", plan)["id"]
        .as_str()
        .unwrap()
        .to_string();
    ledger(&h, &dir, &["approve", &id]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ok_json(roj_in(&h, &dir, "work").args(["load", "pack/systematic-debugging", "--run", &id]));
    let folder = ledger_file(&h, &id).parent().unwrap().to_path_buf();
    let set = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    set(0o555).unwrap();
    // A folder that cannot be written does not stop root, which makes the test mean nothing.
    let probe = std::fs::write(folder.join("probe"), "x").is_ok();
    let out = roj_in(&h, &dir, "work")
        .args(["done", "--run", &id, "--outcome", "dropped"])
        .output()
        .unwrap();
    set(0o755).unwrap();
    assert!(!probe, "this test needs a folder the program cannot write");
    assert!(
        !out.status.success(),
        "done must fail with the ledger unwritable"
    );
    let outcomes = journal_outcomes(&h, &id);
    assert_eq!(
        outcomes,
        ["started"],
        "the journal says the run ended while its ledger still runs"
    );

    ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &id, "--outcome", "dropped"]));
    assert_eq!(show(&h, &dir, &id)["state"], "stopped");
}

/// The outcome of each journal line of the run, oldest first, from every journal file of the
/// scratch home.
#[cfg(unix)]
fn journal_outcomes(h: &Home, id: &str) -> Vec<String> {
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "jsonl") {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    files(&h.dir.path().join("roj-home"), &mut all);
    let mut lines: Vec<Value> = all.iter().flat_map(|f| journal_lines(f)).collect();
    lines.retain(|l| l["id"] == id);
    lines.sort_by_key(|l| l["seq"].as_u64());
    lines
        .iter()
        .map(|l| l["outcome"].as_str().unwrap().to_string())
        .collect()
}

/// Source: the ROJ-95 design, "every save re-reads under the lock and re-checks its move": a
/// step the plan replaced while its checks ran must not be marked done on the old step's checks.
#[cfg(unix)]
#[test]
fn a_step_replaced_while_its_check_runs_gets_no_result() {
    let t = held(PLAN);
    let revised = r#"{"steps":[
      {"job":"verify-again","checks":["hold"]},
      {"job":"debug","skill":"a/debug"},
      {"job":"post","skill":"a/post","outside":true}]}"#;
    // Step 1 is running in `held`, so the revision must keep it; a plan whose first step is
    // still planned is the documented flow, so the test moves it back first.
    ledger(&t.h, &t.dir, &["step", &t.id, "1", "--state", "planned"]);
    let out = t.check_while(|| {
        ok_json(
            roj_in(&t.h, &t.dir, "work")
                .args(["ledger", "revise", &t.id])
                .write_stdin(revised),
        );
    });
    assert!(
        out["not_recorded"].as_str().unwrap().contains("replaced"),
        "{out}"
    );
    let shown = show(&t.h, &t.dir, &t.id);
    assert_eq!(shown["steps"][0]["job"], "verify-again");
    assert_eq!(shown["steps"][0]["state"], "planned");
}
