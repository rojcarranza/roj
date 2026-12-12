//! `roj add`: register a source, a collection or one skill (tech spec, `roj add`).

use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::output::Output;
use crate::paths::{Scope, display};
use crate::registry::{Ctx, short, skills_in};
use crate::skill;
use serde_json::json;
use std::path::{Path, PathBuf};

/// Short names of the built-in index and the repository each one means.
pub const INDEX: &[(&str, &str)] = &[
    ("superpowers", "obra/superpowers"),
    ("addy", "addyosmani/agent-skills"),
    ("matt", "mattpocock/skills"),
    ("kun", "kunchenguid/kun"),
    ("ponytail", "DietrichGebert/ponytail"),
    ("anthropic", "anthropics/skills"),
    ("awesome-copilot", "github/awesome-copilot"),
];

pub struct AddArgs {
    pub target: String,
    pub project: bool,
    pub git_ref: Option<String>,
    pub skills: Vec<String>,
    pub yes: bool,
}

struct Target {
    name: String,
    repo: String,
    local: bool,
    skill: Option<String>,
}

fn known_names(ctx: &Ctx) -> Vec<String> {
    let mut names: Vec<String> = INDEX.iter().map(|(n, _)| n.to_string()).collect();
    for scope in ctx.scopes() {
        if let Ok(m) = Manifest::load(&scope.manifest) {
            names.extend(m.sources().into_iter().map(|s| s.name));
        }
    }
    names.sort();
    names.dedup();
    names
}

fn repo_of_short(ctx: &Ctx, name: &str) -> Option<String> {
    if let Some((_, repo)) = INDEX.iter().find(|(n, _)| *n == name) {
        return Some(repo.to_string());
    }
    ctx.scopes().iter().find_map(|s| {
        Manifest::load(&s.manifest)
            .ok()?
            .source(name)
            .map(|src| src.repo)
    })
}

fn name_for_repo(repo: &str) -> String {
    if let Some((n, _)) = INDEX.iter().find(|(_, r)| r.eq_ignore_ascii_case(repo)) {
        return n.to_string();
    }
    repo.trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit(['/', ':'])
        .next()
        .unwrap_or(repo)
        .to_string()
}

fn parse_target(ctx: &Ctx, raw: &str) -> Result<Target> {
    let path = Path::new(raw);
    if path.is_dir() {
        let abs = dunce::canonicalize(path)?;
        let repo = display(&abs);
        return Ok(Target {
            name: name_for_repo(&repo),
            repo,
            local: true,
            skill: None,
        });
    }
    if raw.contains("://") || raw.starts_with("git@") {
        return Ok(Target {
            name: name_for_repo(raw),
            repo: raw.into(),
            local: false,
            skill: None,
        });
    }
    let parts: Vec<&str> = raw.split('/').collect();
    let usage = || {
        Error::new(Kind::Usage, format!("cannot tell what {raw} is")).next(format!(
            "use a known name ({}), owner/repo, a Git address or a folder",
            known_names(ctx).join(", ")
        ))
    };
    match parts.as_slice() {
        [short] => {
            let repo = repo_of_short(ctx, short).ok_or_else(usage)?;
            Ok(Target {
                name: short.to_string(),
                repo,
                local: false,
                skill: None,
            })
        }
        [a, b] => {
            if let Some(repo) = repo_of_short(ctx, a) {
                skill::ensure_clean_name(b)?;
                Ok(Target {
                    name: a.to_string(),
                    repo,
                    local: false,
                    skill: Some(b.to_string()),
                })
            } else {
                let repo = format!("{a}/{b}");
                Ok(Target {
                    name: name_for_repo(&repo),
                    repo,
                    local: false,
                    skill: None,
                })
            }
        }
        [a, b, c] => {
            let repo = format!("{a}/{b}");
            Ok(Target {
                name: name_for_repo(&repo),
                repo,
                local: false,
                skill: Some(c.to_string()),
            })
        }
        _ => Err(usage()),
    }
}

fn url_of(repo: &str, local: bool) -> String {
    if local || repo.contains("://") || repo.starts_with("git@") {
        repo.to_string()
    } else {
        format!("https://github.com/{repo}.git")
    }
}

fn is_local(repo: &str) -> bool {
    Path::new(repo).is_dir()
}

/// Undoes the copies of a failed add, so a failure writes nothing.
fn remove_installed(paths: &[PathBuf]) {
    for p in paths {
        let _ = if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        };
    }
}

struct Stage(PathBuf);

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stage_dir(ctx: &Ctx) -> Result<Stage> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = ctx
        .dirs
        .data
        .join("tmp")
        .join(format!("add-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(Stage(dir))
}

pub fn add(ctx: &Ctx, args: &AddArgs, confirm: &mut dyn FnMut(&str) -> bool) -> Result<Output> {
    let target = parse_target(ctx, &args.target)?;
    skill::ensure_clean_name(&target.name)?;
    if !crate::lock::safe_address(&target.repo) {
        return Err(Error::new(Kind::Usage, "an address may not start with '-'"));
    }
    let scope: Scope = if args.project {
        ctx.project(true)
            .ok_or_else(|| Error::new(Kind::Usage, "no project folder"))?
    } else {
        ctx.machine()
    };
    let mut manifest = Manifest::load(&scope.manifest)?;
    let mut lock = Lock::load(&scope.lock)?;
    let existing = manifest.source(&target.name);
    if let Some(e) = &existing {
        if e.repo != target.repo {
            return Err(Error::new(
                Kind::Conflict,
                format!("source {} is already registered as {}", e.name, e.repo),
            )
            .next(format!("roj remove {} first", e.name)));
        }
        if args.git_ref.is_some() && args.git_ref != e.git_ref {
            return Err(Error::new(
                Kind::Conflict,
                format!("source {} already follows another ref", e.name),
            )
            .next(format!(
                "remove {} and add it again with the new ref (roj update arrives in piece 4)",
                e.name
            )));
        }
    }

    let locked_commit = lock
        .entries
        .iter()
        .find(|e| e.source() == target.name)
        .map(|e| e.commit.clone());
    let git_ref = args
        .git_ref
        .clone()
        .or_else(|| existing.as_ref().and_then(|e| e.git_ref.clone()));
    let rev = match (&locked_commit, &git_ref) {
        (Some(c), _) => Rev::Commit(c),
        (None, Some(r)) => Rev::Ref(r),
        (None, None) => Rev::Default,
    };

    let stage = stage_dir(ctx)?;
    let repo_dir = stage.0.join("repo");
    let url = url_of(&target.repo, target.local || is_local(&target.repo));
    let commit = fetch::fetch(&url, rev, &repo_dir, target.local || is_local(&target.repo))?;

    let found = skill::scan(&repo_dir, target.local || is_local(&target.repo))?;
    if found.is_empty() {
        return Err(Error::new(
            Kind::NotFound,
            format!("no skills found in {}", target.repo),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for f in &found {
        skill::ensure_clean_name(&f.name)?;
        if !seen.insert(f.name.clone()) {
            return Err(Error::new(
                Kind::Conflict,
                format!(
                    "{} has two skills named {} (second at {})",
                    target.name, f.name, f.rel
                ),
            ));
        }
    }

    let mut wanted: Vec<String> = args.skills.clone();
    wanted.extend(target.skill.clone());
    let explicit = !wanted.is_empty();
    for w in &wanted {
        if !found.iter().any(|f| &f.name == w) {
            let neighbours: Vec<_> = found.iter().take(8).map(|f| f.name.as_str()).collect();
            return Err(Error::new(
                Kind::NotFound,
                format!("{} has no skill named {w}", target.name),
            )
            .next(format!("skills there include: {}", neighbours.join(", "))));
        }
    }
    let selected: Vec<_> = match (&existing, explicit) {
        (_, true) => found.iter().filter(|f| wanted.contains(&f.name)).collect(),
        (Some(e), false) if !e.skills.iter().any(|s| s == "*") => found
            .iter()
            .filter(|f| e.skills.contains(&f.name))
            .collect(),
        _ => found.iter().collect(),
    };
    let fresh: Vec<_> = selected
        .into_iter()
        .filter(|f| lock.find(&format!("{}/{}", target.name, f.name)).is_none())
        .collect();
    // A working copy with no lock line is an unmanaged skill and may hold edits.
    for f in &fresh {
        if ctx.store().work(&scope.id, &target.name, &f.name).exists() {
            return Err(Error::new(
                Kind::State,
                format!(
                    "{}/{} already has a working copy but no lock line",
                    target.name, f.name
                ),
            )
            .next("roj doctor --fix removes it after a backup, then add it again"));
        }
    }

    let licence = skill::licence(&repo_dir);
    let mut size = 0;
    let mut scripts = 0;
    for f in &fresh {
        let (s, c) = skill::size_and_scripts(&f.dir)?;
        size += s;
        scripts += c;
    }
    let summary = format!(
        "licence: {licence}  scripts: {scripts}  tools: 0  size: {} KiB",
        size.div_ceil(1024)
    );
    if !fresh.is_empty() && (scripts > 0 || licence == "none") && !args.yes && !confirm(&summary) {
        return Err(Error::new(
            Kind::Refused,
            format!("{} needs your yes ({summary})", target.name),
        )
        .next("run it again with --yes after reading the scripts"));
    }

    let overlaps = overlaps(
        ctx,
        &target.name,
        &fresh.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
    )?;
    let store = ctx.store();
    let mut installed: Vec<PathBuf> = Vec::new();
    let mut new_entries = Vec::new();
    for f in &fresh {
        let hash = skill::hash_dir(&f.dir)?;
        // Another scope may already use this untouched copy; a failed add must not delete it.
        let pristine = store.pristine(&target.name, &f.name, &commit);
        if !pristine.exists() {
            installed.push(pristine);
        }
        installed.push(store.work(&scope.id, &target.name, &f.name));
        installed.push(store.meta_file(&scope.id, &target.name, &f.name));
        if let Err(e) = store.install(&scope.id, &target.name, &f.name, &f.dir, &commit, &hash) {
            remove_installed(&installed);
            return Err(e);
        }
        new_entries.push(Entry {
            name: format!("{}/{}", target.name, f.name),
            repo: target.repo.clone(),
            git_ref: git_ref.clone(),
            commit: commit.clone(),
            path: f.rel.clone(),
            hash,
        });
    }

    let mut skills_list = match &existing {
        Some(e) => e.skills.clone(),
        None => Vec::new(),
    };
    if !explicit && existing.is_none() {
        skills_list = vec!["*".into()];
    } else if explicit && !skills_list.iter().any(|s| s == "*") {
        for w in &wanted {
            if !skills_list.contains(w) {
                skills_list.push(w.clone());
            }
        }
    }
    manifest.put_source(&Source {
        name: target.name.clone(),
        repo: target.repo.clone(),
        git_ref: git_ref.clone(),
        skills: skills_list,
    });
    for e in new_entries {
        lock.put(e);
    }
    let old_lock = std::fs::read_to_string(&scope.lock).ok();
    let saved = lock.save(&scope.lock).and_then(|_| manifest.save());
    if let Err(e) = saved {
        remove_installed(&installed);
        match old_lock {
            Some(text) => {
                let _ = std::fs::write(&scope.lock, text);
            }
            None => {
                let _ = std::fs::remove_file(&scope.lock);
            }
        }
        return Err(e);
    }

    let names: Vec<String> = fresh
        .iter()
        .map(|f| format!("{}/{}", target.name, f.name))
        .collect();
    let mut lines = vec![
        format!(
            "registered: {} skills  source: {}  repo: {}  commit: {}",
            fresh.len(),
            target.name,
            target.repo,
            short(&commit)
        ),
        summary.clone(),
    ];
    if !overlaps.is_empty() {
        lines.push(format!("overlaps[{}]:", overlaps.len()));
        for (skill, other) in &overlaps {
            lines.push(format!("  {}/{skill}  also in {other}", target.name));
        }
    }
    let json = json!({
        "registered": fresh.len(),
        "source": target.name,
        "repo": target.repo,
        "commit": commit,
        "licence": licence,
        "scripts": scripts,
        "size_bytes": size,
        "skills": names,
        "overlaps": overlaps.iter().map(|(s, o)| json!({"skill": s, "also_in": o})).collect::<Vec<_>>(),
    });
    Ok(Output::new(json, lines).next("roj list"))
}

/// Skills of the new source whose name another registered source also ships.
fn overlaps(ctx: &Ctx, source: &str, added: &[String]) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        for info in skills_in(ctx, &scope)? {
            if info.source != source && added.contains(&info.skill) {
                out.push((info.skill.clone(), info.name.clone()));
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}
