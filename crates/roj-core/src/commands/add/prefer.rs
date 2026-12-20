//! `[prefer]` lines: `roj add --prefer <job>=<skill>`, with a source or alone, and the
//! question `roj add` asks when a new skill can do a job another registered skill already
//! does (architecture, conflicts: two skills for one job).

use super::Overlap;
use crate::ask::Ask;
use crate::error::{Error, Kind, Result};
use crate::jobs;
use crate::manifest::{Manifest, PreferLine};
use crate::output::Report;
use crate::paths::display;
use crate::registry::{Ctx, skills_in};
use crate::skill::ensure_clean_name;
use crate::view::{Mark, View, friendly_path, plural};
use serde::Serialize;
use std::path::PathBuf;

pub struct PreferArgs {
    pub prefer: Vec<String>,
    pub project: bool,
}

/// One `[prefer]` line written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preferred {
    pub job: String,
    pub skill: String,
}

/// `roj add --prefer` with no source: records which registered skill does each job.
pub fn prefer(ctx: &Ctx, args: &PreferArgs) -> Result<PreferResult> {
    if args.prefer.is_empty() {
        return Err(Error::new(
            Kind::Usage,
            "name a source to add, or --prefer <job>=<skill>",
        )
        .next("roj add superpowers"));
    }
    let wanted = parse_all(&args.prefer)?;
    let _registry = ctx.registry_lock()?;
    check_registered(ctx, &wanted, &[])?;
    let scope = super::target_scope(ctx, args.project)?;
    let mut manifest = Manifest::load(&scope.manifest)?;
    for p in &wanted {
        manifest.put_prefer(&p.job, &p.skill)?;
    }
    manifest.save()?;
    Ok(PreferResult {
        preferred: wanted,
        file: display(&scope.manifest),
    })
}

#[derive(Debug, Serialize)]
pub struct PreferResult {
    pub preferred: Vec<Preferred>,
    /// The `roj.toml` that holds the lines.
    pub file: String,
}

impl Report for PreferResult {
    fn view(&self, v: &mut View) {
        v.answer(
            Mark::Ok,
            format!(
                "Saved {} {}",
                self.preferred.len(),
                plural(self.preferred.len(), "preference", "preferences")
            ),
        )
        .pairs(
            self.preferred
                .iter()
                .map(|p| (p.job.as_str(), p.skill.clone()))
                .collect(),
        )
        .context(format!("in {}", friendly_path(&self.file)));
        if let Some(n) = self.next() {
            v.next(n, Some("checks the choice"));
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "preferred[{}]:  file: {}",
            self.preferred.len(),
            self.file
        )];
        lines.extend(
            self.preferred
                .iter()
                .map(|p| format!("  {} = {}", p.job, p.skill)),
        );
        lines
    }

    fn next(&self) -> Option<String> {
        Some("roj doctor".into())
    }
}

/// Reads each `job=source/skill`.
pub(super) fn parse_all(raw: &[String]) -> Result<Vec<Preferred>> {
    let mut out: Vec<Preferred> = Vec::new();
    for line in raw {
        let bad = || {
            Error::new(
                Kind::Usage,
                format!("--prefer {line} is not <job>=<source>/<skill>"),
            )
            .next("roj add --prefer tdd=superpowers/test-driven-development")
        };
        let (job, skill) = line.split_once('=').ok_or_else(bad)?;
        let (job, skill) = (job.trim(), skill.trim());
        let job_ok = !job.is_empty()
            && job
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        let skill_ok = skill
            .split_once('/')
            .is_some_and(|(s, k)| ensure_clean_name(s).is_ok() && ensure_clean_name(k).is_ok());
        if !job_ok || !skill_ok {
            return Err(bad());
        }
        out.retain(|p| p.job != job);
        out.push(Preferred {
            job: job.into(),
            skill: skill.into(),
        });
    }
    Ok(out)
}

/// A preference may name only a skill that is registered, or that this call registers.
fn check_registered(ctx: &Ctx, wanted: &[Preferred], adding: &[String]) -> Result<()> {
    if wanted.is_empty() {
        return Ok(());
    }
    let mut known: Vec<String> = adding.to_vec();
    for scope in ctx.scopes() {
        known.extend(skills_in(ctx, &scope)?.into_iter().map(|i| i.name));
    }
    for p in wanted {
        if !known.contains(&p.skill) {
            return Err(Error::new(
                Kind::Refused,
                format!("{} is not registered, so it cannot do {}", p.skill, p.job),
            )
            .next(format!("roj add {}", p.skill)));
        }
    }
    Ok(())
}

/// Checks the asked preferences and settles the overlaps. Returns the lines to write to
/// `[prefer]`, which the caller writes under the registry lock.
pub(super) fn decide(
    ctx: &Ctx,
    asked: &[Preferred],
    adding: &[String],
    overlaps: &mut [Overlap],
    ask: &mut dyn Ask,
) -> Result<Vec<Preferred>> {
    check_registered(ctx, asked, adding)?;
    let source = adding
        .first()
        .and_then(|n| n.split_once('/'))
        .map_or("", |(s, _)| s);
    let mut preferred = asked.to_vec();
    preferred.extend(settle(ctx, overlaps, asked, source, ask)?);
    Ok(preferred)
}

/// Gives each overlap its job and the preferred skill, and asks the person to pick one
/// for every job still without a preference. Returns the picks, to be written to
/// `[prefer]`; with no terminal nothing is picked and the overlaps stay open.
fn settle(
    ctx: &Ctx,
    overlaps: &mut [Overlap],
    asked: &[Preferred],
    source: &str,
    ask: &mut dyn Ask,
) -> Result<Vec<Preferred>> {
    if overlaps.is_empty() {
        return Ok(Vec::new());
    }
    // The asked lines are written with this call, so they come before the saved ones, as
    // `roj doctor` will read them once written.
    let mut prefs: Vec<jobs::Preference> = asked
        .iter()
        .map(|p| jobs::Preference {
            line: PreferLine {
                table: "[prefer]".into(),
                job: p.job.clone(),
                skill: p.skill.clone(),
            },
            file: PathBuf::new(),
        })
        .collect();
    prefs.extend(jobs::preferences(ctx)?);
    for o in overlaps.iter_mut() {
        let new = format!("{source}/{}", o.skill);
        // The first line naming either skill gives the job its name; else the shared name is
        // the job.
        o.job = prefs
            .iter()
            .find(|p| p.line.skill == o.also_in || p.line.skill == new)
            .map_or_else(|| o.skill.clone(), |p| p.line.job.clone());
        o.preferred = jobs::preferred(&prefs, &o.job).map(|p| p.line.skill.clone());
    }
    Ok(ask_open(overlaps, source, ask))
}

/// Asks once per job that has no preferred skill yet, offering every skill that can do it,
/// and marks each of that job's overlaps with the pick.
fn ask_open(overlaps: &mut [Overlap], source: &str, ask: &mut dyn Ask) -> Vec<Preferred> {
    let mut open: Vec<String> = overlaps
        .iter()
        .filter(|o| o.preferred.is_none())
        .map(|o| o.job.clone())
        .collect();
    open.sort();
    open.dedup();
    let mut picks = Vec::new();
    for job in open {
        let mut options: Vec<String> = overlaps
            .iter()
            .filter(|o| o.job == job)
            .flat_map(|o| [format!("{source}/{}", o.skill), o.also_in.clone()])
            .collect();
        options.sort();
        options.dedup();
        let question = format!(
            "{} registered skills can do {job}. Which should Roj prefer?",
            options.len()
        );
        let Some(skill) = ask.choose(&question, &options).and_then(|n| options.get(n)) else {
            continue;
        };
        for o in overlaps.iter_mut().filter(|o| o.job == job) {
            o.preferred = Some(skill.clone());
        }
        picks.push(Preferred {
            job,
            skill: skill.clone(),
        });
    }
    picks
}

#[cfg(test)]
mod tests {
    //! Intent: the owner's ask that `roj add` asks which skill to prefer when a new skill
    //! does a job another registered skill does. Layer: unit, because the terminal itself
    //! cannot be driven from the end-to-end tests; the answer here is scripted.
    use super::{Overlap, Preferred, ask_open};
    use crate::ask::Ask;

    /// Answers each question with a fixed option and keeps what it was shown.
    struct Scripted {
        answer: Option<usize>,
        shown: Vec<(String, Vec<String>)>,
    }

    impl Ask for Scripted {
        fn confirm(&mut self, _summary: &str, _question: &str) -> bool {
            false
        }
        fn choose(&mut self, question: &str, options: &[String]) -> Option<usize> {
            self.shown.push((question.to_string(), options.to_vec()));
            self.answer
        }
    }

    fn overlap(skill: &str, also_in: &str, preferred: Option<&str>) -> Overlap {
        Overlap {
            skill: skill.into(),
            also_in: also_in.into(),
            job: skill.into(),
            preferred: preferred.map(str::to_string),
        }
    }

    #[test]
    fn an_open_job_is_asked_once_with_every_candidate_and_the_pick_is_kept() {
        let mut overlaps = vec![
            overlap("tdd", "addy/tdd", None),
            overlap("tdd", "matt/tdd", None),
            overlap("debug", "addy/debug", Some("addy/debug")),
        ];
        let mut ask = Scripted {
            answer: Some(2),
            shown: Vec::new(),
        };
        let picks = ask_open(&mut overlaps, "superpowers", &mut ask);
        assert_eq!(
            ask.shown,
            vec![(
                "3 registered skills can do tdd. Which should Roj prefer?".to_string(),
                vec![
                    "addy/tdd".to_string(),
                    "matt/tdd".to_string(),
                    "superpowers/tdd".to_string()
                ]
            )]
        );
        assert_eq!(
            picks,
            vec![Preferred {
                job: "tdd".into(),
                skill: "superpowers/tdd".into()
            }]
        );
        assert_eq!(overlaps[0].preferred.as_deref(), Some("superpowers/tdd"));
        assert_eq!(overlaps[1].preferred.as_deref(), Some("superpowers/tdd"));
    }

    #[test]
    fn no_answer_leaves_the_job_open() {
        let mut overlaps = vec![overlap("tdd", "addy/tdd", None)];
        let mut ask = Scripted {
            answer: None,
            shown: Vec::new(),
        };
        assert_eq!(ask_open(&mut overlaps, "matt", &mut ask), Vec::new());
        assert_eq!(overlaps[0].preferred, None);
    }
}
