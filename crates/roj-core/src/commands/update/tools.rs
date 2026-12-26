//! The tools of a collection registered whole, on update: the new entries and scripts are
//! staged beside the skills, named with what changed, and never run. A script that changed
//! loses its allow, because an allow names one version by its hash.

use crate::allow::{AllowEntry, AllowList};
use crate::atomic_file;
use crate::error::Result;
use crate::lock::{Lock, ToolEntry};
use crate::manifest::Source;
use crate::paths::Scope;
use crate::registry::Ctx;
use crate::textdiff;
use crate::tool;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One source's tools in one scope, staged and not yet written.
pub(super) struct ToolPlan {
    pub scope: usize,
    pub source: String,
    /// The source's line this was planned from.
    pub registered: Source,
    pub before: Vec<ToolEntry>,
    pub after: Vec<ToolEntry>,
    /// The new stored folder, in the scratch folder.
    pub staged: PathBuf,
    pub changes: Vec<ToolChange>,
    /// The tools' licence at the new commit, from the licence file nearest `tools/`.
    pub licence: String,
}

/// What an update did to one tool.
#[derive(Debug, Clone, Serialize)]
pub struct ToolChange {
    pub tool: String,
    /// `added`, `changed` or `gone`.
    pub change: String,
    pub script: Option<String>,
    /// The changed lines of the entry and its script, each file's lines after a line
    /// naming it.
    pub diff: Vec<String>,
    /// The old version was allowed, and this one is not until `roj tool allow`.
    pub allow_lost: bool,
}

impl ToolChange {
    /// Whether the person must see it before saying yes: a script that is new or changed.
    pub(super) fn needs_yes(&self) -> bool {
        self.script.is_some() && self.change != "gone"
    }
}

/// Plans the tools of `src` at the fetched commit; `None` when nothing about them moves.
pub(super) fn plan(
    ctx: &Ctx,
    index: usize,
    scope: &Scope,
    src: &Source,
    lock: &Lock,
    up: &super::Fetched,
    staged: PathBuf,
) -> Result<Option<ToolPlan>> {
    let (root, commit) = (up.root.as_path(), up.commit.as_str());
    // Naming one skill leaves the tools out of the update, so it still updates the skills.
    let brought = tool::scan(root).map_err(|e| {
        e.next(format!(
            "roj update {}/<skill> updates its skills and leaves its tools as they are; ask the collection's author to fix the entry",
            src.name
        ))
    })?;
    let after = tool::entries(
        &src.name,
        &src.repo,
        src.git_ref.as_deref(),
        commit,
        &brought,
    );
    let before = lock.tools_of(&src.name);
    if before == after {
        return Ok(None);
    }
    tool::stage(root, &brought, &staged)?;
    let allow = AllowList::load(&ctx.dirs)?;
    let stored = ctx.store().tools(&scope.id, &src.name);
    let mut changes = Vec::new();
    for a in &after {
        let old = before.iter().find(|b| b.name == a.name);
        let (change, diff) = match old {
            None => ("added", diff_parts(None, &stored, a, root)),
            Some(b) if b.hash != a.hash => ("changed", diff_parts(Some(b), &stored, a, root)),
            Some(_) => continue,
        };
        changes.push(ToolChange {
            tool: a.name.clone(),
            change: change.into(),
            script: a.script.clone(),
            diff,
            allow_lost: old.is_some_and(|b| allow.find(&b.name, &b.hash).is_some()),
        });
    }
    for b in before
        .iter()
        .filter(|b| !after.iter().any(|a| a.name == b.name))
    {
        changes.push(ToolChange {
            tool: b.name.clone(),
            change: "gone".into(),
            script: b.script.clone(),
            diff: Vec::new(),
            allow_lost: false,
        });
    }
    Ok(Some(ToolPlan {
        scope: index,
        source: src.name.clone(),
        registered: src.clone(),
        before,
        after,
        staged,
        changes,
        licence: crate::skill::licence(root, &root.join("tools")),
    }))
}

/// The diff of the entry and of its script, old from the stored copy, new from upstream.
fn diff_parts(old: Option<&ToolEntry>, stored: &Path, new: &ToolEntry, root: &Path) -> Vec<String> {
    let read = |dir: &Path, rel: Option<&str>| {
        rel.and_then(|r| atomic_file::read(dir.join(r)).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for (old_rel, new_rel) in [
        (old.map(|o| o.path.as_str()), Some(new.path.as_str())),
        (old.and_then(|o| o.script.as_deref()), new.script.as_deref()),
    ] {
        let Some(name) = new_rel else {
            continue;
        };
        let lines = textdiff::diff(&read(stored, old_rel), &read(root, new_rel));
        if !lines.is_empty() {
            out.push(format!("{name}:"));
            out.extend(lines);
        }
    }
    out
}

/// What undo needs to put one source's tools back.
#[derive(Serialize, Deserialize)]
pub(super) struct ToolItem {
    pub source: String,
    pub before: Vec<ToolEntry>,
    pub after: Vec<ToolEntry>,
    /// A stored folder existed before; it waits in the record's `tools/<source>`.
    pub had_dir: bool,
    /// The allows of this source's tools as they were before the update, which undo puts
    /// back: an allow given to the updated script replaces the old one in `allow.toml`. Old
    /// records have none, and undo then leaves the allow list alone.
    #[serde(default)]
    pub allow_before: Option<Vec<AllowEntry>>,
    /// The tools the update added, changed or removed: undo restores only their allows, so
    /// an allow given meanwhile to a tool the update left alone stays.
    #[serde(default)]
    pub changed_tools: Vec<String>,
}

/// Writes one plan's stored folder and lock lines, keeping the old folder in the record.
pub(super) fn apply(
    ctx: &Ctx,
    scope: &Scope,
    plan: &ToolPlan,
    record_dir: &Path,
    lock: &mut Lock,
    rollback: &mut atomic_file::Rollback,
) -> Result<ToolItem> {
    let stored = ctx.store().tools(&scope.id, &plan.source);
    let had_dir = stored.is_dir();
    if had_dir {
        rollback.mv(&stored, &record_dir.join("tools").join(&plan.source))?;
    }
    if plan.staged.is_dir() && !plan.after.is_empty() {
        rollback.mv(&plan.staged, &stored)?;
    }
    lock.set_tools(&plan.source, plan.after.clone());
    let allow = AllowList::load(&ctx.dirs)?;
    let changed: Vec<String> = plan.changes.iter().map(|c| c.tool.clone()).collect();
    Ok(ToolItem {
        allow_before: Some(allow.entries_of(&changed)),
        changed_tools: changed,
        source: plan.source.clone(),
        before: plan.before.clone(),
        after: plan.after.clone(),
        had_dir,
    })
}

/// Puts one source's tools back as they were before the update.
pub(super) fn undo(
    ctx: &Ctx,
    scope: &Scope,
    item: &ToolItem,
    record_dir: &Path,
    lock: &mut Lock,
    rollback: &mut atomic_file::Rollback,
) -> Result<()> {
    let stored = ctx.store().tools(&scope.id, &item.source);
    if stored.is_dir() {
        rollback.mv(&stored, &record_dir.join("tools-after").join(&item.source))?;
    }
    if item.had_dir {
        rollback.mv(&record_dir.join("tools").join(&item.source), &stored)?;
    }
    lock.set_tools(&item.source, item.before.clone());
    if let Some(kept) = &item.allow_before {
        let mut allow = AllowList::load(&ctx.dirs)?;
        rollback.will_save(allow.path())?;
        allow.restore(&item.changed_tools, kept);
        allow.save()?;
    }
    Ok(())
}
