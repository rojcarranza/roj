//! What a profile's journal says was used, and when (for `roj stats` and `roj remove --unused`).

use crate::clock;
use crate::journal::Read;
use crate::lookup::Verdict;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Use {
    pub runs: u32,
    /// Seconds since 1970 of the last snapshot of the newest run that used it.
    pub last: i64,
}

#[derive(Debug, Default)]
pub(crate) struct Usage {
    pub skills: BTreeMap<String, Use>,
    pub tools: BTreeMap<String, Use>,
    pub lookups: Lookups,
    pub wiki: WikiUses,
    pub outcomes: Outcomes,
}

/// How many runs ended each way, whether or not they used a skill or a tool; `started` counts
/// those still open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Outcomes {
    pub done: u32,
    pub partial: u32,
    pub dropped: u32,
    pub started: u32,
}

/// In how many runs a page of the person's own wiki fitted, and in how many none did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct WikiUses {
    pub hit: u32,
    pub miss: u32,
}

/// How many runs' searches for a known fix ended each way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Lookups {
    pub hit: u32,
    pub miss: u32,
    pub skipped: u32,
}

pub(crate) fn of(read: &Read) -> Usage {
    let mut usage = Usage::default();
    for run in &read.runs {
        let at = clock::parse(&run.latest.t).unwrap_or(0);
        let note = |map: &mut BTreeMap<String, Use>, name: &str| {
            let u = map.entry(name.to_string()).or_default();
            u.runs += 1;
            u.last = u.last.max(at);
        };
        match run.latest.outcome.as_str() {
            "done" => usage.outcomes.done += 1,
            "partial" => usage.outcomes.partial += 1,
            "dropped" => usage.outcomes.dropped += 1,
            _ => usage.outcomes.started += 1,
        }
        match run.latest.lookup {
            Some(Verdict::Hit) => usage.lookups.hit += 1,
            Some(Verdict::Miss) => usage.lookups.miss += 1,
            Some(Verdict::Skipped) => usage.lookups.skipped += 1,
            None => {}
        }
        match run.latest.wiki {
            Some(Verdict::Hit) => usage.wiki.hit += 1,
            Some(Verdict::Miss) => usage.wiki.miss += 1,
            Some(Verdict::Skipped) | None => {}
        }
        for s in &run.latest.skills {
            note(&mut usage.skills, s);
        }
        for t in &run.latest.tools {
            note(&mut usage.tools, &t.name);
        }
    }
    usage
}

/// Whether something with this use has not been used since `cutoff` (seconds).
pub(crate) fn unused_since(u: Option<&Use>, cutoff: i64) -> bool {
    u.is_none_or(|u| u.last < cutoff)
}

/// What a skill costs the agent's context while it is registered: its name and its
/// description, at about four characters a token.
pub(crate) fn context_tokens(name: &str, description: &str) -> usize {
    (name.chars().count() + description.chars().count()).div_ceil(4)
}

#[cfg(test)]
mod tests {
    //! Intent: PRD MEM-5, "a skill with no use in 60 days appears; one used yesterday does not".
    use super::*;

    #[test]
    fn a_skill_used_after_the_cutoff_is_in_use_and_an_older_or_missing_one_is_not() {
        let u = Use {
            runs: 1,
            last: 1000,
        };
        assert!(!unused_since(Some(&u), 999));
        assert!(unused_since(Some(&u), 1001));
        assert!(unused_since(None, 0));
    }

    #[test]
    fn context_cost_rounds_up_at_four_characters_a_token() {
        assert_eq!(context_tokens("a/b", "12345"), 2);
    }
}
