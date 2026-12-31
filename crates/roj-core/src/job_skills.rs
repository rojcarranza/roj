//! The skill that does each job of a playbook, and what to say where a job's own skill is not
//! among the registered ones (ADR-0058). `roj route` and `roj doctor` both ask here, so that a
//! job one of them names is one the other names too.

use crate::again::word;
use crate::error::Result;
use crate::follow;
use crate::index;
use crate::jobs::{self, Preference};
use crate::manifest::{Manifest, Source};
use crate::naming;
use crate::paths::ScopeKind;
use crate::playbook::{self, Playbook};
use crate::rank::{rank, words_of_name};
use crate::registry::{Ctx, SkillInfo};
use crate::starter;
use crate::state::State;
use serde::Serialize;
use std::collections::BTreeSet;

/// Why a step has the skill it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    Preferred,
    OwnCommands,
    NamedLikeTheJob,
    StarterPack,
    NamedLikeThePacks,
    TextMatch,
}

impl Why {
    /// What a step says of its skill. `None` for the project's own commands, which only the project
    /// can name.
    pub(crate) fn text(self) -> Option<&'static str> {
        match self {
            Why::Preferred => Some("preferred"),
            Why::OwnCommands => None,
            Why::NamedLikeTheJob => Some("named like the job"),
            Why::StarterPack => Some("starter pack"),
            Why::NamedLikeThePacks => Some("named like the starter pack's"),
            Why::TextMatch => Some("text match"),
        }
    }
}

/// What a step's skill is chosen from.
pub(crate) struct JobSkills {
    /// The registered skills whose files can be read, the project's copy first.
    pub skills: Vec<SkillInfo>,
    /// Those whose files cannot be read.
    pub unread: Vec<SkillInfo>,
    /// The sources this computer follows.
    pub followed: BTreeSet<String>,
    pub prefs: Vec<Preference>,
    /// The sources that the `roj.toml` files of every scope register.
    pub registered: Vec<Source>,
}

/// A job of a playbook that no registered skill of its own does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingJob {
    pub job: String,
    /// The skill meant for the job: the preferred one, else the starter pack's. `None` where
    /// neither names one.
    pub own: Option<String>,
    /// What keeps that skill from the step, such as `not registered`.
    pub why: String,
    /// The skill the step has in its place, if any.
    pub stand_in: Option<String>,
    /// The command that gives the job its own skill.
    pub add: String,
    /// The command that makes the stand-in the person's own pick for the job.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep: Option<String>,
}

/// A known collection the request names, of which not every skill is registered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingCollection {
    pub collection: String,
    /// Its skills that are registered.
    pub registered: Vec<String>,
    pub add: String,
}

fn add_command(skill: &str) -> String {
    format!("roj add {}", word(skill))
}

fn prefer_command(job: &str, skill: &str) -> String {
    format!("roj add --prefer {}", word(&format!("{job}={skill}")))
}

impl JobSkills {
    /// Sorts what every scope has registered, the project's scope first.
    pub(crate) fn of(ctx: &Ctx, registered: Vec<SkillInfo>) -> Result<JobSkills> {
        let (mut skills, mut unread): (Vec<SkillInfo>, Vec<SkillInfo>) = (Vec::new(), Vec::new());
        for info in registered {
            if !info.state.loadable() {
                unread.push(info);
            } else if !skills.iter().any(|s| s.name == info.name) {
                skills.push(info);
            }
        }
        let mut sources = Vec::new();
        for scope in ctx.scopes() {
            sources.extend(Manifest::load(&scope.manifest)?.sources());
        }
        Ok(JobSkills {
            skills,
            unread,
            followed: follow::sources(ctx)?.into_iter().map(|s| s.name).collect(),
            prefs: jobs::preferences(ctx)?,
            registered: sources,
        })
    }

    fn preferred(&self, job: &str) -> Option<&str> {
        jobs::preferred(&self.prefs, job).map(|p| p.line.skill.as_str())
    }

    /// The skill that does a job: the preference order first (the project's file, the profile,
    /// the general pick), else a registered skill named like the job, else the starter pack's
    /// skill for it or one of that name from another source, else the best text match for what
    /// the job is. A followed skill is never picked in the last three ways (ADR-0045): the
    /// person's own skills are asked for by name, and a playbook step must not take one on a
    /// likeness of words.
    /// A pick with no skill names who does the job instead; no pick means nothing registered fits.
    pub(crate) fn pick(&self, job: &str) -> Option<(Option<&SkillInfo>, Why)> {
        if let Some(name) = self.preferred(job)
            && let Some(s) = self.skills.iter().find(|s| s.name == name)
        {
            return Some((Some(s), Why::Preferred));
        }
        // ADR-0011: checks are commands, because a skill is advice a model may skip. A skill whose
        // name or text says "check" must not take their place unasked.
        if job == "checks" {
            return Some((None, Why::OwnCommands));
        }
        if let Some(s) = self.skills.iter().find(|s| s.skill == job) {
            return Some((Some(s), Why::NamedLikeTheJob));
        }
        let skills: Vec<&SkillInfo> = self
            .skills
            .iter()
            .filter(|s| !(s.scope == ScopeKind::Machine && self.followed.contains(&s.source)))
            .collect();
        if let Some(pick) = starter::pick(job) {
            if let Some(s) = skills.iter().find(|s| s.name == pick) {
                return Some((Some(s), Why::StarterPack));
            }
            if let Some(s) = skills.iter().find(|s| s.skill == bare(pick)) {
                return Some((Some(s), Why::NamedLikeThePacks));
            }
        }
        let texts: Vec<String> = skills
            .iter()
            .map(|s| format!("{} {}", words_of_name(&s.name), s.description))
            .collect();
        // A skill must carry the job's own words in its name or description to stand in for it.
        rank(&texts, &playbook::job_words(job))
            .into_iter()
            .find(|r| r.share >= 0.25)
            .map(|r| (Some(skills[r.index]), Why::TextMatch))
    }

    /// What to say of a job that no registered skill of its own does: the preferred skill is not
    /// here, or nothing better than a likeness of words fits.
    pub(crate) fn missing(&self, job: &str) -> Option<MissingJob> {
        let pick = self.pick(job);
        let wanted = self.preferred(job);
        match pick {
            Some((_, Why::Preferred)) => return None,
            Some((_, Why::TextMatch)) | None => {}
            Some(_) if wanted.is_some() => {}
            Some(_) => return None,
        }
        let stand_in = pick.and_then(|(s, _)| s).map(|s| s.name.clone());
        let from_pack = starter::pick(job);
        let its_own = |s: &&SkillInfo| match wanted {
            Some(name) => s.name == name,
            None => s.skill == job || from_pack.is_some_and(|p| s.skill == bare(p)),
        };
        let search = || format!("roj search {} --known", word(job));
        let (own, why, add) = if let Some(s) = self.unread.iter().find(its_own) {
            let add = if s.state == State::Missing && s.commit.is_none() {
                format!("roj update {}", word(&s.name))
            } else {
                "roj doctor --fix".into()
            };
            (Some(s.name.as_str()), "registered without its files", add)
        } else if let Some(s) = self.skills.iter().find(its_own) {
            let why = "followed, and only a preference puts a followed skill in a step";
            (Some(s.name.as_str()), why, prefer_command(job, &s.name))
        } else {
            let own = wanted.or(from_pack);
            // `roj add` reads any other source as the `owner/repo` of a repository on GitHub.
            let known = |name: &&str| {
                name.split_once('/').is_some_and(|(source, _)| {
                    index::INDEX.iter().any(|k| k.name == source)
                        || self.registered.iter().any(|s| s.name == source)
                })
            };
            let add = own.filter(known).map_or_else(search, add_command);
            (own, "not registered", add)
        };
        Some(MissingJob {
            job: job.into(),
            own: own.map(str::to_string),
            why: why.into(),
            // Another line may already name a skill for this job, and which file it is in decides.
            keep: stand_in
                .as_ref()
                .filter(|_| wanted.is_none())
                .map(|s| prefer_command(job, s)),
            stand_in,
            add,
        })
    }

    /// The missing jobs of `books`, each once, in the order their steps name them.
    pub(crate) fn missing_in<'a>(
        &self,
        books: impl IntoIterator<Item = &'a Playbook>,
    ) -> Vec<MissingJob> {
        let mut seen = BTreeSet::new();
        books
            .into_iter()
            .flat_map(|b| &b.steps)
            .filter(|s| seen.insert(s.job.as_str()))
            .filter_map(|s| self.missing(&s.job))
            .collect()
    }

    /// The known collections `need` names while not every skill of them is registered. Left out is
    /// one whose skill of its own name is here, such as `ponytail/ponytail`, and one that already
    /// does the work, because it ships a skill in `doing`.
    pub(crate) fn missing_collections<'a>(
        &self,
        need: &str,
        doing: impl Iterator<Item = &'a str>,
    ) -> Vec<MissingCollection> {
        let doing: Vec<&str> = doing.collect();
        let mut out = Vec::new();
        for known in index::INDEX {
            // "Use roj to ..." asks for this program, not for the collection of that name.
            if known.name == starter::OWN || !naming::names_collection(need, known.name) {
                continue;
            }
            let here: Vec<&Source> = self.registered.iter().filter(|s| known.is(s)).collect();
            let ships = |skill: &str| {
                let source = skill.split_once('/').map(|(source, _)| source);
                here.iter().any(|s| Some(s.name.as_str()) == source)
            };
            let of_its_name = |s: &SkillInfo| s.skill == known.name && ships(&s.name);
            if here.iter().any(|s| s.whole())
                || self.skills.iter().any(of_its_name)
                || doing.iter().any(|s| ships(s))
            {
                continue;
            }
            out.push(MissingCollection {
                collection: known.name.into(),
                registered: self
                    .skills
                    .iter()
                    .filter(|s| ships(&s.name))
                    .map(|s| s.skill.clone())
                    .collect(),
                add: add_command(known.name),
            });
        }
        out
    }
}

fn bare(name: &str) -> &str {
    name.split_once('/').map_or(name, |(_, skill)| skill)
}

/// The command to run first: for a skill that is not registered, the one that adds with it every
/// other skill missing from the same collection.
pub(crate) fn first_command(missing: &[MissingJob]) -> Option<String> {
    let first = missing.first()?;
    let added = |m: &MissingJob| -> Option<(String, String)> {
        let own = m.own.as_ref().filter(|own| m.add == add_command(own))?;
        let (source, skill) = own.split_once('/')?;
        Some((source.to_string(), skill.to_string()))
    };
    let Some((source, _)) = added(first) else {
        return Some(first.add.clone());
    };
    let skills: BTreeSet<String> = missing
        .iter()
        .filter_map(added)
        .filter(|(s, _)| *s == source)
        .map(|(_, skill)| skill)
        .collect();
    if skills.len() == 1 {
        return Some(first.add.clone());
    }
    let named: Vec<String> = skills.iter().map(|s| word(s)).collect();
    Some(format!(
        "{} --skill {}",
        add_command(&source),
        named.join(" --skill ")
    ))
}

impl MissingJob {
    /// The line both commands print.
    pub(crate) fn line(&self) -> String {
        let what = match &self.own {
            Some(own) => format!("{own} is {}", self.why),
            None => "no skill is known for it".into(),
        };
        let instead = match &self.stand_in {
            Some(s) => format!(", so {s} stands in"),
            None => " and nothing stands in".into(),
        };
        let keep = self
            .keep
            .as_ref()
            .map_or_else(String::new, |k| format!("; or to keep the stand-in: {k}"));
        format!(
            "job {}: {what}{instead}; to get it: {}{keep}",
            self.job, self.add
        )
    }

    /// The same for the one step whose stand-in the agent is about to load.
    pub(crate) fn before_loading(&self) -> Option<String> {
        let stand_in = self.stand_in.as_ref()?;
        Some(match &self.own {
            Some(own) => format!(
                "{stand_in} stands in for {own}, which is {} (to get it: {})",
                self.why, self.add
            ),
            None => format!(
                "{stand_in} stands in, because no skill is known for {} (to get one: {})",
                self.job, self.add
            ),
        })
    }
}

impl MissingCollection {
    fn said(&self) -> String {
        if self.registered.is_empty() {
            "nothing of it is registered".into()
        } else {
            let here = self.registered.join(", ");
            format!("only this of it is registered: {here}")
        }
    }

    pub(crate) fn line(&self) -> String {
        format!(
            "collection {}: the request names it, and {}; to get it: {}",
            self.collection,
            self.said(),
            self.add
        )
    }

    pub(crate) fn before_loading(&self) -> String {
        format!(
            "the request names {}, and {} (to get it: {})",
            self.collection,
            self.said(),
            self.add
        )
    }
}

#[cfg(test)]
pub(crate) mod tests;
