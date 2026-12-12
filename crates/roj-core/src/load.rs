//! `roj load`: where a registered skill's files are, so the host reads them by path.
//! The journal line, `--run` and the routing fields arrive with the journal.

use crate::error::{Error, Kind, Result};
use crate::output::Output;
use crate::paths::{ScopeKind, display};
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::skill;
use crate::state::State;
use serde_json::json;

pub struct LoadArgs {
    pub names: Vec<String>,
    pub scope: Option<ScopeKind>,
}

pub fn load(ctx: &Ctx, args: &LoadArgs) -> Result<Output> {
    let mut all: Vec<SkillInfo> = Vec::new();
    // Project first: inside a project, the project's pin is the one that loads.
    for scope in ctx.scopes() {
        if args.scope.is_some_and(|k| k != scope.kind) {
            continue;
        }
        all.extend(skills_in(ctx, &scope)?);
    }

    let mut chosen = Vec::new();
    for name in &args.names {
        // A copy that can be read wins over one that cannot, whichever scope holds it.
        let hit = all
            .iter()
            .find(|i| &i.name == name && i.state.loadable())
            .or_else(|| all.iter().find(|i| &i.name == name));
        let Some(info) = hit else {
            let tail = name.rsplit('/').next().unwrap_or(name);
            let mut near: Vec<&str> = all
                .iter()
                .filter(|i| i.skill == tail || i.name.contains(tail))
                .map(|i| i.name.as_str())
                .collect();
            if near.is_empty() {
                near = all.iter().take(8).map(|i| i.name.as_str()).collect();
            }
            return Err(
                Error::new(Kind::NotRegistered, format!("{name} is not registered"))
                    .next(format!("registered: {}", near.join(", "))),
            );
        };
        if !info.state.loadable() {
            return Err(Error::new(
                Kind::State,
                format!(
                    "{name} is {}: its working copy cannot be read",
                    info.state.name()
                ),
            )
            .next(info.state.way_out()));
        }
        chosen.push(info);
    }

    let mut lines = Vec::new();
    let mut rows = Vec::new();
    for info in &chosen {
        let files = skill::file_list(&info.work_dir)?;
        lines.push(format!(
            "loaded: {}  state: {}  scope: {}",
            info.name,
            info.state.name(),
            info.scope.name()
        ));
        if !matches!(info.state, State::Current | State::Edited) {
            lines.push(format!(
                "warning: {} is {}; way out: {}",
                info.name,
                info.state.name(),
                info.state.way_out()
            ));
        }
        lines.push(format!("path: {}", display(&info.work_dir)));
        lines.push(format!("files[{}]: {}", files.len(), files.join(", ")));
        rows.push(json!({
            "name": info.name,
            "state": info.state.name(),
            "scope": info.scope.name(),
            "commit": info.commit,
            "description": info.description,
            "path": display(&info.work_dir),
            "files": files,
        }));
    }
    Ok(Output::new(json!({ "loaded": rows }), lines).next("read SKILL.md at path"))
}
