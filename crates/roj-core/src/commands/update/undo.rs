//! `roj update --undo`: puts back what the last update changed, in every scope it touched.
//! A working copy edited after the update is kept aside, never deleted.

use super::{Item, Record, undo_dir};
use crate::atomic_file::{self, Moves};
use crate::error::{Error, Kind, Result};
use crate::lock::Lock;
use crate::output::Output;
use crate::paths::{Scope, ScopeKind, display};
use crate::registry::{Ctx, pristine_in_use};
use crate::skill;
use serde_json::json;
use std::path::PathBuf;

pub(super) fn undo(ctx: &Ctx, only: Option<ScopeKind>) -> Result<Output> {
    let candidates: Vec<(Scope, Record)> = ctx
        .scopes()
        .into_iter()
        .filter(|s| only.is_none_or(|k| k == s.kind))
        .filter_map(|s| read_record(ctx, &s).map(|r| (s, r)))
        .collect();
    let newest = candidates
        .iter()
        .map(|(_, r)| r.batch)
        .max()
        .ok_or_else(|| Error::new(Kind::NotFound, "no update to undo"))?;
    let last: Vec<&(Scope, Record)> = candidates
        .iter()
        .filter(|(_, r)| r.batch == newest)
        .collect();
    // Every scope is checked before any is changed.
    for (scope, record) in &last {
        let lock = Lock::load(&scope.lock)?;
        for item in &record.items {
            let name = format!("{}/{}", item.source, item.skill);
            if lock.find(&name) != Some(&item.after) {
                return Err(Error::new(
                    Kind::Conflict,
                    format!("{name} changed after the update, so the update cannot be undone"),
                )
                .next("roj list"));
            }
        }
    }
    let mut names = Vec::new();
    let mut kept = Vec::new();
    for (scope, record) in &last {
        let (n, k) = undo_scope(ctx, scope, record)?;
        names.extend(n);
        kept.extend(k);
    }
    let mut lines = vec![format!(
        "restored: {}  skill: {}",
        names.len(),
        names.join(", ")
    )];
    if !kept.is_empty() {
        lines.push(format!("kept[{}]:", kept.len()));
        lines.extend(
            kept.iter()
                .map(|(n, p)| format!("  {n}  edited after the update; that copy is at {p}")),
        );
    }
    let json = json!({
        "restored": names,
        "kept": kept.iter().map(|(n, p)| json!({"skill": n, "path": p})).collect::<Vec<_>>(),
    });
    Ok(Output::new(json, lines).next("roj list"))
}

type Restored = (Vec<String>, Vec<(String, String)>);

fn undo_scope(ctx: &Ctx, scope: &Scope, record: &Record) -> Result<Restored> {
    let dir = undo_dir(ctx, scope);
    let store = ctx.store();
    let mut lock = Lock::load(&scope.lock)?;
    let old_lock = atomic_file::read_to_string(&scope.lock).ok();
    let mut moves = Moves::default();
    let mut kept: Vec<(String, String)> = Vec::new();
    let result = (|| -> Result<()> {
        for (n, item) in record.items.iter().enumerate() {
            let slot = dir.join("skills").join(n.to_string());
            let work = store.work(&scope.id, &item.source, &item.skill);
            let meta = store.meta_file(&scope.id, &item.source, &item.skill);
            if work.is_dir() {
                if skill::hash_dir(&work)? == item.written_hash {
                    moves.mv(&work, &slot.join("after"))?;
                } else {
                    let aside = kept_dir(ctx, scope, record, item);
                    moves.mv(&work, &aside)?;
                    kept.push((format!("{}/{}", item.source, item.skill), display(&aside)));
                }
            }
            if meta.is_file() {
                moves.mv(&meta, &slot.join("after-meta.toml"))?;
            }
            if item.had_work {
                moves.mv(&slot.join("work"), &work)?;
            }
            if item.had_meta {
                moves.mv(&slot.join("meta.toml"), &meta)?;
            }
            for c in &item.kept_pristine {
                let pristine = store.pristine(&item.source, &item.skill, c);
                // The same commit may have been fetched again since: keep that copy.
                if !pristine.exists() {
                    moves.mv(&slot.join("pristine").join(c), &pristine)?;
                }
            }
            match &item.before {
                Some(e) => lock.put(e.clone()),
                None => {
                    lock.remove(&item.after.name);
                }
            }
        }
        for (n, item) in record.items.iter().enumerate() {
            let c = &item.after.commit;
            let pristine = store.pristine(&item.source, &item.skill, c);
            if item.made_pristine
                && pristine.is_dir()
                && !pristine_in_use(ctx, scope, &lock, &item.source, &item.skill, c)
            {
                let slot = dir.join("skills").join(n.to_string());
                moves.mv(&pristine, &slot.join("after-pristine"))?;
            }
        }
        lock.save(&scope.lock)
    })();
    if let Err(e) = result {
        moves.rollback();
        let _ = match &old_lock {
            Some(text) => atomic_file::write(&scope.lock, text),
            None => atomic_file::remove_file(&scope.lock),
        };
        return Err(e);
    }
    atomic_file::remove_dir_all(&dir)?;
    let names = record
        .items
        .iter()
        .map(|i| format!("{}/{}", i.source, i.skill))
        .collect();
    Ok((names, kept))
}

/// Where a working copy edited after the update waits, outside the record that undo deletes.
fn kept_dir(ctx: &Ctx, scope: &Scope, record: &Record, item: &Item) -> PathBuf {
    ctx.dirs
        .data
        .join("undo")
        .join(format!("kept-{}-{}", scope.id, record.batch))
        .join(&item.source)
        .join(&item.skill)
}

fn read_record(ctx: &Ctx, scope: &Scope) -> Option<Record> {
    let text = atomic_file::read_to_string(undo_dir(ctx, scope).join("record.json")).ok()?;
    serde_json::from_str(&text).ok()
}
