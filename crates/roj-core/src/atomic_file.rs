//! File io for the whole engine: every read, write and move goes through here so a failure
//! names the path it was about, plus the helpers that keep a failed write from leaving half
//! a file and let a failed command put everything back.
//!
//! `clippy.toml` refuses the standard library's file writes everywhere else, so product code
//! writes files through here. Not every helper flushes: a save that must survive a power cut
//! uses `write_atomic` or `write_person_file`.

// The one place those calls are made.
#![allow(clippy::disallowed_methods)]

use crate::error::{Error, Kind, Result};
use crate::paths::display;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod rollback_tests;

/// Writes beside the target and renames over it, so a reader sees the old file or the new one,
/// and flushes both steps, so a power cut leaves the old file or the new one too.
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<()> {
    replace(path, text, None)
}

/// Like `write_atomic` for a file the person owns and may have linked or locked down: a link is
/// written through to its target, and the new file keeps the old one's permissions, so a
/// config holding other programs' tokens does not become readable by others.
pub(crate) fn write_person_file(path: &Path, text: &str) -> Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let permissions = std::fs::metadata(&target).ok().map(|m| m.permissions());
    replace(&target, text, permissions)
}

/// The file is flushed before the rename, or the new name could reach the disk ahead of the
/// content; the folder is flushed after it, or the rename itself could be lost. A failed
/// folder flush is reported with the new file already in place.
fn replace(target: &Path, text: &str, permissions: Option<std::fs::Permissions>) -> Result<()> {
    let folder = folder_of(target);
    create_dir_all(folder)?;
    let tmp = target.with_extension(format!("{COPY}{}", std::process::id()));
    let saved = write_flushed(&tmp, text, permissions).and_then(|()| rename(&tmp, target));
    if let Err(e) = saved {
        let _ = remove_file(&tmp);
        return Err(e);
    }
    sync_dir(folder)
}

/// The extension of the copy a save writes before its rename, with the process id after it.
const COPY: &str = "tmp";

/// Removes the copies that killed saves of `target` left beside it. The caller holds the lock
/// every save of `target` is made under, or a save still going would lose its copy.
pub(crate) fn remove_left_copies(target: &Path) -> Result<()> {
    let folder = folder_of(target);
    for entry in read_dir(folder)? {
        let path = at(folder, entry)?.path();
        let of_a_save = path
            .extension()
            .and_then(|e| e.to_str()?.strip_prefix(COPY))
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        if of_a_save && path.file_stem() == target.file_stem() {
            remove_file(&path)?;
        }
    }
    Ok(())
}

fn write_flushed(path: &Path, text: &str, permissions: Option<std::fs::Permissions>) -> Result<()> {
    let file = at(
        path,
        step("write", &[path], || {
            let mut file = std::fs::File::create(path)?;
            file.write_all(text.as_bytes())?;
            Ok(file)
        }),
    )?;
    if let Some(permissions) = permissions {
        at(path, file.set_permissions(permissions))?;
    }
    let flushed = step("sync", &[path], || file.sync_all());
    at(path, unless_no_flush(flushed, &[ErrorKind::Unsupported]))
}

/// Puts on disk a file that another program wrote. Opened to write, which Windows asks for.
pub(crate) fn flush(path: &Path) -> Result<()> {
    let flushed = File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.sync_all());
    at(path, unless_no_flush(flushed, &[ErrorKind::Unsupported]))
}

/// Puts a folder's renames and deletes on disk. Windows has no such call for a folder.
fn sync_dir(dir: &Path) -> Result<()> {
    if cfg!(unix) {
        let folder = at(dir, std::fs::File::open(dir))?;
        let flushed = step("sync-dir", &[dir], || folder.sync_all());
        // Some older network mounts answer a folder's flush with "invalid argument".
        let none = [ErrorKind::Unsupported, ErrorKind::InvalidInput];
        at(dir, unless_no_flush(flushed, &none))?;
    }
    Ok(())
}

/// A filesystem with no flush to offer, such as a Mac's network share, does not fail the
/// save: it is no less safe than one never asked. Every other refusal is reported.
fn unless_no_flush(flushed: std::io::Result<()>, none: &[ErrorKind]) -> std::io::Result<()> {
    match flushed {
        Err(e) if none.contains(&e.kind()) => Ok(()),
        other => other,
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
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

/// Not flushed to disk.
pub(crate) fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    at(path.as_ref(), std::fs::write(path.as_ref(), data))
}

/// Adds `bytes` to the end of `path`, making the file if needed. Not flushed to disk.
pub(crate) fn append(path: &Path, bytes: &[u8]) -> Result<()> {
    let appended = File::options()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes));
    at(path, appended)
}

/// Opens a lock file, making it if needed and keeping what it holds; the caller locks it.
pub(crate) fn open_lock_file(path: &Path) -> Result<File> {
    let mut options = File::options();
    options.create(true).truncate(false).write(true);
    at(path, options.open(path))
}

/// Makes a lock file that must not exist yet.
pub(crate) fn create_lock_file(path: &Path) -> Result<File> {
    at(
        path,
        File::options().create_new(true).write(true).open(path),
    )
}

/// Opens a lock file another run made, and never makes one.
pub(crate) fn open_existing_lock_file(path: &Path) -> Result<File> {
    at(path, File::options().write(true).open(path))
}

/// An empty file for a child program's output; nothing keeps it, so it is not flushed.
pub(crate) fn create_output_file(path: &Path) -> Result<File> {
    at(path, File::create(path))
}

pub(crate) fn create_dir_all(path: impl AsRef<Path>) -> Result<()> {
    at(path.as_ref(), std::fs::create_dir_all(path.as_ref()))
}

pub(crate) fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    between(
        from,
        to,
        step("rename", &[from, to], || std::fs::rename(from, to)),
    )
}

pub(crate) fn remove_dir_all(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    at(
        path,
        step("remove-dir", &[path], || std::fs::remove_dir_all(path)),
    )
}

pub(crate) fn remove_file(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    at(path, step("remove", &[path], || std::fs::remove_file(path)))
}

pub(crate) fn metadata(path: impl AsRef<Path>) -> Result<std::fs::Metadata> {
    at(path.as_ref(), std::fs::metadata(path.as_ref()))
}

/// Not flushed to disk.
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
#[serde(default)]
pub(crate) struct Rollback {
    #[serde(skip)]
    intent: Option<PathBuf>,
    moves: Vec<(PathBuf, PathBuf)>,
    /// Old undo slots wait aside until the whole command has succeeded.
    parked: Vec<(PathBuf, PathBuf)>,
    /// Folders this run is done with, set aside until it has succeeded; unlike `parked` they
    /// come back before anything else is undone, because the moves already made lead into them.
    retired: Vec<(PathBuf, PathBuf)>,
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
        rollback.intent = Some(intent.to_path_buf());
        rollback.undo_all()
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

    /// Sets `dir` aside for good once the command has succeeded; a kill before then puts it back.
    pub(crate) fn retire(&mut self, dir: &Path, aside: &Path) -> Result<()> {
        self.retired.push((dir.to_path_buf(), aside.to_path_buf()));
        self.persist()?;
        if let Err(e) = rename(dir, aside) {
            self.retired.pop();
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

    /// Puts everything back, in stages. A stage that fails is named in the error, the later
    /// ones do not run and the intent is kept, so the next command tries again: a later stage
    /// may delete the folder that holds what an earlier one could not move back.
    pub(crate) fn undo_all(&mut self) -> Result<()> {
        half_done(&self.put_back_retired())?;
        half_done(&self.remove_written())?;
        half_done(&self.move_back())?;
        half_done(&self.restore_saved())?;
        half_done(&self.remove_created())?;
        half_done(&self.put_back_parked())?;
        if let Some(path) = &self.intent {
            remove_file(path)?;
        }
        Ok(())
    }

    fn put_back_retired(&self) -> Vec<String> {
        let put_back = |(orig, aside): &(PathBuf, PathBuf)| {
            if there(aside)? && !there(orig)? {
                rename(aside, orig)?;
            }
            Ok(())
        };
        failures(self.retired.iter().rev(), "putting back", put_back)
    }

    /// Before the moves back, so they land where they started. Struck off the intent before
    /// the first of those moves: a repeat would otherwise delete the original put back there.
    fn remove_written(&mut self) -> Vec<String> {
        let failed = failures(self.written.iter(), "removing", |path| {
            if path.is_dir() {
                gone(remove_dir_all(path), path)
            } else {
                gone(remove_file(path), path)
            }
        });
        if !failed.is_empty() || self.written.is_empty() {
            return failed;
        }
        self.written.clear();
        self.strike_off().err().into_iter().map(said).collect()
    }

    /// Last move first, each struck off the intent once undone: two moves can share a place,
    /// so a repeat of one already undone would take the original away again.
    fn move_back(&mut self) -> Vec<String> {
        while let Some((from, to)) = self.moves.last() {
            if let Err(e) = move_one_back(from, to) {
                return vec![format!("moving back {}", said(e))];
            }
            self.moves.pop();
            if let Err(e) = self.strike_off() {
                return vec![said(e)];
            }
        }
        Vec::new()
    }

    fn restore_saved(&self) -> Vec<String> {
        failures(self.saved.iter().rev(), "restoring", |(path, old)| {
            restore(path, old.as_deref())
        })
    }

    fn remove_created(&self) -> Vec<String> {
        failures(self.created.iter(), "removing", |dir| {
            // The original of a parked folder may already be back from an earlier replay.
            for (orig, aside) in &self.parked {
                if orig == dir && !there(aside)? {
                    return Ok(());
                }
            }
            gone(remove_dir_all(dir), dir)
        })
    }

    fn put_back_parked(&self) -> Vec<String> {
        let put_back = |(orig, aside): &(PathBuf, PathBuf)| {
            if there(aside)? {
                rename(aside, orig)?;
            }
            Ok(())
        };
        failures(self.parked.iter().rev(), "putting back", put_back)
    }

    /// Saves the intent with less left to undo. A folder that refuses its flush must not stop
    /// every later command, so an intent that already reads as wanted is enough.
    fn strike_off(&self) -> Result<()> {
        self.persist().or_else(|e| {
            let now = self.intent.as_ref().map(read_to_string);
            let wanted = serde_json::to_string(self).ok();
            match now {
                Some(Ok(now)) if Some(&now) == wanted.as_ref() => Ok(()),
                _ => Err(e),
            }
        })
    }

    /// The command's changes stand. Dropping the intent comes first, so a kill after it only
    /// leaves old slots aside, never a half-finished command.
    pub(crate) fn commit(&self) {
        fail_point();
        // The set-aside copies are what an intent needs to undo, so they stay unless it is
        // gone for good: one that returned after a power cut would undo with nothing to use.
        if let Some(intent) = &self.intent
            && !drop_for_good(intent)
        {
            return;
        }
        for (_, aside) in self.parked.iter().chain(&self.retired) {
            let _ = remove_dir_all(aside);
        }
    }
}

/// Undoes one move. One that was never made, or is already back, leaves nothing at `to`.
fn move_one_back(from: &Path, to: &Path) -> Result<()> {
    if !there(to)? {
        return Ok(());
    }
    if there(from)? {
        return Err(Error::new(
            Kind::Io,
            format!(
                "{}: something else is there now, and what was there waits in {}",
                display(from),
                display(to)
            ),
        ));
    }
    // A command that failed removes its scratch folder, which its last moves came from. The
    // new copy still has to leave, or the old one could not come back to its place.
    create_dir_all(folder_of(from))?;
    rename(to, from)
}

/// Whether something is at `path`. A question the system could not answer is an error, never
/// a no: recovery would skip the step and then delete the record of it.
pub(crate) fn there(path: &Path) -> Result<bool> {
    at(path, path.try_exists())
}

/// A removal that failed because nothing was there is done.
fn gone(removed: Result<()>, path: &Path) -> Result<()> {
    removed.or_else(|e| match there(path) {
        Ok(false) => Ok(()),
        _ => Err(e),
    })
}

fn failures<T>(
    steps: impl Iterator<Item = T>,
    what: &str,
    undo: impl Fn(T) -> Result<()>,
) -> Vec<String> {
    steps
        .filter_map(|step| undo(step).err())
        .map(|e| format!("{what} {}", said(e)))
        .collect()
}

fn said(e: Error) -> String {
    e.message
}

fn half_done(failed: &[String]) -> Result<()> {
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::new(
        Kind::Io,
        format!(
            "could not put back everything a command left half done: {}",
            failed.join("; ")
        ),
    )
    .next("fix the cause, then run any roj command again to retry"))
}

/// Whether `file` is gone and will stay gone after a power cut.
fn drop_for_good(file: &Path) -> bool {
    match remove_file(file) {
        Ok(()) => sync_dir(folder_of(file)).is_ok(),
        // A command that changed nothing never wrote it.
        Err(_) => matches!(there(file), Ok(false)),
    }
}

/// Puts a lock or manifest back as it stood; `None` means it did not exist.
fn restore(path: &Path, old: Option<&str>) -> Result<()> {
    // A folder that is gone, such as a deleted project's, is not made again.
    let folder = folder_of(path);
    match std::fs::metadata(folder) {
        Ok(found) if found.is_dir() => {}
        Ok(_) => return Ok(()),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(());
        }
        Err(e) => return at(folder, Err(e)),
    }
    let stands = || match old {
        Some(text) => std::fs::read_to_string(path).is_ok_and(|now| now == text),
        None => matches!(there(path), Ok(false)),
    };
    if stands() {
        // An earlier try may have put it back and been refused the flush.
        let _ = sync_dir(folder_of(path));
        return Ok(());
    }
    let put_back = match old {
        Some(text) => write_person_file(path, text),
        None => remove_file(path).and_then(|()| sync_dir(folder_of(path))),
    };
    // A refused flush must not keep the intent, which would stop every later command, once
    // the file already reads as it did.
    put_back.or_else(|e| if stands() { Ok(()) } else { Err(e) })
}

/// Lets a test end the program, or hold it, at the n-th step on the intent file: to show what
/// the next command makes of a command killed there, and that a command which holds the
/// registry lock there keeps the others out. Not in release builds.
#[cfg(debug_assertions)]
fn fail_point() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static STEPS: AtomicUsize = AtomicUsize::new(0);
    let step = STEPS.fetch_add(1, Ordering::SeqCst) + 1;
    let at = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            == Some(step)
    };
    if at("ROJ_TEST_ABORT_AFTER_INTENT_WRITES") {
        std::process::abort();
    }
    if at("ROJ_TEST_PAUSE_AT_INTENT_WRITE") {
        hold_for_test();
    }
}

#[cfg(not(debug_assertions))]
fn fail_point() {}

/// Holds the command until a test lets it go, through the named pipes `started` and `release`
/// in the folder `ROJ_TEST_PAUSE_DIR` names. Each carries a line, and the reader waits for that
/// line and not for the pipe's end: macOS can lose the end of a pipe that is opened and closed
/// with nothing written, and its reader then waits forever. Not in release builds.
#[cfg(debug_assertions)]
pub(crate) fn hold_for_test() {
    use std::io::BufRead as _;
    let Some(dir) = std::env::var_os("ROJ_TEST_PAUSE_DIR") else {
        return;
    };
    let dir = Path::new(&dir);
    let _ = tell_test(dir.join("started"), "held\n");
    if let Ok(release) = File::open(dir.join("release")) {
        let _ = std::io::BufReader::new(release).read_line(&mut String::new());
    }
}

/// Adds a line to the file or the named pipe a test gave. Neither emptied nor opened to append:
/// Windows refuses both on a pipe. Not in release builds.
#[cfg(debug_assertions)]
pub(crate) fn tell_test(to: impl AsRef<Path>, line: &str) -> std::io::Result<()> {
    use std::io::Seek as _;
    let mut to = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(to)?;
    // A pipe has no end to go to.
    let _ = to.seek(std::io::SeekFrom::End(0));
    to.write_all(line.as_bytes())
}

/// Makes one step of a save or a delete. Debug builds let a test see the steps: each one done
/// is added to the file `ROJ_TEST_FILE_STEPS` names, and `ROJ_TEST_FAIL_FILE_STEP`
/// (`<step>:<start of the file name>`, with `@n` for the n-th such step or `@*` for every one,
/// and `!unsupported` or `!invalid` for that kind of error) makes it fail.
#[cfg(debug_assertions)]
fn step<T>(
    name: &str,
    paths: &[&Path],
    run: impl FnOnce() -> std::io::Result<T>,
) -> std::io::Result<T> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static MATCHED: AtomicUsize = AtomicUsize::new(0);
    #[cfg(test)]
    rollback_tests::fault(name)?;
    if let Ok(wanted) = std::env::var("ROJ_TEST_FAIL_FILE_STEP") {
        let (wanted, kind) = wanted.split_once('!').unwrap_or((&wanted, ""));
        let (wanted, nth) = wanted.split_once('@').unwrap_or((wanted, "1"));
        let file = paths[0].file_name().unwrap_or_default().to_string_lossy();
        if let Some((step, start)) = wanted.split_once(':')
            && step == name
            && file.starts_with(start)
            && (nth == "*" || nth.parse() == Ok(MATCHED.fetch_add(1, Ordering::SeqCst) + 1))
        {
            let kind = match kind {
                "unsupported" => std::io::ErrorKind::Unsupported,
                "invalid" => std::io::ErrorKind::InvalidInput,
                _ => std::io::ErrorKind::Other,
            };
            return Err(std::io::Error::new(
                kind,
                "failed by ROJ_TEST_FAIL_FILE_STEP",
            ));
        }
    }
    let done = run()?;
    if let Some(log) = std::env::var_os("ROJ_TEST_FILE_STEPS") {
        let mut line = name.to_string();
        for path in paths {
            line.push('\t');
            line.push_str(&display(path));
        }
        line.push('\n');
        tell_test(log, &line)?;
    }
    Ok(done)
}

#[cfg(not(debug_assertions))]
fn step<T>(
    _name: &str,
    _paths: &[&Path],
    run: impl FnOnce() -> std::io::Result<T>,
) -> std::io::Result<T> {
    run()
}

/// Names the path in an io error, so a failure says which file it was about.
fn at<T>(path: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(display(path), &e))
}

/// Like `at`, for a move or copy that may fail on either side.
fn between<T>(from: &Path, to: &Path, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::io(format!("{} -> {}", display(from), display(to)), &e))
}
