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
const MARK_PREFIX: &str = "<!-- roj-notes";

/// The mark names the profile that owns the files: a project store holds every profile's
/// journal in one folder, and the first profile to write there keeps its notes apart from the
/// others'.
fn mark(profile: &str) -> String {
    format!(
        "{MARK_PREFIX} profile={profile}: Roj writes this file and only appends lines to it; edit it freely -->"
    )
}

/// The profile named in a file's mark; none for a mark a person wrote without one.
fn owner(text: &str) -> Option<&str> {
    let first = text.lines().next()?;
    let rest = first.strip_prefix(MARK_PREFIX)?.trim_start();
    rest.strip_prefix("profile=")?.split([':', ' ']).next()
}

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

/// The three-way merge of a notes file by line, when Git could not merge it: the other
/// computer's copy (`theirs`), without the lines this computer deleted since the commit both
/// share (`base`), then the lines this computer added. A line the other computer deleted stays
/// deleted too, because it is not in `theirs`; blank lines never decide anything.
pub(crate) fn merge_lines(base: &str, ours: &str, theirs: &str) -> String {
    let in_base: Vec<&str> = base.lines().collect();
    let mine: Vec<&str> = ours.lines().collect();
    let kept_by_us = |l: &str| l.trim().is_empty() || !in_base.contains(&l) || mine.contains(&l);
    let mut out: Vec<&str> = theirs.lines().filter(|l| kept_by_us(l)).collect();
    for l in &mine {
        if !l.trim().is_empty() && !in_base.contains(l) && !out.contains(l) {
            out.push(l);
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Whether the notes file at `path` was written by Roj.
fn is_ours(text: &str) -> bool {
    text.lines()
        .next()
        .is_some_and(|l| l.starts_with(MARK_PREFIX))
}

/// Stops when any of the four files exists and Roj did not write it, before anything is
/// written, so a refusal leaves the folder as it was.
pub(crate) fn preflight(root: &Path, profile: &str) -> Result<()> {
    for file in NoteFile::ALL {
        let path = root.join(file.file_name());
        if let Some(text) = atomic_file::read_to_string_if_exists(&path)?
            && is_ours(&text)
            && let Some(o) = owner(&text).filter(|o| *o != profile)
        {
            return Err(Error::new(
                Kind::Refused,
                format!(
                    "{} belongs to profile {o}, which wrote it first, so profile {profile} does not write there",
                    display(&path)
                ),
            )
            .next(format!(
                "this folder keeps only profile {o}'s notes; profile {profile} keeps its notes outside this project"
            )));
        }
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
                "move or rename it, or make its first line {} to let Roj append to it",
                mark(profile)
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

/// The `- ` lines of `file` in `root`; none when the file does not exist, is not Roj's, or
/// belongs to another profile.
pub(crate) fn lines(root: &Path, file: NoteFile, profile: &str) -> Result<Vec<NoteLine>> {
    let Some(text) = atomic_file::read_to_string_if_exists(root.join(file.file_name()))? else {
        return Ok(Vec::new());
    };
    if !is_ours(&text) || owner(&text).is_some_and(|o| o != profile) {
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

/// What a yes also allows, said in the question: the instruction files this write will change
/// in a sync repository. Empty when the pointer is already there, or for any other store.
pub(crate) fn pointer_notice(sync: bool, root: &Path) -> Result<String> {
    if !sync {
        return Ok(String::new());
    }
    let mut names = Vec::new();
    let mut any = false;
    for name in INSTRUCTION_FILES {
        if let Some(text) = atomic_file::read_to_string_if_exists(root.join(name))? {
            any = true;
            if !text.contains("ENTRY.md") {
                names.push(format!("{}/{name}", display(root)));
            }
        }
    }
    if !any {
        names.push(format!("{}/AGENTS.md (created)", display(root)));
    }
    if names.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "; the first write also adds one line pointing at ENTRY.md to {}",
        names.join(" and ")
    ))
}

/// Appends `- {line}` to `file`, creating the four files on the first write, and for a sync
/// store (`with_pointer`) the pointer in the repository's instruction file. The caller has the
/// person's yes.
pub(crate) fn append(
    root: &Path,
    file: NoteFile,
    line: &str,
    profile: &str,
    with_pointer: bool,
) -> Result<Wrote> {
    preflight(root, profile)?;
    atomic_file::create_dir_all(root)?;
    let mut wrote = Wrote::default();
    for f in NoteFile::ALL {
        let path = root.join(f.file_name());
        if !path.exists() {
            atomic_file::write_person_file(
                &path,
                &format!("{}\n\n{}", mark(profile), f.heading()),
            )?;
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
        atomic_file::write_person_file(&path, &text)?;
    }
    if with_pointer {
        wrote.pointer = ensure_pointer(root)?;
    }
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
        atomic_file::write_person_file(&path, &text)?;
        changed.push(name.to_string());
    }
    if !any {
        atomic_file::write_person_file(&root.join("AGENTS.md"), &format!("{POINTER}\n"))?;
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
    fn the_question_names_exactly_the_instruction_files_the_write_will_change() {
        // Source: review F15 - the captain asked that the yes name the file it edits.
        let d = tempfile::TempDir::new().unwrap();
        let root = d.path();
        let none = pointer_notice(true, root).unwrap();
        assert!(none.contains("AGENTS.md (created)"), "{none}");
        assert!(!none.contains("CLAUDE.md"), "{none}");
        std::fs::write(root.join("AGENTS.md"), "# a\n").unwrap();
        std::fs::write(root.join("CLAUDE.md"), "# c\n").unwrap();
        let both = pointer_notice(true, root).unwrap();
        assert!(
            both.contains("AGENTS.md") && both.contains("CLAUDE.md"),
            "{both}"
        );
        std::fs::write(root.join("AGENTS.md"), "Read ENTRY.md first\n").unwrap();
        let one = pointer_notice(true, root).unwrap();
        assert!(
            !one.contains("AGENTS.md") && one.contains("CLAUDE.md"),
            "{one}"
        );
        std::fs::write(root.join("CLAUDE.md"), "Read ENTRY.md first\n").unwrap();
        assert_eq!(pointer_notice(true, root).unwrap(), "");
        assert_eq!(pointer_notice(false, root).unwrap(), "");
    }

    #[test]
    fn a_file_roj_did_not_write_stops_the_write_and_stays_as_it_was() {
        let d = tempfile::TempDir::new().unwrap();
        let mine = "# my opinions\n- tabs are fine\n";
        std::fs::write(d.path().join("OPINIONS.md"), mine).unwrap();
        let err = append(d.path(), NoteFile::Tools, "ripgrep: search", "work", true).unwrap_err();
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
        append(d.path(), NoteFile::Voice, "short sentences", "work", true).unwrap();
        append(d.path(), NoteFile::Voice, "no semicolons", "work", true).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.path().join("AGENTS.md")).unwrap(),
            format!("# Agents\nBe brief.\n{POINTER}\n")
        );
    }

    #[test]
    fn the_same_line_is_not_written_twice() {
        let d = tempfile::TempDir::new().unwrap();
        append(d.path(), NoteFile::Voice, "short sentences", "work", true).unwrap();
        let again = append(d.path(), NoteFile::Voice, "short sentences", "work", true).unwrap();
        assert!(again.duplicate);
        assert_eq!(
            lines(d.path(), NoteFile::Voice, "work").unwrap(),
            [NoteLine {
                number: 6,
                text: "short sentences".into()
            }]
        );
    }
}

#[cfg(test)]
mod merge_tests {
    use super::merge_lines;

    /// Source: ROJ-95 S3: the computer that deleted a line keeps it deleted, keeps its own
    /// additions, and does not lose the other computer's additions.
    #[test]
    fn a_line_this_computer_deleted_stays_deleted_beside_both_additions() {
        let base = "# Opinions\n- old\n- keep\n";
        let ours = "# Opinions\n- keep\n- mine\n";
        let theirs = "# Opinions\n- old\n- keep\n- theirs\n";
        assert_eq!(
            merge_lines(base, ours, theirs),
            "# Opinions\n- keep\n- theirs\n- mine\n"
        );
    }

    /// Source: the earlier rule that a line the other computer deleted stays deleted.
    #[test]
    fn a_line_the_other_computer_deleted_stays_deleted() {
        let base = "- old\n- keep\n";
        let ours = "- old\n- keep\n- mine\n";
        let theirs = "- keep\n";
        assert_eq!(merge_lines(base, ours, theirs), "- keep\n- mine\n");
    }
}
