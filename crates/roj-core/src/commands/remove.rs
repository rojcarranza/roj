//! `roj remove` and `roj remove --undo`. A removal keeps everything it took out,
//! edited copies included, so one undo puts it all back.

use crate::ask::Ask;
use crate::atomic_file;
use crate::atomic_file::{Rollback, batch_id};
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::jobs;
use crate::journal::Journal;
use crate::lock::{Entry, Lock, ToolEntry};
use crate::manifest::{Manifest, Source};
use crate::output::Report;
use crate::paths::{Scope, ScopeKind};
use crate::profile;
use crate::registry::{Ctx, SkillInfo, find, pristine_in_use, skills_in};
use crate::state::State;
use crate::usage;
use crate::view::{Cell, Mark, Row, View, plural};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub struct RemoveArgs {
    pub targets: Vec<String>,
    pub force: bool,
    pub scope: Option<ScopeKind>,
}

pub fn remove(ctx: &Ctx, args: &RemoveArgs) -> Result<RemoveResult> {
    if args.targets.is_empty() {
        return Err(Error::new(Kind::Usage, "name a skill or a source to remove").next("roj list"));
    }
    let _registry = ctx.registry_lock()?;
    let mut all = Vec::new();
    for scope in ctx.scopes() {
        if args.scope.is_some_and(|k| k != scope.kind) {
            continue;
        }
        let infos = skills_in(ctx, &scope)?;
        all.push((scope, infos));
    }
    let chosen = resolve_targets(&all, &args.targets)?;
    check_removable(ctx, &chosen, args.force)?;
    let Removed {
        names,
        edited,
        tools,
        unfollowed,
    } = apply_removal(ctx, &chosen)?;
    Ok(RemoveResult {
        removed: names,
        tools,
        unfollowed,
        edited,
        journal_kept: true,
        undo: "roj remove --undo".into(),
    })
}

#[derive(Debug, Serialize)]
pub struct RemoveResult {
    pub removed: Vec<String>,
    /// The tools of a source taken out whole; they come back with `--undo`.
    pub tools: Vec<String>,
    /// What to say of each followed source this removal left partial, so no longer followed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unfollowed: Vec<String>,
    /// An edited working copy was kept aside so `--undo` can bring the edits back.
    pub edited: bool,
    pub journal_kept: bool,
    /// The command that puts the removal back.
    pub undo: String,
}

impl Report for RemoveResult {
    fn view(&self, v: &mut View) {
        v.answer(
            Mark::Ok,
            format!(
                "Removed {} {}: {}",
                self.removed.len(),
                plural(self.removed.len(), "skill", "skills"),
                self.removed.join(", ")
            ),
        );
        if !self.tools.is_empty() {
            v.pairs(vec![("Tools", self.tools.join(", "))]);
        }
        for line in &self.unfollowed {
            v.context(line.clone());
        }
        let mut notes = vec![format!("Undo: {}", self.undo)];
        if self.edited {
            notes.push("your edited copy is kept for it".into());
        }
        v.context(notes.join(" · "));
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "removed: {}  skill: {}  edited: {}",
            self.removed.len(),
            self.removed.join(", "),
            if self.edited {
                "yes, kept for undo"
            } else {
                "no"
            }
        )];
        if !self.tools.is_empty() {
            lines.push(format!("tools: {}", self.tools.join(", ")));
        }
        lines.extend(self.unfollowed.iter().cloned());
        if self.journal_kept {
            lines.push("kept: journal lines".into());
        }
        lines.push(format!("undo: {}", self.undo));
        lines
    }
}

pub struct RemoveUnusedArgs {
    /// A skill with no use in this many days is unused.
    pub days: u32,
    pub scope: Option<ScopeKind>,
    /// Skip the question.
    pub yes: bool,
}

/// A skill the sweep leaves alone, and why.
#[derive(Debug, Serialize)]
pub struct Kept {
    pub name: String,
    pub why: String,
}

#[derive(Debug, Serialize)]
pub struct RemoveUnusedResult {
    pub days: u32,
    pub profile: String,
    pub removed: Vec<String>,
    /// Unused skills a preference or a playbook names, or that have no manifest line.
    pub kept: Vec<Kept>,
    pub tools: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unfollowed: Vec<String>,
    pub edited: bool,
    pub journal_kept: bool,
    pub undo: String,
}

/// Removes the skills the current profile has not used for `days` days, after listing them
/// and asking. A skill a preference or a playbook names stays, and the list says so.
pub fn remove_unused(
    ctx: &Ctx,
    args: &RemoveUnusedArgs,
    ask: &mut dyn Ask,
) -> Result<RemoveUnusedResult> {
    let profile = profile::current(ctx)?;
    let memory = profile::memory(ctx, &profile)?;
    let used = usage::of(&Journal::open(ctx, &memory)?.read()?);
    let cutoff = clock::now_secs() - i64::from(args.days) * 86_400;
    let all = read_scopes(ctx, args.scope)?;
    let mut chosen: Chosen<'_> = Vec::new();
    let mut kept = Vec::new();
    for (scope, infos) in &all {
        for info in infos {
            if !usage::unused_since(used.skills.get(&info.name), cutoff) {
                continue;
            }
            if info.state == State::Unmanaged {
                kept.push(Kept {
                    name: info.name.clone(),
                    why: "it has no manifest line; roj doctor --fix removes it".into(),
                });
                continue;
            }
            let named = jobs::named_by(ctx, &info.name)?;
            if named.is_empty() {
                chosen.push((scope, info));
            } else {
                kept.push(Kept {
                    name: info.name.clone(),
                    why: format!(
                        "named in {}",
                        named
                            .iter()
                            .map(jobs::NamedBy::describe)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                });
            }
        }
    }
    chosen.sort_by(|a, b| (&a.0.id, &a.1.name).cmp(&(&b.0.id, &b.1.name)));
    chosen.dedup_by(|a, b| a.0.id == b.0.id && a.1.name == b.1.name);
    let done = |removed: Removed| RemoveUnusedResult {
        days: args.days,
        profile: profile.clone(),
        removed: removed.names,
        kept,
        tools: removed.tools,
        unfollowed: removed.unfollowed,
        edited: removed.edited,
        journal_kept: true,
        undo: "roj remove --undo".into(),
    };
    if chosen.is_empty() {
        return Ok(done(Removed::default()));
    }
    if !args.yes {
        let list: Vec<&str> = chosen.iter().map(|(_, i)| i.name.as_str()).collect();
        let summary = format!(
            "{} skills with no use in {} days in profile {profile}: {}",
            list.len(),
            args.days,
            list.join(", ")
        );
        if !ask.confirm(&summary, "Remove them?") {
            return Err(Error::new(
                Kind::Refused,
                format!("{summary}. Not confirmed; nothing was removed"),
            )
            .next("roj remove --unused --yes"));
        }
    }
    // Chosen and confirmed without the lock; removed under it, from a fresh reading.
    let confirmed: Vec<(String, String, Option<String>)> = chosen
        .iter()
        .map(|(s, i)| (s.id.clone(), i.name.clone(), i.commit.clone()))
        .collect();
    let _registry = ctx.registry_lock()?;
    let fresh = read_scopes(ctx, args.scope)?;
    let now = confirmed_again(&fresh, &confirmed)?;
    Ok(done(apply_removal(ctx, &now)?))
}

impl Report for RemoveUnusedResult {
    fn view(&self, v: &mut View) {
        if self.removed.is_empty() {
            v.answer(
                Mark::Nothing,
                format!("No skill is unused for {} days; nothing removed", self.days),
            );
        } else {
            v.answer(
                Mark::Ok,
                format!(
                    "Removed {} {} unused for {} days: {}",
                    self.removed.len(),
                    plural(self.removed.len(), "skill", "skills"),
                    self.days,
                    self.removed.join(", ")
                ),
            );
        }
        v.section("Kept").table(
            self.kept
                .iter()
                .map(|k| {
                    Row::new(vec![Cell::name(k.name.clone())])
                        .detail(vec![crate::view::friendly_text(&k.why)])
                })
                .collect(),
        );
        if !self.removed.is_empty() {
            let mut notes = vec![format!("Undo: {}", self.undo)];
            if self.edited {
                notes.push("your edited copy is kept for it".into());
            }
            v.context(notes.join(" · "));
        }
        for line in &self.unfollowed {
            v.context(line.clone());
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "removed: {}  skill: {}  unused for: {} days  profile: {}",
            self.removed.len(),
            self.removed.join(", "),
            self.days,
            self.profile
        )];
        for k in &self.kept {
            lines.push(format!("kept: {}  {}", k.name, k.why));
        }
        lines.extend(self.unfollowed.iter().cloned());
        if self.edited {
            lines.push("edited: yes, kept for undo".into());
        }
        if !self.removed.is_empty() {
            lines.push("kept: journal lines".into());
            lines.push(format!("undo: {}", self.undo));
        }
        lines
    }
}

#[derive(Debug, Serialize)]
pub struct RemoveUndoResult {
    pub restored: Vec<String>,
    /// A restored copy carries edits made before the removal.
    pub edited: bool,
}

impl Report for RemoveUndoResult {
    fn view(&self, v: &mut View) {
        v.answer(
            Mark::Ok,
            format!(
                "Put back {} {}: {}",
                self.restored.len(),
                plural(self.restored.len(), "skill", "skills"),
                self.restored.join(", ")
            ),
        );
        if self.edited {
            v.context("The copy carries the edits you made before the removal.");
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        vec![format!(
            "restored: {}  skill: {}  edited: {}",
            self.restored.len(),
            self.restored.join(", "),
            if self.edited {
                "yes, with your edits"
            } else {
                "no"
            }
        )]
    }

    fn next(&self) -> Option<String> {
        Some("roj list".into())
    }
}

/// Restores the last removal: the newest batch, in every scope it touched.
pub fn remove_undo(ctx: &Ctx, scope: Option<ScopeKind>) -> Result<RemoveUndoResult> {
    let _registry = ctx.registry_lock()?;
    let candidates: Vec<(Scope, Record)> = ctx
        .scopes()
        .into_iter()
        .filter(|s| scope.is_none_or(|k| k == s.kind))
        .filter_map(|s| read_record(ctx, &s).map(|r| (s, r)))
        .collect();
    let newest = candidates
        .iter()
        .map(|(_, r)| r.batch)
        .max()
        .ok_or_else(|| Error::new(Kind::NotFound, "nothing to undo"))?;
    let mut names = Vec::new();
    let mut edited = false;
    let mut rollback = ctx.rollback();
    for (scope, record) in candidates.iter().filter(|(_, r)| r.batch == newest) {
        match undo_scope(ctx, scope, record, &mut rollback) {
            Ok((n, e)) => {
                names.extend(n);
                edited |= e;
            }
            Err(e) => {
                let _ = rollback.undo_all();
                return Err(e);
            }
        }
    }
    rollback.commit();
    Ok(RemoveUndoResult {
        restored: names,
        edited,
    })
}

#[derive(Serialize, Deserialize)]
struct Item {
    name: String,
    source: String,
    skill: String,
    commit: Option<String>,
    edited: bool,
}

#[derive(Serialize, Deserialize)]
struct Record {
    /// Shared by the records of one `remove` call, so one undo restores them all.
    #[serde(default)]
    batch: u128,
    scope_kind: String,
    items: Vec<Item>,
    lock_entries: Vec<Entry>,
    /// The tool lines of each source the removal dropped; their stored copies wait in
    /// `tools/<source>` beside the record.
    #[serde(default)]
    tool_entries: Vec<ToolEntry>,
    /// `[name, repo, ref, skills...]` of each source as it stood before the removal.
    sources: Vec<SourceRecord>,
}

#[derive(Serialize, Deserialize)]
struct SourceRecord {
    name: String,
    repo: String,
    git_ref: Option<String>,
    skills: Vec<String>,
    #[serde(default)]
    follow: bool,
}

fn undo_dir(ctx: &Ctx, scope: &Scope) -> PathBuf {
    ctx.dirs
        .data
        .join("undo")
        .join(format!("remove-{}", scope.id))
}

type Chosen<'a> = Vec<(&'a Scope, &'a SkillInfo)>;

/// Turns each target (`source/skill` or a whole source) into the skills it names, in a
/// stable order without repeats, before anything changes.
fn resolve_targets<'a>(
    all: &'a [(Scope, Vec<SkillInfo>)],
    targets: &[String],
) -> Result<Chosen<'a>> {
    let mut chosen: Chosen<'a> = Vec::new();
    for target in targets {
        if target.contains('/') {
            chosen.push(find(all, target, None)?);
        } else {
            let hits: Vec<_> = all
                .iter()
                .flat_map(|(s, infos)| {
                    infos
                        .iter()
                        .filter(|i| &i.source == target)
                        .map(move |i| (s, i))
                })
                .collect();
            if hits.is_empty() {
                return Err(
                    Error::new(Kind::NotFound, format!("no source named {target}"))
                        .next("roj list"),
                );
            }
            let scopes: std::collections::HashSet<_> =
                hits.iter().map(|(s, _)| s.id.clone()).collect();
            if scopes.len() > 1 {
                return Err(Error::new(
                    Kind::Usage,
                    format!("source {target} is registered in the machine and the project"),
                )
                .next("add --scope machine or --scope project"));
            }
            chosen.extend(hits);
        }
    }
    chosen.sort_by(|a, b| (&a.0.id, &a.1.name).cmp(&(&b.0.id, &b.1.name)));
    chosen.dedup_by(|a, b| a.0.id == b.0.id && a.1.name == b.1.name);
    Ok(chosen)
}

/// Refuses a removal that would take a skill with no manifest line, or one a preference or
/// a playbook names, saying which file names it (PRD REG-5).
fn check_removable(ctx: &Ctx, chosen: &Chosen<'_>, force: bool) -> Result<()> {
    for (_, info) in chosen {
        if info.state == State::Unmanaged {
            return Err(Error::new(
                Kind::State,
                format!("{} has a working copy but no manifest line", info.name),
            )
            .next(State::Unmanaged.way_out()));
        }
    }
    if force {
        return Ok(());
    }
    for (_, info) in chosen {
        let named = jobs::named_by(ctx, &info.name)?;
        if !named.is_empty() {
            return Err(Error::new(
                Kind::Refused,
                format!(
                    "{} is named in {}",
                    info.name,
                    named
                        .iter()
                        .map(jobs::NamedBy::describe)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .next("change that line, or run it again with --force"));
        }
    }
    Ok(())
}

fn read_scopes(ctx: &Ctx, only: Option<ScopeKind>) -> Result<Vec<(Scope, Vec<SkillInfo>)>> {
    let mut all = Vec::new();
    for scope in ctx.scopes() {
        if only.is_none_or(|k| k == scope.kind) {
            let infos = skills_in(ctx, &scope)?;
            all.push((scope, infos));
        }
    }
    Ok(all)
}

/// The skills the person said yes to, found again in a fresh reading; refuses when another
/// command removed, moved or unregistered one meanwhile.
fn confirmed_again<'a>(
    fresh: &'a [(Scope, Vec<SkillInfo>)],
    confirmed: &[(String, String, Option<String>)],
) -> Result<Chosen<'a>> {
    confirmed
        .iter()
        .map(|(scope, name, commit)| {
            fresh
                .iter()
                .filter(|(s, _)| &s.id == scope)
                .flat_map(|(s, infos)| infos.iter().map(move |i| (s, i)))
                .find(|(_, i)| {
                    &i.name == name && &i.commit == commit && i.state != State::Unmanaged
                })
                .ok_or_else(|| {
                    Error::new(
                        Kind::Conflict,
                        format!("{name} was changed by another roj command after you said yes"),
                    )
                    .next("roj remove --unused")
                })
        })
        .collect()
}

/// Removes the chosen skills scope by scope; on any failure everything is put back.
fn apply_removal(ctx: &Ctx, chosen: &Chosen<'_>) -> Result<Removed> {
    let batch = batch_id();
    let mut rollback = ctx.rollback();
    let mut all = Removed::default();
    for (scope, items) in group_by_scope(chosen) {
        match remove_in_scope(ctx, scope, &items, batch, &mut rollback) {
            Ok(one) => {
                all.names.extend(one.names);
                all.edited |= one.edited;
                all.tools.extend(one.tools);
                all.unfollowed.extend(one.unfollowed);
            }
            Err(e) => {
                let _ = rollback.undo_all();
                return Err(e);
            }
        }
    }
    rollback.commit();
    Ok(all)
}

#[derive(Default)]
struct Removed {
    names: Vec<String>,
    edited: bool,
    tools: Vec<String>,
    unfollowed: Vec<String>,
}

/// `chosen` is sorted by scope, so each scope's skills sit together.
fn group_by_scope<'a>(chosen: &Chosen<'a>) -> Vec<(&'a Scope, Vec<&'a SkillInfo>)> {
    let mut groups: Vec<(&Scope, Vec<&SkillInfo>)> = Vec::new();
    for &(scope, info) in chosen {
        match groups.last_mut() {
            Some((s, items)) if s.id == scope.id => items.push(info),
            _ => groups.push((scope, vec![info])),
        }
    }
    groups
}

fn remove_in_scope(
    ctx: &Ctx,
    scope: &Scope,
    items: &[&SkillInfo],
    batch: u128,
    rollback: &mut atomic_file::Rollback,
) -> Result<Removed> {
    let mut manifest = Manifest::load(&scope.manifest)?;
    let mut lock = Lock::load(&scope.lock)?;

    let record_dir = undo_dir(ctx, scope);
    if record_dir.exists() {
        let aside = record_dir.with_extension(format!("old{batch}"));
        rollback.park(&record_dir, &aside)?;
    }
    rollback.will_create(&record_dir)?;
    atomic_file::create_dir_all(record_dir.join("skills"))?;

    let touched: Vec<Source> = manifest
        .sources()
        .into_iter()
        .filter(|src| items.iter().any(|i| i.source == src.name))
        .collect();
    let mut record = Record {
        batch,
        scope_kind: scope.kind.name().into(),
        items: Vec::new(),
        lock_entries: Vec::new(),
        tool_entries: Vec::new(),
        sources: touched
            .iter()
            .map(|src| SourceRecord {
                name: src.name.clone(),
                repo: src.repo.clone(),
                git_ref: src.git_ref.clone(),
                skills: src.skills.clone(),
                follow: src.follow,
            })
            .collect(),
    };
    let kept_edited = take_out_skills(
        ctx,
        scope,
        items,
        &record_dir,
        &mut lock,
        &mut record,
        rollback,
    )?;
    let mut unfollowed = Vec::new();
    for original in touched {
        let name = original.name.clone();
        // A project's follow does nothing, so there is nothing for its removal to end.
        let followed = scope.kind == ScopeKind::Machine && original.follow && original.whole();
        update_source(&mut manifest, &lock, items, original)?;
        if followed && let Some(left) = manifest.source(&name).filter(|s| !s.whole()) {
            unfollowed.push(format!(
                "{name} is no longer followed, because following needs the whole collection. To follow it again: roj remove {name}, then roj add {} --follow",
                left.repo
            ));
        }
        if manifest.source(&name).is_none() {
            take_out_tools(
                ctx,
                scope,
                &name,
                &record_dir,
                &mut lock,
                &mut record,
                rollback,
            )?;
        }
    }
    let tools: Vec<String> = record.tool_entries.iter().map(|t| t.name.clone()).collect();
    let text = serde_json::to_string_pretty(&record)
        .map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
    crate::atomic_file::write_atomic(&record_dir.join("record.json"), &text)?;
    rollback.will_save(&scope.lock)?;
    rollback.will_save(&scope.manifest)?;
    lock.save(&scope.lock)?;
    manifest.save()?;
    Ok(Removed {
        names: items.iter().map(|i| i.name.clone()).collect(),
        edited: kept_edited,
        tools,
        unfollowed,
    })
}

/// A source dropped from the manifest takes its tools with it: their lock lines go into
/// the record and their stored copies beside it, so `--undo` brings them back.
fn take_out_tools(
    ctx: &Ctx,
    scope: &Scope,
    source: &str,
    record_dir: &std::path::Path,
    lock: &mut Lock,
    record: &mut Record,
    rollback: &mut atomic_file::Rollback,
) -> Result<()> {
    record.tool_entries.extend(lock.tools_of(source));
    lock.set_tools(source, Vec::new());
    let stored = ctx.store().tools(&scope.id, source);
    if stored.is_dir() {
        rollback.mv(&stored, &record_dir.join("tools").join(source))?;
    }
    Ok(())
}

/// Moves each skill's files into its undo slot and its lock line into the record. Returns
/// whether any removed copy held the person's edits.
fn take_out_skills(
    ctx: &Ctx,
    scope: &Scope,
    items: &[&SkillInfo],
    record_dir: &std::path::Path,
    lock: &mut Lock,
    record: &mut Record,
    rollback: &mut atomic_file::Rollback,
) -> Result<bool> {
    let store = ctx.store();
    let mut kept_edited = false;
    for (n, info) in items.iter().enumerate() {
        // The working-copy fact, not the state: a drifted copy can be edited too.
        let edited = info.edited;
        kept_edited |= edited;
        let slot = record_dir.join("skills").join(n.to_string());
        atomic_file::create_dir_all(&slot)?;
        if info.work_dir.is_dir() {
            rollback.mv(&info.work_dir, &slot.join("work"))?;
        }
        let meta = store.meta_file(&scope.id, &info.source, &info.skill);
        if meta.is_file() {
            rollback.mv(&meta, &slot.join("meta.toml"))?;
        }
        if let Some(e) = lock.remove(&info.name) {
            record.lock_entries.push(e);
        }
        if let Some(c) = &info.commit {
            let pristine = store.pristine(&info.source, &info.skill, c);
            if pristine.is_dir() && !pristine_in_use(ctx, scope, lock, &info.source, &info.skill, c)
            {
                rollback.mv(&pristine, &slot.join("pristine"))?;
            }
        }
        record.items.push(Item {
            name: info.name.clone(),
            source: info.source.clone(),
            skill: info.skill.clone(),
            commit: info.commit.clone(),
            edited,
        });
    }
    Ok(kept_edited)
}

/// Drops a source's manifest line when nothing of it is left, otherwise rewrites it
/// without the removed skills.
fn update_source(
    manifest: &mut Manifest,
    lock: &Lock,
    items: &[&SkillInfo],
    original: Source,
) -> Result<()> {
    let src = original.name.clone();
    let gone: Vec<&str> = items
        .iter()
        .filter(|i| i.source == src)
        .map(|i| i.skill.as_str())
        .collect();
    let left_in_lock = lock.entries.iter().filter(|e| e.source() == src).count();
    let explicit_left: Vec<String> = original
        .skills
        .iter()
        .filter(|s| *s != "*" && !gone.contains(&s.as_str()))
        .cloned()
        .collect();
    if left_in_lock == 0 && explicit_left.is_empty() {
        manifest.remove_source(&src)
    } else {
        let skills = if original.skills.iter().any(|s| s == "*") {
            lock.entries
                .iter()
                .filter(|e| e.source() == src)
                .map(|e| e.skill().to_string())
                .collect()
        } else {
            explicit_left
        };
        manifest.put_source(&Source { skills, ..original })
    }
}

/// Puts back the tool lines and stored tools of each source the removal dropped.
fn restore_tools(
    ctx: &Ctx,
    scope: &Scope,
    record: &Record,
    dir: &std::path::Path,
    lock: &mut Lock,
    rollback: &mut Rollback,
) -> Result<()> {
    let mut sources: Vec<&str> = record.tool_entries.iter().map(ToolEntry::source).collect();
    sources.sort_unstable();
    sources.dedup();
    for source in sources {
        lock.set_tools(
            source,
            record
                .tool_entries
                .iter()
                .filter(|t| t.source() == source)
                .cloned()
                .collect(),
        );
        let kept = dir.join("tools").join(source);
        let stored = ctx.store().tools(&scope.id, source);
        if kept.is_dir() && !stored.exists() {
            rollback.mv(&kept, &stored)?;
        }
    }
    Ok(())
}

fn read_record(ctx: &Ctx, scope: &Scope) -> Option<Record> {
    let text = atomic_file::read_to_string(undo_dir(ctx, scope).join("record.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn undo_scope(
    ctx: &Ctx,
    scope: &Scope,
    record: &Record,
    rollback: &mut Rollback,
) -> Result<(Vec<String>, bool)> {
    let dir = undo_dir(ctx, scope);
    let store = ctx.store();
    let mut manifest = Manifest::load(&scope.manifest)?;
    let mut lock = Lock::load(&scope.lock)?;

    for item in &record.items {
        if lock.find(&item.name).is_some() {
            return Err(Error::new(
                Kind::Conflict,
                format!(
                    "{} is registered again, so the removal cannot be undone",
                    item.name
                ),
            )
            .next("roj remove the new one first"));
        }
    }
    let result = (|| -> Result<()> {
        rollback.will_save(&scope.lock)?;
        rollback.will_save(&scope.manifest)?;
        for (n, item) in record.items.iter().enumerate() {
            let slot = dir.join("skills").join(n.to_string());
            if slot.join("work").is_dir() {
                rollback.mv(
                    &slot.join("work"),
                    &store.work(&scope.id, &item.source, &item.skill),
                )?;
            }
            if slot.join("meta.toml").is_file() {
                rollback.mv(
                    &slot.join("meta.toml"),
                    &store.meta_file(&scope.id, &item.source, &item.skill),
                )?;
            }
            let c = item.commit.as_deref().unwrap_or_default();
            // The same commit may have been fetched again since: keep that copy.
            if slot.join("pristine").is_dir()
                && !store.pristine(&item.source, &item.skill, c).exists()
            {
                rollback.mv(
                    &slot.join("pristine"),
                    &store.pristine(&item.source, &item.skill, c),
                )?;
            }
        }
        for e in &record.lock_entries {
            lock.put(e.clone());
        }
        restore_tools(ctx, scope, record, &dir, &mut lock, rollback)?;
        for original in &record.sources {
            let removed: Vec<String> = record
                .items
                .iter()
                .filter(|i| i.source == original.name)
                .map(|i| i.skill.clone())
                .collect();
            let skills = match manifest.source(&original.name) {
                Some(_) if original.skills.iter().any(|s| s == "*") => vec!["*".to_string()],
                Some(current) => {
                    let mut s = current.skills;
                    for r in removed {
                        if !s.contains(&r) && !s.iter().any(|x| x == "*") {
                            s.push(r);
                        }
                    }
                    s
                }
                None => original.skills.clone(),
            };
            manifest.put_source(&Source {
                name: original.name.clone(),
                repo: original.repo.clone(),
                git_ref: original.git_ref.clone(),
                skills,
                // A later `--no-follow` stands: the record only speaks for a line that
                // the removal dropped.
                follow: manifest
                    .source(&original.name)
                    .map_or(original.follow, |c| c.follow),
            })?;
        }
        lock.save(&scope.lock)?;
        manifest.save()?;
        rollback.retire(&dir, &dir.with_extension(format!("done{}", record.batch)))
    })();
    result?;
    Ok((
        record.items.iter().map(|i| i.name.clone()).collect(),
        record.items.iter().any(|i| i.edited),
    ))
}
