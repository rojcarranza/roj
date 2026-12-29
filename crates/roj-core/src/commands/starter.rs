//! `roj starter`: register the starter pack, nineteen skills each at one pinned commit, and
//! Roj's own collection whole (tech spec, `roj starter`).

use super::add::{AddArgs, AddResult, add};
use crate::ask::Ask;
use crate::error::Result;
use crate::index;
use crate::lock::Lock;
use crate::manifest::{Manifest, Source};
use crate::output::Report;
use crate::registry::{Ctx, short};
use crate::starter::{Group, OWN, PACK};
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
    /// before at another one, which a lock line then keeps. A dry run gives `newest` for
    /// Roj's own collection, which has no commit here.
    pub commit: String,
    /// The source already sat at another commit than the pack's; `roj update` moves it.
    pub held_elsewhere: bool,
    /// The skills this run registered, or with `--dry-run` the ones it would; `*` stands for
    /// every skill of Roj's own collection, which a dry run does not fetch.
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

/// The commit shown for Roj's own collection before it is fetched.
const NEWEST: &str = "newest";

/// Every skill of a collection, as `roj.toml` writes it.
const EVERY: &str = "*";

pub fn starter(ctx: &Ctx, args: &StarterArgs, ask: &mut dyn Ask) -> Result<StarterResult> {
    let manifest = Manifest::load(&ctx.machine().manifest)?;
    // What each group still needs, worked out once so the count shown is the count fetched.
    let needs: Vec<(&Group, Option<Source>, Vec<String>)> = PACK
        .iter()
        .map(|group| {
            // A fork or a folder the person registered under the short name stands in for it.
            let existing = index::registered(&manifest, group.source)
                .or_else(|| manifest.source(group.source));
            let wanted = group
                .skills
                .iter()
                .filter(|s| !existing.as_ref().is_some_and(|e| e.covers(s)))
                .map(ToString::to_string)
                .collect();
            (group, existing, wanted)
        })
        .collect();
    let own = index::registered(&manifest, OWN);
    let own_wanted = !own.as_ref().is_some_and(Source::whole);
    if !args.dry_run {
        ctx.progress.expect(
            needs
                .iter()
                .filter(|(_, _, wanted)| !wanted.is_empty())
                .count()
                + usize::from(own_wanted),
        );
    }
    let mut rows = Vec::new();
    for (group, existing, wanted) in needs {
        let already = group.skills.len() - wanted.len();
        let mut row = row(ctx, group.source, existing.as_ref(), group.commit, already);
        row.skills.clone_from(&wanted);
        if !wanted.is_empty() && !args.dry_run {
            let pinned = AddArgs {
                pin: Some(group.commit.into()),
                skills: wanted,
                yes: args.yes,
                ..whole(group.source)
            };
            row.take(add(ctx, &pinned, ask));
        }
        row.held_elsewhere = row.failed.is_none() && row.commit != group.commit;
        rows.push(row);
    }
    rows.push(own_row(ctx, own.as_ref(), own_wanted, args.dry_run, ask));
    Ok(StarterResult {
        dry_run: args.dry_run,
        registered: rows.iter().map(StarterRow::new_skills).sum(),
        rows,
    })
}

/// Roj's own collection. Installing Roj is the yes to it, so it asks no trust question, and a
/// first registration follows it. One that is registered already keeps the choice made then:
/// this also runs at every update of Roj, and must not follow again what a person stopped
/// following (ADR-0045).
fn own_row(
    ctx: &Ctx,
    existing: Option<&Source>,
    wanted: bool,
    dry_run: bool,
    ask: &mut dyn Ask,
) -> StarterRow {
    let already = existing.map_or(0, |e| registered_skills(ctx, &e.name));
    let mut row = row(ctx, OWN, existing, NEWEST, already);
    if wanted && dry_run {
        row.skills = vec![EVERY.into()];
    } else if wanted {
        let own = AddArgs {
            yes: true,
            follow: existing.is_none().then_some(true),
            ..whole(OWN)
        };
        row.take(add(ctx, &own, ask));
    }
    row
}

/// `roj add` of a whole collection on this computer.
fn whole(source: &str) -> AddArgs {
    AddArgs {
        target: source.into(),
        project: false,
        git_ref: None,
        pin: None,
        skills: Vec::new(),
        prefer: Vec::new(),
        yes: false,
        follow: None,
        adopt: None,
    }
}

fn row(
    ctx: &Ctx,
    source: &str,
    existing: Option<&Source>,
    commit: &str,
    already: usize,
) -> StarterRow {
    let name = existing.map_or(source, |e| &e.name);
    StarterRow {
        source: name.into(),
        commit: locked_commit(ctx, name).unwrap_or_else(|| commit.into()),
        held_elsewhere: false,
        skills: Vec::new(),
        already,
        failed: None,
    }
}

fn registered_skills(ctx: &Ctx, source: &str) -> usize {
    Lock::load(&ctx.machine().lock).map_or(0, |lock| {
        lock.entries.iter().filter(|e| e.source() == source).count()
    })
}

impl StarterRow {
    /// Takes over what `roj add` did for the source.
    fn take(&mut self, added: Result<AddResult>) {
        match added {
            Ok(r) => {
                self.source = r.source;
                self.commit = r.commit;
                self.skills = r
                    .skills
                    .iter()
                    .map(|n| n.rsplit('/').next().unwrap_or(n).to_string())
                    .collect();
            }
            Err(e) => {
                self.skills.clear();
                self.failed = Some(match e.next {
                    Some(next) => format!("{}; {next}", e.message),
                    None => e.message,
                });
            }
        }
    }

    /// A dry run fetches nothing, so it cannot say how many skills Roj's own collection has.
    fn uncounted(&self) -> bool {
        self.skills.iter().any(|s| s == EVERY)
    }

    fn new_skills(&self) -> usize {
        if self.uncounted() {
            0
        } else {
            self.skills.len()
        }
    }

    fn row(&self) -> Row {
        if let Some(why) = &self.failed {
            // The reason sits under the row: in a column it would widen it for the other rows.
            return Row::new(vec![Cell::name(self.source.clone()), Cell::dim("left out")])
                .detail(vec![why.clone()]);
        }
        let mut counts = if self.uncounted() {
            "every skill".to_string()
        } else {
            format!("{} new", self.skills.len())
        };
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
        let new = self.registered;
        let uncounted = self.rows.iter().find(|r| r.uncounted());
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
        } else if let Some(all) = uncounted {
            let whole = format!("every skill of {}", all.source);
            let what = if new == 0 {
                whole
            } else {
                format!("{new} starter {} and {whole}", skills(new))
            };
            (
                Mark::Ok,
                format!(
                    "{verb} {what} from {sources} {}",
                    plural(sources, "source", "sources")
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
                    "  {}  {short}{}  {}, {} already  {}",
                    r.source,
                    if r.held_elsewhere {
                        " (not the pack's commit)"
                    } else {
                        ""
                    },
                    if r.uncounted() {
                        "every skill".to_string()
                    } else {
                        format!("{} new", r.skills.len())
                    },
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
