//! `roj setup`: this machine's profile, where each profile keeps its journal, the `roj` skill
//! and crew agent file in each host's folders, the optional start line and a project's
//! `[checks]`. Running it again changes nothing.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::host::{self, Host, Write};
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::profile::{self, StoreKind};
use crate::propose;
use crate::registry::Ctx;
use serde::Serialize;
use std::fmt::Write as _;

#[allow(clippy::struct_excessive_bools)] // one flag per independent setup action
pub struct SetupArgs {
    /// The machine's profile; the profile `--memory` and `--remote` apply to.
    pub profile: Option<String>,
    /// `local`, `sync` or `project`.
    pub memory: Option<String>,
    /// The private repository of a `sync` store.
    pub remote: Option<String>,
    /// Hosts to write to; none means the hosts found on this machine.
    pub hosts: Vec<String>,
    /// Write the one-sentence start line into each host's instruction file.
    pub start_line: bool,
    /// Take that sentence out again.
    pub remove_start_line: bool,
    /// Propose `[checks]` for the project from its files.
    pub checks: bool,
    /// Confirm the proposal: write it to the project's `roj.toml`.
    pub yes: bool,
}

#[derive(Debug, Serialize)]
pub struct HostRow {
    pub host: &'static str,
    pub skill: String,
    pub crew_file: Option<String>,
    /// `new`, `replaced` or `unchanged`.
    pub written: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SetupResult {
    pub profile: String,
    pub memory: StoreKind,
    pub remote: Option<String>,
    pub file: String,
    pub changed: bool,
    pub hosts: Vec<HostRow>,
    /// `on` where a start line is in a file Roj wrote it to, else `off`.
    pub start_line: &'static str,
    /// What `--checks` found, as name and command.
    pub checks_proposed: Vec<(String, String)>,
    pub checks_written: bool,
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
    let hosts = write_hosts(args)?;
    let (checks_proposed, checks_written) = checks(ctx, args)?;
    let start_line = hosts_start_line(ctx, args)?;
    Ok(SetupResult {
        profile,
        memory: memory.kind,
        remote: memory.remote,
        file: display(&file),
        changed,
        hosts,
        start_line,
        checks_proposed,
        checks_written,
    })
}

/// The hosts to write to: those named, else those found. Every target is checked before the
/// first write, so a file Roj did not write stops the command with nothing changed.
fn chosen_hosts(args: &SetupArgs, home: &std::path::Path) -> Result<Vec<Host>> {
    if args.hosts.is_empty() {
        return Ok(host::HOSTS
            .iter()
            .copied()
            .filter(|h| h.detected(home))
            .collect());
    }
    args.hosts.iter().map(|h| host::find(h)).collect()
}

fn write_hosts(args: &SetupArgs) -> Result<Vec<HostRow>> {
    let home = host::home()?;
    let roj = std::env::current_exe().map_err(|e| Error::io("Roj's own program", &e))?;
    let skill = host::skill_text(&roj);
    let crew = host::crew_text();
    let hosts = chosen_hosts(args, &home)?;
    let mut plans = Vec::new();
    for h in &hosts {
        let skill_plan = host::plan_write(&h.skill_file(&home), &skill)?;
        let crew_plan = match h.crew_path(&home) {
            Some(f) => Some((f.clone(), host::plan_write(&f, &crew)?)),
            None => None,
        };
        plans.push((*h, skill_plan, crew_plan));
    }
    let mut rows = Vec::new();
    for (h, skill_plan, crew_plan) in plans {
        let file = h.skill_file(&home);
        if skill_plan != Write::Same {
            atomic_file::write_atomic(&file, &skill)?;
        }
        let mut written = label(skill_plan);
        if let Some((f, plan)) = &crew_plan
            && *plan != Write::Same
        {
            atomic_file::write_atomic(f, &crew)?;
            if written == "unchanged" {
                written = label(*plan);
            }
        }
        rows.push(HostRow {
            host: h.id,
            skill: display(&file),
            crew_file: crew_plan.map(|(f, _)| display(&f)),
            written,
        });
    }
    Ok(rows)
}

fn label(w: Write) -> &'static str {
    match w {
        Write::Same => "unchanged",
        Write::New => "new",
        Write::Replace => "replaced",
    }
}

/// Adds or removes the start line, and says whether any host has it now. Nothing touches an
/// instruction file unless the person asks with a flag.
fn hosts_start_line(ctx: &Ctx, args: &SetupArgs) -> Result<&'static str> {
    if args.start_line && args.remove_start_line {
        return Err(Error::new(
            Kind::Usage,
            "--start-line and --remove-start-line cannot go together",
        ));
    }
    let home = host::home()?;
    let project = ctx.project_root();
    let hosts = chosen_hosts(args, &home)?;
    let mut on = false;
    for h in hosts {
        let file = h.start_line_path(&home, &project);
        let old = atomic_file::read_to_string_if_exists(&file)?;
        if args.start_line {
            let text = host::with_start_line(old.as_deref().unwrap_or_default());
            if old.as_deref() != Some(text.as_str()) {
                atomic_file::write_atomic(&file, &text)?;
            }
            on = true;
        } else if args.remove_start_line {
            if let Some(old) = old {
                let text = host::without_start_line(&old);
                if text.is_empty() {
                    atomic_file::remove_file(&file)?;
                } else if text != old {
                    atomic_file::write_atomic(&file, &text)?;
                }
            }
        } else if old.as_deref().is_some_and(host::has_start_line) {
            on = true;
        }
    }
    Ok(if on { "on" } else { "off" })
}

/// With `--checks`, what the project's files suggest; with `--yes` too, written to its
/// `roj.toml` unless the project already has `[checks]`.
fn checks(ctx: &Ctx, args: &SetupArgs) -> Result<(Vec<(String, String)>, bool)> {
    if !args.checks {
        return Ok((Vec::new(), false));
    }
    let scope = ctx
        .project(true)
        .ok_or_else(|| Error::new(Kind::Usage, "no project folder"))?;
    let mut manifest = Manifest::load(&scope.manifest)?;
    let have = manifest.checks();
    if !have.is_empty() {
        return Ok((have, false));
    }
    let proposed = propose::propose(&ctx.project_root());
    if proposed.is_empty() || !args.yes {
        return Ok((proposed, false));
    }
    manifest.put_checks(&proposed)?;
    manifest.save()?;
    Ok((proposed, true))
}

impl Report for SetupResult {
    fn lines(&self) -> Vec<String> {
        let mut head = format!("profile: {}  memory: {}", self.profile, self.memory.name());
        if let Some(r) = &self.remote {
            let _ = write!(head, "  remote: {r}");
        }
        let mut lines = vec![head, format!("file: {}", self.file)];
        if self.hosts.is_empty() {
            lines.push("hosts: none found on this machine; name them with --hosts claude-code,copilot-vscode".into());
        } else {
            lines.push(format!("hosts[{}]:", self.hosts.len()));
            for h in &self.hosts {
                let mut line = format!("  {}  skill: {}  {}", h.host, h.skill, h.written);
                if let Some(c) = &h.crew_file {
                    let _ = write!(line, "  crew file: {c}");
                }
                lines.push(line);
            }
        }
        lines.push(format!("start-line: {}", self.start_line));
        if !self.checks_proposed.is_empty() {
            let names: Vec<&str> = self
                .checks_proposed
                .iter()
                .map(|(n, _)| n.as_str())
                .collect();
            let how = if self.checks_written {
                "written to roj.toml"
            } else {
                "confirm with --yes"
            };
            lines.push(format!(
                "checks[{}]: {}  {how}",
                names.len(),
                names.join(", ")
            ));
            for (n, c) in &self.checks_proposed {
                lines.push(format!("  {n} = {c}"));
            }
        }
        lines
    }

    fn next(&self) -> Option<String> {
        (self.memory == StoreKind::Sync).then(|| "roj sync".into())
    }
}
