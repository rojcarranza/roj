//! The person's own notes: four Markdown files in the root of the place a profile's memory is
//! kept, beside its `AGENTS.md` or `CLAUDE.md` (ADR-0018). Roj writes a line only after the
//! person's yes, and touches no file it did not write.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::display;
use crate::profile::{Memory, StoreKind};
use crate::registry::Ctx;
use std::path::{Path, PathBuf};

/// First line of every file Roj writes. A file without it was written by the person or
/// another program, and Roj stops instead of appending to it.
const MARK: &str =
    "<!-- roj-notes: Roj writes this file and only appends lines to it; edit it freely -->";
const MARK_PREFIX: &str = "<!-- roj-notes";

/// The one line added to the instruction file beside the notes.
const POINTER: &str = "Read ENTRY.md in this folder first: it holds my own notes for sorting an ask and naming a recipe.";

const INSTRUCTION_FILES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteFile {
    Entry,
    Opinions,
    Tools,
    Voice,
}

impl NoteFile {
    pub(crate) const ALL: [NoteFile; 4] = [
        NoteFile::Entry,
        NoteFile::Opinions,
        NoteFile::Tools,
        NoteFile::Voice,
    ];

    pub(crate) fn file_name(self) -> &'static str {
        match self {
            NoteFile::Entry => "ENTRY.md",
            NoteFile::Opinions => "OPINIONS.md",
            NoteFile::Tools => "TOOLS.md",
            NoteFile::Voice => "VOICE.md",
        }
    }

    pub(crate) fn parse(word: &str) -> Option<NoteFile> {
        match word.to_ascii_lowercase().as_str() {
            "entry" => Some(NoteFile::Entry),
            "opinions" => Some(NoteFile::Opinions),
            "tools" => Some(NoteFile::Tools),
            "voice" => Some(NoteFile::Voice),
            _ => None,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            NoteFile::Entry => "# Entry\n\nHow my asks are sorted, and the recipe each one gets.\n",
            NoteFile::Opinions => {
                "# Opinions\n\nWhat I prefer, each with the date and the runs or words behind it.\n"
            }
            NoteFile::Tools => "# Tools\n\nThe tools I registered and what I use each for.\n",
            NoteFile::Voice => {
                "# Voice\n\nHow I write. Read it only when writing as me, never for anything else.\n"
            }
        }
    }
}

/// Where this profile's notes live: the sync clone's root, the project's root, or the
/// profile's own folder in the machine's data folder.
pub(crate) fn root(ctx: &Ctx, memory: &Memory) -> PathBuf {
    match memory.kind {
        StoreKind::Sync => crate::journal::sync_dir(ctx, &memory.profile),
        StoreKind::Project => ctx.project_root(),
        StoreKind::Local => ctx.dirs.data.join("profiles").join(&memory.profile),
    }
}

/// Names Roj commits in a sync clone: the four notes and the instruction files that carry
/// the pointer.
pub(crate) fn synced_names() -> Vec<String> {
    NoteFile::ALL
        .iter()
        .map(|f| f.file_name())
        .chain(INSTRUCTION_FILES)
        .map(str::to_string)
        .collect()
}

/// The contents of every file `synced_names` names that exists in `dir`.
pub(crate) fn read_synced(dir: &Path) -> Vec<(String, String)> {
    synced_names()
        .into_iter()
        .filter_map(|n| {
            atomic_file::read_to_string_if_exists(dir.join(&n))
                .ok()
                .flatten()
                .map(|t| (n, t))
        })
        .collect()
}

/// Adds to each file in `dir` the lines of `mine` it lacks, after a reset took the other
/// machine's copy. Returns the names it changed.
pub(crate) fn union_back(dir: &Path, mine: &[(String, String)]) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    for (name, text) in mine {
        let path = dir.join(name);
        let mut now = atomic_file::read_to_string_if_exists(&path)?.unwrap_or_default();
        let mut added = false;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if !now.lines().any(|l| l == line) {
                if !now.is_empty() && !now.ends_with('\n') {
                    now.push('\n');
                }
                now.push_str(line);
                now.push('\n');
                added = true;
            }
        }
        if added {
            atomic_file::write_atomic(&path, &now)?;
            changed.push(name.clone());
        }
    }
    Ok(changed)
}

/// Whether the notes file at `path` was written by Roj.
fn is_ours(text: &str) -> bool {
    text.lines()
        .next()
        .is_some_and(|l| l.starts_with(MARK_PREFIX))
}

/// Stops when any of the four files exists and Roj did not write it, before anything is
/// written, so a refusal leaves the folder as it was.
pub(crate) fn preflight(root: &Path) -> Result<()> {
    for file in NoteFile::ALL {
        let path = root.join(file.file_name());
        if let Some(text) = atomic_file::read_to_string_if_exists(&path)?
            && !is_ours(&text)
        {
            return Err(Error::new(
                Kind::Refused,
                format!(
                    "{} already exists and Roj did not write it, so Roj left it as it is",
                    display(&path)
                ),
            )
            .next(format!(
                "move or rename it, or make its first line {MARK} to let Roj append to it"
            )));
        }
    }
    Ok(())
}

/// One note line of a file Roj wrote: its text after the dash, and its 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteLine {
    pub number: usize,
    pub text: String,
}

/// The `- ` lines of `file` in `root`; none when the file does not exist or is not Roj's.
pub(crate) fn lines(root: &Path, file: NoteFile) -> Result<Vec<NoteLine>> {
    let Some(text) = atomic_file::read_to_string_if_exists(root.join(file.file_name()))? else {
        return Ok(Vec::new());
    };
    if !is_ours(&text) {
        return Ok(Vec::new());
    }
    Ok(text
        .lines()
        .enumerate()
        .filter_map(|(n, l)| {
            l.strip_prefix("- ").map(|t| NoteLine {
                number: n + 1,
                text: t.trim().to_string(),
            })
        })
        .collect())
}

/// What one write did, for the report.
#[derive(Debug, Default)]
pub(crate) struct Wrote {
    /// Notes files created by this write.
    pub created: Vec<String>,
    /// Instruction files that gained the pointer line, or were created for it.
    pub pointer: Vec<String>,
    /// The line was already in the file.
    pub duplicate: bool,
}

/// Appends `- {line}` to `file`, creating the four files and the pointer on the first write.
/// The caller has the person's yes.
pub(crate) fn append(root: &Path, file: NoteFile, line: &str) -> Result<Wrote> {
    preflight(root)?;
    atomic_file::create_dir_all(root)?;
    let mut wrote = Wrote::default();
    for f in NoteFile::ALL {
        let path = root.join(f.file_name());
        if !path.exists() {
            atomic_file::write_atomic(&path, &format!("{MARK}\n\n{}", f.heading()))?;
            wrote.created.push(f.file_name().to_string());
        }
    }
    let path = root.join(file.file_name());
    let mut text = atomic_file::read_to_string(&path)?;
    let entry = format!("- {line}");
    if text.lines().any(|l| l == entry) {
        wrote.duplicate = true;
    } else {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&entry);
        text.push('\n');
        atomic_file::write_atomic(&path, &text)?;
    }
    wrote.pointer = ensure_pointer(root)?;
    Ok(wrote)
}

/// Puts the pointer into each instruction file that exists and lacks a mention of `ENTRY.md`;
/// when neither exists, creates `AGENTS.md` holding only the pointer.
fn ensure_pointer(root: &Path) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    let mut any = false;
    for name in INSTRUCTION_FILES {
        let path = root.join(name);
        let Some(mut text) = atomic_file::read_to_string_if_exists(&path)? else {
            continue;
        };
        any = true;
        if text.contains("ENTRY.md") {
            continue;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(POINTER);
        text.push('\n');
        atomic_file::write_atomic(&path, &text)?;
        changed.push(name.to_string());
    }
    if !any {
        atomic_file::write_atomic(&root.join("AGENTS.md"), &format!("{POINTER}\n"))?;
        changed.push("AGENTS.md".to_string());
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    //! Intent: the captain's checks "an existing file Roj did not write is left untouched" and
    //! "one line pointing at ENTRY.md" in the instruction file beside the notes.
    //! Layer: unit over real files in a scratch folder; the journeys are in tests/cli/notes.rs.
    use super::*;

    #[test]
    fn a_file_roj_did_not_write_stops_the_write_and_stays_as_it_was() {
        let d = tempfile::TempDir::new().unwrap();
        let mine = "# my opinions\n- tabs are fine\n";
        std::fs::write(d.path().join("OPINIONS.md"), mine).unwrap();
        let err = append(d.path(), NoteFile::Tools, "ripgrep: search").unwrap_err();
        assert_eq!(err.kind, Kind::Refused);
        assert_eq!(
            std::fs::read_to_string(d.path().join("OPINIONS.md")).unwrap(),
            mine
        );
        assert!(!d.path().join("TOOLS.md").exists());
        assert!(!d.path().join("AGENTS.md").exists());
    }

    #[test]
    fn the_pointer_is_one_line_added_once_to_the_existing_instruction_file() {
        let d = tempfile::TempDir::new().unwrap();
        std::fs::write(d.path().join("AGENTS.md"), "# Agents\nBe brief.").unwrap();
        append(d.path(), NoteFile::Voice, "short sentences").unwrap();
        append(d.path(), NoteFile::Voice, "no semicolons").unwrap();
        assert_eq!(
            std::fs::read_to_string(d.path().join("AGENTS.md")).unwrap(),
            format!("# Agents\nBe brief.\n{POINTER}\n")
        );
    }

    #[test]
    fn the_same_line_is_not_written_twice() {
        let d = tempfile::TempDir::new().unwrap();
        append(d.path(), NoteFile::Voice, "short sentences").unwrap();
        let again = append(d.path(), NoteFile::Voice, "short sentences").unwrap();
        assert!(again.duplicate);
        assert_eq!(
            lines(d.path(), NoteFile::Voice).unwrap(),
            [NoteLine {
                number: 6,
                text: "short sentences".into()
            }]
        );
    }
}
