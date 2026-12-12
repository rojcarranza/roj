//! `roj remove` and `roj remove --undo`. A removal keeps everything it took out,
//! edited copies included, so one undo puts it all back.

use crate::error::{Error, Kind, Result};
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::output::Output;
use crate::paths::{Scope, ScopeKind};
use crate::registry::{Ctx, SkillInfo, find, skills_in};
use crate::state::State;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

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

/// Moves that can be taken back, so a failure part-way leaves everything where it was.
#[derive(Default)]
struct Moves(Vec<(PathBuf, PathBuf)>);

impl Moves {
    fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::rename(from, to)?;
        self.0.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    fn rollback(&mut self) {
        while let Some((from, to)) = self.0.pop() {
            let _ = std::fs::rename(to, from);
        }
    }
}

fn batch_id() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Whether any lock line in any scope still names this untouched copy.
fn pristine_in_use(
    ctx: &Ctx,
    skip: &Scope,
    kept: &Lock,
    source: &str,
    skill: &str,
    commit: &str,
) -> bool {
    let name = format!("{source}/{skill}");
    let names = |l: &Lock| {
        l.entries
            .iter()
            .any(|e| e.name == name && e.commit == commit)
    };
    names(kept)
        || ctx.store().used_outside(&skip.id, source, skill, commit)
        || ctx
            .scopes()
            .iter()
            .filter(|s| s.id != skip.id)
            .any(|s| Lock::load(&s.lock).map(|l| names(&l)).unwrap_or(false))
}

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

    // Resolve and check every target before changing anything.
    let mut chosen: Vec<(&Scope, &SkillInfo)> = Vec::new();
    for target in &args.targets {
        if target.contains('/') {
            chosen.push(find(&all, target, None)?);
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

    for (scope, info) in &chosen {
        if info.state == State::Unmanaged {
            return Err(Error::new(
                Kind::State,
                format!("{} has a working copy but no manifest line", info.name),
            )
            .next("roj doctor --fix removes it after a backup"));
        }
        let named = Manifest::load(&scope.manifest)?.preferred_jobs_naming(&info.name);
        if !named.is_empty() && !args.force {
            return Err(Error::new(
                Kind::Refused,
                format!("{} is named in {}", info.name, named.join(", ")),
            )
            .next("change that line, or run it again with --force"));
        }
    }

    let batch = batch_id();
    let mut scope_ids: Vec<String> = chosen.iter().map(|(s, _)| s.id.clone()).collect();
    scope_ids.dedup();

    let mut moves = Moves::default();
    // Old undo slots wait aside until the whole removal has succeeded.
    let mut parked: Vec<(PathBuf, PathBuf)> = Vec::new();
    // Only folders this run made may be deleted on failure; an older record that could not
    // be parked is the one the last undo needs.
    let mut created: Vec<PathBuf> = Vec::new();
    let mut saved: Vec<(PathBuf, Option<String>)> = Vec::new();
    let result = (|| -> Result<(Vec<String>, bool)> {
        let store = ctx.store();
        let mut removed_names = Vec::new();
        let mut kept_edited = false;
        for id in &scope_ids {
            let scope = chosen
                .iter()
                .find(|(s, _)| &s.id == id)
                .map(|(s, _)| (*s).clone())
                .expect("scope");
            let items: Vec<&SkillInfo> = chosen
                .iter()
                .filter(|(s, _)| &s.id == id)
                .map(|(_, i)| *i)
                .collect();
            let mut manifest = Manifest::load(&scope.manifest)?;
            let mut lock = Lock::load(&scope.lock)?;

            let record_dir = undo_dir(ctx, &scope);
            if record_dir.exists() {
                let aside = record_dir.with_extension(format!("old{batch}"));
                std::fs::rename(&record_dir, &aside)?;
                parked.push((record_dir.clone(), aside));
            }
            created.push(record_dir.clone());
            std::fs::create_dir_all(record_dir.join("skills"))?;

            let mut record = Record {
                batch,
                scope_kind: scope.kind.name().into(),
                items: Vec::new(),
                lock_entries: Vec::new(),
                sources: Vec::new(),
            };
            for src in manifest.sources() {
                if items.iter().any(|i| i.source == src.name) {
                    record.sources.push(SourceRecord {
                        name: src.name,
                        repo: src.repo,
                        git_ref: src.git_ref,
                        skills: src.skills,
                    });
                }
            }
            for (n, info) in items.iter().enumerate() {
                let edited = matches!(info.state, State::Edited | State::EditedBehind);
                kept_edited |= edited;
                let slot = record_dir.join("skills").join(n.to_string());
                std::fs::create_dir_all(&slot)?;
                if info.work_dir.is_dir() {
                    moves.mv(&info.work_dir, &slot.join("work"))?;
                }
                let meta = store.meta_file(&scope.id, &info.source, &info.skill);
                if meta.is_file() {
                    moves.mv(&meta, &slot.join("meta.toml"))?;
                }
                if let Some(e) = lock.remove(&info.name) {
                    record.lock_entries.push(e);
                }
                if let Some(c) = &info.commit {
                    let pristine = store.pristine(&info.source, &info.skill, c);
                    if pristine.is_dir()
                        && !pristine_in_use(ctx, &scope, &lock, &info.source, &info.skill, c)
                    {
                        moves.mv(&pristine, &slot.join("pristine"))?;
                    }
                }
                record.items.push(Item {
                    name: info.name.clone(),
                    source: info.source.clone(),
                    skill: info.skill.clone(),
                    commit: info.commit.clone(),
                    edited,
                });
                removed_names.push(info.name.clone());
            }
            for src in record
                .sources
                .iter()
                .map(|s| s.name.clone())
                .collect::<Vec<_>>()
            {
                let original = manifest.source(&src).expect("source");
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
            let text = serde_json::to_string_pretty(&record)
                .map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
            crate::fsx::write_atomic(&record_dir.join("record.json"), &text)?;
            saved.push((
                scope.lock.clone(),
                std::fs::read_to_string(&scope.lock).ok(),
            ));
            lock.save(&scope.lock)?;
            saved.push((
                scope.manifest.clone(),
                std::fs::read_to_string(&scope.manifest).ok(),
            ));
            manifest.save()?;
        }
        Ok((removed_names, kept_edited))
    })();

    let (removed_names, kept_edited) = match result {
        Ok(v) => v,
        Err(e) => {
            moves.rollback();
            for (path, old) in saved.iter().rev() {
                match old {
                    Some(text) => {
                        let _ = std::fs::write(path, text);
                    }
                    None => {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
            for dir in &created {
                let _ = std::fs::remove_dir_all(dir);
            }
            for (orig, aside) in parked.iter().rev() {
                let _ = std::fs::rename(aside, orig);
            }
            return Err(e);
        }
    };
    for (_, aside) in &parked {
        let _ = std::fs::remove_dir_all(aside);
    }

    let mut lines = vec![format!(
        "removed: {}  skill: {}  edited: {}",
        removed_names.len(),
        removed_names.join(", "),
        if kept_edited {
            "yes, kept for undo"
        } else {
            "no"
        }
    )];
    lines.push("kept: journal lines".into());
    lines.push("undo: roj remove --undo".into());
    let json = json!({"removed": removed_names, "edited": kept_edited, "journal_kept": true, "undo": "roj remove --undo"});
    Ok(Output::new(json, lines))
}

fn read_record(ctx: &Ctx, scope: &Scope) -> Option<Record> {
    let text = std::fs::read_to_string(undo_dir(ctx, scope).join("record.json")).ok()?;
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
    let old_lock = std::fs::read_to_string(&scope.lock).ok();
    let old_manifest = std::fs::read_to_string(&scope.manifest).ok();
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
                    let _ = std::fs::write(path, text);
                }
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        return Err(e);
    }
    std::fs::remove_dir_all(&dir)?;
    Ok((
        record.items.iter().map(|i| i.name.clone()).collect(),
        record.items.iter().any(|i| i.edited),
    ))
}
