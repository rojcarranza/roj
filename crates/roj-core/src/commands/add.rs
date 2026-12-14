//! `roj add`: register a source, a collection or one skill (tech spec, `roj add`).

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::output::Report;
use crate::paths::{Scope, display};
use crate::registry::{Ctx, short, skills_in};
use crate::skill::{self, Found};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub struct AddArgs {
    pub target: String,
    pub project: bool,
    pub git_ref: Option<String>,
    pub skills: Vec<String>,
    pub yes: bool,
}

pub fn add(ctx: &Ctx, args: &AddArgs, confirm: &mut dyn FnMut(&str) -> bool) -> Result<AddResult> {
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
    manifest.check_sources_editable()?;
    let mut lock = Lock::load(&scope.lock)?;
    let existing = manifest.source(&target.name);
    if let Some(e) = &existing {
        check_same_source(e, &target, args)?;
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
    let (url, local) = fetch::address(&target.repo);
    let local = local || target.local;
    let commit = fetch::fetch(&url, rev, &repo_dir, local)?;

    let found = scan_clean(&repo_dir, local, &target)?;
    let mut wanted: Vec<String> = args.skills.clone();
    wanted.extend(target.skill.clone());
    let explicit = !wanted.is_empty();
    check_wanted(&found, &wanted, &target)?;
    let fresh = pick_fresh(&found, &wanted, existing.as_ref(), &lock, &target.name);
    check_no_stray_copies(ctx, &scope, &target, &fresh)?;

    let trust = Trust::of(&repo_dir, &fresh)?;
    if !fresh.is_empty()
        && (trust.scripts > 0 || trust.licence == "none")
        && !args.yes
        && !confirm(&trust.summary())
    {
        return Err(Error::new(
            Kind::Refused,
            format!("{} needs your yes ({})", target.name, trust.summary()),
        )
        .next("run it again with --yes after reading the scripts"));
    }

    let overlaps = overlaps(
        ctx,
        &target.name,
        &fresh.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
    )?;
    let (installed, new_entries) =
        install_copies(ctx, &scope, &target, &fresh, &commit, git_ref.as_deref())?;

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
    let put = manifest.put_source(&Source {
        name: target.name.clone(),
        repo: target.repo.clone(),
        git_ref,
        skills: skills_list,
    });
    if let Err(e) = put {
        remove_installed(&installed);
        return Err(e);
    }
    for e in new_entries {
        lock.put(e);
    }
    save_or_undo(&scope, &mut lock, &manifest, &installed)?;

    Ok(add_result(&target, &fresh, &commit, &trust, overlaps))
}

fn add_result(
    target: &Target,
    fresh: &[&Found],
    commit: &str,
    trust: &Trust,
    overlaps: Vec<Overlap>,
) -> AddResult {
    AddResult {
        registered: fresh.len(),
        source: target.name.clone(),
        repo: target.repo.clone(),
        commit: commit.to_string(),
        licence: trust.licence.clone(),
        scripts: trust.scripts,
        size_bytes: trust.size,
        skills: fresh
            .iter()
            .map(|f| format!("{}/{}", target.name, f.name))
            .collect(),
        overlaps,
    }
}

#[derive(Debug, Serialize)]
pub struct AddResult {
    pub registered: usize,
    pub source: String,
    pub repo: String,
    pub commit: String,
    pub licence: String,
    pub scripts: usize,
    pub size_bytes: u64,
    pub skills: Vec<String>,
    pub overlaps: Vec<Overlap>,
}

/// A new skill whose name another registered source also ships.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Overlap {
    pub skill: String,
    pub also_in: String,
}

impl Report for AddResult {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!(
                "registered: {} skills  source: {}  repo: {}  commit: {}",
                self.registered,
                self.source,
                self.repo,
                short(&self.commit)
            ),
            skill::trust_line(&self.licence, self.scripts, self.size_bytes),
        ];
        if !self.overlaps.is_empty() {
            lines.push(format!("overlaps[{}]:", self.overlaps.len()));
            for o in &self.overlaps {
                lines.push(format!(
                    "  {}/{}  also in {}",
                    self.source, o.skill, o.also_in
                ));
            }
        }
        lines
    }

    fn next(&self) -> Option<String> {
        Some("roj list".into())
    }
}

/// Short names of the built-in index and the repository each one means.
const INDEX: &[(&str, &str)] = &[
    ("superpowers", "obra/superpowers"),
    ("addy", "addyosmani/agent-skills"),
    ("matt", "mattpocock/skills"),
    ("kun", "kunchenguid/kun"),
    ("ponytail", "DietrichGebert/ponytail"),
    ("anthropic", "anthropics/skills"),
    ("awesome-copilot", "github/awesome-copilot"),
];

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
        let abs = atomic_file::canonicalize(path)?;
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

/// Undoes the copies of a failed add, so a failure writes nothing.
fn remove_installed(paths: &[PathBuf]) {
    for p in paths {
        let _ = if p.is_dir() {
            atomic_file::remove_dir_all(p)
        } else {
            atomic_file::remove_file(p)
        };
    }
}

struct Stage(PathBuf);

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = atomic_file::remove_dir_all(&self.0);
    }
}

fn stage_dir(ctx: &Ctx) -> Result<Stage> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = ctx
        .dirs
        .data
        .join("tmp")
        .join(format!("add-{}-{nanos}", std::process::id()));
    atomic_file::create_dir_all(&dir)?;
    Ok(Stage(dir))
}

/// An existing source of this name must be the same repository and follow the same ref.
fn check_same_source(e: &Source, target: &Target, args: &AddArgs) -> Result<()> {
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
            "change the ref of {} in roj.toml, then run roj update {}",
            e.name, e.name
        )));
    }
    Ok(())
}

/// The skills in the fetched repository; none, or two with one name, is an error.
fn scan_clean(repo_dir: &Path, local: bool, target: &Target) -> Result<Vec<Found>> {
    let found = skill::scan(repo_dir, local)?;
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
    Ok(found)
}

fn check_wanted(found: &[Found], wanted: &[String], target: &Target) -> Result<()> {
    for w in wanted {
        if !found.iter().any(|f| &f.name == w) {
            let neighbours: Vec<_> = found.iter().take(8).map(|f| f.name.as_str()).collect();
            return Err(Error::new(
                Kind::NotFound,
                format!("{} has no skill named {w}", target.name),
            )
            .next(format!("skills there include: {}", neighbours.join(", "))));
        }
    }
    Ok(())
}

/// The skills this call registers: the ones asked for, else the ones the source already
/// lists, else all; minus those already in the lock.
fn pick_fresh<'a>(
    found: &'a [Found],
    wanted: &[String],
    existing: Option<&Source>,
    lock: &Lock,
    source: &str,
) -> Vec<&'a Found> {
    let selected: Vec<&Found> = match (existing, !wanted.is_empty()) {
        (_, true) => found.iter().filter(|f| wanted.contains(&f.name)).collect(),
        (Some(e), false) if !e.skills.iter().any(|s| s == "*") => found
            .iter()
            .filter(|f| e.skills.contains(&f.name))
            .collect(),
        _ => found.iter().collect(),
    };
    selected
        .into_iter()
        .filter(|f| lock.find(&format!("{source}/{}", f.name)).is_none())
        .collect()
}

/// A working copy with no lock line is an unmanaged skill and may hold edits.
fn check_no_stray_copies(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    fresh: &[&Found],
) -> Result<()> {
    for f in fresh {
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
    Ok(())
}

/// What the person is asked to trust before the skills are registered.
struct Trust {
    licence: String,
    scripts: usize,
    size: u64,
}

impl Trust {
    fn of(repo_dir: &Path, fresh: &[&Found]) -> Result<Trust> {
        let licence = skill::licence(repo_dir);
        let mut size = 0;
        let mut scripts = 0;
        for f in fresh {
            let (s, c) = skill::size_and_scripts(&f.dir)?;
            size += s;
            scripts += c;
        }
        Ok(Trust {
            licence,
            scripts,
            size,
        })
    }

    fn summary(&self) -> String {
        skill::trust_line(&self.licence, self.scripts, self.size)
    }
}

/// Copies each fresh skill into the store. Returns every path made, for undoing a later
/// failure, and the lock entries to write. A failure here undoes its own copies.
fn install_copies(
    ctx: &Ctx,
    scope: &Scope,
    target: &Target,
    fresh: &[&Found],
    commit: &str,
    git_ref: Option<&str>,
) -> Result<(Vec<PathBuf>, Vec<Entry>)> {
    let store = ctx.store();
    let mut installed: Vec<PathBuf> = Vec::new();
    let mut new_entries = Vec::new();
    for f in fresh {
        let hash = skill::hash_dir(&f.dir)?;
        // Another scope may already use this untouched copy; a failed add must not delete it.
        let pristine = store.pristine(&target.name, &f.name, commit);
        if !pristine.exists() {
            installed.push(pristine);
        }
        installed.push(store.work(&scope.id, &target.name, &f.name));
        installed.push(store.meta_file(&scope.id, &target.name, &f.name));
        if let Err(e) = store.install(&scope.id, &target.name, &f.name, &f.dir, commit, &hash) {
            remove_installed(&installed);
            return Err(e);
        }
        new_entries.push(Entry {
            name: format!("{}/{}", target.name, f.name),
            repo: target.repo.clone(),
            git_ref: git_ref.map(str::to_string),
            commit: commit.to_string(),
            path: f.rel.clone(),
            hash,
        });
    }
    Ok((installed, new_entries))
}

/// Writes the lock, then the manifest; if either fails the copies and the old lock come back.
fn save_or_undo(
    scope: &Scope,
    lock: &mut Lock,
    manifest: &Manifest,
    installed: &[PathBuf],
) -> Result<()> {
    let old_lock = atomic_file::read_to_string(&scope.lock).ok();
    let saved = lock.save(&scope.lock).and_then(|()| manifest.save());
    if let Err(e) = saved {
        remove_installed(installed);
        match old_lock {
            Some(text) => {
                let _ = atomic_file::write(&scope.lock, text);
            }
            None => {
                let _ = atomic_file::remove_file(&scope.lock);
            }
        }
        return Err(e);
    }
    Ok(())
}

/// Skills of the new source whose name another registered source also ships.
fn overlaps(ctx: &Ctx, source: &str, added: &[String]) -> Result<Vec<Overlap>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        for info in skills_in(ctx, &scope)? {
            if info.source != source && added.contains(&info.skill) {
                out.push(Overlap {
                    skill: info.skill.clone(),
                    also_in: info.name.clone(),
                });
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}
