//! `roj list`: every registered skill with its source, commit, scope and state, and with
//! `--tools` every registered tool.

use crate::commands::tool::ToolRow;
use crate::error::Result;
use crate::output::Report;
use crate::paths::ScopeKind;
use crate::registry::{Ctx, short, skills_in};
use crate::state::State;
use crate::tool;
use serde::Serialize;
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

impl Report for ListResult {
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
