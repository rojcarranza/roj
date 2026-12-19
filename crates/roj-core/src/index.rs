//! The built-in index of known collections, and turning what a person typed into a source:
//! a short name, `owner/repo`, a Git address, a folder, or one skill of any of these.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::manifest::Manifest;
use crate::paths::display;
use crate::registry::Ctx;
use crate::skill;
use std::path::Path;

/// A collection Roj knows by a short name. Only the name and the address live here;
/// the skills stay in their own repository under their own licence (PRD REG-9).
pub(crate) struct Known {
    pub name: &'static str,
    pub repo: &'static str,
    /// What the collection holds, in Roj's own words, for `roj search --known`.
    pub about: &'static str,
}

pub(crate) const INDEX: &[Known] = &[
    Known {
        name: "superpowers",
        repo: "obra/superpowers",
        about: "brainstorming, plans, tests first, systematic debugging, code review and subagent workflows",
    },
    Known {
        name: "addy",
        repo: "addyosmani/agent-skills",
        about: "engineering skills: specs, tests first, code review and quality, documents and decision records, git workflow",
    },
    Known {
        name: "matt",
        repo: "mattpocock/skills",
        about: "short skills: interview until the plan is clear, tests first, research, handoff and retro",
    },
    Known {
        name: "kun",
        repo: "kunchenguid/kun",
        about: "Kun Chen's opinions, tools and working method for a second opinion",
    },
    Known {
        name: "ponytail",
        repo: "DietrichGebert/ponytail",
        about: "one-pass code review with concrete cases, audit and debt skills",
    },
    Known {
        name: "anthropic",
        repo: "anthropics/skills",
        about: "example skills: writing skills, documents, spreadsheets, slides and design",
    },
    Known {
        name: "awesome-copilot",
        repo: "github/awesome-copilot",
        about: "community instructions, prompts and skills for GitHub Copilot",
    },
];

/// What a command was asked to fetch.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    /// The source name skills are registered under.
    pub name: String,
    /// The manifest's `repo` value: `owner/repo`, a Git address or a folder.
    pub repo: String,
    pub local: bool,
    /// One skill of the source, when the target named one.
    pub skill: Option<String>,
}

/// Reads a short name, `owner/repo`, a Git address, a folder, `<source>/<skill>` or
/// `owner/repo/skill`. A short name is a known collection or a source already registered.
pub(crate) fn parse_target(ctx: &Ctx, raw: &str) -> Result<Target> {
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
                name: (*short).to_string(),
                repo,
                local: false,
                skill: None,
            })
        }
        [a, b] => {
            if let Some(repo) = repo_of_short(ctx, a) {
                skill::ensure_clean_name(b)?;
                Ok(Target {
                    name: (*a).to_string(),
                    repo,
                    local: false,
                    skill: Some((*b).to_string()),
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
            skill::ensure_clean_name(c)?;
            let repo = format!("{a}/{b}");
            Ok(Target {
                name: name_for_repo(&repo),
                repo,
                local: false,
                skill: Some((*c).to_string()),
            })
        }
        _ => Err(usage()),
    }
}

/// The index's short names and the sources registered in any scope, sorted.
pub(crate) fn known_names(ctx: &Ctx) -> Vec<String> {
    let mut names: Vec<String> = INDEX.iter().map(|k| k.name.to_string()).collect();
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
    if let Some(k) = INDEX.iter().find(|k| k.name == name) {
        return Some(k.repo.to_string());
    }
    ctx.scopes().iter().find_map(|s| {
        Manifest::load(&s.manifest)
            .ok()?
            .source(name)
            .map(|src| src.repo)
    })
}

/// The index's short name for a repository, else the repository's last path segment.
pub(crate) fn name_for_repo(repo: &str) -> String {
    if let Some(k) = INDEX.iter().find(|k| k.repo.eq_ignore_ascii_case(repo)) {
        return k.name.to_string();
    }
    repo.trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit(['/', ':'])
        .next()
        .unwrap_or(repo)
        .to_string()
}
