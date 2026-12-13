//! `roj remove` and `roj remove --undo`. A removal keeps everything it took out,
//! edited copies included, so one undo puts it all back.

use crate::error::{Error, Kind, Result};
use crate::fsx;
use crate::fsx::{Moves, batch_id};
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::output::Output;
use crate::paths::{Scope, ScopeKind};
use crate::registry::{Ctx, SkillInfo, find, pristine_in_use, skills_in};
use crate::state::State;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;

pub struct RemoveArgs {
    pub targets: Vec<String>,
    pub force: bool,
    pub undo: bool,
    pub scope: Option<ScopeKind>,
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
    /// `[name, repo, ref, skills...]` of each source as it stood before the removal.
    sources: Vec<SourceRecord>,
}

#[derive(Serialize, Deserialize)]
struct SourceRecord {
    name: String,
    repo: String,
    git_ref: Option<String>,
    skills: Vec<String>,
}

fn undo_dir(ctx: &Ctx, scope: &Scope) -> PathBuf {
    ctx.dirs
        .data
        .join("undo")
        .join(format!("remove-{}", scope.id))
}

type Chosen<'a> = Vec<(&'a Scope, &'a SkillInfo)>;

pub fn remove(ctx: &Ctx, args: &RemoveArgs) -> Result<Output> {
    if args.undo {
        return undo(ctx, args);
    }
    if args.targets.is_empty() {
        return Err(Error::new(Kind::Usage, "name a skill or a source to remove").next("roj list"));
    }
    let mut all = Vec::new();
    for scope in ctx.scopes() {
        if args.scope.is_some_and(|k| k != scope.kind) {
            continue;
        }
        let infos = skills_in(ctx, &scope)?;
        all.push((scope, infos));
    }
    let chosen = resolve_targets(&all, &args.targets)?;
    check_removable(&chosen, args.force)?;
    let (removed_names, kept_edited) = apply_removal(ctx, &chosen)?;
    Ok(report_removal(&removed_names, kept_edited))
}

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

/// Refuses a removal that would take a skill with no manifest line or one a preference names.
fn check_removable(chosen: &Chosen<'_>, force: bool) -> Result<()> {
    for (scope, info) in chosen {
        if info.state == State::Unmanaged {
            return Err(Error::new(
                Kind::State,
                format!("{} has a working copy but no manifest line", info.name),
            )
            .next("roj doctor --fix removes it after a backup"));
        }
        let named = Manifest::load(&scope.manifest)?.preferred_jobs_naming(&info.name);
        if !named.is_empty() && !force {
            return Err(Error::new(
                Kind::Refused,
                format!("{} is named in {}", info.name, named.join(", ")),
            )
            .next("change that line, or run it again with --force"));
        }
    }
    Ok(())
}

/// What a removal has done so far, so a failure part-way can put all of it back.
#[derive(Default)]
struct Rollback {
    moves: Moves,
    /// Old undo slots wait aside until the whole removal has succeeded.
    parked: Vec<(PathBuf, PathBuf)>,
    /// Only folders this run made may be deleted on failure; an older record that could not
    /// be parked is the one the last undo needs.
    created: Vec<PathBuf>,
    /// Each lock and manifest as it stood before this run wrote it.
    saved: Vec<(PathBuf, Option<String>)>,
}

impl Rollback {
    fn undo_all(&mut self) {
        self.moves.rollback();
        for (path, old) in self.saved.iter().rev() {
            match old {
                Some(text) => {
                    let _ = fsx::write(path, text);
                }
                None => {
                    let _ = fsx::remove_file(path);
                }
            }
        }
        for dir in &self.created {
            let _ = fsx::remove_dir_all(dir);
        }
        for (orig, aside) in self.parked.iter().rev() {
            let _ = fsx::rename(aside, orig);
        }
    }

    fn discard_parked(&self) {
        for (_, aside) in &self.parked {
            let _ = fsx::remove_dir_all(aside);
        }
    }
}

/// Removes the chosen skills scope by scope; on any failure everything is put back.
fn apply_removal(ctx: &Ctx, chosen: &Chosen<'_>) -> Result<(Vec<String>, bool)> {
    let batch = batch_id();
    let mut rollback = Rollback::default();
    let mut removed_names = Vec::new();
    let mut kept_edited = false;
    for (scope, items) in group_by_scope(chosen) {
        match remove_in_scope(ctx, scope, &items, batch, &mut rollback) {
            Ok((names, edited)) => {
                removed_names.extend(names);
                kept_edited |= edited;
            }
            Err(e) => {
                rollback.undo_all();
                return Err(e);
            }
        }
    }
    rollback.discard_parked();
    Ok((removed_names, kept_edited))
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
    rollback: &mut Rollback,
) -> Result<(Vec<String>, bool)> {
    let mut manifest = Manifest::load(&scope.manifest)?;
    let mut lock = Lock::load(&scope.lock)?;

    let record_dir = undo_dir(ctx, scope);
    if record_dir.exists() {
        let aside = record_dir.with_extension(format!("old{batch}"));
        fsx::rename(&record_dir, &aside)?;
        rollback.parked.push((record_dir.clone(), aside));
    }
    rollback.created.push(record_dir.clone());
    fsx::create_dir_all(record_dir.join("skills"))?;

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
        sources: touched
            .iter()
            .map(|src| SourceRecord {
                name: src.name.clone(),
                repo: src.repo.clone(),
                git_ref: src.git_ref.clone(),
                skills: src.skills.clone(),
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
    for original in touched {
        update_source(&mut manifest, &lock, items, original);
    }
    let text = serde_json::to_string_pretty(&record)
        .map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
    crate::fsx::write_atomic(&record_dir.join("record.json"), &text)?;
    rollback
        .saved
        .push((scope.lock.clone(), fsx::read_to_string(&scope.lock).ok()));
    lock.save(&scope.lock)?;
    rollback.saved.push((
        scope.manifest.clone(),
        fsx::read_to_string(&scope.manifest).ok(),
    ));
    manifest.save()?;
    Ok((items.iter().map(|i| i.name.clone()).collect(), kept_edited))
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
    rollback: &mut Rollback,
) -> Result<bool> {
    let store = ctx.store();
    let mut kept_edited = false;
    for (n, info) in items.iter().enumerate() {
        // The working-copy fact, not the state: a drifted copy can be edited too.
        let edited = info.edited;
        kept_edited |= edited;
        let slot = record_dir.join("skills").join(n.to_string());
        fsx::create_dir_all(&slot)?;
        if info.work_dir.is_dir() {
            rollback.moves.mv(&info.work_dir, &slot.join("work"))?;
        }
        let meta = store.meta_file(&scope.id, &info.source, &info.skill);
        if meta.is_file() {
            rollback.moves.mv(&meta, &slot.join("meta.toml"))?;
        }
        if let Some(e) = lock.remove(&info.name) {
            record.lock_entries.push(e);
        }
        if let Some(c) = &info.commit {
            let pristine = store.pristine(&info.source, &info.skill, c);
            if pristine.is_dir() && !pristine_in_use(ctx, scope, lock, &info.source, &info.skill, c)
            {
                rollback.moves.mv(&pristine, &slot.join("pristine"))?;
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
fn update_source(manifest: &mut Manifest, lock: &Lock, items: &[&SkillInfo], original: Source) {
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
        manifest.remove_source(&src);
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
        manifest.put_source(&Source { skills, ..original });
    }
}

fn report_removal(removed_names: &[String], kept_edited: bool) -> Output {
    let lines = vec![
        format!(
            "removed: {}  skill: {}  edited: {}",
            removed_names.len(),
            removed_names.join(", "),
            if kept_edited {
                "yes, kept for undo"
            } else {
                "no"
            }
        ),
        "kept: journal lines".into(),
        "undo: roj remove --undo".into(),
    ];
    let json = json!({"removed": removed_names, "edited": kept_edited, "journal_kept": true, "undo": "roj remove --undo"});
    Output::new(json, lines)
}

fn read_record(ctx: &Ctx, scope: &Scope) -> Option<Record> {
    let text = fsx::read_to_string(undo_dir(ctx, scope).join("record.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Restores the last removal: the newest batch, in every scope it touched.
fn undo(ctx: &Ctx, args: &RemoveArgs) -> Result<Output> {
    let candidates: Vec<(Scope, Record)> = ctx
        .scopes()
        .into_iter()
        .filter(|s| args.scope.is_none_or(|k| k == s.kind))
        .filter_map(|s| read_record(ctx, &s).map(|r| (s, r)))
        .collect();
    let newest = candidates
        .iter()
        .map(|(_, r)| r.batch)
        .max()
        .ok_or_else(|| Error::new(Kind::NotFound, "nothing to undo"))?;
    let mut names = Vec::new();
    let mut edited = false;
    for (scope, record) in candidates.iter().filter(|(_, r)| r.batch == newest) {
        let (n, e) = undo_scope(ctx, scope, record)?;
        names.extend(n);
        edited |= e;
    }
    let lines = vec![format!(
        "restored: {}  skill: {}  edited: {}",
        names.len(),
        names.join(", "),
        if edited { "yes, with your edits" } else { "no" }
    )];
    Ok(Output::new(json!({"restored": names, "edited": edited}), lines).next("roj list"))
}

fn undo_scope(ctx: &Ctx, scope: &Scope, record: &Record) -> Result<(Vec<String>, bool)> {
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
    let mut moves = Moves::default();
    let old_lock = fsx::read_to_string(&scope.lock).ok();
    let old_manifest = fsx::read_to_string(&scope.manifest).ok();
    let result = (|| -> Result<()> {
        for (n, item) in record.items.iter().enumerate() {
            let slot = dir.join("skills").join(n.to_string());
            if slot.join("work").is_dir() {
                moves.mv(
                    &slot.join("work"),
                    &store.work(&scope.id, &item.source, &item.skill),
                )?;
            }
            if slot.join("meta.toml").is_file() {
                moves.mv(
                    &slot.join("meta.toml"),
                    &store.meta_file(&scope.id, &item.source, &item.skill),
                )?;
            }
            let c = item.commit.as_deref().unwrap_or_default();
            // The same commit may have been fetched again since: keep that copy.
            if slot.join("pristine").is_dir()
                && !store.pristine(&item.source, &item.skill, c).exists()
            {
                moves.mv(
                    &slot.join("pristine"),
                    &store.pristine(&item.source, &item.skill, c),
                )?;
            }
        }
        for e in &record.lock_entries {
            lock.put(e.clone());
        }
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
            });
        }
        lock.save(&scope.lock)?;
        manifest.save()
    })();
    if let Err(e) = result {
        moves.rollback();
        for (path, old) in [(&scope.lock, old_lock), (&scope.manifest, old_manifest)] {
            match old {
                Some(text) => {
                    let _ = fsx::write(path, text);
                }
                None => {
                    let _ = fsx::remove_file(path);
                }
            }
        }
        return Err(e);
    }
    fsx::remove_dir_all(&dir)?;
    Ok((
        record.items.iter().map(|i| i.name.clone()).collect(),
        record.items.iter().any(|i| i.edited),
    ))
}
