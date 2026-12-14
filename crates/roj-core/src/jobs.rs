//! Jobs and what names a skill (architecture, jobs and preferences; conflicts).
//!
//! A job is a role such as `tdd`. A `[prefer]` line names the skill that does it. Until a
//! line does, the skills that share a name, such as `superpowers/test-driven-development`
//! and `addy/test-driven-development`, are the candidates for the job of that name: Roj
//! reads no skill's meaning, so a shared name is the overlap a program can see.

use crate::atomic_file;
use crate::error::Result;
use crate::manifest::{Manifest, PreferLine};
use crate::paths::display;
use crate::registry::{Ctx, SkillInfo};
use std::path::{Path, PathBuf};

/// A preference line with the file that holds it.
#[derive(Debug, Clone)]
pub(crate) struct Preference {
    pub line: PreferLine,
    pub file: PathBuf,
}

/// The profile whose `[profiles.<name>.prefer]` applies: the one this command runs as.
pub(crate) fn current_profile(ctx: &Ctx) -> Option<String> {
    crate::profile::current(ctx).ok()
}

/// Every preference line that applies here, in the order that decides a job: the project's
/// file before the machine's, and in each the current profile's table before `[prefer]`.
/// Another profile's table does not apply on this machine and is left out.
pub(crate) fn preferences(ctx: &Ctx) -> Result<Vec<Preference>> {
    let profile = current_profile(ctx).map(|p| format!("[profiles.{p}.prefer]"));
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        let manifest = Manifest::load(&scope.manifest)?;
        let lines = manifest.preferences();
        let mut ordered: Vec<&PreferLine> = lines
            .iter()
            .filter(|l| Some(&l.table) == profile.as_ref())
            .collect();
        ordered.extend(lines.iter().filter(|l| l.table == "[prefer]"));
        out.extend(ordered.into_iter().map(|line| Preference {
            line: line.clone(),
            file: scope.manifest.clone(),
        }));
    }
    Ok(out)
}

/// The skill that does `job` here, from the first line that names the job.
pub(crate) fn preferred<'a>(prefs: &'a [Preference], job: &str) -> Option<&'a Preference> {
    prefs.iter().find(|p| p.line.job == job)
}

/// The job a skill fills: the job a preference line gives it, else its own name.
pub(crate) fn job_of(prefs: &[Preference], name: &str) -> String {
    prefs.iter().find(|p| p.line.skill == name).map_or_else(
        || name.rsplit('/').next().unwrap_or(name).to_string(),
        |p| p.line.job.clone(),
    )
}

/// A job that more than one registered skill can do.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    pub name: String,
    /// The candidates' names, sorted, each once.
    pub candidates: Vec<String>,
    pub preferred: Option<String>,
}

/// Jobs with two or more candidates among the registered skills.
pub(crate) fn shared_jobs(skills: &[SkillInfo], prefs: &[Preference]) -> Vec<Job> {
    let mut by_name: std::collections::BTreeMap<&str, Vec<String>> =
        std::collections::BTreeMap::new();
    for s in skills {
        by_name.entry(&s.skill).or_default().push(s.name.clone());
    }
    by_name
        .into_iter()
        .filter_map(|(skill, mut names)| {
            names.sort();
            names.dedup();
            (names.len() > 1).then(|| {
                // A preference may name one of them under a job of its own name.
                let job = names
                    .iter()
                    .find_map(|n| prefs.iter().find(|p| &p.line.skill == n))
                    .map_or_else(|| skill.to_string(), |p| p.line.job.clone());
                Job {
                    preferred: preferred(prefs, &job).map(|p| p.line.skill.clone()),
                    name: job,
                    candidates: names,
                }
            })
        })
        .collect()
}

/// A file that names a skill, so removing the skill would leave it pointing at nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedBy {
    pub file: String,
    /// `[prefer] tdd`, or `playbook bug`.
    pub what: String,
}

impl NamedBy {
    pub(crate) fn describe(&self) -> String {
        format!("{} ({})", self.file, self.what)
    }
}

/// Every preference line, of any profile, and every playbook that names `name`. Every
/// profile counts here: a removal on this machine must not break another profile's pick.
pub(crate) fn named_by(ctx: &Ctx, name: &str) -> Result<Vec<NamedBy>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        let manifest = Manifest::load(&scope.manifest)?;
        for line in manifest.preferences() {
            if line.skill == name {
                out.push(NamedBy {
                    file: display(&scope.manifest),
                    what: format!("{} {}", line.table, line.job),
                });
            }
        }
    }
    for file in playbook_files(ctx) {
        let Ok(text) = atomic_file::read_to_string(&file) else {
            continue;
        };
        let Ok(value) = text.parse::<toml::Table>() else {
            continue;
        };
        if names_skill(&toml::Value::Table(value.clone()), name) {
            let title = value
                .get("name")
                .and_then(toml::Value::as_str)
                .map_or_else(|| stem(&file), str::to_string);
            out.push(NamedBy {
                file: display(&file),
                what: format!("playbook {title}"),
            });
        }
    }
    Ok(out)
}

/// The folders of the person's playbooks, the config folder's first so a project's own
/// playbook of the same name wins.
pub(crate) fn playbook_dirs(ctx: &Ctx) -> Vec<PathBuf> {
    let mut dirs = vec![ctx.dirs.config.join("playbooks")];
    if let Some(project) = ctx.project(false) {
        dirs.extend(project.manifest.parent().map(|r| r.join("playbooks")));
    }
    dirs
}

/// The person's playbooks: `playbooks/*.toml` in the config folder and in the project.
fn playbook_files(ctx: &Ctx) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = playbook_dirs(ctx)
        .iter()
        .filter_map(|d| atomic_file::read_dir(d).ok())
        .flat_map(|entries| entries.filter_map(std::result::Result::ok))
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    files
}

/// Whether any text value in the playbook is the skill's name. A playbook's steps name
/// jobs, and a person may write a skill's own name in one.
fn names_skill(value: &toml::Value, name: &str) -> bool {
    match value {
        toml::Value::String(s) => s == name,
        toml::Value::Array(items) => items.iter().any(|v| names_skill(v, name)),
        toml::Value::Table(t) => t.values().any(|v| names_skill(v, name)),
        _ => false,
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}
