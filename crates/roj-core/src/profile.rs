//! Profiles: a name such as `work` or `personal`, and where each keeps its journal
//! (architecture, chapter 8; ADR-0014 and ADR-0015).

use crate::again;
use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::journal::{self, Journal, Line};
use crate::ledger;
use crate::manifest::Manifest;
use crate::registry::Ctx;
use crate::skill::ensure_clean_name;
use crate::wiki::Wiki;
use crate::wiki_ask;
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
    Ok(set(ctx)?.unwrap_or_else(|| DEFAULT.into()))
}

/// The profile the person set, by the option, the environment or a `roj.toml`.
fn set(ctx: &Ctx) -> Result<Option<String>> {
    if let Some(p) = &ctx.profile_override {
        check_name(p)?;
        return Ok(Some(p.clone()));
    }
    for scope in ctx.scopes() {
        if let Some(p) = Manifest::load(&scope.manifest)?.profile() {
            check_name(&p)?;
            return Ok(Some(p));
        }
    }
    Ok(None)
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

/// What a command names that belongs to a profile (ADR-0050).
#[derive(Debug, Clone, Copy)]
pub enum Named<'a> {
    Wiki(&'a str),
    /// A wiki to search, by any name a request can use for it: a wrong guess changes nothing.
    WikiToSearch(&'a str),
    Run(&'a str, RunCommand),
}

/// The command that names a run: each has its own hint and its own refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunCommand {
    Load,
    Run,
    Step,
    Done,
    Handoff,
}

/// The profile that a name led to, when none was set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chosen {
    pub profile: String,
    /// The name, such as `wiki notes` or `run k7m2`.
    #[serde(rename = "profile_from")]
    pub from: String,
}

impl Chosen {
    /// The line that opens the answer.
    pub fn line(&self) -> String {
        format!("profile: {} (from {})", self.profile, self.from)
    }
}

impl Ctx {
    /// Runs the command as the one profile that has what it names, when no profile is set.
    /// `typed` is the command as given, without `roj` and any `--profile`, for the hints.
    pub fn find_profile(&mut self, named: Named, typed: &str) -> Result<Option<Chosen>> {
        let chosen = find(self, named, typed)?;
        if let Some(c) = &chosen {
            self.profile_override = Some(c.profile.clone());
        }
        Ok(chosen)
    }
}

/// The one profile that has what `named` names, or none when a profile is set or the command
/// itself has the better answer. It only reads.
pub(crate) fn find(ctx: &Ctx, named: Named, typed: &str) -> Result<Option<Chosen>> {
    let set = set(ctx)?;
    let mut holders = match named {
        Named::Wiki(name) => with_wiki(ctx, called(name))?,
        Named::WikiToSearch(name) => {
            // The profile that is set has it under any of its names, also where another profile
            // has a wiki called just that.
            let exact = if set.is_some() {
                Vec::new()
            } else {
                with_wiki(ctx, called(name))?
            };
            if exact.is_empty() {
                with_wiki(ctx, |wikis| wiki_ask::meant(name, wikis).is_some())?
            } else {
                exact
            }
        }
        Named::Run(id, by) => {
            let planned = ledger::find_ledger(ctx, id)?;
            if let Some(profile) = &set
                && refuses_itself(ctx, profile, id, by, planned.as_ref())?
            {
                return Ok(None);
            }
            match planned {
                Some(led) => vec![led.profile],
                None if by == RunCommand::Step => return Ok(None),
                None => with_run(ctx, id, by)?,
            }
        }
    };
    let from = match named {
        Named::Wiki(name) | Named::WikiToSearch(name) => format!("wiki {name}"),
        Named::Run(id, _) => format!("run {id}"),
    };
    let commands = holders
        .iter()
        .map(|p| format!("roj --profile {} {typed}", again::word(p)))
        .collect::<Vec<_>>()
        .join(" or ");
    if let Some(profile) = set {
        if holders.is_empty() || holders.contains(&profile) {
            return Ok(None);
        }
        let have = if holders.len() == 1 { "has" } else { "have" };
        let others = all_of(&holders);
        return Err(Error::new(
            Kind::NotFound,
            format!("profile {profile} has no {from}, {others} {have} one"),
        )
        .next(commands));
    }
    match holders.len() {
        0 => Err(nowhere(ctx, named)?),
        1 => Ok(Some(Chosen {
            profile: holders.remove(0),
            from,
        })),
        _ => Err(Error::new(
            Kind::Conflict,
            format!("{from} is in the profiles {}", all_of(&holders)),
        )
        .next(commands)),
    }
}

/// Whether the command, given in `profile`, takes the run or has a refusal of its own that says
/// more than that the run is elsewhere.
fn refuses_itself(
    ctx: &Ctx,
    profile: &str,
    id: &str,
    by: RunCommand,
    planned: Option<&ledger::Ledger>,
) -> Result<bool> {
    let memory = memory(ctx, profile)?;
    let by_plan = match (planned, by) {
        (None, _) | (_, RunCommand::Handoff) => false,
        (Some(led), RunCommand::Done) => led.ensure_not_shared_elsewhere(ctx, &memory).is_err(),
        (Some(_), _) => true,
    };
    Ok(by_plan || has_run(ctx, &memory, id, by)?)
}

fn called(name: &str) -> impl Fn(&[Wiki]) -> bool {
    move |wikis| wikis.iter().any(|w| w.name == name)
}

/// The profiles whose wikis `wanted` says yes to. A project's file names none.
fn with_wiki(ctx: &Ctx, wanted: impl Fn(&[Wiki]) -> bool) -> Result<Vec<String>> {
    let machine = Manifest::load(&ctx.machine().manifest)?;
    Ok(machine
        .wiki_profiles()
        .into_iter()
        .filter(|p| ensure_clean_name(p).is_ok())
        .filter(|p| wanted(&machine.wikis(p)))
        .collect())
}

/// The profiles whose journal has a run that the command takes. One that cannot be read does
/// not keep a run that another journal has from its command.
fn with_run(ctx: &Ctx, id: &str, by: RunCommand) -> Result<Vec<String>> {
    let mut holders = Vec::new();
    let mut unread = None;
    for profile in known(ctx)? {
        match memory(ctx, &profile).and_then(|m| has_run(ctx, &m, id, by)) {
            Ok(true) => holders.push(profile),
            Ok(false) => {}
            Err(e) => unread = unread.or(Some(e)),
        }
    }
    match unread {
        Some(e) if holders.is_empty() => Err(e),
        _ => Ok(holders),
    }
}

/// Whether a journal of this machine has the run as a direct one, which never had a plan. A
/// planned run says so in its journal line, also when its ledger is gone.
pub(crate) fn has_direct_run(ctx: &Ctx, id: &str) -> Result<bool> {
    for profile in with_run(ctx, id, RunCommand::Load)? {
        let read = Journal::open(ctx, &memory(ctx, &profile)?)?.read()?;
        if read
            .runs
            .iter()
            .any(|r| r.latest.id == id && r.latest.mode == "direct")
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `roj run` goes on with a run that any computer of a synced journal began; the other commands
/// change only runs of this machine. Looking must write nothing, and must not wait for a command
/// that holds a journal's lock: `Journal::read` makes and takes one for each file, and opening a
/// synced journal names a machine that has no name, which has written no line there yet.
fn has_run(ctx: &Ctx, memory: &Memory, id: &str, by: RunCommand) -> Result<bool> {
    if memory.kind == StoreKind::Sync {
        if by == RunCommand::Run {
            return in_a_shard(ctx, memory, id);
        }
        let named = atomic_file::read_to_string_if_exists(ctx.dirs.data.join("machine-id"))?;
        if named.is_none_or(|n| n.trim().is_empty()) {
            return Ok(false);
        }
    }
    Journal::open(ctx, memory)?.has_own_run(id)
}

fn in_a_shard(ctx: &Ctx, memory: &Memory, id: &str) -> Result<bool> {
    let dir = journal::sync_dir(ctx, &memory.profile).join("journal");
    for file in journal::shards(&dir)? {
        let text = atomic_file::read_to_string_if_exists(&file)?.unwrap_or_default();
        let mut lines = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Line>(l).ok());
        if lines.any(|l| l.id == id && l.profile == memory.profile) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The error for a name that no profile has. It never gives the names of a profile's wikis.
fn nowhere(ctx: &Ctx, named: Named) -> Result<Error> {
    let (message, next) = match named {
        Named::Wiki(name) | Named::WikiToSearch(name) => {
            let lists: Vec<String> = with_wiki(ctx, |wikis| !wikis.is_empty())?
                .iter()
                .map(|p| format!("roj wiki list --profile {}", again::word(p)))
                .collect();
            let next = if lists.is_empty() {
                add_wiki(name)
            } else {
                lists.join(" or ")
            };
            (format!("no profile has a wiki {name}"), next)
        }
        Named::Run(id, by) => {
            let next = match by {
                RunCommand::Load | RunCommand::Run => {
                    "roj load <skill> starts a run and prints its id"
                }
                RunCommand::Done => "roj history --all shows the runs of every profile",
                RunCommand::Handoff => {
                    "roj handoff begin writes the line before the words are sent"
                }
                RunCommand::Step => "roj ledger list",
            };
            let message = format!("no profile has a run {id} on this machine");
            (message, next.to_string())
        }
    };
    Ok(Error::new(Kind::NotFound, message).next(next))
}

/// `roj` for a hint that names no wiki or run, which could not find this command's profile again
/// when no file sets it.
pub(crate) fn roj(ctx: &Ctx) -> String {
    ctx.profile_override.as_ref().map_or("roj".into(), |p| {
        format!("roj --profile {}", again::word(p))
    })
}

/// The command that makes a wiki of this name.
pub(crate) fn add_wiki(name: &str) -> String {
    format!(
        "roj wiki add {} --space <KEY> --repo <address>",
        again::word(name)
    )
}

fn all_of(names: &[String]) -> String {
    match names {
        [most @ .., last] if !most.is_empty() => format!("{} and {last}", most.join(", ")),
        _ => names.concat(),
    }
}
