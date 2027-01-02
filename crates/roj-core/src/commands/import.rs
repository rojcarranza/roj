//! `roj import --from-old`: register the skills of the old tool's manifest and lock at the
//! commits the lock pins (tech spec, `roj import`; PRD MIG-1).

use super::add::{AddArgs, add};
use crate::ask::Ask;
use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::host::{self, Folders};
use crate::lock::Lock;
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::registry::{Ctx, short};
use crate::view::{Cell, Mark, Row, View, plural};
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
    /// The commit the source is registered at, or with `--dry-run` would be; none when the
    /// old lock pinned none and the source follows its branch.
    pub commit: Option<String>,
    /// Every skill of the source that is registered after the run.
    pub skills: Vec<String>,
    /// How many of those were registered before this run.
    pub already: usize,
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
    /// The old `sources:` repositories, each with the command that registers it.
    pub old_sources: Vec<String>,
    /// A manifest whose lock was not found, so its skills follow their refs' heads.
    pub no_lock: Vec<String>,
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
        old_sources: Vec::new(),
        no_lock: Vec::new(),
        old_skill: Vec::new(),
        start_rule: Vec::new(),
    };
    let mut fields = BTreeSet::new();
    for place in &places {
        import_one(ctx, place, args, ask, &mut out, &mut fields)?;
    }
    out.unmapped_fields = fields.into_iter().collect();
    out.sources = out.rows.len();
    out.registered = out
        .rows
        .iter()
        .filter(|r| r.failed.is_none())
        .map(|r| r.skills.len() - r.already)
        .sum();
    if let Ok(home) = host::home() {
        find_old(&Folders::new(home, |name| std::env::var_os(name)), &mut out);
    }
    Ok(out)
}

/// A manifest and its lock. The old tool keeps the lock beside the real file, so a symlinked
/// manifest (its setups linked `cali.yaml` into a skills repository) is followed first.
fn place(yaml: &Path, project: bool) -> Where {
    let real = atomic_file::canonicalize(yaml).unwrap_or_else(|_| yaml.to_path_buf());
    let lock = real.with_file_name("cali.lock");
    Where {
        yaml: real,
        lock,
        project,
    }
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
        let found = place(&yaml, false);
        let project = ctx.has_project_root() && found.yaml.parent() == Some(&ctx.project_root());
        return Ok(vec![Where { project, ..found }]);
    }
    let mut found = Vec::new();
    // `CALI_MANIFEST` is the old tool's own way to name the machine's manifest file.
    let named = std::env::var_os("CALI_MANIFEST")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let global = named.filter(|f| f.is_file()).or_else(|| {
        old_config_dir()
            .map(|d| d.join("cali.yaml"))
            .filter(|f| f.is_file())
    });
    if let Some(yaml) = global {
        found.push(place(&yaml, false));
    }
    let root = ctx.project_root();
    if ctx.has_project_root() && root.join("cali.yaml").is_file() {
        found.push(place(&root.join("cali.yaml"), true));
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
    let lock: OldLock = if let Some(t) = atomic_file::read_to_string_if_exists(&place.lock)? {
        serde_json::from_str(&t)
            .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(&place.lock))))?
    } else {
        if !manifest.skills.is_empty() {
            out.no_lock.push(format!(
                "{}: not found, so these skills register at the head of their refs",
                display(&place.lock)
            ));
        }
        OldLock::default()
    };
    if !manifest.targets.is_empty() {
        fields.insert("targets".into());
    }
    for spec in &manifest.sources {
        let repo = split_spec(spec).map_or_else(|_| spec.clone(), |(r, _, _)| r);
        out.old_sources.push(format!("roj add {repo}"));
    }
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
    if !args.dry_run {
        ctx.progress.expect(groups.len());
    }
    for (key, skills) in groups {
        let row = register_group(ctx, place, args, ask, &key, &skills)?;
        if row.failed.is_none()
            && let Some(at) = &row.commit
        {
            for m in &skills {
                if let Some(p) = m.commit.as_ref().filter(|p| *p != at) {
                    out.moved_commits
                        .push(format!("{}: pinned {p}, registered at {at}", m.skill));
                }
            }
        }
        out.rows.push(row);
    }
    Ok(())
}

/// Registers the skills of one repository as one source, at the first pinned commit.
fn register_group(
    ctx: &Ctx,
    place: &Where,
    args: &ImportArgs,
    ask: &mut dyn Ask,
    key: &str,
    skills: &[Mapped],
) -> Result<ImportRow> {
    let scope = if place.project { "project" } else { "machine" };
    let pinned = skills.iter().find_map(|m| m.commit.clone());
    let repo = skills[0].repo.clone();
    // An address that `add` refuses too: its reason goes on the row there.
    let source = crate::index::parse_target(ctx, &repo)
        .map_or_else(|_| crate::index::name_for_repo(&repo), |t| t.name);
    let git_ref = skills.iter().find_map(|m| m.git_ref.clone());
    let names: Vec<String> = skills.iter().map(|m| m.skill.clone()).collect();
    let scope_files = super::add::target_scope(ctx, place.project)?;
    let registered = Manifest::load(&scope_files.manifest)?.source(&source);
    // A source registered before keeps the commit its lock line holds.
    let held = registered.as_ref().and_then(|_| {
        Lock::load(&scope_files.lock)
            .ok()?
            .entries
            .iter()
            .find(|e| e.source() == source)
            .map(|e| e.commit.clone())
    });
    let mut row = ImportRow {
        scope: scope.into(),
        source: source.clone(),
        repo: key.to_string(),
        commit: held.or_else(|| pinned.clone()),
        skills: names.clone(),
        already: names
            .iter()
            .filter(|n| registered.as_ref().is_some_and(|r| r.covers(n)))
            .count(),
        failed: None,
    };
    if !args.dry_run {
        let added = add(
            ctx,
            &AddArgs {
                target: repo,
                project: place.project,
                git_ref: registered.is_none().then_some(git_ref).flatten(),
                pin: registered.is_none().then(|| pinned.clone()).flatten(),
                skills: names.clone(),
                prefer: Vec::new(),
                yes: args.yes,
                follow: None,
                adopt: None,
            },
            ask,
        );
        match added {
            Ok(r) => {
                row.commit = Some(r.commit);
                row.already = names.len() - r.registered;
            }
            Err(e) => {
                row.skills.clear();
                row.already = 0;
                row.failed = Some(match e.next {
                    Some(n) => format!("{}; {n}", e.message),
                    None => e.message,
                });
            }
        }
    }
    Ok(row)
}

fn map_skill(
    name: &str,
    old: &OldSkill,
    locked: Option<&OldEntry>,
) -> std::result::Result<Mapped, String> {
    let (repo, spec_path, spec_ref) = split_spec(&old.source)?;
    if repo.eq_ignore_ascii_case("rojcarranza/cali") {
        return Err(
            "the old tool's own skill; /roj replaces it, so Roj does not register it".into(),
        );
    }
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

/// The folders an app reads its skills from and, beside those, the person's own instructions.
const READ: [(&str, &str); 4] = [
    (".claude", "CLAUDE.md"),
    (".copilot", "copilot-instructions.md"),
    (".agents", "AGENTS.md"),
    (".gemini", "GEMINI.md"),
];

/// The old skill and the start rule it left, named and never removed. The old tool wrote to the
/// usual folders only, so a folder that a variable moved is looked in beside them (ADR-0062).
fn find_old(folders: &Folders, out: &mut ImportResult) {
    let places: Vec<(PathBuf, &str)> = READ
        .iter()
        .flat_map(|(usual, file)| folders.each(usual).map(move |(at, _)| (at, *file)))
        .collect();
    let skills = places.iter().map(|(at, _)| at.join("skills")).collect();
    for dir in folders.with_moved_skills(skills) {
        let folder = dir.join("cali");
        if crate::skill::holds_skill(&folder) {
            out.old_skill.push(display(&folder));
        }
    }
    for (at, file) in places {
        let path = at.join(file);
        if let Ok(Some(text)) = atomic_file::read_to_string_if_exists(&path)
            && text.contains("using-superpowers")
        {
            out.start_rule.push(display(&path));
        }
    }
}

impl ImportResult {
    /// The one answer line: nothing to do, nothing imported, or the count with what was left out.
    fn answer(&self, v: &mut View) {
        let left_out = self.rows.iter().filter(|r| r.failed.is_some()).count();
        let verb = if self.dry_run {
            "Would import"
        } else {
            "Imported"
        };
        let sources = self.rows.len() - left_out;
        let left = format!(
            "{left_out} {} left out",
            plural(left_out, "source was", "sources were")
        );
        if self.registered == 0 && left_out == 0 {
            v.answer(
                Mark::Nothing,
                format!(
                    "Every skill is already registered; {}",
                    if self.dry_run {
                        "nothing would change"
                    } else {
                        "nothing changed"
                    }
                ),
            );
        } else if self.registered == 0 {
            v.answer(
                Mark::Attention,
                format!(
                    "No skill {}; {left}",
                    if self.dry_run {
                        "would be imported"
                    } else {
                        "was imported"
                    }
                ),
            );
        } else {
            v.answer(
                if left_out > 0 {
                    Mark::Attention
                } else {
                    Mark::Ok
                },
                format!(
                    "{verb} {} {} from {sources} {}{}",
                    self.registered,
                    plural(self.registered, "skill", "skills"),
                    plural(sources, "source", "sources"),
                    if left_out > 0 {
                        format!("; {left}")
                    } else {
                        String::new()
                    }
                ),
            );
        }
    }
}

impl Report for ImportResult {
    fn view(&self, v: &mut View) {
        self.answer(v);
        v.table(
            self.rows
                .iter()
                .map(|r| {
                    let name = if r.scope == "machine" {
                        Cell::name(r.source.clone())
                    } else {
                        Cell::name_noted(r.source.clone(), &r.scope)
                    };
                    match &r.failed {
                        Some(why) => {
                            Row::new(vec![name, Cell::dim("left out")]).detail(vec![why.clone()])
                        }
                        None => Row::new(vec![
                            name,
                            Cell::dim(
                                r.commit
                                    .as_deref()
                                    .map_or("default branch".to_string(), |c| short(c).to_string()),
                            ),
                            Cell::dim(if r.already > 0 {
                                format!(
                                    "{} new, {} already",
                                    r.skills.len() - r.already.min(r.skills.len()),
                                    r.already
                                )
                            } else {
                                format!("{} new", r.skills.len())
                            }),
                        ]),
                    }
                })
                .collect(),
        );
        for (title, list) in [
            ("Fields Roj has no use for", &self.unmapped_fields),
            ("Skills Roj cannot register", &self.unmapped_skills),
            (
                "Registered at another commit than the old lock",
                &self.moved_commits,
            ),
            ("Old sources; register each with roj add", &self.old_sources),
            ("No lock found; these follow their branch", &self.no_lock),
            ("Old skill, left in place", &self.old_skill),
            ("Old start rule, left in place", &self.start_rule),
        ] {
            v.section(title).table(
                list.iter()
                    .map(|l| Row::new(vec![Cell::name(l.clone())]))
                    .collect(),
            );
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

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
                    "  {} ({})  {commit}  {} already  {}",
                    r.source,
                    r.scope,
                    r.already,
                    r.skills.join(" ")
                ),
            });
        }
        for (label, list) in [
            ("sources", &self.old_sources),
            ("no-lock-found", &self.no_lock),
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

#[cfg(test)]
mod tests {
    //! Intent: the review's finding that a re-run import said "Imported 0 skills" with a check
    //! mark; the tech spec gives `·` for nothing to do. Layer: unit, the view is a pure function
    //! of the result.
    use super::*;
    use crate::output::Output;

    fn result_of(registered: usize, rows: Vec<ImportRow>) -> ImportResult {
        ImportResult {
            dry_run: false,
            registered,
            sources: rows.len(),
            rows,
            unmapped_fields: Vec::new(),
            unmapped_skills: Vec::new(),
            moved_commits: Vec::new(),
            old_sources: Vec::new(),
            no_lock: Vec::new(),
            old_skill: Vec::new(),
            start_rule: Vec::new(),
        }
    }

    fn view_text(registered: usize, failed: Option<&str>) -> String {
        let row = |source: &str, failed: Option<&str>| ImportRow {
            scope: "machine".into(),
            source: source.into(),
            repo: format!("owner/{source}"),
            commit: Some("522986dabe61efd8bee711a6ffe30df679cf6195".into()),
            skills: vec!["a".into(), "b".into()],
            already: if registered == 0 { 2 } else { 0 },
            failed: failed.map(str::to_string),
        };
        let mut rows = vec![row("superpowers", None)];
        if failed.is_some() {
            rows.push(row("matt", failed));
        }
        let result = result_of(registered, rows);
        let out = Output::of(&result).unwrap();
        crate::view::plain(&out.text_lines(80))
    }

    fn first_line(registered: usize, failed: Option<&str>) -> String {
        view_text(registered, failed)
            .lines()
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn a_rerun_that_registered_nothing_is_a_dot_not_a_check() {
        assert_eq!(
            first_line(0, None),
            "· Every skill is already registered; nothing changed"
        );
    }

    #[test]
    fn a_left_out_source_is_named_and_not_counted_as_imported() {
        assert_eq!(
            first_line(0, Some("no network")),
            "! No skill was imported; 1 source was left out"
        );
        assert_eq!(
            first_line(2, Some("no network")),
            "! Imported 2 skills from 1 source; 1 source was left out"
        );
        assert!(
            view_text(2, Some("no network")).contains(
                "\n  superpowers  522986d   2 new\n  matt         left out\n      no network\n"
            ),
            "{}",
            view_text(2, Some("no network"))
        );
    }

    /// Source: the issue "roj import misses the old skill and start rule where a variable moved an
    /// app's folder", and ADR-0061: two names of one folder count once.
    #[test]
    fn each_folder_an_app_reads_is_looked_in_once() {
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join("home");
        let moved = base.path().join("moved");
        for folder in [
            "home/.claude/skills",
            "home/.copilot/skills",
            "home/.agents/skills",
            "home/.gemini/skills",
            "moved/skills",
            "moved/.agents/skills",
            "moved/.gemini/skills",
        ] {
            let skill = base.path().join(folder).join("cali");
            std::fs::create_dir_all(&skill).unwrap();
            atomic_file::write(skill.join("SKILL.md"), "the old tool").unwrap();
        }
        for file in [
            "home/.claude/CLAUDE.md",
            "home/.copilot/copilot-instructions.md",
            "home/.agents/AGENTS.md",
            "home/.gemini/GEMINI.md",
            "moved/CLAUDE.md",
            "moved/copilot-instructions.md",
            "moved/.gemini/GEMINI.md",
        ] {
            atomic_file::write(base.path().join(file), "start with using-superpowers").unwrap();
        }
        let found = |variable: &str, value: &Path| {
            let folders = Folders::new(home.clone(), |name| {
                (name == variable).then(|| value.into())
            });
            let mut out = result_of(0, Vec::new());
            find_old(&folders, &mut out);
            let below = |paths: Vec<String>| -> BTreeSet<String> {
                let count = paths.len();
                let base = format!("{}/", display(base.path()));
                let named: BTreeSet<String> =
                    paths.iter().map(|p| p.replacen(&base, "", 1)).collect();
                assert_eq!(named.len(), count, "{paths:?}");
                named
            };
            (below(out.old_skill), below(out.start_rule))
        };
        let (usual_skills, usual_rules) = found("", &moved);
        assert_eq!((usual_skills.len(), usual_rules.len()), (4, 4));
        for (variable, skills, rule) in [
            (
                "CLAUDE_CONFIG_DIR",
                &["moved/skills/cali"][..],
                "moved/CLAUDE.md",
            ),
            (
                "COPILOT_HOME",
                &["moved/skills/cali"],
                "moved/copilot-instructions.md",
            ),
            (
                "GEMINI_CLI_HOME",
                &["moved/.agents/skills/cali", "moved/.gemini/skills/cali"],
                "moved/.gemini/GEMINI.md",
            ),
        ] {
            let (found_skills, found_rules) = found(variable, &moved);
            let more: Vec<&String> = found_skills.difference(&usual_skills).collect();
            assert_eq!(more, skills, "{variable}");
            let more: Vec<&String> = found_rules.difference(&usual_rules).collect();
            assert_eq!(more, [rule], "{variable}");
            assert!(found_skills.is_superset(&usual_skills), "{variable}");
            assert!(found_rules.is_superset(&usual_rules), "{variable}");
        }
        #[cfg(unix)]
        {
            let link = base.path().join("link");
            std::os::unix::fs::symlink(home.join(".copilot"), &link).unwrap();
            let usual = (usual_skills, usual_rules);
            assert_eq!(found("COPILOT_HOME", &link), usual);
        }
    }
}
