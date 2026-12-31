//! The starter pack: twenty skills, one per job, and the four that those call, each from its own
//! repository at one pinned commit, and Roj's own collection whole (architecture, chapter 13).
//! Only names and addresses live here; the skills stay under their own licences.

/// The short name of Roj's own collection, `rojcarranza/skills`, which every install brings
/// whole at its newest commit and follows. It is kept out of `PACK` so that no commit, skill name
/// or count of it stands here: its repository is the one place where it is maintained.
pub(crate) const OWN: &str = "roj";

/// One collection's share of the pack.
pub(crate) struct Group {
    /// The index's short name, which is also the source name the skills register under.
    pub source: &'static str,
    /// A full commit id, never a branch name: the first install is exact, and the source then follows its default branch.
    pub commit: &'static str,
    pub skills: &'static [&'static str],
}

/// Pinned on 17 December 2026. A newer commit reaches a person only through `roj update`.
pub(crate) const PACK: &[Group] = &[
    Group {
        source: "superpowers",
        commit: "522986dabe61efd8bee711a6ffe30df679cf6195",
        skills: &[
            "brainstorming",
            "writing-plans",
            "executing-plans",
            "subagent-driven-development",
            "test-driven-development",
            "systematic-debugging",
            "receiving-code-review",
            "verification-before-completion",
            "finishing-a-development-branch",
            // No job of their own: the two execute skills call them.
            "using-git-worktrees",
            "requesting-code-review",
        ],
    },
    Group {
        source: "matt",
        commit: "61703f8f71d668e40369940cc95e0d758d02e67b",
        skills: &[
            "grill-me",
            "research",
            "handoff",
            "retro",
            // No job of their own: `grill-me` calls the first and `retro` the second.
            "grilling",
            "writing-for-agents",
        ],
    },
    Group {
        source: "addy",
        commit: "57d90c8b288b6d87787e6451f24af6e095ef4488",
        skills: &[
            "spec-driven-development",
            "git-workflow-and-versioning",
            "documentation-and-adrs",
        ],
    },
    Group {
        source: "ponytail",
        commit: "c01848810e995f356b91dfcf5d1d24fa8c5dda67",
        skills: &["ponytail", "ponytail-review"],
    },
    Group {
        source: "anthropic",
        commit: "c82f95bc9d46711013adb11f692bcd915f559ce0",
        skills: &["skill-creator"],
    },
    Group {
        source: "kun",
        commit: "8c21ab66018124b3f95fe56ed6ff6fff06439298",
        skills: &["kun"],
    },
];

/// The pack's skill for each job a built-in playbook names; `checks` has none (ADR-0011).
/// `execute` is the skill that also works on a host with no subagents, whether or not the step
/// may run in one.
pub(crate) const PICKS: &[(&str, &str)] = &[
    ("brainstorm", "superpowers/brainstorming"),
    ("spec", "addy/spec-driven-development"),
    ("plan", "superpowers/writing-plans"),
    ("execute", "superpowers/executing-plans"),
    ("tdd", "superpowers/test-driven-development"),
    ("simplify", "ponytail/ponytail"),
    ("debug", "superpowers/systematic-debugging"),
    ("review", "ponytail/ponytail-review"),
    ("receive-review", "superpowers/receiving-code-review"),
    ("verify", "superpowers/verification-before-completion"),
    ("land", "superpowers/finishing-a-development-branch"),
];

pub(crate) fn pick(job: &str) -> Option<&'static str> {
    PICKS.iter().find(|(j, _)| *j == job).map(|(_, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Source: PRD BLT-1, "twenty skills, one per job, and the four that those call".
    #[test]
    fn the_pack_has_a_skill_for_each_of_twenty_jobs_and_the_four_those_call() {
        let mut all: Vec<&str> = PACK.iter().flat_map(|g| g.skills.iter().copied()).collect();
        assert_eq!(all.len(), 24);
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 24);
    }

    /// What the text of each pack skill names of its own collection, read at the pack's commits
    /// by `scripts/starter-names.sh`.
    const NAMES: &str = include_str!("../../../fixtures/starter/names.txt");

    /// Named by a pack skill and left out on purpose, by collection and with the reason: the
    /// skill that names it does its job without it.
    const LEFT_OUT: &[(&str, &[&str])] = &[
        // A list of what each app calls its tools, under a rule to look for a skill before every
        // answer, which would compete with `/roj`; and a further page on texts that agents read.
        ("superpowers", &["using-superpowers", "writing-skills"]),
        // Where the collection goes deeper. The pack's two skills say the short form themselves,
        // and planning, tests and review are jobs that other skills of the pack have.
        (
            "addy",
            &[
                "api-and-interface-design",
                "code-review-and-quality",
                "context-engineering",
                "deprecation-and-migration",
                "incremental-implementation",
                "planning-and-task-breakdown",
                "shipping-and-launch",
                "test-driven-development",
            ],
        ),
        // Kinds of file in its examples, not skills.
        ("anthropic", &["docx", "pdf", "pptx", "xlsx"]),
    ];

    /// Source: issue #307, "no pack skill calls one that the pack leaves out": `grill-me` was
    /// registered without the skill that holds its whole interview.
    #[test]
    fn no_pack_skill_calls_one_that_the_pack_leaves_out() {
        let mut read = Vec::new();
        let mut left_out = std::collections::BTreeSet::new();
        for line in NAMES.lines() {
            let (skill, named) = line.split_once(':').expect(line);
            read.push(skill.to_string());
            let source = skill.split(' ').next().expect(line);
            let group = PACK.iter().find(|g| g.source == source).expect(line);
            let known = LEFT_OUT.iter().find(|(s, _)| *s == source);
            for name in named.split_whitespace() {
                if group.skills.contains(&name) {
                    continue;
                }
                let reason = known.is_some_and(|(_, names)| names.contains(&name));
                assert!(reason, "{skill} names {name}, which the pack leaves out");
                left_out.insert((source, name));
            }
        }
        let pack: Vec<String> = PACK
            .iter()
            .flat_map(|g| {
                let of = |s: &&str| format!("{} {} {s}", g.source, g.commit);
                g.skills.iter().map(of)
            })
            .collect();
        assert_eq!(
            read, pack,
            "run sh scripts/starter-names.sh >fixtures/starter/names.txt"
        );
        let listed = LEFT_OUT
            .iter()
            .flat_map(|(s, names)| names.iter().map(|n| (*s, *n)));
        assert_eq!(left_out, listed.collect(), "a reason that nothing needs");
    }

    /// Source: the pack is pinned, never a branch (BLT-1).
    #[test]
    fn every_group_is_pinned_to_a_full_commit() {
        for g in PACK {
            assert!(crate::fetch::is_full_commit(g.commit), "{}", g.source);
        }
    }

    /// Source: a short name must resolve in the built-in index, or `add` cannot find it.
    #[test]
    fn every_group_is_a_known_short_name() {
        for g in PACK {
            assert!(crate::index::INDEX.iter().any(|k| k.name == g.source));
        }
        assert!(crate::index::INDEX.iter().any(|k| k.name == OWN));
    }

    /// Source: PRD RTE-3 ends a job's order with the starter pack; a pick the pack does not
    /// register would leave its step to a guess from text.
    #[test]
    fn every_pick_is_a_skill_the_pack_registers() {
        for (job, pick) in PICKS {
            let (source, skill) = pick.split_once('/').unwrap_or_default();
            assert!(
                PACK.iter()
                    .any(|g| g.source == source && g.skills.contains(&skill)),
                "{job}: {pick}"
            );
        }
    }
}
