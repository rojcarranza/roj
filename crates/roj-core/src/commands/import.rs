//! `roj import --from-old`: register the skills of the old tool's manifest and lock at the
//! commits the lock pins (tech spec, `roj import`; PRD MIG-1).

use super::add::{AddArgs, add};
use crate::ask::Ask;
use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::registry::Ctx;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub struct ImportArgs {
    /// A `cali.yaml`, or the folder holding it; none reads the machine's and the project's.
    pub path: Option<PathBuf>,
    pub dry_run: bool,
    pub yes: bool,
}

#[derive(Debug, Default, Deserialize)]
struct OldManifest {
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    skills: BTreeMap<String, OldSkill>,
}

#[derive(Debug, Default, Deserialize)]
struct OldSkill {
    source: String,
    #[serde(rename = "ref", default)]
    git_ref: Option<String>,
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    load: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct OldLock {
    #[serde(default)]
    skills: BTreeMap<String, OldEntry>,
}

#[derive(Debug, Deserialize)]
struct OldEntry {
    #[serde(default)]
    path: String,
    #[serde(default)]
    commit: String,
}

#[derive(Debug, Serialize)]
pub struct ImportRow {
    pub scope: String,
    pub source: String,
    pub repo: String,
    pub commit: Option<String>,
    pub skills: Vec<String>,
    pub failed: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ImportResult {
    pub dry_run: bool,
    pub registered: usize,
    pub sources: usize,
    pub rows: Vec<ImportRow>,
    /// Old fields with no meaning in Roj, so nothing is dropped silently.
    pub unmapped_fields: Vec<String>,
    /// Skills the old manifest holds that Roj cannot register, each with the reason.
    pub unmapped_skills: Vec<String>,
    /// Skills registered at the group's commit although the old lock pinned another.
    pub moved_commits: Vec<String>,
    pub old_skill: Vec<String>,
    pub start_rule: Vec<String>,
}

struct Where {
    yaml: PathBuf,
    lock: PathBuf,
    project: bool,
}

pub fn import(ctx: &Ctx, args: &ImportArgs, ask: &mut dyn Ask) -> Result<ImportResult> {
    let places = places(ctx, args.path.as_deref())?;
    let mut out = ImportResult {
        dry_run: args.dry_run,
        registered: 0,
        sources: 0,
        rows: Vec::new(),
        unmapped_fields: Vec::new(),
        unmapped_skills: Vec::new(),
        moved_commits: Vec::new(),
        old_skill: Vec::new(),
        start_rule: Vec::new(),
    };
    let mut fields = BTreeSet::new();
    for place in &places {
        import_one(ctx, place, args, ask, &mut out, &mut fields)?;
    }
    out.unmapped_fields = fields.into_iter().collect();
    out.sources = out.rows.len();
    out.registered = out.rows.iter().map(|r| r.skills.len()).sum();
    find_old(&mut out);
    Ok(out)
}

fn places(ctx: &Ctx, path: Option<&Path>) -> Result<Vec<Where>> {
    if let Some(p) = path {
        let yaml = if p.is_dir() {
            p.join("cali.yaml")
        } else {
            p.to_path_buf()
        };
        if !yaml.is_file() {
            return Err(Error::new(
                Kind::NotFound,
                format!("no old manifest at {}", display(&yaml)),
            )
            .next("roj import --from-old <path to cali.yaml>"));
        }
        let dir = yaml.parent().map(Path::to_path_buf).unwrap_or_default();
        let dir = atomic_file::canonicalize(&dir).unwrap_or(dir);
        let project = ctx.has_project_root() && dir == ctx.project_root();
        return Ok(vec![Where {
            lock: dir.join("cali.lock"),
            yaml,
            project,
        }]);
    }
    let mut found = Vec::new();
    let global = old_config_dir();
    if let Some(dir) = global.filter(|d| d.join("cali.yaml").is_file()) {
        found.push(Where {
            yaml: dir.join("cali.yaml"),
            lock: dir.join("cali.lock"),
            project: false,
        });
    }
    let root = ctx.project_root();
    if ctx.has_project_root() && root.join("cali.yaml").is_file() {
        found.push(Where {
            yaml: root.join("cali.yaml"),
            lock: root.join("cali.lock"),
            project: true,
        });
    }
    if found.is_empty() {
        return Err(Error::new(
            Kind::NotFound,
            "no old manifest (cali.yaml) on this machine or in this project",
        )
        .next("roj import --from-old <path to cali.yaml>"));
    }
    Ok(found)
}

/// Where the old tool kept the machine's manifest: `CALI_CONFIG_DIR`, else `XDG_CONFIG_HOME`
/// and `cali`, else `.config/cali` in the home folder (Windows too), else its older
/// roaming folder on Windows.
fn old_config_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(d) = env("CALI_CONFIG_DIR") {
        return Some(d);
    }
    if let Some(x) = env("XDG_CONFIG_HOME") {
        return Some(x.join("cali"));
    }
    let home = crate::host::home().ok()?;
    let modern = home.join(".config/cali");
    if modern.join("cali.yaml").is_file() {
        return Some(modern);
    }
    env("APPDATA")
        .map(|a| a.join("cali"))
        .filter(|d| d.join("cali.yaml").is_file())
        .or(Some(modern))
}

/// One skill of the old manifest, read into what Roj needs.
struct Mapped {
    repo: String,
    skill: String,
    commit: Option<String>,
    git_ref: Option<String>,
}

fn import_one(
    ctx: &Ctx,
    place: &Where,
    args: &ImportArgs,
    ask: &mut dyn Ask,
    out: &mut ImportResult,
    fields: &mut BTreeSet<String>,
) -> Result<()> {
    let text = atomic_file::read_to_string(&place.yaml)?;
    let manifest: OldManifest = serde_saphyr::from_str(&text)
        .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(&place.yaml))))?;
    let lock: OldLock = match atomic_file::read_to_string_if_exists(&place.lock)? {
        Some(t) => serde_json::from_str(&t)
            .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(&place.lock))))?,
        None => OldLock::default(),
    };
    if !manifest.targets.is_empty() {
        fields.insert("targets".into());
    }
    if !manifest.sources.is_empty() {
        fields.insert("sources".into());
    }
    let scope = if place.project { "project" } else { "machine" };
    // Skills of one repository register as one source, at the first skill's commit.
    let mut groups: BTreeMap<String, Vec<Mapped>> = BTreeMap::new();
    for (name, old) in &manifest.skills {
        if !old.targets.is_empty() {
            fields.insert("skills.targets".into());
        }
        if !old.requires.is_empty() {
            fields.insert("skills.requires".into());
        }
        if old.load.as_deref() == Some("always") {
            fields.insert("skills.load=always".into());
        }
        let locked = lock.skills.get(name);
        match map_skill(name, old, locked) {
            Ok(m) => groups.entry(m.repo.to_lowercase()).or_default().push(m),
            Err(why) => out.unmapped_skills.push(format!("{name}: {why}")),
        }
    }
    for (key, skills) in groups {
        let first = skills.iter().find_map(|m| m.commit.clone());
        for m in &skills {
            if let (Some(a), Some(b)) = (&m.commit, &first)
                && a != b
            {
                out.moved_commits
                    .push(format!("{}: pinned {a}, registered at {b}", m.skill));
            }
        }
        let repo = skills[0].repo.clone();
        let source = crate::index::name_for_repo(&repo);
        let git_ref = first
            .clone()
            .or_else(|| skills.iter().find_map(|m| m.git_ref.clone()));
        let names: Vec<String> = skills.iter().map(|m| m.skill.clone()).collect();
        let mut row = ImportRow {
            scope: scope.into(),
            source: source.clone(),
            repo: key,
            commit: first,
            skills: names.clone(),
            failed: None,
        };
        if !args.dry_run {
            let scope = super::add::target_scope(ctx, place.project)?;
            let registered = Manifest::load(&scope.manifest)?.source(&source);
            let git_ref = if registered.is_some() { None } else { git_ref };
            let added = add(
                ctx,
                &AddArgs {
                    target: repo,
                    project: place.project,
                    git_ref,
                    skills: names,
                    prefer: Vec::new(),
                    yes: args.yes,
                },
                ask,
            );
            match added {
                Ok(r) => {
                    row.skills = r
                        .skills
                        .iter()
                        .map(|n| n.rsplit('/').next().unwrap_or(n).to_string())
                        .collect();
                }
                Err(e) => {
                    row.skills.clear();
                    row.failed = Some(match e.next {
                        Some(n) => format!("{}; {n}", e.message),
                        None => e.message,
                    });
                }
            }
        }
        out.rows.push(row);
    }
    Ok(())
}

fn map_skill(
    name: &str,
    old: &OldSkill,
    locked: Option<&OldEntry>,
) -> std::result::Result<Mapped, String> {
    let (repo, spec_path, spec_ref) = split_spec(&old.source)?;
    let path = locked
        .map(|l| l.path.clone())
        .filter(|p| !p.is_empty())
        .unwrap_or(spec_path);
    let Some(skill) = path.rsplit('/').next().filter(|s| !s.is_empty()) else {
        return Err("the skill is the repository root, which Roj does not register".into());
    };
    if skill != name {
        return Err(format!(
            "installed as {name} but the folder is {skill}; Roj names a skill by its folder, so register it with roj add {repo} --skill {skill}"
        ));
    }
    let commit = locked
        .map(|l| l.commit.clone())
        .filter(|c| crate::fetch::is_full_commit(c));
    Ok(Mapped {
        repo,
        skill: skill.to_string(),
        commit,
        git_ref: old.git_ref.clone().or(spec_ref),
    })
}

/// `github:owner/repo//path@ref`, `github.com/owner/repo//path@ref` or an `https://` address:
/// the repository as `add` takes it, the path inside it and the ref.
fn split_spec(spec: &str) -> std::result::Result<(String, String, Option<String>), String> {
    if spec == "." || spec.starts_with(".//") {
        return Err("a same-repository source has no address to register".into());
    }
    if spec.starts_with("file://") {
        return Err("a file:// source is a folder on one machine".into());
    }
    // `https://host/...` holds its own `//`, so the address is read after the scheme.
    let (scheme, rest) = match spec.split_once("://") {
        Some((s, r)) => (Some(s), r),
        None => (None, spec),
    };
    let (addr, path) = match rest.split_once("//") {
        Some((a, p)) => (a, Some(p)),
        None => (rest, None),
    };
    // The ref follows the last `@` of the path, or of the address when there is no path.
    let (addr, path, git_ref) = match path {
        Some(p) => match p.rsplit_once('@') {
            Some((p, r)) => (addr, p, Some(r.to_string())),
            None => (addr, p, None),
        },
        None => match addr.rsplit_once('@') {
            Some((a, r)) => (a, "", Some(r.to_string())),
            None => (addr, "", None),
        },
    };
    let github = addr
        .trim_start_matches("github:")
        .trim_start_matches("github.com/");
    let repo = match scheme {
        None => github.to_string(),
        Some(_) if addr.starts_with("github.com/") => github.trim_end_matches(".git").to_string(),
        Some(s) => format!("{s}://{addr}"),
    };
    Ok((repo, path.to_string(), git_ref))
}

/// The old skill and the start rule it left, named and never removed.
fn find_old(out: &mut ImportResult) {
    let Ok(home) = crate::host::home() else {
        return;
    };
    for dir in [".claude/skills", ".copilot/skills", ".agents/skills"] {
        let folder = home.join(dir).join("cali");
        if folder.join("SKILL.md").is_file() {
            out.old_skill.push(display(&folder));
        }
    }
    for file in [
        ".claude/CLAUDE.md",
        ".copilot/copilot-instructions.md",
        ".agents/AGENTS.md",
    ] {
        let path = home.join(file);
        if let Ok(Some(text)) = atomic_file::read_to_string_if_exists(&path)
            && text.contains("using-superpowers")
        {
            out.start_rule.push(display(&path));
        }
    }
}

impl Report for ImportResult {
    fn lines(&self) -> Vec<String> {
        let verb = if self.dry_run {
            "would import"
        } else {
            "imported"
        };
        let mut head = format!(
            "{verb}: {} skills from {} sources",
            self.registered, self.sources
        );
        if !self.unmapped_fields.is_empty() {
            let _ = write!(
                head,
                "  unmapped-fields[{}]: {}",
                self.unmapped_fields.len(),
                self.unmapped_fields.join(", ")
            );
        }
        let mut lines = vec![head];
        for r in &self.rows {
            let commit = r
                .commit
                .as_deref()
                .map_or("default branch", |c| &c[..c.len().min(7)]);
            lines.push(match &r.failed {
                Some(why) => format!("  {} ({})  left out: {why}", r.source, r.scope),
                None => format!(
                    "  {} ({})  {commit}  {}",
                    r.source,
                    r.scope,
                    r.skills.join(" ")
                ),
            });
        }
        for (label, list) in [
            ("unmapped-skills", &self.unmapped_skills),
            ("moved-commits", &self.moved_commits),
        ] {
            if !list.is_empty() {
                lines.push(format!("{label}[{}]:", list.len()));
                lines.extend(list.iter().map(|l| format!("  {l}")));
            }
        }
        lines.push(format!(
            "old-skill: {}  start-rule: {}",
            found(&self.old_skill),
            found(&self.start_rule)
        ));
        lines
    }

    fn next(&self) -> Option<String> {
        Some(
            if self.rows.iter().any(|r| r.failed.is_some()) {
                "roj doctor"
            } else {
                "roj setup"
            }
            .into(),
        )
    }

    fn exit(&self) -> u8 {
        u8::from(self.rows.iter().any(|r| r.failed.is_some()))
    }
}

fn found(list: &[String]) -> String {
    if list.is_empty() {
        "none".into()
    } else {
        format!("found {}", list.join(", "))
    }
}
