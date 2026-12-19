//! The registry lock: one command at a time changes what is registered, and a command that
//! was killed part-way is rolled back before the next one looks (ROJ-95, findings R1 and R2).
//!
//! The lock is held for the whole command, so every read it makes is already the latest and a
//! save can never replace a newer one. The operating system frees it when the program ends,
//! however it ends, so no stale lock file is ever left to clean up.

use crate::atomic_file::{self, Rollback};
use crate::error::{Error, Kind, Result};
use crate::paths::{Dirs, display};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A fetch or a question to the person may hold the lock; longer than that is a stuck command.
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

fn acquire_within(dirs: &Dirs, wait: Duration) -> Result<RegistryLock> {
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

    /// Source: the design in ROJ-95, "a registry lock file": a second command waits for the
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

    /// Source: ROJ-95 R2: a command killed after it moved files must be undone by the next one.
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
}
