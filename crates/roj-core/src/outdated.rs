//! `roj outdated` (tech spec, `roj outdated`): per source, how many commits it is behind,
//! how many of its registered files changed and how many skills the user edited. It
//! fetches history without file contents into a scratch folder and changes nothing.

use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::fsx::Scratch;
use crate::lock::Lock;
use crate::manifest::Manifest;
use crate::output::Output;
use crate::paths::ScopeKind;
use crate::registry::{Ctx, short, skills_in};
use crate::state::State;
use serde_json::json;
use std::collections::BTreeSet;

pub struct OutdatedArgs {
    pub source: Option<String>,
    pub scope: Option<ScopeKind>,
}

struct Row {
    source: String,
    scope: ScopeKind,
    upstream: String,
    /// `None` when a locked commit is not in the source's history any more.
    behind: Option<u64>,
    changed: Vec<String>,
    edited: usize,
}

pub fn outdated(ctx: &Ctx, args: &OutdatedArgs) -> Result<Output> {
    let scratch = Scratch::new(&ctx.dirs.data, "outdated")?;
    let mut rows: Vec<Row> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut failed: Vec<(String, Error)> = Vec::new();
    let mut tried = 0;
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
                .filter(|i| i.source == src.name)
                .filter(|i| matches!(i.state, State::Edited | State::EditedBehind))
                .count();
            let (url, local) = fetch::address(&src.repo);
            let into = scratch.path().join(format!("fetch-{tried}"));
            let rev = src.git_ref.as_deref().map_or(Rev::Default, Rev::Ref);
            let tip = match fetch::fetch_history(&url, rev, &into, local) {
                Ok(tip) => tip,
                Err(e) => {
                    failed.push((src.name.clone(), e));
                    continue;
                }
            };
            let commits: BTreeSet<&str> = entries.iter().map(|e| e.commit.as_str()).collect();
            let mut behind = Some(0);
            let mut changed = BTreeSet::new();
            for commit in commits {
                let Some(n) = fetch::commits_between(&into, commit, &tip) else {
                    behind = None;
                    continue;
                };
                behind = behind.map(|b: u64| b.max(n));
                let paths: Vec<&str> = entries
                    .iter()
                    .filter(|e| e.commit == commit)
                    .map(|e| e.path.as_str())
                    .collect();
                changed
                    .extend(fetch::changed_files(&into, commit, &tip, &paths).unwrap_or_default());
            }
            if behind == Some(0) && changed.is_empty() {
                current.push(src.name.clone());
                continue;
            }
            rows.push(Row {
                source: src.name.clone(),
                scope: scope.kind,
                upstream: tip,
                behind,
                changed: changed.into_iter().collect(),
                edited,
            });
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

    let behind_text = |b: Option<u64>| b.map_or("unknown".to_string(), |n| n.to_string());
    let mut lines = vec![format!("outdated[{}]:", rows.len())];
    for r in &rows {
        lines.push(format!(
            "  {}  behind: {}  changed: {}  edited-by-you: {}",
            r.source,
            behind_text(r.behind),
            r.changed.len(),
            r.edited
        ));
    }
    if !failed.is_empty() {
        lines.push(format!("failed[{}]:", failed.len()));
        lines.extend(failed.iter().map(|(s, e)| format!("  {s}  {}", e.message)));
    }
    let json = json!({
        "outdated": rows.iter().map(|r| json!({
            "source": r.source,
            "scope": r.scope.name(),
            "upstream": r.upstream,
            "upstream_short": short(&r.upstream),
            "behind": r.behind,
            "changed": r.changed,
            "edited_by_you": r.edited,
        })).collect::<Vec<_>>(),
        "current": current,
        "failed": failed.iter().map(|(s, e)| json!({"source": s, "kind": e.kind.name(), "message": e.message})).collect::<Vec<_>>(),
    });
    let out = Output::new(json, lines);
    Ok(match rows.as_slice() {
        [] => out,
        [one] => out.next(format!("roj update {}", one.source)),
        _ => out.next("roj update"),
    })
}
