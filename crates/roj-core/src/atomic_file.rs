//! File io for the whole engine: every read, write and move goes through here so a failure
//! names the path it was about, plus the helpers that keep a failed write from leaving half
//! a file and let a failed command put everything back.

use crate::error::{Error, Result};
use crate::paths::display;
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

/// Moves that can be taken back, so a failure part-way leaves everything where it was.
#[derive(Default)]
pub(crate) struct Moves(Vec<(PathBuf, PathBuf)>);

impl Moves {
    pub(crate) fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        if let Some(p) = to.parent() {
            create_dir_all(p)?;
        }
        rename(from, to)?;
        self.0.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    pub(crate) fn rollback(&mut self) {
        while let Some((from, to)) = self.0.pop() {
            let _ = std::fs::rename(to, from);
        }
    }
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

/// What a command has done so far, so a failure part-way can put all of it back.
#[derive(Default)]
pub(crate) struct Rollback {
    pub(crate) moves: Moves,
    /// Old undo slots wait aside until the whole command has succeeded.
    pub(crate) parked: Vec<(PathBuf, PathBuf)>,
    /// Only folders this run made may be deleted on failure; an older record that could not
    /// be parked is the one the last undo needs.
    pub(crate) created: Vec<PathBuf>,
    /// Files this run wrote that did not exist before.
    pub(crate) written: Vec<PathBuf>,
    /// Each lock and manifest as it stood before this run wrote it.
    pub(crate) saved: Vec<(PathBuf, Option<String>)>,
}

impl Rollback {
    pub(crate) fn undo_all(&mut self) {
        // New files first, so the moves back land where they started.
        for file in &self.written {
            let _ = remove_file(file);
        }
        self.moves.rollback();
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
            let _ = rename(aside, orig);
        }
    }

    pub(crate) fn discard_parked(&self) {
        for (_, aside) in &self.parked {
            let _ = remove_dir_all(aside);
        }
    }
}

/// Names the path in an io error, so a failure says which file it was about.
fn at<T>(path: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(display(path), &e))
}

/// Like `at`, for a move or copy that may fail on either side.
fn between<T>(from: &Path, to: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(format!("{} -> {}", display(from), display(to)), &e))
}
