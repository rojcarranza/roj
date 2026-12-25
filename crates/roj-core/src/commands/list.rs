//! `roj list`: every registered skill with its source, commit, scope and state, and with
//! `--tools` every registered tool.

use crate::commands::tool::ToolRow;
use crate::error::Result;
use crate::follow;
use crate::output::Report;
use crate::paths::ScopeKind;
use crate::registry::{Ctx, short, skills_in};
use crate::state::State;
use crate::tool;
use crate::view::{Cell, Mark, Row, View, plural, state_words};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub struct ListArgs {
    pub scope: Option<ScopeKind>,
    pub state: Option<State>,
    pub tools: bool,
}

pub fn list(ctx: &Ctx, args: &ListArgs) -> Result<ListResult> {
    let mut every = Vec::new();
    for scope in ctx.scopes() {
        every.extend(skills_in(ctx, &scope)?);
    }
    let followed: BTreeSet<String> = follow::sources(ctx)?.into_iter().map(|s| s.name).collect();
    // One skill at two commits in two scopes: inside the project the project's pin applies,
    // and each row says what the other scope holds (architecture, conflicts).
    let elsewhere = |r: &crate::registry::SkillInfo| {
        every
            .iter()
            .find(|o| o.name == r.name && o.scope != r.scope && o.commit != r.commit)
            .map(|o| HeldElsewhere {
                scope: o.scope,
                commit: o.commit.clone(),
            })
    };
    let skills = every
        .iter()
        .filter(|r| args.scope.is_none_or(|k| k == r.scope))
        .filter(|r| args.state.is_none_or(|s| s == r.state))
        .map(|r| SkillRow {
            path: crate::paths::display(&r.work_dir),
            name: r.name.clone(),
            source: r.source.clone(),
            repo: r.repo.clone(),
            commit: r.commit.clone(),
            scope: r.scope,
            followed: r.scope == ScopeKind::Machine && followed.contains(&r.source),
            state: r.state,
            description: r.description.clone(),
            held_elsewhere: elsewhere(r),
        })
        .collect();
    let tools = if args.tools {
        Some(
            tool::all_tools(ctx)?
                .iter()
                .filter(|t| args.scope.is_none_or(|k| k == t.scope))
                .map(ToolRow::of)
                .collect(),
        )
    } else {
        None
    };
    Ok(ListResult { skills, tools })
}

#[derive(Debug, Serialize)]
pub struct ListResult {
    pub skills: Vec<SkillRow>,
    /// With `--tools`, every registered tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<ToolRow>>,
}

#[derive(Debug, Serialize)]
pub struct SkillRow {
    pub name: String,
    pub source: String,
    pub repo: String,
    pub commit: Option<String>,
    pub scope: ScopeKind,
    /// `roj route --refresh` keeps its source current.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub followed: bool,
    pub state: State,
    pub description: String,
    pub path: String,
    /// The same skill registered in the other scope at another commit.
    pub held_elsewhere: Option<HeldElsewhere>,
}

#[derive(Debug, Serialize)]
pub struct HeldElsewhere {
    pub scope: ScopeKind,
    pub commit: Option<String>,
}

/// A source's heading, noting the one commit its rows share and whether it is followed.
fn section(v: &mut View, source: &str, commit: Option<&str>, rows: &[&SkillRow]) {
    let mut note: Vec<&str> = commit.into_iter().collect();
    if rows.iter().any(|r| r.followed) {
        note.push("followed");
    }
    if note.is_empty() {
        v.section(source);
    } else {
        v.section_noted(source, note.join(", "));
    }
}

impl Report for ListResult {
    fn view(&self, v: &mut View) {
        if self.skills.is_empty() {
            v.answer(Mark::Nothing, "No skills are registered");
        } else {
            let sources: BTreeSet<&str> = self.skills.iter().map(|r| r.source.as_str()).collect();
            let mut answer = format!(
                "{} {} from {} {}",
                self.skills.len(),
                plural(self.skills.len(), "skill", "skills"),
                sources.len(),
                plural(sources.len(), "source", "sources"),
            );
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for r in &self.skills {
                if r.state != State::Current {
                    *counts.entry(state_words(r.state)).or_default() += 1;
                }
            }
            for (words, n) in &counts {
                let _ = write!(answer, " · {n} {words}");
            }
            let needs_you = self
                .skills
                .iter()
                .any(|r| !matches!(r.state, State::Current | State::Edited));
            v.answer(
                if needs_you {
                    Mark::Attention
                } else {
                    Mark::Plain
                },
                answer,
            );
        }
        let mut groups: BTreeMap<&str, Vec<&SkillRow>> = BTreeMap::new();
        for r in &self.skills {
            groups.entry(r.source.as_str()).or_default().push(r);
        }
        v.share_columns();
        for (source, rows) in groups {
            let commit = rows[0].commit.as_deref().map(short);
            let same = rows
                .iter()
                .all(|r| r.commit.as_deref().map(short) == commit);
            section(v, source, commit.filter(|_| same), &rows);
            v.table(
                rows.iter()
                    .map(|r| {
                        let own = r
                            .name
                            .strip_prefix(&format!("{source}/"))
                            .unwrap_or(&r.name);
                        let mut notes: Vec<String> = Vec::new();
                        if r.scope == ScopeKind::Project {
                            notes.push("project".into());
                        }
                        if r.state != State::Current {
                            notes.push(r.state.name().to_string());
                        }
                        if !same {
                            notes.push(r.commit.as_deref().map_or("-", short).to_string());
                        }
                        if let Some(h) = &r.held_elsewhere {
                            notes.push(format!(
                                "{} holds {}",
                                h.scope.name(),
                                h.commit.as_deref().map_or("-", short)
                            ));
                        }
                        let name = if notes.is_empty() {
                            Cell::name(own)
                        } else {
                            Cell::name_noted(own, notes.join(", "))
                        };
                        Row::new(vec![name, Cell::prose(r.description.clone())])
                    })
                    .collect(),
            );
        }
        if let Some(tools) = &self.tools {
            // Its columns are a mark, a name and notes, not the skills' name and description.
            v.own_columns()
                .section("Tools")
                .table(tools.iter().map(ToolRow::row).collect());
        }
        if self
            .skills
            .iter()
            .any(|r| r.description.chars().count() > 40)
        {
            v.context("Descriptions are cut to fit; roj show <skill> prints the whole text.");
        }
        match self.next() {
            Some(n) => v.next(n, None),
            None => v,
        };
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("skills[{}]:", self.skills.len())];
        for r in &self.skills {
            let mut line = format!(
                "  {}  {}  {}  {}",
                r.name,
                r.scope.name(),
                r.commit.as_deref().map_or("-", short),
                r.state.name()
            );
            if let Some(h) = &r.held_elsewhere {
                let _ = write!(
                    line,
                    "  {} holds {}",
                    h.scope.name(),
                    h.commit.as_deref().map_or("-", short)
                );
            }
            if r.followed {
                line.push_str("  followed");
            }
            let _ = write!(line, "  {}", r.description);
            lines.push(line);
        }
        if let Some(tools) = &self.tools {
            lines.push(format!("tools[{}]:", tools.len()));
            lines.extend(tools.iter().map(ToolRow::line));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        self.skills.is_empty().then(|| "roj add <source>".into())
    }
}
