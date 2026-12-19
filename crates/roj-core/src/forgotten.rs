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
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rule {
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
    pub(crate) fn now(project: Option<String>, before: Option<i64>) -> Rule {
        Rule {
            project,
            before,
            at: clock::now_secs(),
        }
    }

    /// Whether a run of `project` that began at `started` is covered. A start time that does
    /// not parse is never covered, so a damaged line is not removed by a guess.
    pub(crate) fn covers(&self, project: &str, started: &str) -> bool {
        let Some(started) = clock::parse(started) else {
            return false;
        };
        self.project.as_deref().is_none_or(|p| p == project)
            && self.before.is_none_or(|b| started < b)
            && started <= self.at
    }
}

/// The ids of the runs of `read` that `rule` covers.
pub(crate) fn matching(read: &Read, rule: &Rule) -> BTreeSet<String> {
    read.runs
        .iter()
        .filter(|run| rule.covers(&run.latest.project, &run.started))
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
        rules.extend(text.lines().filter_map(|l| serde_json::from_str(l).ok()));
    }
    rules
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
/// A run began at its lowest `seq`, and the whole run goes or stays.
pub(crate) fn drop_covered(text: &str, profile: &str, rules: &[Rule]) -> (String, usize) {
    let lines: Vec<(&str, Option<Line>)> = text
        .lines()
        .map(|raw| (raw, serde_json::from_str::<Line>(raw).ok()))
        .collect();
    let mut first: BTreeMap<&str, (u64, &str)> = BTreeMap::new();
    for line in lines.iter().filter_map(|(_, l)| l.as_ref()) {
        if line.profile != profile {
            continue;
        }
        let entry = first
            .entry(line.id.as_str())
            .or_insert((line.seq, line.t.as_str()));
        if line.seq < entry.0 {
            *entry = (line.seq, line.t.as_str());
        }
    }
    let covered: BTreeSet<&str> = lines
        .iter()
        .filter_map(|(_, l)| l.as_ref())
        .filter(|l| l.profile == profile)
        .filter(|l| {
            let started = first.get(l.id.as_str()).map_or(l.t.as_str(), |f| f.1);
            rules.iter().any(|r| r.covers(&l.project, started))
        })
        .map(|l| l.id.as_str())
        .collect();
    let mut kept = String::new();
    let mut removed = 0;
    for (raw, line) in &lines {
        if line
            .as_ref()
            .is_some_and(|l| l.profile == profile && covered.contains(l.id.as_str()))
        {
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

    /// Source: ROJ-95 S1: a run goes whole, even the snapshot written after the forget.
    #[test]
    fn a_covered_run_goes_whole_and_a_later_run_stays() {
        let rule = Rule {
            project: Some("app".into()),
            before: None,
            at: clock::parse("2026-12-19T10:00:00Z").unwrap(),
        };
        let text = [
            line("old", 1, "2026-12-19T09:00:00Z", "app"),
            line("old", 2, "2026-12-19T11:00:00Z", "app"),
            line("later", 1, "2026-12-19T10:00:01Z", "app"),
            line("other", 1, "2026-12-19T09:00:00Z", "web"),
        ]
        .join("\n")
            + "\n";
        let (kept, removed) = drop_covered(&text, "p", &[rule]);
        assert_eq!(removed, 2);
        assert!(kept.contains(r#""id":"later""#) && kept.contains(r#""id":"other""#));
        assert!(!kept.contains(r#""id":"old""#));
    }
}
