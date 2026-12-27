//! Where a wiki's search lines are kept, and how they change (ADR-0048). An AI was paid to
//! write them, so unlike the index they are never thrown away to be made again, and a file of
//! them that cannot be read is never written over.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::display;
use crate::registry::Ctx;
use crate::wiki::{self, Opened, Wiki};
use std::fs::File;
use std::path::{Path, PathBuf};

/// The file of lines in a copy of a Confluence space.
pub(crate) const IN_A_COPY: &str = "search-lines.jsonl";

/// The lines of the person's own folder lie beside its index, because Roj writes nothing in that
/// folder. A copy is Roj's to fill, and its lines go where the copy goes. No wiki's index can
/// have the name of another's lines: an index always ends in `.jsonl`.
pub(crate) fn file(ctx: &Ctx, profile: &str, wiki: &Wiki) -> PathBuf {
    if wiki.copy.is_some() {
        Path::new(&wiki.folder).join(IN_A_COPY)
    } else {
        let folder = ctx.dirs.data.join("wiki").join(profile);
        folder.join(format!("{}.lines", wiki.name))
    }
}

/// Every write comes after a read, so a link is refused here for both: a copy is a repository
/// others may write to, and theirs could lead to any file of this computer.
pub(crate) fn read(ctx: &Ctx, profile: &str, wiki: &Wiki) -> Result<String> {
    if let Some(e) = wiki::not_copied(wiki) {
        return Err(e);
    }
    if wiki.copy.is_some() {
        return in_copy(Path::new(&wiki.folder));
    }
    Ok(atomic_file::read_to_string_if_exists(file(ctx, profile, wiki))?.unwrap_or_default())
}

/// The lines in a copy's folder.
pub(crate) fn in_copy(folder: &Path) -> Result<String> {
    let file = folder.join(IN_A_COPY);
    if file.is_symlink() {
        let why = format!("{} is a link, and links are not followed", display(&file));
        return Err(Error::new(Kind::Refused, why));
    }
    Ok(atomic_file::read_to_string_if_exists(file)?.unwrap_or_default())
}

/// Keeps the lines of an opened wiki, and with them those of pages whose file is there and
/// cannot be read now.
pub(crate) fn write(ctx: &Ctx, profile: &str, opened: &Opened) -> Result<()> {
    let text = opened
        .index
        .lines_text(&opened.lines_waiting)
        .map_err(|e| Error::new(Kind::Internal, format!("cannot write a search line: {e}")))?;
    atomic_file::write_atomic(&file(ctx, profile, &opened.wiki), &text)
}

/// Held from before the lines are read until they are written, so two commands at once lose none
/// of each other's. It is held for no longer than that, so waiting for it needs no end. A command
/// that also takes the registry lock takes that one first.
pub(crate) struct Lock {
    _file: File,
}

pub(crate) fn lock(ctx: &Ctx) -> Result<Lock> {
    let path = ctx.dirs.data.join("wiki").join("lines.lock");
    atomic_file::create_dir_all(ctx.dirs.data.join("wiki"))?;
    let file = atomic_file::open_lock_file(&path)?;
    file.lock().map_err(|e| Error::io(display(&path), &e))?;
    Ok(Lock { _file: file })
}
