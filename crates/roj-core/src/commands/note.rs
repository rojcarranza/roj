//! `roj note`: adds one line, in the person's own words, to one of their four notes files.
//! The person's yes comes first: a terminal asks, anything else must say `--yes` after the
//! person has said it.

use crate::ask::Ask;
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::notes::{self, NoteFile};
use crate::output::Report;
use crate::paths::display;
use crate::profile::{self, StoreKind};
use crate::registry::Ctx;
use crate::view::{Mark, View, friendly_path};
use serde::Serialize;

const MAX_CHARS: usize = 500;

pub struct NoteArgs {
    pub text: String,
    /// `opinions` (default), `tools`, `voice` or `entry`.
    pub to: Option<String>,
    pub yes: bool,
}

#[derive(Debug, Serialize)]
pub struct NoteResult {
    pub profile: String,
    pub file: String,
    pub line: String,
    /// Notes files this write created.
    pub created: Vec<String>,
    /// Instruction files that gained the pointer to `ENTRY.md`.
    pub pointer: Vec<String>,
    pub duplicate: bool,
}

/// The line as it is written: an opinion carries its date and where it came from.
pub(crate) fn render(file: NoteFile, text: &str, evidence: &str) -> String {
    if file == NoteFile::Opinions {
        format!("{text} ({}; evidence: {evidence})", clock::today())
    } else {
        text.to_string()
    }
}

pub(crate) fn clean(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(['\n', '\r']) || text.chars().count() > MAX_CHARS {
        return Err(Error::new(
            Kind::Usage,
            format!("a note is one line of 1 to {MAX_CHARS} characters"),
        )
        .next("roj note \"I prefer small pull requests\""));
    }
    Ok(text.to_string())
}

pub fn note(ctx: &Ctx, args: &NoteArgs, ask: &mut dyn Ask) -> Result<NoteResult> {
    let text = clean(&args.text)?;
    let file = match args.to.as_deref() {
        None => NoteFile::Opinions,
        Some(w) => NoteFile::parse(w).ok_or_else(|| {
            Error::new(
                Kind::Usage,
                format!("--to is opinions, tools, voice or entry, not {w}"),
            )
        })?,
    };
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let root = notes::root(ctx, &memory);
    notes::preflight(&root, &memory.profile)?;
    let line = render(file, &text, "your words");
    let sync = memory.kind == StoreKind::Sync;
    if !args.yes
        && !ask.confirm(
            &format!(
                "Add to {} for profile {}: {line}{}",
                display(&root.join(file.file_name())),
                memory.profile,
                notes::pointer_notice(sync, &root)?
            ),
            "Write it?",
        )
    {
        return Err(
            Error::new(Kind::Refused, "no yes was given; nothing was written")
                .next("run it again with --yes once the person has said yes, or on a terminal"),
        );
    }
    // The sync round rewrites these files under this lock, so a write waits for it.
    let journal = crate::journal::Journal::open(ctx, &memory)?;
    let _guard = journal.lock(journal.own_path(), true)?;
    let wrote = notes::append(&root, file, &line, &memory.profile, sync)?;
    Ok(NoteResult {
        profile: memory.profile,
        file: display(&root.join(file.file_name())),
        line,
        created: wrote.created,
        pointer: wrote.pointer,
        duplicate: wrote.duplicate,
    })
}

impl Report for NoteResult {
    fn view(&self, v: &mut View) {
        if self.duplicate {
            v.answer(Mark::Nothing, "That note is already there; nothing changed");
        } else {
            v.answer(Mark::Ok, "Saved one note");
        }
        v.pairs(vec![
            ("Note", self.line.clone()),
            ("File", friendly_path(&self.file)),
        ]);
        let mut facts = vec![format!("profile {}", self.profile)];
        if !self.created.is_empty() {
            facts.push(format!("created {}", self.created.join(", ")));
        }
        if !self.pointer.is_empty() {
            facts.push(format!("pointer line added to {}", self.pointer.join(", ")));
        }
        v.context(facts.join(" · "));
    }

    fn lines(&self) -> Vec<String> {
        let mut out = vec![if self.duplicate {
            format!("already there: {}  profile: {}", self.file, self.profile)
        } else {
            format!("wrote to {}  profile: {}", self.file, self.profile)
        }];
        out.push(format!("  - {}", self.line));
        if !self.created.is_empty() {
            out.push(format!("created: {}", self.created.join(", ")));
        }
        if !self.pointer.is_empty() {
            out.push(format!(
                "pointer line added to: {}",
                self.pointer.join(", ")
            ));
        }
        out
    }
}
