//! The starter pack: twenty skills, one per job, each from its own repository at one
//! pinned commit, and Roj's own collection whole (architecture, chapter 13). Only names and
//! addresses live here; the skills stay under their own licences.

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
        ],
    },
    Group {
        source: "matt",
        commit: "61703f8f71d668e40369940cc95e0d758d02e67b",
        skills: &["grill-me", "research", "handoff", "retro"],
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

    /// Source: PRD BLT-1, "a starter pack of twenty skills, one per job".
    #[test]
    fn the_pack_has_twenty_skills_each_once() {
        let mut all: Vec<&str> = PACK.iter().flat_map(|g| g.skills.iter().copied()).collect();
        assert_eq!(all.len(), 20);
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 20);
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
