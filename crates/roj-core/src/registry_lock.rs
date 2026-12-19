//! The registry lock: one command at a time changes what is registered, and a command that
//! was killed part-way is rolled back before the next one looks (ADR-0037).
//!
//! A command holds the lock while it writes, after reading the registry again and checking
//! that what it planned from has not changed; that re-read, under the lock, keeps a save from
//! replacing a newer one. `roj doctor --fix` holds it for its whole run, fetch included. The
//! operating system frees the lock when the program ends, however it ends, so no stale lock
//! file is ever left to clean up.

use crate::atomic_file::{self, Rollback};
use crate::error::{Error, Kind, Result};
use crate::paths::{Dirs, display};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A command holds the lock only for its writes, except `roj doctor --fix`, which also fetches
/// under it; waiting longer than this means a stuck command.
const WAIT: Duration = Duration::from_secs(120);

/// Held while a command changes the registry; dropping it lets the next command in.
pub(crate) struct RegistryLock {
    _file: File,
}

pub(crate) fn lock_file(dirs: &Dirs) -> PathBuf {
    dirs.data.join("registry.lock")
}

/// Where a command writes down what it is doing; present only while one is changing files.
pub(crate) fn intent_file(dirs: &Dirs) -> PathBuf {
    dirs.data.join("registry.intent")
}

/// Waits for the lock, then rolls back an earlier command that was killed part-way.
pub(crate) fn acquire(dirs: &Dirs) -> Result<RegistryLock> {
    acquire_within(dirs, WAIT)
}

pub(crate) fn acquire_within(dirs: &Dirs, wait: Duration) -> Result<RegistryLock> {
    pause_before_lock();
    let path = lock_file(dirs);
    atomic_file::create_dir_all(&dirs.data)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| Error::io(display(&path), &e))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                say_waiting();
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(Error::new(
                    Kind::State,
                    "another roj command is still changing the registry",
                )
                .next(format!(
                    "wait for it to finish, then run this again ({})",
                    display(&path)
                )));
            }
            Err(TryLockError::Error(e)) => return Err(Error::io(display(&path), &e)),
        }
    }
    let lock = RegistryLock { _file: file };
    roll_back_killed(dirs)?;
    Ok(lock)
}

/// Lets a test know this command is now waiting for the lock, so it can let the holder go
/// without guessing a time. Not in release builds.
#[cfg(debug_assertions)]
fn say_waiting() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SAID: AtomicBool = AtomicBool::new(false);
    if let Some(path) = std::env::var_os("ROJ_TEST_LOCK_WAITING")
        && !SAID.swap(true, Ordering::SeqCst)
    {
        let _ = std::fs::write(path, "");
    }
}

#[cfg(not(debug_assertions))]
fn say_waiting() {}

/// Holds a command just before it takes the lock, after it planned and was told yes, so a
/// test can change the registry in that gap. Not in release builds.
#[cfg(debug_assertions)]
fn pause_before_lock() {
    if std::env::var_os("ROJ_TEST_PAUSE_BEFORE_LOCK").is_some()
        && let Some(dir) = std::env::var_os("ROJ_TEST_PAUSE_DIR")
    {
        let dir = PathBuf::from(dir);
        let _ = std::fs::write(dir.join("started"), "");
        let _ = std::fs::read(dir.join("release"));
    }
}

#[cfg(not(debug_assertions))]
fn pause_before_lock() {}

fn roll_back_killed(dirs: &Dirs) -> Result<()> {
    let intent = intent_file(dirs);
    if intent.exists() {
        Rollback::recover(&intent)?;
    }
    Ok(())
}

/// Every command starts here, so a registry left half changed is never read.
pub(crate) fn recover_if_needed(dirs: &Dirs) -> Result<()> {
    if Path::new(&intent_file(dirs)).exists() {
        drop(acquire(dirs)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(root: &Path) -> Dirs {
        Dirs {
            config: root.join("config"),
            data: root.join("data"),
        }
    }

    /// Source: ADR-0037, one registry lock: a second command waits for the
    /// first, and gives up with a message that says what it waited for.
    #[test]
    fn a_second_command_waits_for_the_first_then_says_what_it_waited_for() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(tmp.path());
        let first = acquire(&d).unwrap();
        let err = acquire_within(&d, Duration::from_millis(100))
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::State);
        assert!(
            err.message
                .contains("another roj command is still changing the registry"),
            "{}",
            err.message
        );
        drop(first);
        assert!(acquire_within(&d, Duration::from_millis(100)).is_ok());
    }

    /// Source: design-check finding R2: a command killed after it moved files must be undone by the next one.
    #[test]
    fn the_next_command_puts_back_what_a_killed_one_moved() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(tmp.path());
        let original = tmp.path().join("work");
        let aside = tmp.path().join("slot");
        std::fs::create_dir_all(&original).unwrap();
        std::fs::write(original.join("SKILL.md"), "mine").unwrap();
        // The killed command: it wrote the intent and moved the folder, then ended.
        let mut killed = Rollback::begin(intent_file(&d));
        std::fs::create_dir_all(&d.data).unwrap();
        killed.mv(&original, &aside).unwrap();
        assert!(!original.exists());
        drop(killed);

        let _lock = acquire(&d).unwrap();
        assert_eq!(
            std::fs::read_to_string(original.join("SKILL.md")).unwrap(),
            "mine"
        );
        assert!(!intent_file(&d).exists());
    }

    /// Source: review of ADR-0037: a step recovery cannot do must not delete the record that
    /// would let the next command try again.
    #[test]
    fn a_recovery_step_that_fails_keeps_the_intent_and_says_which() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(tmp.path());
        std::fs::create_dir_all(&d.data).unwrap();
        // Moving back needs a folder `gone/`, but a file of that name is in the way.
        std::fs::write(tmp.path().join("gone"), "").unwrap();
        let moved_to = tmp.path().join("slot");
        std::fs::create_dir_all(&moved_to).unwrap();
        let from = tmp.path().join("gone").join("work");
        std::fs::write(
            intent_file(&d),
            serde_json::json!({"moves": [[from, moved_to]]}).to_string(),
        )
        .unwrap();

        let err = acquire(&d).err().unwrap();
        assert!(
            err.message.contains("could not put back everything"),
            "{}",
            err.message
        );
        assert!(intent_file(&d).exists());
    }

    /// Source: review of ADR-0037: a second recovery after a partial one must not delete the
    /// old record the first one already put back.
    #[test]
    fn a_repeated_recovery_keeps_the_old_record_it_already_put_back() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs(tmp.path());
        let record = tmp.path().join("undo-machine");
        let aside = tmp.path().join("undo-machine.old1");
        std::fs::create_dir_all(&record).unwrap();
        std::fs::write(record.join("record.json"), "old").unwrap();
        std::fs::create_dir_all(&d.data).unwrap();
        // The first recovery moved the old record back, then ended before deleting the intent.
        std::fs::write(
            intent_file(&d),
            serde_json::json!({"parked": [[record, aside]], "created": [record]}).to_string(),
        )
        .unwrap();
        let _lock = acquire(&d).unwrap();
        assert_eq!(
            std::fs::read_to_string(record.join("record.json")).unwrap(),
            "old"
        );
    }
}
