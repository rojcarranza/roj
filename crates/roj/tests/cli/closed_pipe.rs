//! Intent: a command whose reader closed the pipe ends normally, not in a panic (issue #78:
//! "A closed pipe gives a normal exit"). Normal is the exit code the command gives a reader
//! that stayed, and no message.
//! Layer: end to end, because the panic was in how the real program writes its real streams.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::process::{Command, Output, Stdio};

/// The writing end of a pipe whose reader is already gone, so no run races the reader.
fn closed_pipe() -> std::io::PipeWriter {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer
}

fn run(h: &Home, format: &str, args: &[&str], stdout: impl Into<Stdio>) -> Output {
    let mut cmd = h.command();
    cmd.args(["--format", format]).args(args).stdout(stdout);
    cmd.stderr(Stdio::piped())
        .spawn()
        .unwrap()
        .wait_with_output()
        .unwrap()
}

/// Source: issue #78's reproduction, `roj list --format json` piped into a program that is not
/// there, for every format.
#[test]
fn a_result_nobody_reads_ends_with_success_and_no_message() {
    let h = Home::new();
    for format in ["json", "agent", "text"] {
        let out = run(&h, format, &["list"], closed_pipe());
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{format}");
        assert_eq!(out.status.code(), Some(0), "{format}");
    }
}

/// Source: issue #78, for JSON errors, which go to standard output. The exit code is then all a
/// script has left to read (tech spec chapter 6: 5 is not found, 2 is usage).
#[test]
fn a_json_error_nobody_reads_keeps_its_exit_code() {
    let h = Home::new();
    for (args, code) in [(&["show", "nothing/here"][..], 5), (&["load"][..], 2)] {
        let out = run(&h, "json", args, closed_pipe());
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{args:?}");
        assert_eq!(out.status.code(), Some(code), "{args:?}");
    }
}

/// Source: issue #78, for `roj ... 2>&1 | reader`, where agent and usage errors go down the
/// same closed pipe.
#[test]
fn an_error_sent_down_the_same_closed_pipe_keeps_its_exit_code() {
    let h = Home::new();
    for (format, args, code) in [
        ("agent", &["show", "nothing/here"][..], 5),
        ("agent", &["load"][..], 2),
        ("text", &["load"][..], 2),
    ] {
        let pipe = closed_pipe();
        let mut cmd: Command = h.command();
        cmd.args(["--format", format]).args(args);
        cmd.stderr(pipe.try_clone().unwrap()).stdout(pipe);
        assert_eq!(
            cmd.status().unwrap().code(),
            Some(code),
            "{format} {args:?}"
        );
    }
}

/// Source: issue #78, and the tech spec on `roj run --run` for a forgotten run: "the tool's exit
/// code passes through". What roj adds about the run goes down the closed pipe too.
#[test]
fn a_notice_nobody_reads_leaves_the_tool_s_exit_code() {
    let h = Home::new();
    // Only a project store remembers what was forgotten once its lines are gone.
    ok_json(
        h.roj()
            .args(["setup", "--profile", "work", "--memory", "project"]),
    );
    ok_json(roj_probe(&h).args(["tool", "add", "probe", "--use", "print its arguments"]));
    let dir = project(&h, "app");
    let plan = r#"{"steps":[{"job":"print","tool":"probe"}]}"#;
    let ledger = ledger_new(&h, &dir, "act", "print a line", plan);
    let id = ledger["id"].as_str().unwrap();
    let run = |stderr: Stdio| {
        h.command()
            .env("PATH", path_with_git(probe_dir()))
            .env("ROJ_PROFILE", "work")
            .current_dir(&dir)
            .args(["run", "--run", id, "probe", "7"])
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .unwrap()
            .wait_with_output()
            .unwrap()
    };
    let recorded = run(Stdio::piped());
    assert_eq!(recorded.status.code(), Some(7), "{recorded:?}");
    ok_json(roj_in(&h, &dir, "work").args(["forget", "--project", "app", "--yes"]));
    let said = String::from_utf8_lossy(&run(Stdio::piped()).stderr).into_owned();
    assert!(said.contains("roj could not record this run"), "{said}");

    assert_eq!(run(closed_pipe().into()).status.code(), Some(7));
}

/// Source: issue #78, "ends with a normal error instead of a panic", for a write that fails for
/// another reason: a result cut short by a full disk must not look like a whole one.
/// Linux only: `/dev/full` is the one place a write fails with no space left on demand.
#[cfg(target_os = "linux")]
#[test]
fn a_result_a_full_disk_cuts_short_is_an_io_error() {
    let h = Home::new();
    for format in ["json", "agent"] {
        let full = std::fs::File::options()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let out = run(&h, format, &["list"], full);
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "error: io\nmessage: cannot write the result to standard output: No space left on device (os error 28)\n",
            "{format}"
        );
        assert_eq!(out.status.code(), Some(1), "{format}");
    }
}
