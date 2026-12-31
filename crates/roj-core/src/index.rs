//! The built-in index of known collections, and turning what a person typed into a source:
//! a short name, `owner/repo`, a Git address, a folder, or one skill of any of these.

use crate::again;
use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::fetch;
use crate::manifest::{Manifest, Source};
use crate::paths::{Scope, display};
use crate::registry::Ctx;
use crate::skill;
use crate::starter;
use std::path::Path;

/// A collection Roj knows by a short name. Only the name and the address live here;
/// the skills stay in their own repository under their own licence (PRD REG-9).
pub(crate) struct Known {
    pub name: &'static str,
    pub repo: &'static str,
    /// What the collection holds, in Roj's own words, for `roj search --known`.
    pub about: &'static str,
}

impl Known {
    /// Whether a registered source is this collection, under this name or another.
    pub(crate) fn is(&self, source: &Source) -> bool {
        source.name == self.name || same_repo(&source.repo, self.repo)
    }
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
        name: "roj",
        repo: "rojcarranza/skills",
        about: "Roj's own collection, which every install brings: planning, proving, explaining and testing code",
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
/// A repository that is registered keeps the name it has, however it is typed here, because a
/// second name would list each of its skills twice.
pub(crate) fn parse_target(ctx: &Ctx, raw: &str) -> Result<Target> {
    keep_name(typed(ctx, raw)?, &held_by(&ctx.scopes()))
}

/// The same once `scope` no longer has the repository.
pub(crate) fn parse_target_without(ctx: &Ctx, raw: &str, scope: &Scope) -> Result<Target> {
    let others: Vec<Scope> = ctx
        .scopes()
        .into_iter()
        .filter(|s| s.id != scope.id)
        .collect();
    keep_name(typed(ctx, raw)?, &held_by(&others))
}

/// The source `manifest` has for the known collection `short`, under whatever name.
pub(crate) fn registered(manifest: &Manifest, short: &str) -> Option<Source> {
    let known = known(short)?;
    manifest
        .sources()
        .into_iter()
        .find(|s| same_repo(&s.repo, known.repo))
}

/// Whether a saved address is that of Roj's own collection, whatever name it has here.
pub(crate) fn is_own(repo: &str) -> bool {
    known(starter::OWN).is_some_and(|k| same_repo(repo, k.repo))
}

fn known(short: &str) -> Option<&'static Known> {
    INDEX.iter().find(|k| k.name == short)
}

/// Each scope's sources; a manifest that cannot be read has none here, and the command that
/// needs it says why.
fn held_by(scopes: &[Scope]) -> Vec<Vec<Source>> {
    scopes
        .iter()
        .filter_map(|s| Some(Manifest::load(&s.manifest).ok()?.sources()))
        .collect()
}

/// Gives the target the name its repository has in every scope that holds it, the name as typed
/// first. Which scope the caller writes to is not known here, so two scopes with no name in
/// common are refused: either name would be a second one in one of them.
fn keep_name(mut target: Target, scopes: &[Vec<Source>]) -> Result<Target> {
    let held: Vec<Vec<&Source>> = scopes
        .iter()
        .map(|sources| {
            sources
                .iter()
                .filter(|s| same_repo(&s.repo, &target.repo))
                .collect()
        })
        .filter(|same: &Vec<&Source>| !same.is_empty())
        .collect();
    let Some(first) = held.first() else {
        return Ok(target);
    };
    let everywhere = |name: &str| held.iter().all(|h| h.iter().any(|s| s.name == name));
    let name = std::iter::once(target.name.as_str())
        .chain(first.iter().map(|s| s.name.as_str()))
        .find(|n| everywhere(n))
        .map(str::to_string);
    let Some(name) = name else {
        let project = &first[0].name;
        let machine = held.last().map_or(project, |h| &h[0].name);
        return Err(Error::new(
            Kind::Conflict,
            format!(
                "{} is {project} in this project and {machine} on this computer, so its name is not clear",
                target.repo
            ),
        )
        .next(format!(
            "outside this project, run it again for the computer's copy; or roj remove {} --scope project, then roj add {} --project",
            again::word(project),
            again::word(&target.repo)
        )));
    };
    target.name = name;
    // The address as it is registered, or the same repository would look like another one.
    let mut spelled = held
        .iter()
        .flatten()
        .filter(|s| s.name == target.name)
        .map(|s| &s.repo);
    if !spelled.clone().any(|r| *r == target.repo)
        && let Some(repo) = spelled.next()
    {
        target.repo.clone_from(repo);
    }
    Ok(target)
}

/// Whether two saved addresses are one repository. GitHub's forms are read as one, whatever
/// the letter case; any other address is only itself, since another server may tell them apart.
fn same_repo(a: &str, b: &str) -> bool {
    a == b || on_github(a).is_some_and(|a| on_github(b) == Some(a))
}

/// `owner/repo` in lower case for an address on GitHub. Only over https or ssh: a cloned project's
/// `roj.toml` can write any address, and one that is not encrypted, taken for the same repository,
/// would become the computer's own address for it.
fn on_github(repo: &str) -> Option<String> {
    let (url, local) = fetch::address(repo);
    if local {
        return None;
    }
    let rest = match url.split_once("://") {
        Some((scheme, rest)) if matches!(scheme.to_lowercase().as_str(), "https" | "ssh") => rest,
        Some(_) => return None,
        None => url.as_str(),
    };
    let (host, path) = rest.split_once(['/', ':'])?;
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    Some(path.to_lowercase())
}

/// Reads what was typed, before any registered name is looked up for its repository.
fn typed(ctx: &Ctx, raw: &str) -> Result<Target> {
    // Before the folders: `roj starter` and the commands Roj prints use these names in whatever
    // folder they run, and a folder of that name there must not be fetched in place of the
    // collection. `./name` is the folder.
    if let Some(k) = known(raw) {
        return Ok(Target {
            name: k.name.into(),
            repo: k.repo.into(),
            local: false,
            skill: None,
        });
    }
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
    if let Some(k) = known(name) {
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
    if let Some(k) = INDEX.iter().find(|k| same_repo(k.repo, repo)) {
        return k.name.to_string();
    }
    repo.trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit(['/', ':'])
        .next()
        .unwrap_or(repo)
        .to_string()
}

#[cfg(test)]
mod tests {
    //! Intent: issue #224, "One repository should keep the one name it has on a computer": in
    //! every registry that holds a repository, `roj add` of it names it as that registry does,
    //! however it is typed, or refuses. A bounded check: this computer and a project each with
    //! every set of three names for the repository, in four spellings of its address.
    //! Layer: unit, because the answer is a function of the registered lines.
    use super::*;

    const SPELLED: [&str; 4] = [
        "rojcarranza/skills",
        "RojCarranza/Skills",
        "https://github.com/rojcarranza/skills.git",
        "git@github.com:rojcarranza/skills.git",
    ];

    fn source(name: &str, repo: &str) -> Source {
        Source {
            name: name.into(),
            repo: repo.into(),
            git_ref: None,
            skills: vec!["*".into()],
            follow: false,
        }
    }

    #[test]
    fn a_registered_repository_keeps_its_name_however_it_is_typed() {
        const NAMES: [&str; 3] = ["roj", "skills", "mine"];
        // Bit `i` of `set` says whether the scope has the repository as `NAMES[i]`.
        let names = |set: usize| (0..3).filter(move |i| set >> i & 1 == 1).map(|i| NAMES[i]);
        let mut cases = 0;
        for (machine, project) in (0..8).flat_map(|m| (0..8).map(move |p| (m, p))) {
            for (at_machine, at_project) in SPELLED.iter().flat_map(|m| SPELLED.map(|p| (*m, p))) {
                let scope = |set, repo| -> Vec<Source> {
                    std::iter::once(source("another", "rojcarranza/roj"))
                        .chain(names(set).map(|n| source(n, repo)))
                        .collect()
                };
                let scopes = [scope(project, at_project), scope(machine, at_machine)];
                let holders: Vec<usize> =
                    [machine, project].into_iter().filter(|s| *s > 0).collect();
                let shared = holders.iter().fold(7, |all, s| all & s);
                for typed in SPELLED {
                    for name in ["roj", "skills"] {
                        cases += 1;
                        let case = format!(
                            "{typed} as {name}, computer {machine:03b} {at_machine}, project {project:03b} {at_project}"
                        );
                        let target = Target {
                            name: name.into(),
                            repo: typed.into(),
                            local: false,
                            skill: None,
                        };
                        let kept = keep_name(target, &scopes);
                        if holders.is_empty() {
                            let kept = kept.unwrap();
                            assert_eq!(
                                (kept.name.as_str(), kept.repo.as_str()),
                                (name, typed),
                                "{case}"
                            );
                        } else if shared == 0 {
                            assert_eq!(kept.unwrap_err().kind, Kind::Conflict, "{case}");
                        } else {
                            let kept = kept.unwrap();
                            assert!(
                                names(shared).any(|n| n == kept.name),
                                "{case}: {}",
                                kept.name
                            );
                            let written = (machine > 0 && kept.repo == at_machine)
                                || (project > 0 && kept.repo == at_project);
                            assert!(written, "{case}: {}", kept.repo);
                        }
                    }
                }
            }
        }
        assert_eq!(cases, 8 * 8 * 16 * 8);
    }

    #[test]
    fn another_repository_is_not_taken_for_the_registered_one() {
        for other in [
            "rojcarranza/skill",
            "someone/skills",
            "https://gitlab.com/rojcarranza/skills",
            "https://github.com.example.org/rojcarranza/skills",
            "https://example.org/github.com/rojcarranza/skills",
            "/github.com/rojcarranza/skills",
            "http://github.com/rojcarranza/skills",
            "git://github.com/rojcarranza/skills",
        ] {
            assert!(!same_repo(other, "rojcarranza/skills"), "{other}");
        }
        // Another server may keep two repositories whose addresses differ in letter case.
        assert!(!same_repo(
            "https://git.example.org/a/B",
            "https://git.example.org/a/b"
        ));
    }
}
