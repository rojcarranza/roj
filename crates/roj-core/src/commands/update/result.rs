//! The result of `roj update`: what each skill did, and the lines and JSON that say so.

use super::tools::ToolChange;
use super::{Outcome, Plan, Planned, resolve_hint};
use crate::error::Kind;
use crate::output::Report;
use crate::state::State;
use crate::view::{Cell, Mark, Row, View, plural};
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
    /// The trust facts said for a person, for the text view.
    #[serde(skip)]
    trust_words: String,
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

pub(super) fn from_plan(plan: &Plan, summary: &str, trust_words: String) -> UpdateResult {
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
        trust_words,
    }
}

fn tool_row(t: &ToolChange) -> Row {
    let mut notes = vec![t.change.clone()];
    if let Some(s) = &t.script {
        notes.push(format!("script {s}"));
    }
    if t.allow_lost {
        notes.push(format!(
            "allow withdrawn; read it, then roj tool allow {} --version <the version roj show prints>",
            t.tool
        ));
    }
    Row::new(vec![
        Cell::Mark(if t.allow_lost {
            Mark::Attention
        } else {
            Mark::Plain
        }),
        Cell::name(t.tool.clone()),
        Cell::dim(notes.join(", ")),
    ])
    .detail(t.diff.clone())
}

impl UpdateResult {
    /// Something was written, so there is something to undo and to say.
    fn changed(&self) -> bool {
        !(self.updated.is_empty()
            && self.merged.is_empty()
            && self.added.is_empty()
            && self.resolved.is_empty()
            && self.tools_changed.is_empty())
    }

    fn answer(&self) -> (Mark, String) {
        let skills = |n: usize| format!("{n} {}", plural(n, "skill", "skills"));
        let mut parts: Vec<String> = Vec::new();
        let wrote = self.updated.len() + self.added.len();
        if wrote > 0 {
            parts.push(format!("updated {}", skills(wrote)));
        }
        if !self.merged.is_empty() {
            parts.push(format!(
                "merged your edits into {}",
                skills(self.merged.len())
            ));
        }
        if !self.resolved.is_empty() {
            parts.push(format!("settled {}", skills(self.resolved.len())));
        }
        if !self.conflicts.is_empty() {
            parts.push(format!("{} clashed", skills(self.conflicts.len())));
        }
        if !self.tools_changed.is_empty() {
            parts.push(format!(
                "{} {} changed",
                self.tools_changed.len(),
                plural(self.tools_changed.len(), "tool", "tools")
            ));
        }
        if parts.is_empty() {
            let sources: std::collections::BTreeSet<&str> = self
                .unchanged
                .iter()
                .filter_map(|n| n.split_once('/').map(|(s, _)| s))
                .collect();
            let text = match (self.unchanged.len(), sources.len()) {
                (0, _) => "Nothing to update".to_string(),
                (n, 1) => format!(
                    "{}: no upstream change to its {}; nothing to update",
                    sources.iter().next().copied().unwrap_or_default(),
                    skills(n)
                ),
                (n, s) => format!(
                    "No upstream change to {} from {s} sources; nothing to update",
                    skills(n)
                ),
            };
            return (Mark::Nothing, text);
        }
        let text = parts.join(" · ");
        let mut chars = text.chars();
        let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
        let text = first.map_or(text.clone(), |f| f + chars.as_str());
        let mark = if self.conflicts.is_empty() {
            Mark::Ok
        } else {
            Mark::Attention
        };
        (mark, text)
    }
}

impl Report for UpdateResult {
    fn view(&self, v: &mut View) {
        let (mark, text) = self.answer();
        v.answer(mark, text);
        let files_of = |name: &str| {
            self.changed_upstream
                .iter()
                .find(|f| f.skill == name)
                .map(|f| f.files.join(", "))
                .unwrap_or_default()
        };
        let mut rows: Vec<Row> = Vec::new();
        for (names, what) in [(&self.updated, "updated"), (&self.added, "added")] {
            rows.extend(names.iter().map(|n| {
                Row::new(vec![
                    Cell::name(n.clone()),
                    Cell::dim(what),
                    Cell::dim(files_of(n)),
                ])
            }));
        }
        let with_files = |list: &[SkillFiles], what: &'static str| -> Vec<Row> {
            list.iter()
                .map(|s| {
                    Row::new(vec![
                        Cell::name(s.skill.clone()),
                        Cell::dim(what),
                        Cell::dim(s.files.join(", ")),
                    ])
                })
                .collect()
        };
        rows.extend(with_files(&self.merged, "merged with your edits"));
        rows.extend(with_files(&self.resolved, "settled"));
        v.section("Changed").table(rows);
        v.section("Clashes").table(
            self.conflicts
                .iter()
                .map(|c| {
                    Row::new(vec![Cell::Mark(Mark::Fail), Cell::name(c.skill.clone())]).detail(
                        c.files
                            .iter()
                            .map(|f| format!("{}: {}", f.path, f.why))
                            .collect(),
                    )
                })
                .collect(),
        );
        v.section("Scripts changed; read them before they run")
            .table(
                self.scripts_changed
                    .iter()
                    .map(|s| Row::new(vec![Cell::name(s.skill.clone()), Cell::dim(s.file.clone())]))
                    .collect(),
            );
        v.section("Tools")
            .table(self.tools_changed.iter().map(tool_row).collect());
        v.section("No longer in their source").table(
            self.gone
                .iter()
                .map(|g| {
                    Row::new(vec![
                        Cell::name(g.clone()),
                        Cell::dim(format!("roj remove {g}")),
                    ])
                })
                .collect(),
        );
        v.section("Left alone").table(
            self.skipped
                .iter()
                .map(|s| {
                    Row::new(vec![Cell::name(s.skill.clone()), Cell::dim(s.state.name())])
                        .detail(vec![crate::view::friendly_text(&s.way_out)])
                })
                .collect(),
        );
        let mut notes: Vec<String> = Vec::new();
        if self.changed() {
            notes.extend(self.trust.as_ref().map(|_| self.trust_words.clone()));
            notes.extend(self.undo.as_ref().map(|u| format!("Undo: {u}")));
        }
        if !notes.is_empty() {
            v.context(notes.join(" · "));
        }
        if let Some(n) = self
            .next()
            .filter(|_| !self.conflicts.is_empty() || self.changed())
        {
            v.next(n, None);
        }
    }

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
