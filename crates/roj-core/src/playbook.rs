//! Playbooks: named chains of jobs (tech spec, chapter 4). Six are built in and a person's
//! own, in a `playbooks` folder of the config folder or a project, replace one of the same name.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::jobs;
use crate::paths::display;
use crate::registry::Ctx;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Step {
    pub job: String,
    #[serde(default)]
    pub crew: bool,
    pub gate: Option<String>,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Playbook {
    pub name: String,
    pub when: String,
    #[serde(default)]
    pub steps: Vec<Step>,
}

const BUILT_IN: [&str; 6] = [
    include_str!("../embedded/playbooks/idea.toml"),
    include_str!("../embedded/playbooks/feature.toml"),
    include_str!("../embedded/playbooks/bug.toml"),
    include_str!("../embedded/playbooks/refactor.toml"),
    include_str!("../embedded/playbooks/review.toml"),
    include_str!("../embedded/playbooks/feedback.toml"),
];

pub(crate) fn built_in() -> Result<Vec<Playbook>> {
    BUILT_IN
        .iter()
        .map(|text| {
            toml::from_str(text)
                .map_err(|e| Error::new(Kind::Internal, format!("built-in playbook: {e}")))
        })
        .collect()
}

/// Every playbook this command sees, a person's own replacing a built-in of the same name.
pub(crate) fn all(ctx: &Ctx) -> Result<Vec<Playbook>> {
    let mut out = built_in()?;
    for dir in jobs::playbook_dirs(ctx) {
        let Ok(entries) = atomic_file::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<_> = entries
            .filter_map(std::result::Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for file in files {
            let text = atomic_file::read_to_string(&file)?;
            let book: Playbook = toml::from_str(&text)
                .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(&file))))?;
            match out.iter_mut().find(|b| b.name == book.name) {
                Some(slot) => *slot = book,
                None => out.push(book),
            }
        }
    }
    Ok(out)
}

/// The words that say what a job is, for a job no preference names while the starter pack's
/// skill for it is not registered. Roj reads no skill's meaning, so it matches these against
/// the registered skills' text; a `[prefer]` line replaces the guess.
pub(crate) fn job_words(job: &str) -> String {
    match job {
        "brainstorm" => "brainstorm brainstorming explore ideas design",
        "plan" => "plan planning writing plans implementation plan",
        "spec" => "spec specification requirements",
        "tdd" => "test driven development tdd tests first",
        "simplify" => "simplify simplest smallest change yagni over-engineering bloat",
        "debug" => "debug debugging systematic bug root cause",
        "execute" => "execute executing plans implement",
        "review" => "review code review reviewing",
        // Without "review", "feedback" and "comments": a skill that gives a review says them too.
        "receive-review" => "receive receiving respond responding address addressing",
        "verify" => "verification verify before completion evidence",
        "land" => "finish finishing branch merge land",
        other => other,
    }
    .to_string()
}
