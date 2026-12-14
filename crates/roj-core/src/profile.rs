//! Profiles: a name such as `work` or `personal`, and where each keeps its journal
//! (architecture, chapter 8; ADR-0014 and ADR-0015).

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::manifest::Manifest;
use crate::registry::Ctx;
use crate::skill::ensure_clean_name;
use serde::Serialize;
use std::collections::BTreeSet;

/// The profile of a person who never named one.
pub(crate) const DEFAULT: &str = "default";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StoreKind {
    /// The machine's data folder; nothing leaves the machine.
    Local,
    /// Also a private Git repository the person names.
    Sync,
    /// `.roj/journal.jsonl` in the project.
    Project,
}

impl StoreKind {
    pub fn name(self) -> &'static str {
        match self {
            StoreKind::Local => "local",
            StoreKind::Sync => "sync",
            StoreKind::Project => "project",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<StoreKind> {
        match text {
            "local" => Some(StoreKind::Local),
            "sync" => Some(StoreKind::Sync),
            "project" => Some(StoreKind::Project),
            _ => None,
        }
    }
}

/// A profile and the store its journal is kept in.
#[derive(Debug, Clone)]
pub(crate) struct Memory {
    pub profile: String,
    pub kind: StoreKind,
    /// The private repository of a `sync` store.
    pub remote: Option<String>,
}

/// A profile name is also a file name in the data folder, so it must be a safe one.
pub(crate) fn check_name(name: &str) -> Result<()> {
    ensure_clean_name(name).map_err(|_| {
        Error::new(Kind::Usage, format!("not a usable profile name: {name}"))
            .next("use letters, digits and dashes, such as work or personal")
    })
}

/// The profile this command runs as: `--profile` or `ROJ_PROFILE`, else the project's
/// `roj.toml`, else the machine's, else `default`.
pub(crate) fn current(ctx: &Ctx) -> Result<String> {
    if let Some(p) = &ctx.profile_override {
        check_name(p)?;
        return Ok(p.clone());
    }
    for scope in ctx.scopes() {
        if let Some(p) = Manifest::load(&scope.manifest)?.profile() {
            check_name(&p)?;
            return Ok(p);
        }
    }
    Ok(DEFAULT.into())
}

/// Where `profile` keeps its journal. A project that names the project store keeps every
/// profile's lines there, each marked with its profile; otherwise the profile's own table
/// decides, read from the machine's file only, and `local` is the default.
pub(crate) fn memory(ctx: &Ctx, profile: &str) -> Result<Memory> {
    check_name(profile)?;
    let scopes = ctx.scopes();
    for scope in &scopes {
        if Manifest::load(&scope.manifest)?.memory_store().as_deref() == Some("project") {
            return Ok(Memory {
                profile: profile.into(),
                kind: StoreKind::Project,
                remote: None,
            });
        }
    }
    // Only the machine's own file says where a profile's journal goes. A project's file comes
    // with a clone, so letting it name a remote would let any repository send a private
    // journal to an address it chose.
    let table = Manifest::load(&ctx.machine().manifest)?.profile_memory(profile);
    if let Some(text) = table.memory {
        let kind = StoreKind::parse(&text).ok_or_else(|| {
            Error::new(
                Kind::Parse,
                format!("profile {profile}: memory must be local, sync or project"),
            )
        })?;
        return Ok(Memory {
            profile: profile.into(),
            kind,
            remote: table.remote,
        });
    }
    Ok(Memory {
        profile: profile.into(),
        kind: StoreKind::Local,
        remote: None,
    })
}

/// Every profile this machine knows: named in a manifest, or holding a journal here. The
/// current profile is not added when it is neither, so a mistyped `--profile` shows.
pub(crate) fn known(ctx: &Ctx) -> Result<Vec<String>> {
    let mut names = BTreeSet::new();
    for scope in ctx.scopes() {
        names.extend(Manifest::load(&scope.manifest)?.profile_names());
    }
    let local = ctx.dirs.data.join("journal");
    if local.is_dir() {
        for entry in atomic_file::read_dir(&local)?.filter_map(std::result::Result::ok) {
            let path = entry.path();
            if path.extension().is_some_and(|x| x == "jsonl")
                && let Some(stem) = path.file_stem()
            {
                names.insert(stem.to_string_lossy().into_owned());
            }
        }
    }
    let synced = ctx.dirs.data.join("sync");
    if synced.is_dir() {
        for entry in atomic_file::read_dir(&synced)?.filter_map(std::result::Result::ok) {
            if entry.path().is_dir() {
                names.insert(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    // A project that keeps its own journal holds lines of every profile that worked in it.
    let project_journal = ctx.project_root().join(".roj").join("journal.jsonl");
    if let Some(text) = atomic_file::read_to_string_if_exists(&project_journal)? {
        for raw in text.lines() {
            if let Some(p) = serde_json::from_str::<serde_json::Value>(raw)
                .ok()
                .and_then(|v| {
                    v.get("profile")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
            {
                names.insert(p);
            }
        }
    }
    Ok(names
        .into_iter()
        .filter(|n| ensure_clean_name(n).is_ok())
        .collect())
}
