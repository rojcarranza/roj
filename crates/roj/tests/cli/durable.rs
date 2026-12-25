//! Intent: the owner's ask (ADR-0044): a power cut during a save never leaves roj's own files
//! empty or cut short. A real power cut cannot be made here, so these check the order of the
//! steps the real program takes, at every point a cut could fall between two of them.
//! Layer: end to end, because the order is a fact about what the real program does to the disk.
#![allow(clippy::unwrap_used)]

use super::support::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// One step of the program's record: its name and the paths it was done to.
struct Step {
    name: String,
    paths: Vec<PathBuf>,
}

impl Step {
    fn file(&self, n: usize) -> String {
        self.paths[n]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    /// The file a rename of a temporary file saves.
    fn saves(&self) -> Option<String> {
        (self.name == "rename" && self.paths[0].extension()?.to_str()?.starts_with("tmp"))
            .then(|| self.file(1))
    }
}

fn steps(log: &Path) -> Vec<Step> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let mut parts = line.split('\t');
            Step {
                name: parts.next().unwrap().to_string(),
                paths: parts.map(PathBuf::from).collect(),
            }
        })
        .collect()
}

/// Runs `args` and returns whether it succeeded, what it printed and the steps it took.
fn traced(h: &Home, args: &[&str], fail: Option<&str>) -> (bool, String, Vec<Step>) {
    let log = h.dir.path().join("steps.log");
    let _ = std::fs::remove_file(&log);
    let mut cmd = h.command();
    cmd.env("ROJ_TEST_FILE_STEPS", &log)
        .env("ROJ_PROFILE", "work")
        .args(args);
    if let Some(fail) = fail {
        cmd.env("ROJ_TEST_FAIL_FILE_STEP", fail);
    }
    let out = cmd.output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.success(), text, steps(&log))
}

fn done(h: &Home, args: &[&str]) -> Vec<Step> {
    let (ok, out, steps) = traced(h, args, None);
    assert!(ok, "{args:?}: {out}");
    steps
}

/// The first thing a power cut could break, cutting after any of the steps. The disk assumed
/// here keeps a file's content only once the file is flushed, and a rename or a delete only
/// once its folder is flushed, which only Unix does.
fn what_a_cut_could_break(steps: &[Step]) -> Option<String> {
    let mut unflushed_content = BTreeSet::new();
    let mut unflushed_save: Option<&Step> = None;
    // Where the intent is, from its save until it is gone for good.
    let mut intent: Option<&Path> = None;
    let mut intent_removed = false;
    let mut moved_to = BTreeSet::new();
    for (n, step) in steps.iter().enumerate() {
        let path = step.paths[0].as_path();
        if let Some(save) = unflushed_save
            && cfg!(unix)
            && !(step.name == "sync-dir" && Some(path) == save.paths[1].parent())
        {
            return Some(format!(
                "step {n} ({}) comes before the save of {} is on disk",
                step.name,
                save.file(1)
            ));
        }
        match step.name.as_str() {
            "write" => {
                unflushed_content.insert(path);
            }
            "sync" => {
                unflushed_content.remove(path);
            }
            "rename" => {
                if unflushed_content.contains(path) {
                    return Some(format!("{} can come back empty or cut short", step.file(1)));
                }
                let target = step.paths[1].as_path();
                moved_to.insert(target);
                if step.saves().is_some() {
                    unflushed_save = Some(step);
                    if step.file(1) == "registry.intent" {
                        intent = Some(target);
                    }
                }
            }
            "sync-dir" => {
                unflushed_save = None;
                if intent_removed && intent.and_then(Path::parent) == Some(path) {
                    intent = None;
                    intent_removed = false;
                }
            }
            "remove" if step.file(0) == "registry.intent" => {
                intent_removed = cfg!(unix);
                if !cfg!(unix) {
                    intent = None;
                }
            }
            // What a command set aside is what its intent would put back.
            "remove-dir" if intent.is_some() && moved_to.contains(path) => {
                return Some(format!(
                    "step {n} deletes {} while the intent that needs it is there or can return",
                    step.file(0)
                ));
            }
            _ => {}
        }
    }
    unflushed_save
        .filter(|_| cfg!(unix))
        .map(|save| format!("the last save of {} is never put on disk", save.file(1)))
}

/// The files saved by the steps, each as a temporary file written, flushed, then renamed.
fn saved_files(steps: &[Step]) -> BTreeSet<String> {
    let mut saved = BTreeSet::new();
    for (n, step) in steps.iter().enumerate() {
        let Some(target) = step.saves() else { continue };
        let before: Vec<(&str, &Path)> = steps[n.saturating_sub(2)..n]
            .iter()
            .map(|s| (s.name.as_str(), s.paths[0].as_path()))
            .collect();
        let tmp = step.paths[0].as_path();
        assert_eq!(before, [("write", tmp), ("sync", tmp)], "saving {target}");
        saved.insert(target);
    }
    saved
}

fn reword(repo: &Path, text: &str) {
    write(repo, "skills/tdd/SKILL.md", &skill_md("tdd", text));
    git(repo, &["commit", "-q", "-a", "-m", "reword"]);
}

fn two_skills(h: &Home) -> PathBuf {
    collection(
        h.dir.path(),
        "pack",
        &[("tdd", "Tests first."), ("debug", "Root cause.")],
    )
}

/// Source: the owner's ask: write, flush, rename, flush the folder, on every save; the intent
/// is gone for good before the old copies are.
#[test]
fn no_cut_between_two_steps_can_empty_a_file_or_lose_what_an_undo_needs() {
    let h = Home::new();
    let pack = two_skills(&h);
    let other = collection(h.dir.path(), "other", &[("plan", "Plan first.")]);
    let mut saved = BTreeSet::new();
    let mut check = |args: &[&str]| {
        let steps = done(&h, args);
        assert_eq!(what_a_cut_could_break(&steps), None, "{args:?}");
        saved.extend(saved_files(&steps));
    };
    check(&["add", &path_arg(&pack), "--yes"]);
    check(&["add", &path_arg(&other), "--yes"]);
    // The second update and the second removal replace an older undo record, whose set-aside
    // copy the commit deletes.
    for text in ["Tests first, always.", "Red, then green."] {
        reword(&pack, text);
        check(&["update", "pack", "--yes"]);
    }
    check(&["update", "--undo"]);
    check(&["remove", "pack/debug"]);
    check(&["remove", "pack/tdd"]);
    check(&["remove", "--undo"]);
    check(&["note", "I prefer small pull requests", "--yes"]);
    for file in [
        "registry.intent",
        "roj.lock",
        "roj.toml",
        "tdd.toml",
        "record.json",
        "OPINIONS.md",
    ] {
        assert!(saved.contains(file), "no save of {file} in {saved:?}");
    }
}

/// Source: the owner's ask: a failure before the rename removes the temporary file and leaves
/// the target alone.
#[test]
fn a_save_whose_file_flush_fails_leaves_the_old_file_and_no_temporary_one() {
    let h = Home::new();
    done(&h, &["note", "I prefer small pull requests", "--yes"]);
    let home = h.dir.path().join("roj-home");
    let before = snapshot(&home);
    let (ok, out, _) = traced(
        &h,
        &["note", "Short sentences", "--yes"],
        Some("sync:OPINIONS."),
    );
    assert!(!ok, "{out}");
    assert!(out.contains("OPINIONS.tmp"), "{out}");
    assert_unchanged(&before, &snapshot(&home));
}

/// Source: the owner's ask: a failed folder flush keeps the new file and reports the error.
#[cfg(unix)]
#[test]
fn a_save_whose_folder_flush_fails_keeps_the_new_file_and_says_so() {
    let h = Home::new();
    done(&h, &["note", "I prefer small pull requests", "--yes"]);
    let (ok, out, _) = traced(
        &h,
        &["note", "Short sentences", "--yes"],
        Some("sync-dir:work"),
    );
    assert!(!ok, "{out}");
    assert!(out.contains("ROJ_TEST_FAIL_FILE_STEP"), "{out}");
    let text = std::fs::read_to_string(h.data().join("profiles/work/OPINIONS.md")).unwrap();
    assert!(text.contains("\n- Short sentences ("), "{text}");
}

/// Source: the owner's ask: a failed command puts `roj.lock` back with the flushed save.
#[cfg(unix)]
#[test]
fn a_failed_command_puts_the_lock_back_with_a_flushed_save() {
    let h = Home::new();
    let pack = two_skills(&h);
    let other = collection(h.dir.path(), "other", &[("plan", "Plan first.")]);
    done(&h, &["add", &path_arg(&pack), "--yes"]);
    let lock = h.config().join("roj.lock");
    let before = std::fs::read_to_string(&lock).unwrap();
    let (ok, out, steps) = traced(
        &h,
        &["add", &path_arg(&other), "--yes"],
        Some("sync-dir:config"),
    );
    assert!(!ok, "{out}");
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), before);
    let lock_saves = steps
        .iter()
        .filter(|s| s.saves().as_deref() == Some("roj.lock"))
        .count();
    assert_eq!(
        lock_saves, 2,
        "the save and the flushed save that undoes it"
    );
    saved_files(&steps);
}

/// Source: the owner's ask: the commit flushes the data folder before it deletes the
/// set-aside folders, so if that flush fails they stay.
#[cfg(unix)]
#[test]
fn a_commit_that_cannot_flush_keeps_the_old_copies() {
    let second_removal = |fail: Option<&str>| {
        let h = Home::new();
        let pack = two_skills(&h);
        done(&h, &["add", &path_arg(&pack), "--yes"]);
        done(&h, &["remove", "pack/debug"]);
        let (ok, out, steps) = traced(&h, &["remove", "pack/tdd"], fail);
        assert!(ok, "{out}");
        steps
    };
    let data_flushes = |steps: &[Step]| {
        steps
            .iter()
            .filter(|s| s.name == "sync-dir" && s.file(0) == "data")
            .count()
    };
    let deletes = |steps: &[Step]| steps.iter().filter(|s| s.name == "remove-dir").count();
    let whole = second_removal(None);
    assert!(deletes(&whole) > 0, "nothing was set aside");
    // The last flush of the data folder is the commit's.
    let fail = format!("sync-dir:data@{}", data_flushes(&whole));
    assert_eq!(deletes(&second_removal(Some(&fail))), 0);
}

/// Source: the review of ADR-0044's change: a folder or disk that keeps refusing a flush left
/// the intent behind, and every later command stopped on it.
#[cfg(unix)]
#[test]
fn a_flush_that_is_refused_every_time_leaves_no_intent_behind() {
    for fail in ["sync-dir:config@*", "sync:roj.@*"] {
        let h = Home::new();
        let pack = two_skills(&h);
        let other = collection(h.dir.path(), "other", &[("plan", "Plan first.")]);
        done(&h, &["add", &path_arg(&pack), "--yes"]);
        let lock = h.config().join("roj.lock");
        let before = std::fs::read_to_string(&lock).unwrap();
        let (ok, out, _) = traced(&h, &["add", &path_arg(&other), "--yes"], Some(fail));
        assert!(!ok, "{fail}: {out}");
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), before, "{fail}");
        assert!(!h.data().join("registry.intent").exists(), "{fail}");
        let (ok, out, _) = traced(&h, &["list"], Some(fail));
        assert!(ok, "{fail}: {out}");
    }
}

/// Source: the review of ADR-0044's change: where the filesystem offers no flush, such as a
/// Mac's network share, a save goes on; any other refused flush is still reported.
#[cfg(unix)]
#[test]
fn a_filesystem_with_no_flush_to_offer_does_not_fail_the_save() {
    for (fail, saves) in [
        ("sync:OPINIONS.@*!unsupported", true),
        ("sync-dir:work@*!unsupported", true),
        ("sync-dir:work@*!invalid", true),
        ("sync:OPINIONS.@*!invalid", false),
    ] {
        let h = Home::new();
        done(&h, &["note", "I prefer small pull requests", "--yes"]);
        let (ok, out, _) = traced(&h, &["note", "Short sentences", "--yes"], Some(fail));
        assert_eq!(ok, saves, "{fail}: {out}");
        let text = std::fs::read_to_string(h.data().join("profiles/work/OPINIONS.md")).unwrap();
        assert_eq!(text.contains("Short sentences"), saves, "{fail}: {text}");
    }
}

/// Source: the owner's ask, a power cut never leaves roj's own files empty: an empty machine id
/// named a journal shard no other computer reads.
#[test]
fn a_synced_profiles_machine_id_is_saved_flushed_and_an_empty_one_is_replaced() {
    let h = Home::new();
    let remote = h.dir.path().join("memory.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    register(&h, &real_pack(&h));
    done(
        &h,
        &[
            "setup",
            "--profile",
            "work",
            "--memory",
            "sync",
            "--remote",
            &path_arg(&remote),
        ],
    );
    let id = h.data().join("machine-id");
    let _ = std::fs::remove_file(&id);
    std::fs::write(&id, "").unwrap();
    let steps = done(&h, &["load", "pack/refactoring", "--need", "work"]);
    assert_eq!(what_a_cut_could_break(&steps), None);
    assert!(saved_files(&steps).contains("machine-id"));
    let made = std::fs::read_to_string(&id).unwrap();
    assert_eq!(made.len(), 32, "{made:?}");
    done(&h, &["load", "pack/brainstorming", "--need", "work"]);
    assert_eq!(std::fs::read_to_string(&id).unwrap(), made);
}
