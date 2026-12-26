//! Intent: the orders of commands and kills in which the merged wiki search broke one of its rules
//! (docs/models/RojLookup.tla, found by the model checker and replayed on the program): a search
//! that ended stays ended, says how in the run's file and in the journal, and leaves no page text.
//! Layer: end to end, because each order is one of separate commands, some of them killed or
//! running at once, and the rules are about the files they leave.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::lookup::*;
use super::support::*;
use serde_json::Value;
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

const TITLE: &str = "OutOfMemoryError https://cwiki.apache.org/confluence/x/yVFG";

fn hit(id: &str) -> [&str; 9] {
    [
        "ledger", "step", id, "1", "--state", "done", "--lookup", "hit", "--proof",
    ]
}

fn end_with_hit(h: &Home, dir: &Path, id: &str) {
    ok_json(roj(h, dir).args(hit(id)).arg(TITLE));
}

fn file(h: &Home, id: &str) -> String {
    std::fs::read_to_string(ledger_file(h, id)).unwrap()
}

/// The word the run's newest journal line holds.
fn word(h: &Home, id: &str) -> Option<String> {
    let last = journal(h).into_iter().rev().find(|l| l["id"] == id)?;
    last["lookup"].as_str().map(str::to_string)
}

fn refused(cmd: &mut assert_cmd::Command, why: &str) {
    let (code, err) = fails(cmd);
    let said = err["error"]["message"].as_str().unwrap();
    assert!(said.contains(why), "{said}");
    assert_eq!(code, 3, "{err}");
}

/// A command started and left running.
fn start(h: &Home, dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Child {
    let base = roj(h, dir);
    let mut cmd = std::process::Command::new(base.get_program());
    for (key, value) in base.get_envs() {
        match value {
            Some(value) => cmd.env(key, value),
            None => cmd.env_remove(key),
        };
    }
    cmd.envs(env.iter().copied())
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn wait_for(what: &str, mut seen: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !seen() {
        assert!(Instant::now() < end, "never came: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Holds every journal lock, so a step command stops between saving the run's file and saving
/// its word in the journal.
fn hold_the_journal(h: &Home) -> Vec<std::fs::File> {
    let held: Vec<_> = std::fs::read_dir(h.data().join("locks"))
        .unwrap()
        .map(|e| {
            let lock = std::fs::File::options()
                .write(true)
                .open(e.unwrap().path())
                .unwrap();
            lock.lock().unwrap();
            lock
        })
        .collect();
    assert!(!held.is_empty(), "the run has a journal line already");
    held
}

/// Source: `RojLookup` rule 6, "a search that ended or was skipped does not start again", also
/// with both yeses given; the wiki tool itself must not be started.
#[test]
fn the_wiki_tool_starts_only_while_its_step_is_running() {
    let (h, dir) = home(LOOKUP);
    let mark = h.dir.path().join("mark");
    let never_starts = |id: &str, state: &str| {
        let _ = std::fs::remove_file(&mark);
        refused(
            roj(&h, &dir)
                .args(["run", "--run", id, "--step", "1", "confluence"])
                .args(SEARCH),
            &format!("step 1 (known-fix) is {state}"),
        );
        assert!(!mark.exists(), "the wiki tool started while {state}");
    };
    let id = new_run(&h, &dir);
    ledger(&h, &dir, &["approve", &id, "--rev", "1"]);
    ledger(&h, &dir, &["approve", &id, "--rev", "1", "--step", "1"]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    never_starts(&id, "planned");
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    assert!(wiki(&h, &dir, &id, &SEARCH).status.success());
    ledger(&h, &dir, &["step", &id, "1", "--state", "skipped"]);
    never_starts(&id, "skipped");

    let id = searching(&h, &dir);
    end_with_hit(&h, &dir, &id);
    never_starts(&id, "done");
}

/// Source: `RojLookup` rules 5 and 6, and ADR-0046, "a search that ended says which it was": the
/// word, title and link stay whatever step command comes after.
#[test]
fn an_ended_search_keeps_its_state_its_word_and_its_page() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    end_with_hit(&h, &dir, &id);
    let ended = file(&h, &id);
    for (state, more) in [
        ("running", &[][..]),
        ("planned", &[]),
        ("failed", &[]),
        ("skipped", &[]),
        ("done", &["--lookup", "miss"]),
    ] {
        refused(
            roj(&h, &dir)
                .args(["ledger", "step", &id, "1", "--state", state])
                .args(more),
            "step 1 (known-fix) has ended (hit)",
        );
        assert_eq!(file(&h, &id), ended, "after {state}");
    }
    ok_json(roj(&h, &dir).args(["done", "--run", &id, "--outcome", "partial"]));
    assert_eq!(word(&h, &id).as_deref(), Some("hit"));
    assert!(file(&h, &id).contains(&format!("lookup: hit\n{TITLE}")));
}

/// Source: `Journal::record_lookup`, "a step command that was cut short between the ledger and
/// the journal can be given again": the same word is taken again, and a reason already kept is
/// not lost when the command leaves it out.
#[test]
fn the_same_word_can_be_given_again_and_keeps_the_reason() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    let skip = ["ledger", "step", &id, "1", "--state", "skipped"];
    ok_json(roj(&h, &dir).args(skip).args(["--proof", "no answer"]));
    let ended = file(&h, &id);
    ok_json(roj(&h, &dir).args(skip));
    assert_eq!(file(&h, &id), ended);
    assert_eq!(word(&h, &id).as_deref(), Some("skipped"));
}

/// Source: `RojLookup` rule 4, "a search that ended says how": a check named for the search would
/// put its output in place of the verdict and links, and a failed one would stop the run.
#[test]
fn a_check_named_for_the_search_is_refused_and_does_not_run() {
    let (h, dir) = home(LOOKUP);
    write(
        &dir,
        "roj.toml",
        "version = 1\n[checks]\nmark = \"confluence search checked\"\n",
    );
    let mark = h.dir.path().join("mark");
    let id = searching(&h, &dir);
    let check = || {
        let before = file(&h, &id);
        let (code, err) = fails(roj(&h, &dir).args(["check", "mark", "--run", &id, "--step", "1"]));
        assert_eq!((code, &err["error"]["kind"]), (2, &"usage".into()), "{err}");
        assert!(!mark.exists(), "the check ran");
        assert_eq!(file(&h, &id), before);
    };
    check();
    end_with_hit(&h, &dir, &id);
    check();
}

/// Source: `RojLookup` rule 5, "once a run is recorded as ended, the journal's word is the one in
/// the run's file": the step command is killed after it saved the file and before the journal.
#[test]
fn a_word_lost_to_a_kill_reaches_the_journal_when_the_run_ends() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    assert!(wiki(&h, &dir, &id, &SEARCH).status.success());
    let held = hold_the_journal(&h);
    let mut args = hit(&id).to_vec();
    args.push(TITLE);
    let mut step = start(&h, &dir, &args, &[]);
    wait_for("the search's end in the file", || {
        file(&h, &id).contains("lookup: hit")
    });
    step.kill().unwrap();
    step.wait().unwrap();
    drop(held);
    assert_eq!(word(&h, &id), None, "the kill came before the journal");
    ok_json(roj(&h, &dir).args(["done", "--run", &id, "--outcome", "partial"]));
    assert_eq!(word(&h, &id).as_deref(), Some("hit"));
}

/// Source: `RojLookup` rule 5, for two step commands at once: the first is held between its two
/// saves while the second gives another word.
#[test]
fn two_step_commands_at_once_leave_one_word_in_the_file_and_the_journal() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    assert!(wiki(&h, &dir, &id, &SEARCH).status.success());
    let held = hold_the_journal(&h);
    let mut args = hit(&id).to_vec();
    args.push(TITLE);
    let mut first = start(&h, &dir, &args, &[]);
    wait_for("the first word in the file", || {
        file(&h, &id).contains("lookup: hit")
    });
    let miss = [
        "ledger", "step", &id, "1", "--state", "done", "--lookup", "miss",
    ];
    let mut second = start(&h, &dir, &miss, &[]);
    wait_for("the second command's end or its save", || {
        second.try_wait().unwrap().is_some() || file(&h, &id).contains("lookup: miss")
    });
    drop(held);
    assert!(first.wait().unwrap().success());
    assert_eq!(second.wait().unwrap().code(), Some(3));
    assert!(file(&h, &id).contains(&format!("lookup: hit\n{TITLE}")));
    assert_eq!(word(&h, &id).as_deref(), Some("hit"));
}

/// Source: `RojLookup` rule 3, "no later answer, ending, stop or kill leaves any page text behind":
/// a command is killed after it wrote the new copy beside the run's file and before it renamed it.
#[cfg(unix)]
#[test]
fn page_text_a_killed_save_left_is_gone_once_the_search_ends() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    assert!(wiki(&h, &dir, &id, &SEARCH).status.success());
    write(&dir, "design.md", "more memory\n");
    let folder = ledger_file(&h, &id).parent().unwrap().to_path_buf();
    let copies = || {
        let names = std::fs::read_dir(&folder).unwrap();
        names
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| e.to_string_lossy().starts_with("tmp"))
            })
            .collect::<Vec<_>>()
    };
    // Nobody reads the pipe, so the program stops at its first step, the copy just written.
    let steps = named_pipe(&h, "steps");
    let design = ["ledger", "design", &id, "--file", "design.md"];
    let mut save = start(&h, &dir, &design, &[("ROJ_TEST_FILE_STEPS", &steps)]);
    wait_for("the copy beside the run's file", || {
        copies()
            .iter()
            .any(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("PermGen")))
    });
    save.kill().unwrap();
    save.wait().unwrap();
    assert_eq!(copies().len(), 1, "the kill left the copy");

    end_with_hit(&h, &dir, &id);
    assert_eq!(copies(), Vec::<std::path::PathBuf>::new());
    assert!(!kept(&h).contains("PermGen"));
    let shown: Value = ledger(&h, &dir, &["show", &id]);
    assert_eq!(shown["steps"][0]["state"], "done");
}

/// Source: `RojLookup` rule 3, as above, on every system: the copy a killed save left is planted
/// here, since the kill itself needs a pipe. Another run's save may be under way, so its copy
/// stays.
#[test]
fn ending_a_search_removes_its_own_runs_left_copies_only() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    let other = new_run(&h, &dir);
    let page = String::from_utf8(wiki(&h, &dir, &id, &SEARCH).stdout).unwrap();
    let copy = |of: &str| ledger_file(&h, of).with_extension("tmp4242");
    for run in [&id, &other] {
        std::fs::write(copy(run), &page).unwrap();
    }
    end_with_hit(&h, &dir, &id);
    assert!(!copy(&id).exists(), "the search ended and its page stays");
    assert_eq!(std::fs::read_to_string(copy(&other)).unwrap(), page);
}

/// Source: `RojLookup` rule 3, whose sweep removes every copy with the run's name: the review
/// page is written through such a copy, so no save may come while it is under way.
#[cfg(unix)]
#[test]
fn a_review_page_being_written_keeps_saves_out() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    // Nobody reads the pipe, so the program stops with its copy just written.
    let steps = named_pipe(&h, "steps");
    let show = ["ledger", "page", &id];
    let mut page = start(&h, &dir, &show, &[("ROJ_TEST_FILE_STEPS", &steps)]);
    let folder = ledger_file(&h, &id).parent().unwrap().to_path_buf();
    wait_for("the page's copy", || {
        std::fs::read_dir(&folder).unwrap().any(|e| {
            let path = e.unwrap().path();
            path.extension()
                .is_some_and(|e| e.to_string_lossy().starts_with("tmp"))
        })
    });
    let lock = std::fs::File::open(folder.join(format!("{id}.md.lock"))).unwrap();
    let free = lock.try_lock().is_ok();
    page.kill().unwrap();
    page.wait().unwrap();
    assert!(!free, "a save could remove the page's copy");
}
