//! `roj sync`: brings a profile's journal to and from its private Git repository.
//! A profile whose store is `local` is never read by it.

use crate::error::{Error, Kind, Result};
use crate::output::Report;
use crate::profile::{self, StoreKind};
use crate::registry::Ctx;
use crate::sync as engine;
use serde::Serialize;

pub struct SyncArgs {
    /// Say what would be pushed; touch no remote.
    pub dry_run: bool,
}

#[derive(Debug, Serialize)]
pub struct SyncRow {
    pub profile: String,
    pub store: StoreKind,
    /// `synced`, `skipped` (the remote could not be reached), `dry-run`, or `not synced`.
    pub status: String,
    pub pulled: usize,
    pub from_machines: usize,
    pub pushed: usize,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SyncResult {
    pub profiles: Vec<SyncRow>,
}

pub fn sync(ctx: &Ctx, args: &SyncArgs) -> Result<SyncResult> {
    let names = if ctx.profile_override.is_some() {
        vec![profile::current(ctx)?]
    } else {
        let mut all = profile::known(ctx)?;
        let current = profile::current(ctx)?;
        if !all.contains(&current) {
            all.push(current);
            all.sort();
        }
        all
    };
    let mut memories = Vec::new();
    for name in names {
        let memory = profile::memory(ctx, &name)?;
        memories.push((name, memory));
    }
    if !args.dry_run {
        ctx.progress.expect(
            memories
                .iter()
                .filter(|(_, m)| m.kind == StoreKind::Sync)
                .count(),
        );
    }
    let mut profiles = Vec::new();
    for (name, memory) in memories {
        let row = match memory.kind {
            StoreKind::Sync => {
                let o = engine::run(ctx, &memory, args.dry_run)?;
                SyncRow {
                    profile: name,
                    store: memory.kind,
                    status: match (&o.skipped, args.dry_run) {
                        (Some(_), _) => "skipped",
                        (None, true) => "dry-run",
                        (None, false) => "synced",
                    }
                    .into(),
                    pulled: o.pulled,
                    from_machines: o.from_machines,
                    pushed: o.pushed,
                    note: o.skipped,
                }
            }
            StoreKind::Local | StoreKind::Project => SyncRow {
                note: Some(
                    if memory.kind == StoreKind::Local {
                        "local, not synced"
                    } else {
                        "project store, shared by the project's own repository"
                    }
                    .into(),
                ),
                profile: name,
                store: memory.kind,
                status: "not synced".into(),
                pulled: 0,
                from_machines: 0,
                pushed: 0,
            },
        };
        profiles.push(row);
    }
    if profiles.is_empty() {
        return Err(Error::new(Kind::NotFound, "no profile to sync"));
    }
    Ok(SyncResult { profiles })
}

impl Report for SyncResult {
    fn lines(&self) -> Vec<String> {
        self.profiles
            .iter()
            .map(|p| match p.status.as_str() {
                "synced" => format!(
                    "profile: {}  pulled: {}  from: {} machines  pushed: {}",
                    p.profile, p.pulled, p.from_machines, p.pushed
                ),
                "dry-run" => format!(
                    "profile: {}  would push: {}  from: {} machines",
                    p.profile, p.pushed, p.from_machines
                ),
                "skipped" => format!(
                    "profile: {}  skipped: {}",
                    p.profile,
                    p.note.as_deref().unwrap_or("remote not reached")
                ),
                _ => format!(
                    "profile: {}  {}",
                    p.profile,
                    p.note.as_deref().unwrap_or("not synced")
                ),
            })
            .collect()
    }
}
