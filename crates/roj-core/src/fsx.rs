//! File helpers that keep a failed write from leaving half a file.

use crate::error::Result;
use std::path::{Path, PathBuf};

/// Writes beside the target and renames over it, so a reader sees the old file or the new one.
pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Moves that can be taken back, so a failure part-way leaves everything where it was.
#[derive(Default)]
pub(crate) struct Moves(Vec<(PathBuf, PathBuf)>);

impl Moves {
    pub(crate) fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::rename(from, to)?;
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
        .map(|d| d.as_nanos())
        .unwrap_or(0)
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
        std::fs::create_dir_all(&dir)?;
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
