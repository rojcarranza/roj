//! Intent: ADR-0016, the skill of a playbook step follows one fixed order, and issue #301, a job
//! is said to miss its skill exactly when no registered skill of its own does it. Layer: unit,
//! because the checks run every mix of the skills that order chooses between.

use super::*;
use crate::manifest::PreferLine;
use std::path::PathBuf;

pub(crate) fn registered(name: &str, description: &str) -> SkillInfo {
    let (source, skill) = name.split_once('/').unwrap_or_default();
    SkillInfo {
        name: name.into(),
        source: source.into(),
        skill: skill.into(),
        scope: ScopeKind::Machine,
        repo: String::new(),
        commit: Some("c".repeat(40)),
        state: State::Current,
        edited: false,
        description: description.into(),
        short_names: Vec::new(),
        work_dir: PathBuf::new(),
    }
}

pub(crate) fn prefer(job: &str, skill: &str) -> Preference {
    Preference {
        line: PreferLine {
            table: "[prefer]".into(),
            job: job.into(),
            skill: skill.into(),
        },
        file: PathBuf::new(),
    }
}

pub(crate) fn job_skills(
    skills: Vec<SkillInfo>,
    followed: &[&str],
    prefs: Vec<Preference>,
) -> JobSkills {
    JobSkills {
        skills,
        unread: Vec::new(),
        followed: followed.iter().map(|s| (*s).to_string()).collect(),
        prefs,
        registered: Vec::new(),
    }
}

fn source(name: &str, skills: &[&str]) -> Source {
    Source {
        name: name.into(),
        repo: "https://github.com/DietrichGebert/ponytail".into(),
        git_ref: None,
        skills: skills.iter().map(|s| (*s).to_string()).collect(),
        follow: false,
    }
}

/// Every ordering of every subset of `items`, the empty one included.
pub(crate) fn arrangements(items: &[usize]) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new()];
    for (i, first) in items.iter().enumerate() {
        let rest: Vec<usize> = [&items[..i], &items[i + 1..]].concat();
        for mut tail in arrangements(&rest) {
            tail.insert(0, *first);
            out.push(tail);
        }
    }
    out
}

/// Source: PRD RTE-3 and ADR-0016, a preference first and the starter pack after it, with
/// ADR-0045's "a followed skill fills a playbook step only when a preference names it or it
/// has the step's name", and ADR-0058, a skill of the pack's name from another source before a
/// guess from text. A bounded check: for each job the pack has a skill for, every mix of the
/// five kinds of skill in every order of registration, the pack's source followed or not.
#[test]
fn a_step_takes_its_skill_in_one_fixed_order_whatever_else_is_registered() {
    let mut cases = 0;
    for (job, pick) in starter::PICKS {
        // Best first. The last one's text says every word the job is matched by, so a
        // guess from text always prefers it to the pack's skill.
        let order = [
            registered("own/preferred", "Something else"),
            registered(&format!("own/{job}"), "Something else"),
            registered(pick, "Something else"),
            registered(&format!("fork/{}", bare(pick)), "Something else"),
            registered("own/lookalike", &playbook::job_words(job)),
        ];
        let pack_source = order[2].source.clone();
        for followed in [&[][..], &[pack_source.as_str()]] {
            for here in arrangements(&[0, 1, 2, 3, 4]) {
                let skills: Vec<SkillInfo> = here.iter().map(|i| order[*i].clone()).collect();
                let want = (0..order.len())
                    .filter(|i| here.contains(i))
                    .find(|i| *i != 2 || followed.is_empty())
                    .map(|i| order[i].name.as_str());
                let from = job_skills(skills, followed, vec![prefer(job, "own/preferred")]);
                let got = from.pick(job).and_then(|p| p.0).map(|s| s.name.as_str());
                let names: Vec<&str> = from.skills.iter().map(|s| s.name.as_str()).collect();
                assert_eq!(got, want, "{job} among {names:?}, followed {followed:?}");
                cases += 1;
            }
        }
    }
    // Eleven jobs, the source followed or not, 326 ways to register up to five skills.
    assert_eq!(cases, 11 * 2 * 326);
}

/// What a computer has for one job.
#[derive(Debug, Clone, Copy)]
struct Has {
    /// The skill a preference line names for the job: no line, not registered, or registered.
    preferred: Option<bool>,
    named_like_the_job: bool,
    pack: Pack,
    fork_of_the_pack: bool,
    lookalike: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pack {
    Absent,
    WithoutItsFiles,
    Followed,
    Registered,
}

impl Has {
    fn every() -> Vec<Has> {
        let mut out = Vec::new();
        for preferred in [None, Some(false), Some(true)] {
            for pack in [
                Pack::Absent,
                Pack::WithoutItsFiles,
                Pack::Followed,
                Pack::Registered,
            ] {
                for bits in 0..8 {
                    out.push(Has {
                        preferred,
                        pack,
                        named_like_the_job: bits & 1 > 0,
                        fork_of_the_pack: bits & 2 > 0,
                        lookalike: bits & 4 > 0,
                    });
                }
            }
        }
        out
    }

    /// The rule itself: the person's pick does the job, or with no pick a skill named like the
    /// job or like the starter pack's.
    fn its_own(self) -> bool {
        match self.preferred {
            Some(registered) => registered,
            None => {
                self.named_like_the_job || self.pack == Pack::Registered || self.fork_of_the_pack
            }
        }
    }

    fn job_skills(self, job: &str, pack_skill: &str) -> JobSkills {
        // A known source, so that `roj add` can name it; the pack has no such skill.
        let preferred = "matt/preferred";
        let mut skills = Vec::new();
        let mut unread = Vec::new();
        if self.lookalike {
            skills.push(registered("own/lookalike", &playbook::job_words(job)));
        }
        if self.named_like_the_job {
            skills.push(registered(&format!("own/{job}"), "Something else"));
        }
        if self.fork_of_the_pack {
            let name = format!("fork/{}", bare(pack_skill));
            skills.push(registered(&name, "Something else"));
        }
        if self.preferred == Some(true) {
            skills.push(registered(preferred, "Something else"));
        }
        let packs = registered(pack_skill, "Something else");
        let source = packs.source.clone();
        match self.pack {
            Pack::Absent => {}
            Pack::WithoutItsFiles => unread.push(SkillInfo {
                state: State::Missing,
                ..packs
            }),
            Pack::Followed | Pack::Registered => skills.push(packs),
        }
        let followed = [source.as_str()];
        let line = self.preferred.map(|_| prefer(job, preferred));
        JobSkills {
            unread,
            ..job_skills(
                skills,
                &followed[..usize::from(self.pack == Pack::Followed)],
                line.into_iter().collect(),
            )
        }
    }

    /// What the computer has once `command` ran.
    fn after(self, command: &str, job: &str, pack_skill: &str) -> Has {
        let mut then = self;
        if command == "roj add matt/preferred" {
            then.preferred = Some(true);
        } else if command == format!("roj add {pack_skill}") {
            then.pack = Pack::Registered;
        } else if command == "roj doctor --fix" {
            assert_eq!(self.pack, Pack::WithoutItsFiles, "{command}");
            then.pack = Pack::Registered;
        } else {
            let skill = command.strip_prefix(&format!("roj add --prefer {job}="));
            let here = self.job_skills(job, pack_skill).skills;
            let skill = skill.unwrap_or_else(|| panic!("{command}"));
            assert!(here.iter().any(|s| s.name == skill), "{command}");
            then.preferred = Some(true);
        }
        then
    }
}

/// Source: issue #301, "a job is named exactly when no registered skill of its own does it", and
/// "the commands named do end the notice". A bounded check: for each job the pack has a skill for,
/// every mix of what a computer can have for it.
#[test]
fn a_job_is_named_exactly_when_no_skill_of_its_own_does_it() {
    let mut cases = 0;
    for (job, pack_skill) in starter::PICKS {
        for has in Has::every() {
            let from = has.job_skills(job, pack_skill);
            let said = from.missing(job);
            assert_eq!(said.is_none(), has.its_own(), "{job}, {has:?}: {said:?}");
            cases += 1;
            let Some(said) = said else { continue };
            // What stands in is what the step has, and the line names both and the command.
            let has_now = from.pick(job).and_then(|p| p.0).map(|s| s.name.clone());
            assert_eq!(said.stand_in, has_now, "{job}, {has:?}");
            let line = said.line();
            for part in [&said.own, &said.stand_in, &Some(said.add.clone())] {
                let part = part.as_deref().unwrap_or("nothing stands in");
                assert!(line.contains(part), "{part}: {line}");
            }
            for command in std::iter::once(&said.add).chain(&said.keep) {
                let then = has.after(command, job, pack_skill);
                let still = then.job_skills(job, pack_skill).missing(job);
                assert_eq!(still, None, "{job}, {has:?} after {command}");
            }
        }
    }
    // Eleven jobs, three kinds of preference, four states of the pack's skill, three more skills
    // that are there or not.
    assert_eq!(cases, 11 * 3 * 4 * 8);
}

/// Source: ADR-0011, a review's checks are the project's own commands, so nothing is missing; and
/// issue #301 for a job of a person's own playbook, which Roj knows no skill for.
#[test]
fn checks_need_no_skill_and_a_job_of_ones_own_is_looked_for() {
    let none = || job_skills(Vec::new(), &[], Vec::new());
    assert_eq!(none().missing("checks"), None);
    let chosen = job_skills(Vec::new(), &[], vec![prefer("checks", "matt/checker")]);
    assert_eq!(
        chosen.missing("checks").unwrap().add,
        "roj add matt/checker"
    );

    let said = none().missing("deploy").unwrap();
    assert_eq!(said.own, None);
    assert_eq!(said.add, "roj search deploy --known");
    let ships = job_skills(
        vec![registered("own/ship", "Use to deploy a release")],
        &[],
        Vec::new(),
    );
    let said = ships.missing("deploy").unwrap();
    assert_eq!(said.stand_in.as_deref(), Some("own/ship"));
    assert_eq!(
        said.keep.as_deref(),
        Some("roj add --prefer deploy=own/ship")
    );

    // `roj add acme/plans` would fetch the repository of that name on GitHub.
    let unknown = job_skills(Vec::new(), &[], vec![prefer("plan", "acme/plans")]);
    assert_eq!(
        unknown.missing("plan").unwrap().add,
        "roj search plan --known"
    );
}

/// Source: issue #301, "say so in the lines the agent reads and name the command that adds it":
/// the words for each thing that can keep a skill from its step.
#[test]
fn each_reason_a_skill_is_not_in_its_step_has_its_own_words_and_command() {
    let pack = "superpowers/writing-plans";
    let lookalike = || registered("own/lookalike", &playbook::job_words("plan"));
    let unread = |state: State, commit: Option<String>| JobSkills {
        unread: vec![SkillInfo {
            commit,
            state,
            ..registered(pack, "")
        }],
        ..job_skills(Vec::new(), &[], Vec::new())
    };
    let cases = [
        (
            job_skills(vec![lookalike()], &[], vec![prefer("plan", "matt/plans")]),
            "job plan: matt/plans is not registered, so own/lookalike stands in; to get it: roj add matt/plans",
        ),
        // `roj add` knows a source by its short name from Roj's own list or from a `roj.toml`.
        (
            JobSkills {
                registered: vec![source("mine", &["other"])],
                ..job_skills(Vec::new(), &[], vec![prefer("plan", "mine/plans")])
            },
            "job plan: mine/plans is not registered and nothing stands in; to get it: roj add mine/plans",
        ),
        (
            job_skills(Vec::new(), &[], vec![prefer("plan", "mine/plans")]),
            "job plan: mine/plans is not registered and nothing stands in; to get it: roj search plan --known",
        ),
        (
            unread(State::Missing, Some("c".repeat(40))),
            "job plan: superpowers/writing-plans is registered without its files and nothing stands in; to get it: roj doctor --fix",
        ),
        // Without a line in roj.lock there is no version for --fix to fetch again.
        (
            unread(State::Missing, None),
            "job plan: superpowers/writing-plans is registered without its files and nothing stands in; to get it: roj update superpowers/writing-plans",
        ),
        (
            job_skills(vec![registered(pack, "")], &["superpowers"], Vec::new()),
            "job plan: superpowers/writing-plans is followed, and only a preference puts a followed skill in a step and nothing stands in; to get it: roj add --prefer plan=superpowers/writing-plans",
        ),
    ];
    for (from, line) in cases {
        let said = from.missing("plan").unwrap();
        assert_eq!(said.line(), line);
        assert_eq!(first_command(std::slice::from_ref(&said)), Some(said.add));
    }

    let ships = registered("own/ship", "Use to deploy a release");
    let said = job_skills(vec![ships], &[], Vec::new()).missing("deploy");
    assert_eq!(
        said.unwrap().before_loading().unwrap(),
        "own/ship stands in, because no skill is known for deploy (to get one: roj search deploy --known)"
    );
}

/// Source: issue #301, "a collection the request names, of which nothing or only a part is
/// registered, is said with the command that adds it", and ADR-0058: "unless its skill of the same
/// name is here or a skill of it does the work already".
#[test]
fn a_named_collection_is_said_unless_it_is_here_or_does_the_work() {
    const REVIEW: &[&str] = &["ponytail-review"];
    let need = "use ponytail to add a discount field";
    let said = |need: &str, from: &str, skills: &[&str], doing: Option<&str>| -> Vec<String> {
        let here = skills.iter().filter(|s| **s != "*");
        let all = JobSkills {
            registered: vec![source(from, skills)],
            ..job_skills(
                here.map(|s| registered(&format!("{from}/{s}"), ""))
                    .collect(),
                &[],
                Vec::new(),
            )
        };
        let missing = all.missing_collections(need, doing.into_iter());
        missing
            .iter()
            .flat_map(|m| [m.line(), m.before_loading()])
            .collect()
    };
    let part = [
        "collection ponytail: the request names it, and only this of it is registered: ponytail-review; to get it: roj add ponytail",
        "the request names ponytail, and only this of it is registered: ponytail-review (to get it: roj add ponytail)",
    ];
    assert_eq!(said(need, "ponytail", REVIEW, None), part);
    // The same collection under a name of the person's own.
    assert_eq!(said(need, "lean", REVIEW, None), part);
    assert_eq!(
        said(need, "lean", REVIEW, Some("addy/ponytail-review")),
        part
    );
    assert_eq!(
        said(
            "use superpowers to add a discount field",
            "ponytail",
            REVIEW,
            None
        ),
        [
            "collection superpowers: the request names it, and nothing of it is registered; to get it: roj add superpowers",
            "the request names superpowers, and nothing of it is registered (to get it: roj add superpowers)",
        ]
    );

    let quiet = [
        (need, "ponytail", &["*"][..], None),
        (need, "lean", &["ponytail", "ponytail-review"], None),
        (need, "lean", REVIEW, Some("lean/ponytail-review")),
        // This program, and not Roj's own collection.
        ("use roj to add a discount field", "ponytail", REVIEW, None),
        ("add a discount field", "ponytail", REVIEW, None),
    ];
    for (need, from, skills, doing) in quiet {
        let got = said(need, from, skills, doing);
        assert_eq!(got, [""; 0], "{need}: {from} {skills:?}, doing {doing:?}");
    }
}

/// Source: `again::word`'s reason: a name in a cloned project's `roj.toml` must not become a
/// command when an agent runs the line.
#[test]
fn a_name_from_a_projects_file_stays_one_word_of_the_command() {
    let from = job_skills(Vec::new(), &[], vec![prefer("plan", "matt/x; touch y")]);
    let said = vec![from.missing("plan").unwrap()];
    assert_eq!(said[0].add, "roj add 'matt/x; touch y'");
    assert_eq!(first_command(&said).unwrap(), "roj add 'matt/x; touch y'");
}
