//! File helpers that keep a failed write from leaving half a file.

use crate::error::{Error, Result};
use crate::paths::display;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Writes beside the target and renames over it, so a reader sees the old file or the new one.
pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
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

/// Lowercase hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Names the path in an io error, so a failure says which file it was about.
fn at<T>(path: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(display(path), &e))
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
    at(from.as_ref(), std::fs::rename(from.as_ref(), to.as_ref()))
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
    at(from.as_ref(), std::fs::copy(from.as_ref(), to.as_ref()))
}

pub(crate) fn set_permissions(path: impl AsRef<Path>, perms: std::fs::Permissions) -> Result<()> {
    at(
        path.as_ref(),
        std::fs::set_permissions(path.as_ref(), perms),
    )
}

pub(crate) fn canonicalize(path: impl AsRef<Path>) -> Result<PathBuf> {
    at(path.as_ref(), dunce::canonicalize(path.as_ref()))
}
