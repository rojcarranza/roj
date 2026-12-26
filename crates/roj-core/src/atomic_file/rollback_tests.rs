//! Intent: ADR-0037 and the bug where a recovery step that found nothing at a path was
//! skipped and the intent then deleted: recovery puts everything back, or keeps the intent
//! and says what is left, and the next recovery finishes it.

use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    /// The program ends at the step: it and every later one do not happen.
    Killed,
    /// The system refuses that one step.
    Refused,
}

thread_local! {
    /// How many renames and removals still work, and what happens at the next one.
    static STOP: Cell<Option<(usize, Stop)>> = const { Cell::new(None) };
    /// Answers every flush as a filesystem that offers none does. A kill loses nothing that
    /// was not flushed, and thousands of real flushes would take minutes.
    static NO_FLUSH: Cell<bool> = const { Cell::new(false) };
}

/// Called by `step` before it does anything.
pub(super) fn fault(name: &str) -> std::io::Result<()> {
    let counted = matches!(name, "rename" | "remove" | "remove-dir");
    match STOP.get() {
        Some((0, Stop::Killed)) => {}
        Some((0, Stop::Refused)) if counted => STOP.set(None),
        Some((left, how)) if counted => {
            STOP.set(Some((left - 1, how)));
            return Ok(());
        }
        _ if NO_FLUSH.get() && name.starts_with("sync") => {
            return Err(ErrorKind::Unsupported.into());
        }
        _ => return Ok(()),
    }
    Err(std::io::Error::new(
        ErrorKind::PermissionDenied,
        "stopped by the test",
    ))
}

/// Runs `work` with a stop after `steps` steps; the bool says whether the stop was reached.
fn stopped<T>(steps: usize, how: Stop, work: impl FnOnce() -> T) -> (T, bool) {
    STOP.set(Some((steps, how)));
    let done = work();
    let reached = !matches!(STOP.replace(None), Some((left, _)) if left > 0);
    (done, reached)
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Every file with its text, without the scratch folder and the intent.
fn files(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_path_buf();
            if name.starts_with("tmp") || name.starts_with("registry.intent") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(name, std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    found
}

/// A data folder with one skill and the record of an earlier update.
fn home(root: &Path) {
    put(&root.join("work/plan/SKILL.md"), "edited by the person");
    put(&root.join("meta/plan.toml"), "old commit");
    put(&root.join("undo/record.json"), "the update before");
    put(&root.join("undo/slot/work/SKILL.md"), "the copy before");
    put(&root.join("roj.lock"), "old lock");
    put(&root.join("tmp/staged/work/SKILL.md"), "new");
    put(&root.join("tmp/staged/pristine/SKILL.md"), "new, untouched");
}

/// The steps of `roj update`, in the order of `apply_scope`, up to its commit.
fn update(root: &Path) -> Result<()> {
    let mut r = Rollback::begin(root.join("registry.intent"));
    let (work, meta) = (root.join("work/plan"), root.join("meta/plan.toml"));
    let (undo, staged) = (root.join("undo"), root.join("tmp/staged"));
    r.park(&undo, &root.join("undo.old1"))?;
    r.will_create(&undo)?;
    let slot = undo.join("slot");
    create_dir_all(&slot)?;
    r.mv(&work, &slot.join("work"))?;
    r.mv(&meta, &slot.join("meta.toml"))?;
    r.mv(&staged.join("work"), &work)?;
    r.mv(&staged.join("pristine"), &root.join("pristine/plan"))?;
    r.will_write(&meta)?;
    write_atomic(&meta, "new commit")?;
    write_atomic(&undo.join("record.json"), "this update")?;
    r.will_save(&root.join("roj.lock"))?;
    write_atomic(&root.join("roj.lock"), "new lock")
}

/// The steps of `roj update --undo`, in the order of its `undo_scope`, up to its commit.
fn update_undo(root: &Path) -> Result<()> {
    let mut r = Rollback::begin(root.join("registry.intent"));
    let (work, undo) = (root.join("work/plan"), root.join("undo"));
    let slot = undo.join("slot");
    r.will_save(&root.join("roj.lock"))?;
    r.mv(&work, &slot.join("after"))?;
    r.mv(&slot.join("work"), &work)?;
    write_atomic(&root.join("roj.lock"), "lock before")?;
    r.retire(&undo, &root.join("undo.done1"))
}

/// The shortest order in which a new file takes the place of a moved one: the first move
/// undone lands where the new file was just removed.
fn replace_one_file(root: &Path) -> Result<()> {
    let mut r = Rollback::begin(root.join("registry.intent"));
    let meta = root.join("meta/plan.toml");
    r.mv(&meta, &root.join("undo/slot/meta.toml"))?;
    r.will_write(&meta)?;
    write_atomic(&meta, "new commit")
}

/// Rule: wherever a command is killed, and wherever the recovery after it is killed or
/// refused a step, that recovery put everything back or kept the intent, and the next one
/// puts back every file as it was.
///
/// Bounded check of every such pair of steps; an update, which moves its new copies out of a
/// scratch folder, also with that folder gone, as a failed command removes it.
fn recovers_from_every_pair(how: Stop) {
    let commands = [
        ("update", false, update as Command),
        ("update", true, update),
        ("update --undo", false, update_undo),
        ("one file replaced", false, replace_one_file),
    ];
    // A thread for each command: a stop is the thread's own, and most of the time is disk waits.
    let cases: usize = std::thread::scope(|scope| {
        let checks = commands.map(|(name, scratch_gone, run)| {
            scope.spawn(move || {
                NO_FLUSH.set(true);
                let kills = (0..).take_while(|kill| {
                    let tmp = tempfile::tempdir().unwrap();
                    home(tmp.path());
                    stopped(*kill, Stop::Killed, || run(tmp.path())).1
                });
                // The last one is a kill after every step and before the commit.
                (1..=kills.count())
                    .map(|kill| every_stop_after(name, run, kill, scratch_gone, how))
                    .sum::<usize>()
            })
        });
        checks.into_iter().map(|c| c.join().unwrap()).sum()
    });
    println!("{cases} cases");
    assert!(cases > 300, "only {cases} cases");
}

type Command = fn(&Path) -> Result<()>;

/// Stops the recovery at each of its steps in turn, and returns how many cases that made.
fn every_stop_after(name: &str, run: Command, kill: usize, scratch_gone: bool, how: Stop) -> usize {
    for stop in 0.. {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        home(root);
        let before = files(root);
        let intent = root.join("registry.intent");
        let _ = stopped(kill, Stop::Killed, || run(root));
        if scratch_gone {
            std::fs::remove_dir_all(root.join("tmp")).unwrap();
        }
        let (first, reached) = stopped(stop, how, || Rollback::recover(&intent));
        let case = format!(
            "{name} killed after {kill} steps, recovery {how:?} after {stop}, scratch gone: {scratch_gone}"
        );
        assert_eq!(first.is_err(), intent.exists(), "{case}");
        if first.is_err() {
            Rollback::recover(&intent).unwrap_or_else(|e| panic!("{case}: {e}"));
        }
        assert_eq!(files(root), before, "{case}");
        if !reached {
            return stop + 1;
        }
    }
    unreachable!("a recovery has an end")
}

#[test]
fn a_recovery_killed_anywhere_is_finished_by_the_next_one() {
    recovers_from_every_pair(Stop::Killed);
}

#[test]
fn a_recovery_refused_any_step_is_finished_by_the_next_one() {
    recovers_from_every_pair(Stop::Refused);
}

/// Source: the bug: the move back found its parent folder gone, was skipped as "not found",
/// and the intent was deleted with the folder still set aside.
#[test]
fn a_move_back_makes_the_missing_parent_folder_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, slot) = (tmp.path().join("work/plan"), tmp.path().join("slot"));
    put(&from.join("SKILL.md"), "mine");
    let intent = tmp.path().join("registry.intent");
    Rollback::begin(intent.clone()).mv(&from, &slot).unwrap();
    std::fs::remove_dir(tmp.path().join("work")).unwrap();

    Rollback::recover(&intent).unwrap();
    assert_eq!(read_to_string(from.join("SKILL.md")).unwrap(), "mine");
    assert!(!slot.exists() && !intent.exists());
}

/// Source: the same bug's other way to skip a move: something new stands where the set-aside
/// folder belongs, such as a copy an editor saved after the kill. Neither copy is lost.
#[test]
fn a_move_back_to_a_place_taken_since_keeps_both_copies_and_names_them() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, undo) = (tmp.path().join("work/plan"), tmp.path().join("undo"));
    let slot = undo.join("work");
    put(&from.join("SKILL.md"), "mine");
    let intent = tmp.path().join("registry.intent");
    let mut killed = Rollback::begin(intent.clone());
    killed.will_create(&undo).unwrap();
    killed.mv(&from, &slot).unwrap();
    put(&from.join("SKILL.md"), "saved since");

    let e = Rollback::recover(&intent).unwrap_err();
    for path in [&from, &slot] {
        assert!(e.message.contains(&display(path)), "{}", e.message);
    }
    assert_eq!(
        read_to_string(from.join("SKILL.md")).unwrap(),
        "saved since"
    );
    assert_eq!(read_to_string(slot.join("SKILL.md")).unwrap(), "mine");

    std::fs::remove_dir_all(&from).unwrap();
    Rollback::recover(&intent).unwrap();
    assert_eq!(read_to_string(from.join("SKILL.md")).unwrap(), "mine");
}

/// Source: the same bug: a system that could not say whether the set-aside folder is there
/// was read as "it is not", so nothing was moved back and the intent was deleted.
#[cfg(unix)]
#[test]
fn a_set_aside_folder_that_cannot_be_looked_at_is_not_taken_for_gone() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (from, undo) = (tmp.path().join("work"), tmp.path().join("undo"));
    put(&from.join("SKILL.md"), "mine");
    let intent = tmp.path().join("registry.intent");
    let mut killed = Rollback::begin(intent.clone());
    killed.mv(&from, &undo.join("work")).unwrap();

    let mode = |m| std::fs::set_permissions(&undo, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let refused = Rollback::recover(&intent);
    mode(0o755);
    assert!(refused.is_err() && intent.exists());
    Rollback::recover(&intent).unwrap();
    assert_eq!(read_to_string(from.join("SKILL.md")).unwrap(), "mine");
}
