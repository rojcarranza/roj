//! `roj update --undo`: puts back what the last update changed, in every scope it touched.
//! A working copy edited after the update is kept aside, never deleted.

use super::{Item, Record, tools, undo_dir};
use crate::atomic_file::{self, Rollback};
use crate::error::{Error, Kind, Result};
use crate::lock::Lock;
use crate::output::Report;
use crate::paths::{Scope, ScopeKind, display};
use crate::registry::{Ctx, pristine_in_use};
use crate::skill;
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::path::PathBuf;

pub fn update_undo(ctx: &Ctx, only: Option<ScopeKind>) -> Result<UpdateUndoResult> {
    let _registry = ctx.registry_lock()?;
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
        for item in &record.tools {
            if lock.tools_of(&item.source) != item.after {
                return Err(Error::new(
                    Kind::Conflict,
                    format!(
                        "the tools of {} changed after the update, so the update cannot be undone",
                        item.source
                    ),
                )
                .next("roj tool list"));
            }
        }
    }
    let mut names = Vec::new();
    let mut kept = Vec::new();
    let mut restored_tools = Vec::new();
    let mut rollback = ctx.rollback();
    for (scope, record) in &last {
        let (n, k) = match undo_scope(ctx, scope, record, &mut rollback) {
            Ok(done) => done,
            Err(e) => {
                let _ = rollback.undo_all();
                return Err(e);
            }
        };
        names.extend(n);
        kept.extend(k);
        restored_tools.extend(record.tools.iter().map(|t| t.source.clone()));
    }
    rollback.commit();
    Ok(UpdateUndoResult {
        restored: names,
        tools_of: restored_tools,
        kept: kept
            .into_iter()
            .map(|(skill, path)| KeptCopy { skill, path })
            .collect(),
    })
}

#[derive(Debug, Serialize)]
pub struct UpdateUndoResult {
    pub restored: Vec<String>,
    /// Sources whose tools went back to their versions before the update.
    pub tools_of: Vec<String>,
    /// Copies edited after the update, set aside instead of overwritten.
    pub kept: Vec<KeptCopy>,
}

#[derive(Debug, Serialize)]
pub struct KeptCopy {
    pub skill: String,
    pub path: String,
}

impl Report for UpdateUndoResult {
    fn view(&self, v: &mut View) {
        v.answer(
            Mark::Ok,
            format!(
                "Put back {} {} as they were before the update",
                self.restored.len(),
                plural(self.restored.len(), "skill", "skills")
            ),
        );
        if !self.tools_of.is_empty() {
            v.pairs(vec![("Tools", self.tools_of.join(", "))]);
        }
        v.section("Edited after the update, set aside").table(
            self.kept
                .iter()
                .map(|k| {
                    Row::new(vec![
                        Cell::name(k.skill.clone()),
                        Cell::dim(crate::view::friendly_path(&k.path)),
                    ])
                })
                .collect(),
        );
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "restored: {}  skill: {}",
            self.restored.len(),
            self.restored.join(", ")
        )];
        if !self.tools_of.is_empty() {
            lines.push(format!("tools restored: {}", self.tools_of.join(", ")));
        }
        if !self.kept.is_empty() {
            lines.push(format!("kept[{}]:", self.kept.len()));
            lines.extend(self.kept.iter().map(|k| {
                format!(
                    "  {}  edited after the update; that copy is at {}",
                    k.skill, k.path
                )
            }));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        Some("roj list".into())
    }
}

type Restored = (Vec<String>, Vec<(String, String)>);

fn undo_scope(
    ctx: &Ctx,
    scope: &Scope,
    record: &Record,
    rollback: &mut Rollback,
) -> Result<Restored> {
    let dir = undo_dir(ctx, scope);
    let store = ctx.store();
    let mut lock = Lock::load(&scope.lock)?;
    let mut kept: Vec<(String, String)> = Vec::new();
    let result = (|| -> Result<()> {
        rollback.will_save(&scope.lock)?;
        for (n, item) in record.items.iter().enumerate() {
            let slot = dir.join("skills").join(n.to_string());
            let work = store.work(&scope.id, &item.source, &item.skill);
            let meta = store.meta_file(&scope.id, &item.source, &item.skill);
            if work.is_dir() {
                if skill::hash_dir(&work)? == item.written_hash {
                    rollback.mv(&work, &slot.join("after"))?;
                } else {
                    let aside = kept_dir(ctx, scope, record, item);
                    rollback.mv(&work, &aside)?;
                    kept.push((format!("{}/{}", item.source, item.skill), display(&aside)));
                }
            }
            if meta.is_file() {
                rollback.mv(&meta, &slot.join("after-meta.toml"))?;
            }
            if item.had_work {
                rollback.mv(&slot.join("work"), &work)?;
            }
            if item.had_meta {
                rollback.mv(&slot.join("meta.toml"), &meta)?;
            }
            for c in &item.kept_pristine {
                let pristine = store.pristine(&item.source, &item.skill, c);
                // The same commit may have been fetched again since: keep that copy.
                if !pristine.exists() {
                    rollback.mv(&slot.join("pristine").join(c), &pristine)?;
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
                rollback.mv(&pristine, &slot.join("after-pristine"))?;
            }
        }
        for item in &record.tools {
            tools::undo(ctx, scope, item, &dir, &mut lock, rollback)?;
        }
        lock.save(&scope.lock)?;
        rollback.retire(&dir, &dir.with_extension(format!("done{}", record.batch)))
    })();
    result?;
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
