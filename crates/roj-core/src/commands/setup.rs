//! `roj setup`: this machine's profile and where each profile keeps its journal.
//! Writing the skill to hosts and proposing checks arrive with the skill and host pieces.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::profile::{self, StoreKind};
use crate::registry::Ctx;
use serde::Serialize;
use std::fmt::Write as _;

pub struct SetupArgs {
    /// The machine's profile; the profile `--memory` and `--remote` apply to.
    pub profile: Option<String>,
    /// `local`, `sync` or `project`.
    pub memory: Option<String>,
    /// The private repository of a `sync` store.
    pub remote: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SetupResult {
    pub profile: String,
    pub memory: StoreKind,
    pub remote: Option<String>,
    pub file: String,
    pub changed: bool,
}

pub fn setup(ctx: &Ctx, args: &SetupArgs) -> Result<SetupResult> {
    let file = ctx.machine().manifest;
    let mut manifest = Manifest::load(&file)?;
    let before = atomic_file::read_to_string_if_exists(&file)?;
    if let Some(p) = &args.profile {
        profile::check_name(p)?;
        manifest.set_profile(p);
    }
    let target = match &args.profile {
        Some(p) => p.clone(),
        None => profile::current(ctx)?,
    };
    if let Some(m) = &args.memory {
        if StoreKind::parse(m).is_none() {
            return Err(Error::new(
                Kind::Usage,
                format!("--memory is local, sync or project, not {m}"),
            ));
        }
        let have = manifest.profile_memory(&target).remote;
        if m == "sync" && args.remote.is_none() && have.is_none() {
            return Err(Error::new(
                Kind::Usage,
                "a profile that syncs needs the private repository it syncs to",
            )
            .next(format!(
                "roj setup --profile {target} --memory sync --remote github.com/<you>/roj-memory"
            )));
        }
        manifest.put_profile_memory(&target, Some(m), args.remote.as_deref())?;
    } else if args.remote.is_some() {
        return Err(Error::new(Kind::Usage, "--remote goes with --memory sync"));
    }
    let wrote = args.profile.is_some() || args.memory.is_some();
    if wrote {
        manifest.save()?;
    }
    let changed = wrote && atomic_file::read_to_string_if_exists(&file)? != before;
    let profile = profile::current(ctx)?;
    let memory = profile::memory(ctx, &profile)?;
    Ok(SetupResult {
        profile,
        memory: memory.kind,
        remote: memory.remote,
        file: display(&file),
        changed,
    })
}

impl Report for SetupResult {
    fn lines(&self) -> Vec<String> {
        let mut head = format!("profile: {}  memory: {}", self.profile, self.memory.name());
        if let Some(r) = &self.remote {
            let _ = write!(head, "  remote: {r}");
        }
        vec![head, format!("file: {}", self.file)]
    }

    fn next(&self) -> Option<String> {
        (self.memory == StoreKind::Sync).then(|| "roj sync".into())
    }
}
