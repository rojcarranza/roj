//! `roj load`: where a registered skill's files are, so the host reads them by path.
//! The journal line, `--run` and the routing fields arrive with the journal.

use crate::error::{Error, Kind, Result};
use crate::output::Report;
use crate::paths::{ScopeKind, display};
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::skill;
use crate::state::State;
use serde::Serialize;

pub struct LoadArgs {
    pub names: Vec<String>,
    pub scope: Option<ScopeKind>,
}

pub fn load(ctx: &Ctx, args: &LoadArgs) -> Result<LoadResult> {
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
        let hit = all.iter().find(|i| &i.name == name);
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
            let next = if near.is_empty() {
                "roj add <source>".to_string()
            } else {
                format!("registered: {}", near.join(", "))
            };
            return Err(
                Error::new(Kind::NotRegistered, format!("{name} is not registered")).next(next),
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

    let mut loaded = Vec::new();
    for info in &chosen {
        loaded.push(LoadedSkill {
            name: info.name.clone(),
            state: info.state,
            scope: info.scope,
            commit: info.commit.clone(),
            description: info.description.clone(),
            path: display(&info.work_dir),
            files: skill::file_list(&info.work_dir)?,
        });
    }
    Ok(LoadResult { loaded })
}

#[derive(Debug, Serialize)]
pub struct LoadResult {
    pub loaded: Vec<LoadedSkill>,
}

#[derive(Debug, Serialize)]
pub struct LoadedSkill {
    pub name: String,
    pub state: State,
    pub scope: ScopeKind,
    pub commit: Option<String>,
    pub description: String,
    pub path: String,
    pub files: Vec<String>,
}

impl Report for LoadResult {
    fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for s in &self.loaded {
            lines.push(format!(
                "loaded: {}  state: {}  scope: {}",
                s.name,
                s.state.name(),
                s.scope.name()
            ));
            if !matches!(s.state, State::Current | State::Edited) {
                lines.push(format!(
                    "warning: {} is {}; way out: {}",
                    s.name,
                    s.state.name(),
                    s.state.way_out()
                ));
            }
            lines.push(format!("path: {}", s.path));
            lines.push(format!("files[{}]: {}", s.files.len(), s.files.join(", ")));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        Some("read SKILL.md at path".into())
    }
}
