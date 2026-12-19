//! The result of `roj update`: what each skill did, and the lines and JSON that say so.

use super::tools::ToolChange;
use super::{Outcome, Plan, Planned, resolve_hint};
use crate::error::Kind;
use crate::output::Report;
use crate::state::State;
use serde::Serialize;
use std::fmt::Write as _;

#[derive(Debug, Serialize)]
pub struct UpdateResult {
    /// Took upstream because the copy had no edits.
    pub updated: Vec<String>,
    /// Edits and upstream changes merged.
    pub merged: Vec<SkillFiles>,
    /// Already at upstream's files; only the lock moves, or nothing does.
    pub unchanged: Vec<String>,
    pub added: Vec<String>,
    /// What upstream changed in each skill it wrote, whatever the copy's edits.
    pub changed_upstream: Vec<SkillFiles>,
    /// Conflicts that `--resolve` settled, with the files it settled.
    pub resolved: Vec<SkillFiles>,
    /// Skills not written because a file clashed; each file says why.
    pub conflicts: Vec<ConflictedSkill>,
    pub scripts_changed: Vec<ChangedScript>,
    /// Tools of a collection registered whole that were added, changed or gone, each with
    /// the lines that changed; none of them ran.
    pub tools_changed: Vec<ToolChange>,
    /// Lock lines whose skill the source no longer has.
    pub gone: Vec<String>,
    pub skipped: Vec<SkippedSkill>,
    /// The trust line, present only when the update wrote something.
    pub trust: Option<String>,
    /// The command that takes the update back, present only when it wrote something.
    pub undo: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SkillFiles {
    pub skill: String,
    pub files: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ConflictedSkill {
    pub skill: String,
    pub files: Vec<ConflictedFile>,
}

#[derive(Debug, Serialize)]
pub struct ConflictedFile {
    pub path: String,
    pub why: String,
}

#[derive(Debug, Serialize)]
pub struct ChangedScript {
    pub skill: String,
    pub file: String,
}

#[derive(Debug, Serialize)]
pub struct SkippedSkill {
    pub skill: String,
    pub state: State,
    pub way_out: String,
}

pub(super) fn from_plan(plan: &Plan, summary: &str) -> UpdateResult {
    let with_outcome =
        |o: Outcome| -> Vec<&Planned> { plan.planned.iter().filter(|p| p.outcome == o).collect() };
    let names = |v: &[&Planned]| v.iter().map(|p| p.name()).collect::<Vec<_>>();
    let merged = with_outcome(Outcome::Merged);
    let mut unchanged = plan.current.clone();
    unchanged.extend(with_outcome(Outcome::Unchanged).iter().map(|p| p.name()));
    unchanged.sort();
    let wrote = !plan.planned.is_empty() || !plan.tools.is_empty();
    UpdateResult {
        updated: names(&with_outcome(Outcome::Updated)),
        merged: merged
            .iter()
            .map(|p| SkillFiles {
                skill: p.name(),
                files: p.files.clone(),
            })
            .collect(),
        unchanged,
        added: names(&with_outcome(Outcome::Added)),
        changed_upstream: plan
            .planned
            .iter()
            .filter(|p| !p.upstream_files.is_empty())
            .map(|p| SkillFiles {
                skill: p.name(),
                files: p.upstream_files.clone(),
            })
            .collect(),
        resolved: plan
            .planned
            .iter()
            .filter(|p| !p.resolved.is_empty())
            .map(|p| SkillFiles {
                skill: p.name(),
                files: p.resolved.clone(),
            })
            .collect(),
        conflicts: plan
            .conflicts
            .iter()
            .map(|c| ConflictedSkill {
                skill: c.name.clone(),
                files: c
                    .files
                    .iter()
                    .map(|(path, why)| ConflictedFile {
                        path: path.clone(),
                        why: why.describe(),
                    })
                    .collect(),
            })
            .collect(),
        scripts_changed: plan
            .planned
            .iter()
            .flat_map(|p| {
                p.scripts.iter().map(move |s| ChangedScript {
                    skill: p.name(),
                    file: s.clone(),
                })
            })
            .collect(),
        tools_changed: plan.tools.iter().flat_map(|t| t.changes.clone()).collect(),
        gone: plan.gone.clone(),
        skipped: plan
            .skipped
            .iter()
            .map(|(name, state)| SkippedSkill {
                skill: name.clone(),
                state: *state,
                way_out: state.way_out().into(),
            })
            .collect(),
        trust: wrote.then(|| summary.to_string()),
        undo: wrote.then(|| "roj update --undo".into()),
    }
}

impl Report for UpdateResult {
    fn lines(&self) -> Vec<String> {
        let mut head = format!(
            "updated: {}  merged: {}  unchanged: {}  conflicts: {}",
            self.updated.len(),
            self.merged.len(),
            self.unchanged.len(),
            self.conflicts.len()
        );
        if !self.added.is_empty() {
            let _ = write!(head, "  added: {}", self.added.len());
        }
        let mut lines = vec![head];
        lines.extend(self.trust.clone());
        let mut list = |title: &str, rows: Vec<String>| {
            if !rows.is_empty() {
                lines.push(format!("{title}[{}]:", rows.len()));
                lines.extend(rows.into_iter().map(|r| format!("  {r}")));
            }
        };
        let with_files = |rows: &[SkillFiles]| {
            rows.iter()
                .map(|r| format!("{}  files: {}", r.skill, r.files.join(", ")))
                .collect()
        };
        list("changed-upstream", with_files(&self.changed_upstream));
        list("merged", with_files(&self.merged));
        list("resolved", with_files(&self.resolved));
        list("added", self.added.clone());
        list(
            "conflicts",
            self.conflicts
                .iter()
                .flat_map(|c| {
                    c.files
                        .iter()
                        .map(move |f| format!("{}  {}: {}", c.skill, f.path, f.why))
                })
                .collect(),
        );
        list(
            "scripts-changed",
            self.scripts_changed
                .iter()
                .map(|s| format!("{}  {}", s.skill, s.file))
                .collect(),
        );
        list(
            "gone",
            self.gone
                .iter()
                .map(|g| format!("{g}  no longer in its source; roj remove {g}"))
                .collect(),
        );
        list(
            "skipped",
            self.skipped
                .iter()
                .map(|s| format!("{}  {}; way out: {}", s.skill, s.state.name(), s.way_out))
                .collect(),
        );
        if !self.tools_changed.is_empty() {
            lines.push(format!("tools-changed[{}]:", self.tools_changed.len()));
            for t in &self.tools_changed {
                let mut head = format!("  {}  {}", t.tool, t.change);
                if let Some(s) = &t.script {
                    let _ = write!(head, "  script: {s}");
                }
                if t.allow_lost {
                    let _ = write!(
                        head,
                        "  allow withdrawn; read it, then roj tool allow {} --version <the version roj show prints>",
                        t.tool
                    );
                }
                lines.push(head);
                lines.extend(t.diff.iter().map(|d| format!("    {d}")));
            }
        }
        if let Some(undo) = &self.undo {
            lines.push(format!("undo: {undo}"));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        Some(if self.conflicts.is_empty() {
            "roj list".into()
        } else {
            resolve_hint(
                &self
                    .conflicts
                    .iter()
                    .map(|c| c.skill.as_str())
                    .collect::<Vec<_>>(),
            )
        })
    }

    /// Some skills updated and some did not: the run is not a clean success.
    fn exit(&self) -> u8 {
        if self.conflicts.is_empty() {
            0
        } else {
            Kind::Conflict.exit_code()
        }
    }
}
