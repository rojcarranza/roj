//! Forget rules: what `roj forget` leaves behind so every computer forgets the same runs.
//!
//! A forget on a sync or project profile cannot edit lines another computer or branch is still
//! writing, so it records a rule beside the journal. A rule covers each run of its project (and
//! began before its date, when it has one) that began no later than the moment of the forget.
//! Readers skip covered runs, and a computer drops them from its own file when it next syncs.
//! Rule files only gain lines, one file per computer, so Git never has to merge them.

use crate::atomic_file;
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::journal::{Line, Read};
use crate::paths::display;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rule {
    /// The profile that forgot: a project store holds several profiles' lines in one file.
    pub profile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Runs that began before this time, in seconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    /// When the forget happened: a run that began later is not covered.
    pub at: i64,
}

impl Rule {
    /// The rule `roj forget` makes now.
    pub(crate) fn now(profile: &str, project: Option<String>, before: Option<i64>) -> Rule {
        Rule {
            profile: profile.to_string(),
            project,
            before,
            at: clock::now_secs(),
        }
    }

    /// Whether a line of run `id` is covered. A run began when its id was made, so a snapshot
    /// that survives a merge without the run's first line is still covered; `written` (the
    /// line's own time) stands in for an id that carries no time. A start that cannot be read
    /// is never covered, so a damaged line is not removed by a guess.
    pub(crate) fn covers(&self, profile: &str, project: &str, id: &str, written: &str) -> bool {
        let Some(started) = clock::id_secs(id).or_else(|| clock::parse(written)) else {
            return false;
        };
        self.profile == profile
            && self.project.as_deref().is_none_or(|p| p == project)
            && self.before.is_none_or(|b| started < b)
            && started <= self.at
    }
}

/// Whether any of `rules` covers a line.
pub(crate) fn any_covers(rules: &[Rule], profile: &str, line: &Line) -> bool {
    rules
        .iter()
        .any(|r| r.covers(profile, &line.project, &line.id, &line.t))
}

/// The ids of the runs of `read` that `rule` covers.
pub(crate) fn matching(read: &Read, rule: &Rule) -> BTreeSet<String> {
    read.runs
        .iter()
        .filter(|run| {
            rule.covers(
                &rule.profile,
                &run.latest.project,
                &run.latest.id,
                &run.started,
            )
        })
        .map(|run| run.latest.id.clone())
        .collect()
}

/// Every rule in the files `files` name; a line that is not a rule is skipped.
pub(crate) fn read_rules(files: &[std::path::PathBuf]) -> Vec<Rule> {
    let mut rules = Vec::new();
    for file in files {
        let Ok(Some(text)) = atomic_file::read_to_string_if_exists(file) else {
            continue;
        };
        rules.extend(parse_rules(&text));
    }
    rules
}

/// The rules in `text`, one per line; a line that is not a rule is skipped.
pub(crate) fn parse_rules(text: &str) -> Vec<Rule> {
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Adds `rule` to the end of `file`.
pub(crate) fn append(file: &Path, rule: &Rule) -> Result<()> {
    if let Some(parent) = file.parent() {
        atomic_file::create_dir_all(parent)?;
    }
    let mut bytes = Vec::new();
    if std::fs::read(file).is_ok_and(|b| b.last().is_some_and(|c| *c != b'\n')) {
        bytes.push(b'\n');
    }
    let json = serde_json::to_string(rule)
        .map_err(|e| Error::new(Kind::Internal, format!("cannot write the forget rule: {e}")))?;
    bytes.extend_from_slice(json.as_bytes());
    bytes.push(b'\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut f| f.write_all(&bytes))
        .map_err(|e| Error::io(display(file), &e))
}

/// `text` without the lines of `profile`'s runs that `rules` cover, and how many lines went.
pub(crate) fn drop_covered(text: &str, profile: &str, rules: &[Rule]) -> (String, usize) {
    let mut kept = String::new();
    let mut removed = 0;
    for raw in text.lines() {
        let hit = serde_json::from_str::<Line>(raw)
            .is_ok_and(|l| l.profile == profile && any_covers(rules, profile, &l));
        if hit {
            removed += 1;
        } else {
            kept.push_str(raw);
            kept.push('\n');
        }
    }
    (kept, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, seq: u64, t: &str, project: &str) -> String {
        format!(
            r#"{{"id":"{id}","seq":{seq},"t":"{t}","project":"{project}","host":"h","profile":"p","kind":"k","need":"n","playbook":null,"mode":"m","skills":[],"outcome":"started"}}"#
        )
    }

    fn id(at: &str) -> String {
        clock::id_at(u64::try_from(clock::parse(at).unwrap()).unwrap() * 1000)
    }

    /// Source: ROJ-95 S1 and the plan's "a union merge cannot bring a forgotten run back into
    /// view": a run goes whole, even a later snapshot whose first line is gone, and a run that
    /// began after the forget or belongs to another profile stays.
    #[test]
    fn a_covered_run_goes_whole_and_a_later_or_other_profiles_run_stays() {
        let rule = Rule {
            profile: "p".into(),
            project: Some("app".into()),
            before: None,
            at: clock::parse("2026-12-19T10:00:00Z").unwrap(),
        };
        let (old, later, other) = (
            id("2026-12-19T09:00:00Z"),
            id("2026-12-19T10:00:01Z"),
            id("2026-12-19T09:00:00Z"),
        );
        let text = [
            line(&old, 2, "2026-12-19T11:00:00Z", "app"),
            line(&later, 1, "2026-12-19T10:00:01Z", "app"),
            line(&other, 1, "2026-12-19T09:00:00Z", "web"),
        ]
        .join("\n")
            + "\n";
        let (kept, removed) = drop_covered(&text, "p", std::slice::from_ref(&rule));
        assert_eq!(removed, 1);
        assert!(kept.contains(&later) && kept.contains(&other));
        assert!(!kept.contains(&old));
        let other = Rule {
            profile: "q".into(),
            ..rule
        };
        let (_, removed) = drop_covered(&text, "p", &[other]);
        assert_eq!(removed, 0, "another profile's rule is not this profile's");
    }
}
