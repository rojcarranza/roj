//! `roj list`: every registered skill with its source, commit, scope and state.

use crate::error::Result;
use crate::output::Output;
use crate::paths::ScopeKind;
use crate::registry::{Ctx, short, skills_in};
use crate::state::State;
use serde_json::json;

pub struct ListArgs {
    pub scope: Option<ScopeKind>,
    pub state: Option<State>,
}

pub fn list(ctx: &Ctx, args: &ListArgs) -> Result<Output> {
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
    let mut lines = vec![format!("skills[{}]:", rows.len())];
    for r in &rows {
        lines.push(format!(
            "  {}  {}  {}  {}  {}",
            r.name,
            r.scope.name(),
            r.commit.as_deref().map_or("-", short),
            r.state.name(),
            r.description
        ));
    }
    let json = json!({
        "skills": rows.iter().map(|r| json!({
            "name": r.name,
            "source": r.source,
            "repo": r.repo,
            "commit": r.commit,
            "scope": r.scope.name(),
            "state": r.state.name(),
            "description": r.description,
            "path": crate::paths::display(&r.work_dir),
        })).collect::<Vec<_>>(),
    });
    let out = Output::new(json, lines);
    Ok(if rows.is_empty() {
        out.next("roj add <source>")
    } else {
        out
    })
}
