//! File io for the whole engine: every read, write and move goes through here so a failure
//! names the path it was about, plus the helpers that keep a failed write from leaving half
//! a file and let a failed command put everything back.

use crate::error::{Error, Kind, Result};
use crate::paths::display;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Writes beside the target and renames over it, so a reader sees the old file or the new one.
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    write(&tmp, text)?;
    if let Err(e) = rename(&tmp, path) {
        let _ = remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Like `write_atomic` for a file the person owns and may have linked or locked down: a link is
/// written through to its target, and the new file keeps the old one's permissions, so a
/// config holding other programs' tokens does not become readable by others.
pub(crate) fn write_person_file(path: &Path, text: &str) -> Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let permissions = std::fs::metadata(&target).ok().map(|m| m.permissions());
    if let Some(parent) = target.parent() {
        create_dir_all(parent)?;
    }
    let tmp = target.with_extension(format!("tmp{}", std::process::id()));
    write(&tmp, text)?;
    if let Some(permissions) = permissions
        && let Err(e) = std::fs::set_permissions(&tmp, permissions)
    {
        let _ = remove_file(&tmp);
        return Err(Error::io(display(&tmp), &e));
    }
    if let Err(e) = rename(&tmp, &target) {
        let _ = remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Shared by the undo records one command writes, so one undo restores them all.
pub(crate) fn batch_id() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

/// A folder of a command's own under `data/tmp`, removed with everything in it when
/// the command ends, so a failed or refused command leaves nothing behind.
pub(crate) struct Scratch {
    dir: PathBuf,
    /// `data/tmp` did not exist before, so the command that ends removes it again: a
    /// command that changes nothing leaves the home exactly as it found it.
    made_tmp: bool,
}

impl Scratch {
    /// Under `data/tmp`, so staged copies reach the store with a rename on the same disk.
    pub(crate) fn new(data: &Path, what: &str) -> Result<Scratch> {
        let tmp = data.join("tmp");
        let made_tmp = !tmp.exists();
        let dir = tmp.join(format!("{what}-{}-{}", std::process::id(), batch_id()));
        create_dir_all(&dir)?;
        Ok(Scratch { dir, made_tmp })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        if self.made_tmp
            && let Some(tmp) = self.dir.parent()
        {
            // Fails, and keeps it, while another command still has a folder there.
            let _ = std::fs::remove_dir(tmp);
        }
    }
}

pub(crate) fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
    at(path.as_ref(), std::fs::read(path.as_ref()))
}

pub(crate) fn read_to_string(path: impl AsRef<Path>) -> Result<String> {
    at(path.as_ref(), std::fs::read_to_string(path.as_ref()))
}

/// The file's text, or `None` when it does not exist.
pub(crate) fn read_to_string_if_exists(path: impl AsRef<Path>) -> Result<Option<String>> {
    match std::fs::read_to_string(path.as_ref()) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(display(path.as_ref()), &e)),
    }
}

pub(crate) fn read_dir(path: impl AsRef<Path>) -> Result<std::fs::ReadDir> {
    at(path.as_ref(), std::fs::read_dir(path.as_ref()))
}

pub(crate) fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    at(path.as_ref(), std::fs::write(path.as_ref(), data))
}

pub(crate) fn create_dir_all(path: impl AsRef<Path>) -> Result<()> {
    at(path.as_ref(), std::fs::create_dir_all(path.as_ref()))
}

pub(crate) fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    between(
        from.as_ref(),
        to.as_ref(),
        std::fs::rename(from.as_ref(), to.as_ref()),
    )
}

pub(crate) fn remove_dir_all(path: impl AsRef<Path>) -> Result<()> {
    at(path.as_ref(), std::fs::remove_dir_all(path.as_ref()))
}

pub(crate) fn remove_file(path: impl AsRef<Path>) -> Result<()> {
    at(path.as_ref(), std::fs::remove_file(path.as_ref()))
}

pub(crate) fn metadata(path: impl AsRef<Path>) -> Result<std::fs::Metadata> {
    at(path.as_ref(), std::fs::metadata(path.as_ref()))
}

pub(crate) fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<u64> {
    between(
        from.as_ref(),
        to.as_ref(),
        std::fs::copy(from.as_ref(), to.as_ref()),
    )
}

// Only the Unix executable-bit helper calls it; Windows has no such caller.
#[cfg(unix)]
pub(crate) fn set_permissions(path: impl AsRef<Path>, perms: std::fs::Permissions) -> Result<()> {
    at(
        path.as_ref(),
        std::fs::set_permissions(path.as_ref(), perms),
    )
}

pub(crate) fn canonicalize(path: impl AsRef<Path>) -> Result<PathBuf> {
    at(path.as_ref(), dunce::canonicalize(path.as_ref()))
}

/// What a registry command has done so far, kept in an intent file beside the registry lock,
/// so a failure part-way puts all of it back, and so does the next command if this one was
/// killed. Each step is written down before it is done: undoing a step that never happened
/// is harmless, while one that happened and was not written down could not be undone.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Rollback {
    #[serde(skip)]
    intent: Option<PathBuf>,
    moves: Vec<(PathBuf, PathBuf)>,
    /// Old undo slots wait aside until the whole command has succeeded.
    parked: Vec<(PathBuf, PathBuf)>,
    /// Only folders this run made may be deleted on failure; an older record that could not
    /// be parked is the one the last undo needs.
    created: Vec<PathBuf>,
    /// Files and folders this run makes that did not exist before.
    written: Vec<PathBuf>,
    /// Each lock and manifest as it stood before this run wrote it.
    saved: Vec<(PathBuf, Option<String>)>,
}

impl Rollback {
    /// Starts a command's intent; `intent` is where it is written down.
    pub(crate) fn begin(intent: PathBuf) -> Rollback {
        Rollback {
            intent: Some(intent),
            ..Rollback::default()
        }
    }

    /// Takes back what the intent file at `intent` says a killed command did, then deletes it.
    pub(crate) fn recover(intent: &Path) -> Result<()> {
        let text = read_to_string(intent)?;
        let mut rollback: Rollback = serde_json::from_str(&text).map_err(|e| {
            Error::new(
                Kind::Parse,
                format!("{} is not an intent record: {e}", display(intent)),
            )
            .next("move it away and run the command again")
        })?;
        rollback.undo_all();
        remove_file(intent)
    }

    /// Writes the intent down. A failure to write it stops the command before its next step.
    fn persist(&self) -> Result<()> {
        let Some(path) = &self.intent else {
            return Ok(());
        };
        let text =
            serde_json::to_string(self).map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
        write_atomic(path, &text)?;
        fail_point();
        Ok(())
    }

    pub(crate) fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        if let Some(p) = to.parent() {
            create_dir_all(p)?;
        }
        self.moves.push((from.to_path_buf(), to.to_path_buf()));
        self.persist()?;
        if let Err(e) = rename(from, to) {
            self.moves.pop();
            self.persist()?;
            return Err(e);
        }
        Ok(())
    }

    /// Moves an old undo slot aside until the command has succeeded.
    pub(crate) fn park(&mut self, slot: &Path, aside: &Path) -> Result<()> {
        self.parked.push((slot.to_path_buf(), aside.to_path_buf()));
        self.persist()?;
        if let Err(e) = rename(slot, aside) {
            self.parked.pop();
            self.persist()?;
            return Err(e);
        }
        Ok(())
    }

    /// Call before making `dir`: a failure deletes it, whatever it holds by then.
    pub(crate) fn will_create(&mut self, dir: &Path) -> Result<()> {
        self.created.push(dir.to_path_buf());
        self.persist()
    }

    /// Call before making the file or folder `path`, which did not exist.
    pub(crate) fn will_write(&mut self, path: &Path) -> Result<()> {
        self.written.push(path.to_path_buf());
        self.persist()
    }

    /// Call before changing the file `path`: a failure puts back what it holds now.
    pub(crate) fn will_save(&mut self, path: &Path) -> Result<()> {
        self.saved
            .push((path.to_path_buf(), read_to_string(path).ok()));
        self.persist()
    }

    pub(crate) fn undo_all(&mut self) {
        // New files first, so the moves back land where they started.
        for path in &self.written {
            let _ = if path.is_dir() {
                remove_dir_all(path)
            } else {
                remove_file(path)
            };
        }
        // A replayed intent may list a move that was never made, or already put back.
        for (from, to) in self.moves.iter().rev() {
            if to.exists() && !from.exists() {
                let _ = std::fs::rename(to, from);
            }
        }
        for (path, old) in self.saved.iter().rev() {
            let _ = match old {
                Some(text) => write(path, text),
                None => remove_file(path),
            };
        }
        for dir in &self.created {
            let _ = remove_dir_all(dir);
        }
        for (orig, aside) in self.parked.iter().rev() {
            if aside.exists() {
                let _ = rename(aside, orig);
            }
        }
        if let Some(path) = &self.intent {
            let _ = remove_file(path);
        }
    }

    /// The command's changes stand. Dropping the intent comes first, so a kill after it only
    /// leaves old slots aside, never a half-finished command.
    pub(crate) fn commit(&self) {
        fail_point();
        if let Some(path) = &self.intent {
            let _ = remove_file(path);
        }
        for (_, aside) in &self.parked {
            let _ = remove_dir_all(aside);
        }
    }
}

/// Lets a test end the program after its n-th step on the intent file, to show what the next
/// command makes of a command killed at that point. Not in release builds.
#[cfg(debug_assertions)]
fn fail_point() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static STEPS: AtomicUsize = AtomicUsize::new(0);
    let stop_at = std::env::var("ROJ_TEST_ABORT_AFTER_INTENT_WRITES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok());
    if stop_at == Some(STEPS.fetch_add(1, Ordering::SeqCst) + 1) {
        std::process::abort();
    }
}

#[cfg(not(debug_assertions))]
fn fail_point() {}

/// Names the path in an io error, so a failure says which file it was about.
fn at<T>(path: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(display(path), &e))
}

/// Like `at`, for a move or copy that may fail on either side.
fn between<T>(from: &Path, to: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(format!("{} -> {}", display(from), display(to)), &e))
}
