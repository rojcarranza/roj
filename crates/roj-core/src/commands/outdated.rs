//! `roj outdated` (tech spec, `roj outdated`): per source, how many commits it is behind,
//! how many of its registered files changed and how many skills the user edited. It
//! fetches history without file contents into a scratch folder and changes nothing.

use crate::atomic_file::Scratch;
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::lock::Entry;
use crate::lock::Lock;
use crate::manifest::{Manifest, Source};
use crate::output::Report;
use crate::paths::ScopeKind;
use crate::registry::{Ctx, short, skills_in};
use crate::state::State;
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

pub struct OutdatedArgs {
    pub source: Option<String>,
    pub scope: Option<ScopeKind>,
}

pub fn outdated(ctx: &Ctx, args: &OutdatedArgs) -> Result<OutdatedResult> {
    let scratch = Scratch::new(&ctx.dirs.data, "outdated")?;
    let mut rows: Vec<OutdatedRow> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut failed: Vec<(String, Error)> = Vec::new();
    let mut tried = 0;
    let mut expected = 0;
    for scope in ctx.scopes() {
        if args.scope.is_none_or(|k| k == scope.kind) {
            expected += Manifest::load(&scope.manifest)?
                .sources()
                .iter()
                .filter(|s| args.source.as_ref().is_none_or(|n| *n == s.name))
                .count();
        }
    }
    ctx.progress.expect(expected);
    for scope in ctx.scopes() {
        if args.scope.is_some_and(|k| k != scope.kind) {
            continue;
        }
        let lock = Lock::load(&scope.lock)?;
        let infos = skills_in(ctx, &scope)?;
        for src in Manifest::load(&scope.manifest)?.sources() {
            if args.source.as_ref().is_some_and(|n| *n != src.name) {
                continue;
            }
            tried += 1;
            let entries: Vec<_> = lock
                .entries
                .iter()
                .filter(|e| e.source() == src.name && src.covers(e.skill()))
                .collect();
            let edited = infos
                .iter()
                .filter(|i| i.source == src.name && i.state != State::Unmanaged && i.edited)
                .count();
            let into = scratch.path().join(format!("fetch-{tried}"));
            match compare(ctx, &src, &entries, &into, scope.kind, edited) {
                Compared::Failed(e) => failed.push((src.name.clone(), e)),
                Compared::Current => current.push(src.name.clone()),
                Compared::Behind(row) => rows.push(row),
            }
        }
    }
    if let Some(name) = &args.source
        && tried == 0
    {
        return Err(Error::new(Kind::NotFound, format!("no source named {name}")).next("roj list"));
    }
    if tried > 0 && failed.len() == tried {
        let message = failed
            .iter()
            .map(|(s, e)| format!("{s}: {}", e.message))
            .collect::<Vec<_>>()
            .join("; ");
        let first = &failed[0].1;
        let err = Error::new(first.kind, message);
        return Err(match &first.next {
            Some(next) => err.next(next.clone()),
            None => err,
        });
    }

    let failed = failed
        .into_iter()
        .map(|(source, e)| FailedSource {
            source,
            kind: e.kind,
            message: e.message,
        })
        .collect();
    Ok(OutdatedResult {
        outdated: rows,
        current,
        failed,
    })
}

#[derive(Debug, Serialize)]
pub struct OutdatedResult {
    pub outdated: Vec<OutdatedRow>,
    /// Sources with nothing newer upstream.
    pub current: Vec<String>,
    pub failed: Vec<FailedSource>,
}

#[derive(Debug, Serialize)]
pub struct OutdatedRow {
    pub source: String,
    pub scope: ScopeKind,
    pub upstream: String,
    pub upstream_short: String,
    /// `None` when a locked commit is not in the source's history any more.
    pub behind: Option<u64>,
    pub changed: Vec<String>,
    #[serde(rename = "edited_by_you")]
    pub edited: usize,
}

#[derive(Debug, Serialize)]
pub struct FailedSource {
    pub source: String,
    pub kind: Kind,
    pub message: String,
}

impl Report for OutdatedResult {
    fn view(&self, v: &mut View) {
        let total = self.outdated.len() + self.current.len() + self.failed.len();
        let changed: usize = self.outdated.iter().map(|r| r.changed.len()).sum();
        let files = if changed == 0 {
            "no skill files changed".to_string()
        } else {
            format!(
                "{changed} skill {} changed",
                plural(changed, "file", "files")
            )
        };
        if !self.outdated.is_empty() {
            v.answer(
                Mark::Attention,
                format!(
                    "{} of {total} {} behind upstream · {files}",
                    self.outdated.len(),
                    plural(self.outdated.len(), "source is", "sources are"),
                ),
            );
        } else if self.failed.is_empty() {
            v.answer(
                Mark::Ok,
                format!(
                    "All {total} {} up to date",
                    plural(total, "source is", "sources are")
                ),
            );
        } else {
            v.answer(
                Mark::Attention,
                format!("Could not check {} of {total} sources", self.failed.len()),
            );
        }
        // Furthest behind first, an unknown count last, so the source that needs you most leads.
        let mut by_need: Vec<&OutdatedRow> = self.outdated.iter().collect();
        by_need.sort_by_key(|r| std::cmp::Reverse(r.behind));
        v.table(
            by_need
                .into_iter()
                .map(|r| {
                    let behind = match r.behind {
                        Some(n) => format!(
                            "{n} {} behind",
                            plural(usize::try_from(n).unwrap_or(2), "commit", "commits")
                        ),
                        None => "behind by an unknown number of commits".to_string(),
                    };
                    let mut notes: Vec<String> = Vec::new();
                    if !r.changed.is_empty() {
                        notes.push(format!(
                            "{} {} changed",
                            r.changed.len(),
                            plural(r.changed.len(), "file", "files")
                        ));
                    }
                    if r.edited > 0 {
                        notes.push(format!("{} edited by you", r.edited));
                    }
                    Row::new(vec![
                        Cell::name(r.source.clone()),
                        Cell::name(behind),
                        Cell::dim(notes.join(" · ")),
                    ])
                })
                .collect(),
        );
        if !self.failed.is_empty() {
            v.section("Could not check").table(
                self.failed
                    .iter()
                    .map(|f| {
                        Row::new(vec![
                            Cell::Mark(Mark::Fail),
                            Cell::name(f.source.clone()),
                            Cell::prose(f.message.clone()),
                        ])
                    })
                    .collect(),
            );
        }
        if !self.current.is_empty() && !self.outdated.is_empty() {
            v.paragraph(format!("Up to date: {}", self.current.join(", ")));
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let behind_text = |b: Option<u64>| b.map_or("unknown".to_string(), |n| n.to_string());
        let mut lines = vec![format!("outdated[{}]:", self.outdated.len())];
        for r in &self.outdated {
            lines.push(format!(
                "  {}  behind: {}  changed: {}  edited-by-you: {}",
                r.source,
                behind_text(r.behind),
                r.changed.len(),
                r.edited
            ));
        }
        if !self.failed.is_empty() {
            lines.push(format!("failed[{}]:", self.failed.len()));
            lines.extend(
                self.failed
                    .iter()
                    .map(|f| format!("  {}  {}", f.source, f.message)),
            );
        }
        lines
    }

    fn next(&self) -> Option<String> {
        match self.outdated.as_slice() {
            [] => None,
            [one] => Some(format!("roj update {}", one.source)),
            _ => Some("roj update".into()),
        }
    }
}

enum Compared {
    Failed(Error),
    Current,
    Behind(OutdatedRow),
}

/// Fetches one source's history and counts how far its locked commits are behind the tip.
fn compare(
    ctx: &Ctx,
    src: &Source,
    entries: &[&Entry],
    into: &Path,
    scope: ScopeKind,
    edited: usize,
) -> Compared {
    let (url, local) = fetch::address(&src.repo);
    let rev = src.git_ref.as_deref().map_or(Rev::Default, Rev::Ref);
    let fetched = ctx
        .progress
        .fetching(&src.name, || fetch::fetch_history(&url, rev, into, local));
    let tip = match fetched {
        Ok(tip) => tip,
        Err(e) => return Compared::Failed(e),
    };
    let commits: BTreeSet<&str> = entries.iter().map(|e| e.commit.as_str()).collect();
    let mut behind = Some(0);
    let mut changed = BTreeSet::new();
    for commit in commits {
        let Some(n) = fetch::commits_between(into, commit, &tip) else {
            behind = None;
            continue;
        };
        behind = behind.map(|b: u64| b.max(n));
        let paths: Vec<&str> = entries
            .iter()
            .filter(|e| e.commit == commit)
            .map(|e| e.path.as_str())
            .collect();
        changed.extend(fetch::changed_files(into, commit, &tip, &paths).unwrap_or_default());
    }
    if behind == Some(0) && changed.is_empty() {
        return Compared::Current;
    }
    Compared::Behind(OutdatedRow {
        source: src.name.clone(),
        scope,
        upstream_short: short(&tip).to_string(),
        upstream: tip,
        behind,
        changed: changed.into_iter().collect(),
        edited,
    })
}

#[cfg(test)]
mod tests {
    //! Intent: the review of the outdated view: the source furthest behind comes first.
    //! Layer: unit, because the order is a pure function of the rows.
    use super::*;
    use crate::view::plain;

    fn row(source: &str, behind: Option<u64>) -> OutdatedRow {
        OutdatedRow {
            source: source.into(),
            scope: ScopeKind::Machine,
            upstream: String::new(),
            upstream_short: String::new(),
            behind,
            changed: Vec::new(),
            edited: 0,
        }
    }

    #[test]
    fn the_source_furthest_behind_leads_and_an_unknown_count_comes_last() {
        let result = OutdatedResult {
            outdated: vec![
                row("one", Some(1)),
                row("unknown", None),
                row("many", Some(40)),
            ],
            current: Vec::new(),
            failed: Vec::new(),
        };
        let mut v = View::new();
        result.view(&mut v);
        let text = plain(&v.lines(100));
        let order: Vec<&str> = text
            .lines()
            .filter_map(|l| l.trim_start().split("  ").next())
            .filter(|n| ["one", "unknown", "many"].contains(n))
            .collect();
        assert_eq!(order, ["many", "one", "unknown"], "{text}");
    }
}
