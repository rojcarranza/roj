//! `roj starter`: register the starter pack, nineteen skills each at one pinned commit
//! (tech spec, `roj starter`).

use super::add::{AddArgs, add};
use crate::ask::Ask;
use crate::error::Result;
use crate::lock::Lock;
use crate::manifest::Manifest;
use crate::output::Report;
use crate::registry::{Ctx, short};
use crate::starter::{Group, PACK};
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::fmt::Write as _;

pub struct StarterArgs {
    /// Say what would be registered and fetch nothing.
    pub dry_run: bool,
    /// Accept the trust summary of every collection without asking.
    pub yes: bool,
}

#[derive(Debug, Serialize)]
pub struct StarterRow {
    pub source: String,
    /// The commit the source is registered at: the pack's, unless the source was registered
    /// before at another one, which a lock line then keeps.
    pub commit: String,
    /// The source already sat at another commit than the pack's; `roj update` moves it.
    pub held_elsewhere: bool,
    /// The skills this run registered, or with `--dry-run` the ones it would.
    pub skills: Vec<String>,
    /// Skills of the pack that were registered before this run.
    pub already: usize,
    /// Why the collection was left out, with the way on.
    pub failed: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StarterResult {
    pub dry_run: bool,
    pub registered: usize,
    pub rows: Vec<StarterRow>,
}

/// The commit a registered source's lock lines hold, if it has any.
fn locked_commit(ctx: &Ctx, source: &str) -> Option<String> {
    let lock = Lock::load(&ctx.machine().lock).ok()?;
    lock.entries
        .iter()
        .find(|e| e.source() == source)
        .map(|e| e.commit.clone())
}

pub fn starter(ctx: &Ctx, args: &StarterArgs, ask: &mut dyn Ask) -> Result<StarterResult> {
    let manifest = Manifest::load(&ctx.machine().manifest)?;
    let mut rows = Vec::new();
    // What each group still needs, worked out once so the count shown is the count fetched.
    let needs: Vec<(&Group, Vec<String>)> = PACK
        .iter()
        .map(|group| {
            let existing = manifest.source(group.source);
            let wanted = group
                .skills
                .iter()
                .filter(|s| !existing.as_ref().is_some_and(|e| e.covers(s)))
                .map(ToString::to_string)
                .collect();
            (group, wanted)
        })
        .collect();
    if !args.dry_run {
        ctx.progress.expect(
            needs
                .iter()
                .filter(|(_, wanted)| !wanted.is_empty())
                .count(),
        );
    }
    for (group, wanted) in needs {
        let already = group.skills.len() - wanted.len();
        let mut row = StarterRow {
            source: group.source.into(),
            commit: locked_commit(ctx, group.source).unwrap_or_else(|| group.commit.into()),
            held_elsewhere: false,
            skills: wanted.clone(),
            already,
            failed: None,
        };
        if !wanted.is_empty() && !args.dry_run {
            let added = add(
                ctx,
                &AddArgs {
                    target: group.source.into(),
                    project: false,
                    git_ref: None,
                    pin: Some(group.commit.into()),
                    skills: wanted,
                    prefer: Vec::new(),
                    yes: args.yes,
                    follow: None,
                    adopt: None,
                },
                ask,
            );
            match added {
                Ok(r) => {
                    row.commit.clone_from(&r.commit);
                    row.skills = r
                        .skills
                        .iter()
                        .map(|n| n.rsplit('/').next().unwrap_or(n).to_string())
                        .collect();
                }
                Err(e) => {
                    row.skills.clear();
                    row.failed = Some(match e.next {
                        Some(next) => format!("{}; {next}", e.message),
                        None => e.message,
                    });
                }
            }
        }
        row.held_elsewhere = row.failed.is_none() && row.commit != group.commit;
        rows.push(row);
    }
    Ok(StarterResult {
        dry_run: args.dry_run,
        registered: rows.iter().map(|r| r.skills.len()).sum(),
        rows,
    })
}

impl StarterRow {
    fn row(&self) -> Row {
        if let Some(why) = &self.failed {
            // The reason sits under the row: in a column it would widen it for the other rows.
            return Row::new(vec![Cell::name(self.source.clone()), Cell::dim("left out")])
                .detail(vec![why.clone()]);
        }
        let mut counts = format!("{} new", self.skills.len());
        if self.already > 0 {
            let _ = write!(counts, ", {} already", self.already);
        }
        if self.held_elsewhere {
            counts.push_str(", not the pack's commit");
        }
        Row::new(vec![
            Cell::name(self.source.clone()),
            Cell::dim(short(&self.commit).to_string()),
            Cell::dim(counts),
        ])
    }
}

impl Report for StarterResult {
    fn view(&self, v: &mut View) {
        let left_out = self.rows.iter().filter(|r| r.failed.is_some()).count();
        let sources = self.rows.len() - left_out;
        let new: usize = self.rows.iter().map(|r| r.skills.len()).sum();
        let verb = if self.dry_run {
            "Would register"
        } else {
            "Registered"
        };
        let skills = |n: usize| plural(n, "skill", "skills");
        let (mark, text) = if left_out > 0 && new == 0 {
            (
                Mark::Attention,
                format!(
                    "No starter skill was registered; {left_out} {} left out",
                    plural(left_out, "source was", "sources were")
                ),
            )
        } else if left_out > 0 {
            (
                Mark::Attention,
                format!(
                    "{verb} {new} starter {} from {sources} {}; {left_out} {} left out",
                    skills(new),
                    plural(sources, "source", "sources"),
                    plural(left_out, "source was", "sources were")
                ),
            )
        } else if new == 0 {
            (
                Mark::Nothing,
                "Every starter skill is already registered; nothing changed".to_string(),
            )
        } else {
            (
                Mark::Ok,
                format!(
                    "{verb} {new} starter {} from {sources} {}",
                    skills(new),
                    plural(sources, "source", "sources")
                ),
            )
        };
        v.answer(mark, text);
        v.table(self.rows.iter().map(StarterRow::row).collect());
        if let Some(n) = self.next() {
            let why = if left_out > 0 {
                Some("tries the sources again")
            } else if self.dry_run {
                Some("registers them")
            } else {
                Some("writes /roj into the agents on this computer")
            };
            v.next(n, why);
        }
    }

    fn lines(&self) -> Vec<String> {
        let verb = if self.dry_run {
            "would register"
        } else {
            "registered"
        };
        let mut lines = vec![format!("starter pack: {verb} {} skills", self.registered)];
        for r in &self.rows {
            let short = &r.commit[..r.commit.len().min(7)];
            let line = match &r.failed {
                Some(why) => format!("  {}  left out: {why}", r.source),
                None => format!(
                    "  {}  {short}{}  {} new, {} already  {}",
                    r.source,
                    if r.held_elsewhere {
                        " (not the pack's commit)"
                    } else {
                        ""
                    },
                    r.skills.len(),
                    r.already,
                    r.skills.join(" ")
                ),
            };
            lines.push(line);
        }
        lines
    }

    fn next(&self) -> Option<String> {
        if self.rows.iter().any(|r| r.failed.is_some()) {
            Some("roj starter --yes".into())
        } else if self.dry_run {
            Some("roj starter".into())
        } else {
            Some("roj setup".into())
        }
    }

    fn exit(&self) -> u8 {
        u8::from(self.rows.iter().any(|r| r.failed.is_some()))
    }
}
