//! `roj remove` and `roj remove --undo`. A removal keeps everything it took out,
//! edited copies included, so one undo puts it all back.

use crate::error::{Error, Kind, Result};
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::output::Output;
use crate::paths::{Scope, ScopeKind, display};
use crate::registry::{Ctx, SkillInfo, find, skills_in};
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
            .next("roj add --adopt <path>, or roj doctor --fix"));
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

    let store = ctx.store();
    let mut removed_names = Vec::new();
    let mut kept_edited = false;
    let scope_ids: Vec<String> = {
        let mut ids: Vec<_> = chosen.iter().map(|(s, _)| s.id.clone()).collect();
        ids.dedup();
        ids
    };
    for id in scope_ids {
        let scope = &chosen
            .iter()
            .find(|(s, _)| s.id == id)
            .map(|(s, _)| (*s).clone())
            .expect("scope");
        let items: Vec<&SkillInfo> = chosen
            .iter()
            .filter(|(s, _)| s.id == id)
            .map(|(_, i)| *i)
            .collect();
        let mut manifest = Manifest::load(&scope.manifest)?;
        let mut lock = Lock::load(&scope.lock)?;

        let record_dir = undo_dir(ctx, scope);
        if record_dir.exists() {
            std::fs::remove_dir_all(&record_dir)?;
        }
        std::fs::create_dir_all(record_dir.join("skills"))?;

        let mut record = Record {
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
                std::fs::rename(&info.work_dir, slot.join("work"))?;
            }
            let meta = store.meta_file(&scope.id, &info.source, &info.skill);
            if meta.is_file() {
                std::fs::rename(&meta, slot.join("meta.toml"))?;
            }
            if let Some(c) = &info.commit {
                let pristine = store.pristine(&info.source, &info.skill, c);
                if pristine.is_dir() {
                    std::fs::rename(&pristine, slot.join("pristine"))?;
                }
            }
            if let Some(e) = lock.remove(&info.name) {
                record.lock_entries.push(e);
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
        std::fs::write(
            record_dir.join("record.json"),
            serde_json::to_string_pretty(&record)
                .map_err(|e| Error::new(Kind::Internal, e.to_string()))?,
        )?;
        lock.save(&scope.lock)?;
        manifest.save()?;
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

fn undo(ctx: &Ctx, args: &RemoveArgs) -> Result<Output> {
    let scope = ctx
        .scopes()
        .into_iter()
        .filter(|s| args.scope.is_none_or(|k| k == s.kind))
        .find(|s| undo_dir(ctx, s).join("record.json").is_file())
        .ok_or_else(|| Error::new(Kind::NotFound, "nothing to undo"))?;
    let dir = undo_dir(ctx, &scope);
    let record: Record = serde_json::from_str(&std::fs::read_to_string(dir.join("record.json"))?)
        .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(&dir))))?;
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
    for (n, item) in record.items.iter().enumerate() {
        let slot = dir.join("skills").join(n.to_string());
        if slot.join("work").is_dir() {
            let work = store.work(&scope.id, &item.source, &item.skill);
            if let Some(p) = work.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::rename(slot.join("work"), work)?;
        }
        if slot.join("meta.toml").is_file() {
            let meta = store.meta_file(&scope.id, &item.source, &item.skill);
            if let Some(p) = meta.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::rename(slot.join("meta.toml"), meta)?;
        }
        if let (Some(c), true) = (&item.commit, slot.join("pristine").is_dir()) {
            let pristine = store.pristine(&item.source, &item.skill, c);
            if let Some(p) = pristine.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::rename(slot.join("pristine"), pristine)?;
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
            Some(current) if original.skills.iter().any(|s| s == "*") => {
                let _ = current;
                vec!["*".to_string()]
            }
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
    manifest.save()?;
    std::fs::remove_dir_all(&dir)?;

    let names: Vec<String> = record.items.iter().map(|i| i.name.clone()).collect();
    let edited = record.items.iter().any(|i| i.edited);
    let lines = vec![format!(
        "restored: {}  skill: {}  edited: {}",
        names.len(),
        names.join(", "),
        if edited { "yes, with your edits" } else { "no" }
    )];
    Ok(Output::new(json!({"restored": names, "edited": edited}), lines).next("roj list"))
}
