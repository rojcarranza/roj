//! A skill's state, derived by one function (tech spec, chapter 3).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Current,
    Edited,
    Behind,
    EditedBehind,
    Drifted,
    Conflicted,
    Missing,
    Unmanaged,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Current => "current",
            State::Edited => "edited",
            State::Behind => "behind",
            State::EditedBehind => "edited-behind",
            State::Drifted => "drifted",
            State::Conflicted => "conflicted",
            State::Missing => "missing",
            State::Unmanaged => "unmanaged",
        }
    }

    /// The "way out" column of the state table; every state has one.
    pub fn way_out(self) -> &'static str {
        match self {
            State::Current | State::Edited => "none needed",
            State::Behind => "roj doctor --fix moves it forward after a backup",
            State::EditedBehind | State::Drifted => "roj update <skill>",
            State::Conflicted => "roj update <skill> --resolve mine or theirs",
            State::Missing => "roj doctor --fix refetches the locked version",
            State::Unmanaged => {
                "roj add <source> --adopt <path> keeps it, or roj doctor --fix removes it after a backup"
            }
        }
    }

    /// Whether `roj load` may read the copy.
    pub fn loadable(self) -> bool {
        !matches!(self, State::Missing | State::Unmanaged)
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ManifestFact {
    pub repo: String,
    pub git_ref: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct LockFact {
    pub repo: String,
    pub git_ref: Option<String>,
    pub commit: String,
}

#[derive(Debug, Clone)]
pub(crate) struct WorkFact {
    /// The commit the working copy was written from.
    pub from_commit: String,
    /// The working copy differs from the stored copy of that commit.
    pub edited: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    pub manifest: Option<ManifestFact>,
    pub lock: Option<LockFact>,
    pub work: Option<WorkFact>,
    pub conflicted: bool,
}

/// `None` when no fact exists at all.
pub(crate) fn derive(f: &Facts) -> Option<State> {
    let Some(work) = &f.work else {
        return (f.manifest.is_some() || f.lock.is_some()).then_some(State::Missing);
    };
    let Some(manifest) = &f.manifest else {
        return Some(State::Unmanaged);
    };
    let Some(lock) = &f.lock else {
        return Some(State::Missing);
    };
    if f.conflicted {
        return Some(State::Conflicted);
    }
    let ref_differs = match (&manifest.git_ref, &lock.git_ref) {
        (Some(m), Some(l)) => m != l,
        _ => false,
    };
    if manifest.repo != lock.repo || ref_differs {
        return Some(State::Drifted);
    }
    Some(of_copy(work.from_commit != lock.commit, work.edited))
}

/// The state of a registered working copy whose facts agree: written from an older commit
/// than its lock line names, edited since, both or neither.
pub(crate) fn of_copy(behind: bool, edited: bool) -> State {
    match (behind, edited) {
        (false, false) => State::Current,
        (false, true) => State::Edited,
        (true, false) => State::Behind,
        (true, true) => State::EditedBehind,
    }
}

#[cfg(test)]
mod tests {
    //! Intent: issue #85 of the old tool, "one state and one table for every command":
    //! every state is reachable from facts and has a way out. Layer: unit, no files.
    use super::*;

    const ALL: [State; 8] = [
        State::Current,
        State::Edited,
        State::Behind,
        State::EditedBehind,
        State::Drifted,
        State::Conflicted,
        State::Missing,
        State::Unmanaged,
    ];

    fn facts(lock_commit: &str, from: &str, edited: bool) -> Facts {
        Facts {
            manifest: Some(ManifestFact {
                repo: "o/r".into(),
                git_ref: None,
            }),
            lock: Some(LockFact {
                repo: "o/r".into(),
                git_ref: None,
                commit: lock_commit.into(),
            }),
            work: Some(WorkFact {
                from_commit: from.into(),
                edited,
            }),
            conflicted: false,
        }
    }

    #[test]
    fn each_fact_set_derives_the_state_the_table_names() {
        let mut drifted = facts("a", "a", false);
        drifted.manifest.as_mut().unwrap().repo = "o/other".into();
        let mut conflicted = facts("a", "a", false);
        conflicted.conflicted = true;
        let mut unmanaged = facts("a", "a", false);
        unmanaged.manifest = None;
        let mut missing = facts("a", "a", false);
        missing.work = None;
        let cases = [
            (facts("a", "a", false), State::Current),
            (facts("a", "a", true), State::Edited),
            (facts("b", "a", false), State::Behind),
            (facts("b", "a", true), State::EditedBehind),
            (drifted, State::Drifted),
            (conflicted, State::Conflicted),
            (missing, State::Missing),
            (unmanaged, State::Unmanaged),
        ];
        for (f, want) in cases {
            assert_eq!(derive(&f), Some(want));
        }
        assert_eq!(derive(&Facts::default()), None);
    }

    #[test]
    fn every_state_has_a_way_out_and_a_distinct_name() {
        let names: std::collections::HashSet<_> = ALL.iter().map(|s| s.name()).collect();
        assert_eq!(names.len(), 8);
        assert!(ALL.iter().all(|s| !s.way_out().is_empty()));
    }
}
