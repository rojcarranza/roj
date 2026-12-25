//! Intent: a question roj cannot write to standard error counts as a no, and the command ends
//! normally instead of in a panic (found while fixing issue #78). Normal is what the command
//! does when no terminal can ask.
//! Layer: end to end, because the panic was in how the real program writes to its real standard
//! error, and only a real terminal on standard input makes it ask. Unix only, because the tests
//! have no terminal to give it on Windows.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::io::Write;
use std::process::{Command, Output, Stdio};

/// Runs `cmd` for a person whose terminal is on standard input and whose standard error goes to
/// a reader that has gone. `typed` already waits on the terminal, so a program that read an
/// answer would get this one.
fn run_unseen(mut cmd: Command, typed: &str) -> Output {
    let (mut keyboard, terminal) = pseudo_terminal();
    keyboard.write_all(typed.as_bytes()).unwrap();
    let (reader, closed) = std::io::pipe().unwrap();
    drop(reader);
    cmd.stdin(terminal)
        .stdout(Stdio::piped())
        .stderr(closed)
        .spawn()
        .unwrap()
        .wait_with_output()
        .unwrap()
}

/// Source: the follow-up's own case, `roj note "text"` with standard error on a closed pipe.
/// A missing yes is `refused`, exit code 3 (tech spec chapter 6).
#[test]
fn a_yes_typed_to_a_question_nobody_saw_writes_no_note() {
    let h = Home::new();
    let before = snapshot(h.dir.path());
    let mut cmd = h.command();
    cmd.args(["note", "I prefer small pull requests"]);
    let out = run_unseen(cmd, "y\n");
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert_eq!(json(&out.stdout)["error"]["kind"], "refused");
    assert_eq!(snapshot(h.dir.path()), before);
}

/// Source: the same ask for roj's other kind of question, a numbered choice. The tech spec's
/// overlaps rule says what no answer means: the skill registers and no preference is written.
#[test]
fn a_number_typed_to_a_choice_nobody_saw_picks_nothing() {
    let h = Home::new();
    let skill = [("tdd", "Write the failing test first.")];
    register(&h, &collection(h.dir.path(), "pack", &skill));
    let other = collection(h.dir.path(), "other", &skill);
    let mut cmd = h.command();
    cmd.args(["add", &path_arg(&other), "--yes", "--scope", "machine"]);
    let out = run_unseen(cmd, "1\n");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let added = json(&out.stdout);
    assert_eq!(added["skills"], serde_json::json!(["other/tdd"]));
    assert_eq!(added["preferred"], serde_json::json!([]));
}
