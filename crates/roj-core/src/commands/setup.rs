//! `roj setup`: this machine's profile, where each profile keeps its journal, the `roj` skill
//! and crew agent file in each host's folders, the optional start line and a project's
//! `[checks]`. Running it again changes nothing.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::host::{self, Host, Write};
use crate::manifest::Manifest;
use crate::mcp_config;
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
    /// `folder` for a host that reads the skill, `mcp` for one that reaches Roj through `roj mcp`.
    pub via: &'static str,
    /// The skill file a folder host reads.
    pub skill: Option<String>,
    /// The config file an MCP host reads, which now holds Roj's entry.
    pub mcp_config: Option<String>,
    pub crew_file: Option<String>,
    /// The host whose write already reached this one's folder in the same run.
    pub shared_with: Option<&'static str>,
    /// `new`, `replaced`, `unchanged`, or `shared` when an earlier host wrote the same folder.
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
    /// The instruction files this run changed.
    pub start_line_files: Vec<String>,
    /// Hosts whose start line was left out, and why.
    pub start_line_skipped: Vec<String>,
    /// What `--checks` found, as name and command.
    pub checks_proposed: Vec<(String, String)>,
    pub checks_written: bool,
}

pub fn setup(ctx: &Ctx, args: &SetupArgs) -> Result<SetupResult> {
    // Everything that can be refused is checked first, so a refused run changes nothing.
    if args.start_line && args.remove_start_line {
        return Err(Error::new(
            Kind::Usage,
            "--start-line and --remove-start-line cannot go together",
        ));
    }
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
    let home = host::home()?;
    let plan = plan_hosts(args, &home)?;
    let lines = plan_start_line(ctx, args, &home)?;
    checks(ctx, args, false)?;

    let wrote = args.profile.is_some() || args.memory.is_some();
    if wrote {
        manifest.save()?;
    }
    let changed = wrote && atomic_file::read_to_string_if_exists(&file)? != before;
    let profile = profile::current(ctx)?;
    let memory = profile::memory(ctx, &profile)?;
    let hosts = write_hosts(&plan)?;
    let (checks_proposed, checks_written) = checks(ctx, args, true)?;
    let (start_line, start_line_files, start_line_skipped) = apply_start_line(&lines)?;
    Ok(SetupResult {
        profile,
        memory: memory.kind,
        remote: memory.remote,
        file: display(&file),
        changed,
        hosts,
        start_line,
        start_line_files,
        start_line_skipped,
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

struct HostPlan {
    host: Host,
    target: Target,
}

enum Target {
    Folder {
        skill_file: std::path::PathBuf,
        skill: String,
        skill_plan: Write,
        crew: Option<(std::path::PathBuf, String, Write)>,
        /// An earlier host in this run already writes this folder, so this one writes nothing.
        shared_with: Option<&'static str>,
    },
    Mcp {
        config: std::path::PathBuf,
        text: String,
        plan: Write,
    },
}

fn plan_hosts(args: &SetupArgs, home: &std::path::Path) -> Result<Vec<HostPlan>> {
    let roj = std::env::current_exe().map_err(|e| Error::io("Roj's own program", &e))?;
    let skill = host::skill_text(&roj);
    let crew = host::crew_text();
    let mut plans: Vec<HostPlan> = Vec::new();
    for h in chosen_hosts(args, home)? {
        if let Some(config) = h.mcp_config(home) {
            let old = mcp_config::read(&config)?;
            let text = mcp_config::with_entry(&config, old.as_deref(), &roj)?;
            let plan = if old.as_deref() == Some(text.as_str()) {
                Write::Same
            } else if old.is_some() {
                Write::Replace
            } else {
                Write::New
            };
            plans.push(HostPlan {
                host: h,
                target: Target::Mcp { config, text, plan },
            });
            continue;
        }
        let Some(skill_file) = h.skill_file(home) else {
            continue;
        };
        // The fewest folders: a folder an earlier host writes in this run reaches this host too.
        let shared_with = plans.iter().find_map(|p| match &p.target {
            Target::Folder {
                skill_file: f,
                shared_with: None,
                ..
            } if *f == skill_file => Some(p.host.id),
            _ => None,
        });
        let skill_plan = host::plan_write(&skill_file, &skill)?;
        let crew = match h.crew_path(home) {
            Some(f) => {
                let plan = host::plan_write(&f, &crew)?;
                Some((f, crew.clone(), plan))
            }
            None => None,
        };
        plans.push(HostPlan {
            host: h,
            target: Target::Folder {
                skill_file,
                skill: skill.clone(),
                skill_plan,
                crew,
                shared_with,
            },
        });
    }
    Ok(plans)
}

fn write_hosts(plans: &[HostPlan]) -> Result<Vec<HostRow>> {
    let mut rows = Vec::new();
    for p in plans {
        match &p.target {
            Target::Folder {
                skill_file,
                skill,
                skill_plan,
                crew,
                shared_with,
            } => {
                let mut written = label(*skill_plan);
                if shared_with.is_none() {
                    if *skill_plan != Write::Same {
                        atomic_file::write_atomic(skill_file, skill)?;
                    }
                    if let Some((f, text, plan)) = crew
                        && *plan != Write::Same
                    {
                        atomic_file::write_atomic(f, text)?;
                        if written == "unchanged" {
                            written = label(*plan);
                        }
                    }
                } else {
                    written = "shared";
                }
                rows.push(HostRow {
                    host: p.host.id,
                    via: "folder",
                    skill: Some(display(skill_file)),
                    mcp_config: None,
                    crew_file: crew.as_ref().map(|(f, _, _)| display(f)),
                    shared_with: *shared_with,
                    written,
                });
            }
            Target::Mcp { config, text, plan } => {
                if *plan != Write::Same {
                    atomic_file::write_person_file(config, text)?;
                }
                rows.push(HostRow {
                    host: p.host.id,
                    via: "mcp",
                    skill: None,
                    mcp_config: Some(display(config)),
                    crew_file: None,
                    shared_with: None,
                    written: label(*plan),
                });
            }
        }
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

/// One instruction file the start line is added to or taken out of.
struct LineEdit {
    file: std::path::PathBuf,
    /// The file as it will be; none removes it.
    text: Option<String>,
    write: bool,
    on: bool,
}

/// What the start line flags would do, with nothing written. Nothing touches an instruction
/// file unless the person asks with a flag.
fn plan_start_line(
    ctx: &Ctx,
    args: &SetupArgs,
    home: &std::path::Path,
) -> Result<(Vec<LineEdit>, Vec<String>)> {
    let project = ctx.has_project_root().then(|| ctx.project_root());
    let mut edits = Vec::new();
    let mut skipped = Vec::new();
    for h in chosen_hosts(args, home)? {
        if !h.has_start_line_file() {
            continue;
        }
        let Some(file) = h.start_line_path(home, project.as_deref()) else {
            if args.start_line {
                skipped.push(format!(
                    "{}: no project folder here, so its start line is skipped; run setup inside the project",
                    h.id
                ));
            }
            continue;
        };
        // Hosts share instruction files, and a file is edited once.
        if edits.iter().any(|e: &LineEdit| e.file == file) {
            continue;
        }
        let old = atomic_file::read_to_string_if_exists(&file)?;
        let mut edit = LineEdit {
            text: old.clone(),
            file,
            write: false,
            on: old.as_deref().is_some_and(host::has_start_line),
        };
        if args.start_line {
            let text = host::with_start_line(old.as_deref().unwrap_or_default());
            edit.write = old.as_deref() != Some(text.as_str());
            edit.text = Some(text);
            edit.on = true;
        } else if args.remove_start_line
            && let Some(old) = old
        {
            let text = host::without_start_line(&old);
            edit.write = text != old;
            edit.text = (!text.is_empty()).then_some(text);
            edit.on = false;
        }
        edits.push(edit);
    }
    Ok((edits, skipped))
}

fn apply_start_line(
    plan: &(Vec<LineEdit>, Vec<String>),
) -> Result<(&'static str, Vec<String>, Vec<String>)> {
    let mut files = Vec::new();
    for e in &plan.0 {
        if e.write {
            match &e.text {
                Some(text) => atomic_file::write_atomic(&e.file, text)?,
                None => atomic_file::remove_file(&e.file)?,
            }
            files.push(display(&e.file));
        }
    }
    let on = plan.0.iter().any(|e| e.on);
    Ok((if on { "on" } else { "off" }, files, plan.1.clone()))
}

/// With `--checks`, what the project's files suggest; with `--yes` too, written to its
/// `roj.toml` unless the project already has `[checks]`.
fn checks(ctx: &Ctx, args: &SetupArgs, apply: bool) -> Result<(Vec<(String, String)>, bool)> {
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
    if !apply {
        return Ok((proposed, true));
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
            let ids: Vec<&str> = crate::host::HOSTS.iter().map(|h| h.id).collect();
            lines.push(format!(
                "hosts: none found on this machine; name them with --hosts, one of: {}",
                ids.join(", ")
            ));
        } else {
            lines.push(format!("hosts[{}]:", self.hosts.len()));
            for h in &self.hosts {
                let mut line = match (&h.skill, &h.mcp_config) {
                    (Some(skill), _) => {
                        format!("  {}  skill: {skill}  {}", h.host, h.written)
                    }
                    (None, Some(config)) => {
                        format!("  {}  mcp entry in: {config}  {}", h.host, h.written)
                    }
                    (None, None) => format!("  {}  {}", h.host, h.written),
                };
                if let Some(c) = &h.crew_file {
                    let _ = write!(line, "  crew file: {c}");
                }
                lines.push(line);
            }
        }
        lines.push(format!("start-line: {}", self.start_line));
        for f in &self.start_line_files {
            lines.push(format!("  changed: {f}"));
        }
        for s in &self.start_line_skipped {
            lines.push(format!("  {s}"));
        }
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
