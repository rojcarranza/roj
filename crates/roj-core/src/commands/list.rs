//! `roj list`: every registered skill with its source, commit, scope and state.

use crate::error::Result;
use crate::output::Report;
use crate::paths::ScopeKind;
use crate::registry::{Ctx, short, skills_in};
use crate::state::State;
use serde::Serialize;

pub struct ListArgs {
    pub scope: Option<ScopeKind>,
    pub state: Option<State>,
}

pub fn list(ctx: &Ctx, args: &ListArgs) -> Result<ListResult> {
    let mut rows = Vec::new();
    for scope in ctx.scopes() {
        if args.scope.is_some_and(|k| k != scope.kind) {
            continue;
        }
        for info in skills_in(ctx, &scope)? {
            if args.state.is_none_or(|s| s == info.state) {
                rows.push(info);
            }
        }
    }
    let skills = rows
        .into_iter()
        .map(|r| SkillRow {
            path: crate::paths::display(&r.work_dir),
            name: r.name,
            source: r.source,
            repo: r.repo,
            commit: r.commit,
            scope: r.scope,
            state: r.state,
            description: r.description,
        })
        .collect();
    Ok(ListResult { skills })
}

#[derive(Debug, Serialize)]
pub struct ListResult {
    pub skills: Vec<SkillRow>,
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
}

impl Report for ListResult {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("skills[{}]:", self.skills.len())];
        for r in &self.skills {
            lines.push(format!(
                "  {}  {}  {}  {}  {}",
                r.name,
                r.scope.name(),
                r.commit.as_deref().map_or("-", short),
                r.state.name(),
                r.description
            ));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        self.skills.is_empty().then(|| "roj add <source>".into())
    }
}
