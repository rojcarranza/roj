//! Brings an index up to date with its folder, reading only the files that changed.

use crate::index::{Index, page_of};
use crate::words::Words;
use std::collections::BTreeMap;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A bigger file is data that happens to end in `.md`, and is skipped.
const LARGEST: u64 = 2 * 1024 * 1024;

/// A file that changed this shortly before it was read may change again and keep its time, on
/// a disk that counts in steps of two seconds.
const SETTLED: Duration = Duration::from_secs(3);

/// What a refresh found different.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Changes {
    /// Pages the index did not have.
    pub added: usize,
    /// Pages whose text differs; a file only saved again is not counted.
    pub changed: usize,
    /// Pages that left the index, because their file is gone or can no longer be used.
    pub removed: usize,
    /// Files that are Markdown by name and could not be used, by path.
    pub skipped: Vec<Skipped>,
    /// The index differs from the one kept, so it is worth keeping again.
    pub worth_keeping: bool,
}

/// A file or folder that a refresh left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Its path under the wiki's folder, with forward slashes; `.` is that folder itself.
    pub id: String,
    /// The reason, in words a person can read.
    pub why: String,
}

impl Skipped {
    /// Whether the page `id` is this file, or may be in this folder.
    pub fn holds(&self, id: &str) -> bool {
        self.id == "."
            || id
                .strip_prefix(&self.id)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

/// The wiki's folder cannot be read.
#[derive(Debug)]
pub struct FolderError {
    /// The folder that was to be read.
    pub folder: PathBuf,
    /// What the system answered.
    pub source: std::io::Error,
}

impl std::fmt::Display for FolderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.folder.display(), self.source)
    }
}

impl std::error::Error for FolderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Reads the folder's Markdown files into the index: new and changed ones, or every one with
/// `again`. A page whose file is gone leaves the index. Links are not followed, so
/// nothing outside the folder is ever read; folders that start with a dot and `node_modules`
/// are left out.
pub fn refresh(index: &mut Index, folder: &Path, again: bool) -> Result<Changes, FolderError> {
    let mut changes = Changes::default();
    let mut files = BTreeMap::new();
    let entries = std::fs::read_dir(folder).map_err(|source| FolderError {
        folder: folder.to_path_buf(),
        source,
    })?;
    walk(entries, "", &mut files, &mut changes.skipped);

    let mut words = Words::new();
    let mut old = std::mem::take(&mut index.pages);
    for (id, (path, meta)) in files {
        let stamp = stamp(&meta);
        let kept = old.remove(&id);
        if let Some(page) = &kept
            && !again
            && page.stamp.is_some()
            && page.stamp == Some(stamp)
        {
            index.pages.extend(kept.map(|p| (id, p)));
            continue;
        }
        let text = match read_page(&path, &meta) {
            Ok(text) => text,
            Err(why) => {
                changes.worth_keeping |= kept.is_some();
                changes.removed += usize::from(kept.is_some());
                changes.skipped.push(Skipped { id, why });
                continue;
            }
        };
        let mut page = page_of(
            &id,
            &text,
            seconds(&meta),
            settled(&meta).then_some(stamp),
            &mut words,
        );
        if let Some(old) = kept {
            page.line.clone_from(&old.line);
            changes.changed += usize::from(old.hash != page.hash);
            changes.worth_keeping |= old != page;
        } else {
            changes.added += 1;
            changes.worth_keeping = true;
        }
        index.pages.insert(id, page);
    }
    changes.removed += old.len();
    changes.worth_keeping |= !old.is_empty();
    changes.skipped.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(changes)
}

type Files = BTreeMap<String, (PathBuf, Metadata)>;

fn walk(entries: std::fs::ReadDir, under: &str, files: &mut Files, skipped: &mut Vec<Skipped>) {
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                // It names no file, so any page here may be the one missing.
                skipped.push(Skipped {
                    id: under.strip_suffix('/').unwrap_or(".").into(),
                    why: format!("not all of it could be listed: {e}"),
                });
                continue;
            }
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let id = format!("{under}{name}");
        if name == "node_modules" {
            continue;
        }
        // The entry's own metadata, which describes a link and never what it points to.
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                // One that was deleted since the listing is gone. A folder may hold pages.
                let folder = entry.file_type().map_or(true, |kind| kind.is_dir());
                if e.kind() != std::io::ErrorKind::NotFound
                    && (is_markdown(&name) || folder && !name.starts_with('.'))
                {
                    skipped.push(Skipped {
                        id,
                        why: e.to_string(),
                    });
                }
                continue;
            }
        };
        if meta.is_dir() {
            if name.starts_with('.') {
                continue;
            }
            match std::fs::read_dir(entry.path()) {
                Ok(inner) => walk(inner, &format!("{id}/"), files, skipped),
                Err(e) => skipped.push(Skipped {
                    id,
                    why: e.to_string(),
                }),
            }
        } else if is_markdown(&name) && meta.is_file() {
            files.insert(id, (entry.path(), meta));
        } else if is_markdown(&name) {
            skipped.push(Skipped {
                id,
                why: "it is a link, and links are not followed".into(),
            });
        }
    }
}

fn is_markdown(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("markdown"))
}

fn read_page(path: &Path, meta: &Metadata) -> Result<String, String> {
    if meta.len() > LARGEST {
        return Err("it is larger than 2 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".into())
}

fn since_1970(meta: &Metadata) -> Duration {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .unwrap_or_default()
}

fn seconds(meta: &Metadata) -> u64 {
    since_1970(meta).as_secs()
}

fn stamp(meta: &Metadata) -> (u64, u64) {
    let nanos = u64::try_from(since_1970(meta).as_nanos()).unwrap_or(u64::MAX);
    (meta.len(), nanos)
}

fn settled(meta: &Metadata) -> bool {
    meta.modified()
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age > SETTLED)
}
