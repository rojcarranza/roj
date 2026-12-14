//! `roj doctor`: reports what is wrong and the way out; `--fix` repairs what
//! has one safe fix, after a backup.

use crate::atomic_file;
use crate::error::Result;
use crate::fetch::{self, Rev};
use crate::lock::Lock;
use crate::manifest::Manifest;
use crate::output::Output;
use crate::paths::{Scope, display};
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::skill;
use crate::state::State;
use serde_json::json;
use std::path::PathBuf;

pub struct DoctorArgs {
    pub fix: bool,
}

pub fn doctor(ctx: &Ctx, args: &DoctorArgs) -> Result<Output> {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut fixed: Vec<String> = Vec::new();

    let git = fetch::git_version();
    if git.is_none() {
        errors
            .push("git is not installed or not on the path (install: Git for your system)".into());
    }

    for scope in ctx.scopes() {
        match Manifest::load(&scope.manifest) {
            Err(e) => {
                errors.push(e.message);
                continue;
            }
            Ok(m) => {
                for key in m.unknown_keys() {
                    warnings.push(format!(
                        "{}: unknown key {key}, kept",
                        display(&scope.manifest)
                    ));
                }
            }
        }
        if let Err(e) = Lock::load(&scope.lock) {
            errors.push(e.message);
            continue;
        }
        let infos = skills_in(ctx, &scope)?;
        for info in infos {
            if info.state == State::Current || info.state == State::Edited {
                continue;
            }
            let handled = args.fix && git.is_some() && fix_one(ctx, &scope, &info, &mut fixed)?;
            if !handled {
                warnings.push(format!(
                    "{} is {}; way out: {}",
                    info.name,
                    info.state.name(),
                    info.state.way_out()
                ));
            }
        }
    }

    let hosts = host_folders();
    let system = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let mut lines = vec![format!(
        "system: {system}  hosts[{}]: {}",
        hosts.len(),
        hosts
            .iter()
            .map(|h| display(h))
            .collect::<Vec<_>>()
            .join(", ")
    )];
    lines.push(format!("git: {}", git.as_deref().unwrap_or("missing")));
    lines.push(format!(
        "config: {}  data: {}",
        display(&ctx.dirs.config),
        display(&ctx.dirs.data)
    ));
    if !fixed.is_empty() {
        lines.push(format!("fixed[{}]:", fixed.len()));
        lines.extend(fixed.iter().map(|f| format!("  {f}")));
    }
    let problems: Vec<String> = errors
        .iter()
        .map(|e| format!("error: {e}"))
        .chain(warnings.iter().cloned())
        .collect();
    if problems.is_empty() {
        lines.push("problems[0]:".into());
    } else {
        lines.push(format!("problems[{}]:", problems.len()));
        lines.extend(problems.iter().map(|p| format!("  {p}")));
    }
    let json = json!({
        "system": system,
        "git": git,
        "hosts": hosts.iter().map(|h| display(h)).collect::<Vec<_>>(),
        "config": display(&ctx.dirs.config),
        "data": display(&ctx.dirs.data),
        "errors": errors,
        "warnings": warnings,
        "fixed": fixed,
    });
    let out = Output::new(json, lines).exit(u8::from(!errors.is_empty()));
    Ok(if !warnings.is_empty() && !args.fix {
        out.next("roj doctor --fix")
    } else {
        out
    })
}

fn host_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    [".claude/skills", ".agents/skills"]
        .iter()
        .map(|p| home.join(p))
        .filter(|p| p.is_dir())
        .collect()
}

/// Returns whether the state had a safe fix that ran.
fn fix_one(ctx: &Ctx, scope: &Scope, info: &SkillInfo, fixed: &mut Vec<String>) -> Result<bool> {
    let store = ctx.store();
    match info.state {
        State::Unmanaged => {
            let backup = ctx.dirs.data.join("undo").join(format!(
                "doctor-{}-{}",
                scope.id,
                info.name.replace('/', "-")
            ));
            if backup.exists() {
                atomic_file::remove_dir_all(&backup)?;
            }
            if let Some(p) = backup.parent() {
                atomic_file::create_dir_all(p)?;
            }
            atomic_file::rename(&info.work_dir, &backup)?;
            store.remove_meta(&scope.id, &info.source, &info.skill);
            drop_lock_line(scope, &info.name)?;
            fixed.push(format!(
                "{} removed after a backup at {}",
                info.name,
                display(&backup)
            ));
            Ok(true)
        }
        State::Missing | State::Behind => {
            let covered = Manifest::load(&scope.manifest)?
                .source(&info.source)
                .is_some_and(|s| s.covers(&info.skill));
            if !covered {
                // Nothing asks for this skill any more: fetching it again would only
                // make it unmanaged on the next run.
                drop_lock_line(scope, &info.name)?;
                fixed.push(format!(
                    "{} dropped from roj.lock: no manifest line asks for it",
                    info.name
                ));
                return Ok(true);
            }
            let lock = Lock::load(&scope.lock)?;
            let Some(entry) = lock.find(&info.name) else {
                return Ok(false);
            };
            let pristine = store.pristine(&info.source, &info.skill, &entry.commit);
            let (from, tmp_dir);
            if pristine.is_dir() {
                from = pristine;
                tmp_dir = None;
            } else {
                let tmp = ctx
                    .dirs
                    .data
                    .join("tmp")
                    .join(format!("fix-{}", std::process::id()));
                let _ = atomic_file::remove_dir_all(&tmp);
                let url = if entry.repo.contains("://")
                    || entry.repo.starts_with("git@")
                    || std::path::Path::new(&entry.repo).is_dir()
                {
                    entry.repo.clone()
                } else {
                    format!("https://github.com/{}.git", entry.repo)
                };
                let local = std::path::Path::new(&entry.repo).is_dir();
                fetch::fetch(&url, Rev::Commit(&entry.commit), &tmp.join("repo"), local)?;
                from = tmp.join("repo").join(&entry.path);
                tmp_dir = Some(tmp);
            }
            let hash = skill::hash_dir(&from)?;
            if info.work_dir.is_dir() {
                atomic_file::remove_dir_all(&info.work_dir)?;
            }
            store.install(
                &scope.id,
                &info.source,
                &info.skill,
                &from,
                &entry.commit,
                &hash,
            )?;
            if let Some(t) = tmp_dir {
                let _ = atomic_file::remove_dir_all(t);
            }
            fixed.push(format!(
                "{} restored at {}",
                info.name,
                crate::registry::short(&entry.commit)
            ));
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn drop_lock_line(scope: &Scope, name: &str) -> Result<()> {
    let mut lock = Lock::load(&scope.lock)?;
    if lock.remove(name).is_some() {
        lock.save(&scope.lock)?;
    }
    Ok(())
}
