//! `roj forget`: removes history, whole lines only, by project, by date or for a profile
//! (tech spec, `roj forget`). The journal is otherwise kept until the person prunes it.

use crate::ask::Ask;
use crate::atomic_file;
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::forgotten::{self, Rule};
use crate::journal::{self, Journal};
use crate::output::Report;
use crate::profile::{self, StoreKind};
use crate::registry::Ctx;
use crate::sync;
use crate::view::{Mark, View, plural};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

/// Closed ledgers are kept this long before `--closed` prunes them.
const LEDGER_DAYS: i64 = 30;

pub struct ForgetArgs {
    pub project: Option<String>,
    /// Runs that began before this date, `YYYY-MM-DD`.
    pub before: Option<String>,
    /// Closed ledgers older than 30 days.
    pub closed: bool,
    pub yes: bool,
}

#[derive(Debug, Serialize)]
pub struct ForgetResult {
    pub profile: String,
    pub lines: usize,
    pub runs: usize,
    pub project: Option<String>,
    pub ledgers: usize,
    /// The lines stay in the private repository's Git history after a sync profile forgets.
    pub history_kept_in_git: bool,
    /// A sync profile's forget leaves a rule: every other machine drops its own lines when it syncs.
    pub other_machines_at_next_sync: bool,
}

pub fn forget(ctx: &Ctx, args: &ForgetArgs, ask: &mut dyn Ask) -> Result<ForgetResult> {
    if args.project.is_none() && args.before.is_none() && !args.closed {
        return Err(Error::new(
            Kind::Usage,
            "name what to forget: --project, --before or --closed",
        )
        .next("roj forget --before 2026-01-01"));
    }
    let before = match &args.before {
        Some(d) => Some(clock::parse(d).filter(|_| d.len() == 10).ok_or_else(|| {
            Error::new(
                Kind::Usage,
                format!("--before wants a date like 2026-12-01, not {d}"),
            )
        })?),
        None => None,
    };
    let profile = profile::current(ctx)?;
    if ctx.profile_override.is_some() && !profile::known(ctx)?.contains(&profile) {
        return Err(Error::new(
            Kind::NotFound,
            format!("no profile named {profile} on this machine"),
        )
        .next("roj history --all"));
    }
    let memory = profile::memory(ctx, &profile)?;
    let project = match args.project.as_deref() {
        Some(".") => Some(journal::project_id(ctx)),
        other => other.map(str::to_string),
    };

    let journal = Journal::open(ctx, &memory)?;
    let mut ids = BTreeSet::new();
    let mut lines = 0;
    if project.is_some() || before.is_some() {
        ids = forgotten::matching(
            &journal.read()?,
            &Rule::now(&memory.profile, project.clone(), before),
        );
        lines = count_lines(&journal, &ids)?;
    }
    let ledgers = if args.closed {
        closed_ledgers(ctx)
    } else {
        Vec::new()
    };
    // On a sync profile the runs to remove are chosen after the pull, so a filter goes to the
    // repository even when this machine's clone holds no match.
    let on_sync = memory.kind == StoreKind::Sync && (project.is_some() || before.is_some());
    if ids.is_empty() && ledgers.is_empty() && !on_sync {
        return Ok(result(&profile, 0, 0, project, 0, false));
    }

    let summary = if on_sync {
        // This machine's copy may hold none of the runs; the repository decides, after the pull.
        format!(
            "Remove the journal lines of the matching runs of profile {profile} from this machine's file now and from each other machine's file at its next sync, in the private repository (Git's history there keeps them), and {} closed ledgers? This machine's copy holds {lines} such lines of {} runs.",
            ledgers.len(),
            ids.len()
        )
    } else {
        format!(
            "Remove {lines} journal lines of {} runs from profile {profile} and {} closed ledgers?",
            ids.len(),
            ledgers.len()
        )
    };
    if !args.yes {
        if on_sync {
            return Err(
                Error::new(Kind::Refused, format!("{summary} Nothing was removed."))
                    .next("roj forget ... --yes"),
            );
        }
        if !ask.confirm(&summary, "Remove them?") {
            return Err(
                Error::new(Kind::Refused, "not confirmed; nothing was removed")
                    .next("run it again with --yes, or on a terminal"),
            );
        }
    }

    let (removed, runs) = if on_sync {
        // The runs are chosen again after the pull, so runs another machine pushed count too.
        sync::forget_everywhere(ctx, &memory, project.as_deref(), before)?
    } else if ids.is_empty() {
        (0, 0)
    } else {
        let _guard = journal.lock(journal.own_path(), true)?;
        // A project store is shared through Git: the rule keeps a merge from bringing the lines back.
        journal.record_forget(&Rule::now(&memory.profile, project.clone(), before))?;
        (
            journal.rewrite_locked(journal.own_path(), &|id| ids.contains(id))?,
            ids.len(),
        )
    };
    for file in &ledgers {
        atomic_file::remove_file(file)?;
    }
    Ok(result(
        &profile,
        removed,
        runs,
        project,
        ledgers.len(),
        on_sync,
    ))
}

fn result(
    profile: &str,
    lines: usize,
    runs: usize,
    project: Option<String>,
    ledgers: usize,
    on_sync: bool,
) -> ForgetResult {
    ForgetResult {
        profile: profile.into(),
        lines,
        runs,
        project,
        ledgers,
        history_kept_in_git: on_sync && lines > 0,
        other_machines_at_next_sync: on_sync,
    }
}

/// How many lines of the runs `ids` the journal's files hold now (a run has one line per
/// snapshot), so the question shows what the answer would remove.
fn count_lines(journal: &Journal, ids: &BTreeSet<String>) -> Result<usize> {
    let mut n = 0;
    for file in journal.readable() {
        let Some(text) = atomic_file::read_to_string_if_exists(file)? else {
            continue;
        };
        n += text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|v| {
                v.get("id")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|id| ids.contains(id))
                    && v.get("profile").and_then(serde_json::Value::as_str)
                        == Some(journal.memory.profile.as_str())
            })
            .count();
    }
    Ok(n)
}

/// Ledgers whose state is `done` or `stopped` and that nothing has touched for 30 days.
fn closed_ledgers(ctx: &Ctx) -> Vec<PathBuf> {
    let root = ctx.dirs.data.join("ledgers");
    let cutoff = clock::now_secs() - LEDGER_DAYS * 86_400;
    let mut out = Vec::new();
    let Ok(projects) = atomic_file::read_dir(&root) else {
        return out;
    };
    for project in projects.filter_map(std::result::Result::ok) {
        let Ok(files) = atomic_file::read_dir(project.path()) else {
            continue;
        };
        for file in files.filter_map(std::result::Result::ok) {
            let path = file.path();
            let old = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_some_and(|d| i64::try_from(d.as_secs()).is_ok_and(|s| s < cutoff));
            let closed = std::fs::read_to_string(&path).is_ok_and(|t| {
                t.lines()
                    .skip(1)
                    .take_while(|l| *l != "---")
                    .any(|l| matches!(l.trim(), "state: done" | "state: stopped"))
            });
            if path.extension().is_some_and(|x| x == "md") && old && closed {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

impl Report for ForgetResult {
    fn view(&self, v: &mut View) {
        let scope = self
            .project
            .as_ref()
            .map_or(String::new(), |p| format!(" of project {p}"));
        if self.lines == 0 && self.ledgers == 0 {
            if self.other_machines_at_next_sync {
                v.answer(
                    Mark::Ok,
                    format!(
                        "No lines{scope} matched here; the forget is recorded for other machines"
                    ),
                );
            } else {
                v.answer(
                    Mark::Nothing,
                    format!(
                        "Nothing to forget{scope} in profile {}; nothing changed",
                        self.profile
                    ),
                );
            }
        } else {
            v.answer(
                Mark::Ok,
                format!(
                    "Forgot {} {}{scope} from profile {}",
                    self.lines,
                    plural(self.lines, "line", "lines"),
                    self.profile
                ),
            );
        }
        if self.ledgers > 0 {
            v.pairs(vec![(
                "Ledgers",
                format!(
                    "{} closed {} removed",
                    self.ledgers,
                    plural(self.ledgers, "ledger", "ledgers")
                ),
            )]);
        }
        let mut notes: Vec<String> = Vec::new();
        if self.other_machines_at_next_sync {
            notes.push(format!(
                "Other machines remove their lines of the matching runs ({} seen here) at their next roj sync.",
                self.runs
            ));
        }
        if self.history_kept_in_git {
            notes
                .push("The private repository's Git history still holds the removed lines.".into());
        }
        for n in notes {
            v.paragraph(n);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut head = format!("forgot: {} lines  profile: {}", self.lines, self.profile);
        if let Some(p) = &self.project {
            let _ = write!(head, "  project: {p}");
        }
        let mut lines = vec![head];
        if self.ledgers > 0 {
            lines.push(format!("ledgers: {} closed ledgers removed", self.ledgers));
        }
        if self.other_machines_at_next_sync {
            lines.push(format!(
                "other machines: each removes its lines of the matching runs ({} seen now) at its next roj sync",
                self.runs
            ));
        }
        if self.history_kept_in_git {
            lines.push(
                "kept: the private repository's Git history still holds the removed lines".into(),
            );
        }
        lines
    }
}
