//! `roj advise`: the person's own note lines that bear on a question, then where Kun's notes
//! are. The order of the result is the order an answer cites them in: the person's own lines
//! first. Roj calls no model, so it finds the lines and the skill writes the answer.
//! `VOICE.md` is never read here; it is only for writing as the person.

use crate::error::Result;
use crate::notes::{self, NoteFile};
use crate::output::Report;
use crate::paths::display;
use crate::profile;
use crate::registry::Ctx;
use crate::view::{Cell, Mark, Row, View, friendly_path, plural};
use serde::Serialize;
use std::collections::BTreeSet;

use super::show::{ShowArgs, ShowResult, show};

/// Where `roj add kun` registers the notes of Kun Chen.
const KUN: &str = "kun/kun";

const STOP_WORDS: [&str; 24] = [
    "the", "and", "for", "with", "that", "this", "how", "should", "what", "when", "which", "from",
    "into", "does", "use", "are", "was", "not", "but", "can", "his", "her", "its", "you",
];

pub struct AdviseArgs {
    pub need: String,
}

#[derive(Debug, Serialize)]
pub struct Hit {
    pub file: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct KunNotes {
    /// The folder of his registered notes, to read.
    pub path: String,
    pub commit: Option<String>,
    /// The day the copy was made.
    pub copied: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AdviseResult {
    pub profile: String,
    pub need: String,
    /// The person's own lines, best match first. Cite these before anything else.
    pub mine: Vec<Hit>,
    /// True when no note line speaks to the need, or the person has no notes yet.
    pub silent: bool,
    /// Kun's notes, when registered. Cite them after the person's own lines, and say where they differ.
    pub kun: Option<KunNotes>,
    pub root: String,
}

fn words(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !STOP_WORDS.contains(w))
        .map(str::to_string)
        .collect()
}

pub fn advise(ctx: &Ctx, args: &AdviseArgs) -> Result<AdviseResult> {
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let root = notes::root(ctx, &memory);
    let want = words(&args.need);
    let mut scored: Vec<(usize, Hit)> = Vec::new();
    for file in [NoteFile::Opinions, NoteFile::Entry, NoteFile::Tools] {
        for l in notes::lines(&root, file, &memory.profile)? {
            // Only the "(date; evidence: ...)" Roj appends is not what the line says; any other
            // parenthesis is the person's own words.
            let said = l
                .text
                .rsplit_once(" (")
                .filter(|(_, tail)| tail.ends_with(')') && tail.contains("; evidence: "))
                .map_or(l.text.as_str(), |(t, _)| t);
            let shared = words(said).intersection(&want).count();
            if shared > 0 {
                scored.push((
                    shared,
                    Hit {
                        file: file.file_name().to_string(),
                        line: l.number,
                        text: l.text,
                    },
                ));
            }
        }
    }
    // Stable: equal matches keep the file order above (opinions first), then line order.
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mine: Vec<Hit> = scored.into_iter().map(|(_, h)| h).collect();
    let kun = match show(
        ctx,
        &ShowArgs {
            name: KUN.into(),
            files: false,
            scope: None,
        },
    ) {
        Ok(ShowResult::Skill(d)) => Some(KunNotes {
            path: d.path,
            commit: d.commit,
            copied: d.copied,
        }),
        _ => None,
    };
    Ok(AdviseResult {
        profile: memory.profile,
        need: args.need.clone(),
        silent: mine.is_empty(),
        mine,
        kun,
        root: display(&root),
    })
}

impl Report for AdviseResult {
    fn view(&self, v: &mut View) {
        if self.silent {
            v.answer(Mark::Nothing, "Your notes say nothing about this");
        } else {
            v.answer(
                Mark::Ok,
                format!(
                    "{} {} of yours {} to this",
                    self.mine.len(),
                    plural(self.mine.len(), "note", "notes"),
                    plural(self.mine.len(), "speaks", "speak")
                ),
            );
        }
        v.table(
            self.mine
                .iter()
                .map(|h| {
                    Row::new(vec![
                        Cell::dim(format!("{} line {}", h.file, h.line)),
                        Cell::prose(h.text.clone()),
                    ])
                })
                .collect(),
        );
        if let Some(k) = &self.kun {
            let mut pairs = vec![("Kun's notes", friendly_path(&k.path))];
            if let Some(d) = &k.copied {
                pairs.push(("Copied", d.clone()));
            }
            v.pairs(pairs);
        } else {
            v.pairs(vec![("Kun's notes", "not registered".to_string())]);
        }
        v.context(format!("profile {} · need: {}", self.profile, self.need));
        if self.kun.is_none() {
            v.next("roj add kun", Some("brings them in"));
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut out = vec![format!("profile: {}  need: {}", self.profile, self.need)];
        if self.silent {
            out.push("your notes: nothing speaks to this".into());
        } else {
            out.push(format!("your notes[{}]:", self.mine.len()));
            out.extend(
                self.mine
                    .iter()
                    .map(|h| format!("  {} line {}: {}", h.file, h.line, h.text)),
            );
        }
        match &self.kun {
            Some(k) => out.push(format!(
                "Kun's notes: {}{}",
                k.path,
                k.copied
                    .as_ref()
                    .map_or_else(String::new, |d| format!("  copied: {d}"))
            )),
            None => out.push("Kun's notes: not registered (roj add kun)".into()),
        }
        out
    }
}
