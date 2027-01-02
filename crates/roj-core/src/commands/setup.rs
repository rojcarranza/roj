//! `roj setup`: this machine's profile, where each profile keeps its journal, the `roj` skill
//! and crew agent file in each host's folders, the optional start line and a project's
//! `[checks]`, and the `call-roj` skill in a folder the user names. Running it again changes
//! nothing.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::host::{self, Folders, Host, Place, Via, Write};
use crate::manifest::Manifest;
use crate::mcp_config;
use crate::output::Report;
use crate::paths::display;
use crate::profile::{self, StoreKind};
use crate::propose;
use crate::registry::Ctx;
use crate::view::{Cell, Mark, Row, View, friendly_path, plural};
use serde::Serialize;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::PathBuf;

mod start_line;

use start_line::{apply_start_line, plan_start_line, way_out};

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
    /// Where the `claude-duet` skill folder goes.
    pub dir: Option<PathBuf>,
    /// Write the one-sentence start line into the person's own instruction file of each host.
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
    /// `folder` for a host that reads the skill, `mcp` for one that reaches Roj through `roj mcp`,
    /// `upload` for one whose skill the user adds to their account.
    pub via: &'static str,
    /// The skill file a folder host reads, or the one to upload.
    pub skill: Option<String>,
    /// The config file an MCP host reads, which now holds Roj's entry.
    pub mcp_config: Option<String>,
    pub crew_file: Option<String>,
    /// The small-model wiki helper of this host, and the command that asks it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wiki_files: Vec<String>,
    /// The host whose write already reached this one's folder in the same run.
    pub shared_with: Option<&'static str>,
    /// `new`, `replaced`, `unchanged`, `shared` when an earlier host wrote the same folder, or
    /// `left-out` when a variable names a folder in the project, where Roj writes nothing.
    pub written: &'static str,
    /// What is left for the user to do before the host has the skill.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SetupResult {
    pub profile: String,
    pub memory: StoreKind,
    pub remote: Option<String>,
    pub file: String,
    pub changed: bool,
    /// One row for each place a host reads, so a host has two where a variable moved its folder.
    pub hosts: Vec<HostRow>,
    /// `on` where a start line is in a file Roj wrote it to, else `off`.
    pub start_line: &'static str,
    /// The instruction files this run changed.
    pub start_line_files: Vec<String>,
    /// Hosts whose start line was left out, and why.
    pub start_line_skipped: Vec<String>,
    /// The project's files that hold the line beside your own, so that an app can read it twice.
    pub start_line_twice: Vec<String>,
    /// What leaves the line in your own files alone; none when no project's file holds it too.
    pub start_line_way_out: Option<String>,
    /// What `--checks` found, as name and command.
    pub checks_proposed: Vec<(String, String)>,
    pub checks_written: bool,
}

pub fn setup(ctx: &Ctx, args: &SetupArgs) -> Result<SetupResult> {
    setup_in(ctx, args, host::home, |name| std::env::var_os(name))
}

/// `setup` with the person's home folder and environment given.
fn setup_in(
    ctx: &Ctx,
    args: &SetupArgs,
    home: impl FnOnce() -> Result<PathBuf>,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<SetupResult> {
    // Everything that can be refused is checked first, so a refused run changes nothing.
    if args.start_line && args.remove_start_line {
        return Err(Error::new(
            Kind::Usage,
            "--start-line and --remove-start-line cannot go together",
        ));
    }
    let _registry = ctx.registry_lock()?;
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
    let mut folders = Folders::new(home()?, &variable);
    folders.project = ctx.has_project_root().then(|| ctx.project_root());
    let plan = plan_hosts(args, &folders)?;
    let lines = plan_start_line(ctx, args, &folders, variable)?;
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
    let line = apply_start_line(&lines)?;
    Ok(SetupResult {
        profile,
        memory: memory.kind,
        remote: memory.remote,
        file: display(&file),
        changed,
        hosts,
        start_line: line.state,
        start_line_files: line.files,
        start_line_skipped: line.skipped,
        start_line_way_out: (!line.twice.is_empty()).then(|| way_out(&args.hosts)),
        start_line_twice: line.twice,
        checks_proposed,
        checks_written,
    })
}

/// The hosts to write to: those named, else those found. Every target is checked before the
/// first write, so a file Roj did not write stops the command with nothing changed.
fn chosen_hosts(args: &SetupArgs, folders: &Folders) -> Result<Vec<Host>> {
    if args.hosts.is_empty() {
        return Ok(host::HOSTS
            .iter()
            .copied()
            .filter(|h| h.detected(folders))
            .collect());
    }
    args.hosts.iter().map(|h| host::find(h)).collect()
}

const LEFT_OUT: &str = "left-out";

struct HostPlan {
    host: Host,
    target: Target,
}

enum Target {
    Folder {
        skill_file: std::path::PathBuf,
        skill: String,
        skill_plan: Write,
        /// The files that go with the skill, each with its text: the search instructions and,
        /// where the host has one, the crew agent.
        beside: Vec<(PathBuf, String, Write)>,
        crew_file: Option<PathBuf>,
        /// This host's own files, written also when an earlier host writes the folder.
        wiki_files: Vec<(PathBuf, String, Write)>,
        /// An earlier host in this run already writes this folder, so this one writes nothing.
        shared_with: Option<&'static str>,
    },
    /// The skill file of a folder in the project, where nothing goes.
    LeftOut(PathBuf),
    Mcp {
        config: std::path::PathBuf,
        roj: std::path::PathBuf,
        plan: Write,
    },
    Upload {
        skill_file: PathBuf,
        skill: String,
        plan: Write,
    },
}

fn plan_hosts(args: &SetupArgs, folders: &Folders) -> Result<Vec<HostPlan>> {
    let home = folders.home.as_path();
    let roj = std::env::current_exe().map_err(|e| Error::io("Roj's own program", &e))?;
    let skill = host::skill_text(&roj);
    let mut plans: Vec<HostPlan> = Vec::new();
    let chosen = chosen_hosts(args, folders)?;
    if args.dir.is_some() && !chosen.iter().any(|h| h.via == Via::Upload) {
        return Err(Error::new(
            Kind::Usage,
            "--dir goes with --hosts claude-duet",
        ));
    }
    for h in chosen {
        if h.via == Via::Upload {
            let Some(dir) = &args.dir else {
                return Err(Error::new(
                    Kind::Usage,
                    format!("{} reads no folder here, so name one for its skill", h.id),
                )
                .next(format!("roj setup --hosts {} --dir <folder>", h.id)));
            };
            let dir = std::path::absolute(dir).map_err(|e| Error::io("the --dir folder", &e))?;
            let skill_file = host::call_roj_file(&dir);
            let skill = host::call_roj_text();
            let plan = host::plan_write(&skill_file, &skill)?;
            plans.push(HostPlan {
                host: h,
                target: Target::Upload {
                    skill_file,
                    skill,
                    plan,
                },
            });
            continue;
        }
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
                target: Target::Mcp {
                    config,
                    roj: roj.clone(),
                    plan,
                },
            });
            continue;
        }
        for place in h.places(folders, &roj, !args.hosts.is_empty()) {
            let target = plan_place(place, &plans, &skill)?;
            plans.push(HostPlan { host: h, target });
        }
    }
    Ok(plans)
}

fn plan_place(place: Place, plans: &[HostPlan], skill: &str) -> Result<Target> {
    let Place {
        skill_file,
        crew_file,
        wiki_files,
        in_project,
    } = place;
    if in_project {
        return Ok(Target::LeftOut(skill_file));
    }
    // The fewest folders: a folder an earlier host writes in this run reaches this host too.
    let shared_with = plans.iter().find_map(|p| match &p.target {
        Target::Folder {
            skill_file: f,
            shared_with: None,
            ..
        } if *f == skill_file => Some(p.host.id),
        _ => None,
    });
    let planned = |files: Vec<(PathBuf, String)>| -> Result<Vec<_>> {
        let plan = |(file, text): (PathBuf, String)| {
            let plan = host::plan_write(&file, &text)?;
            Ok((file, text, plan))
        };
        files.into_iter().map(plan).collect()
    };
    let skill_plan = host::plan_write(&skill_file, skill)?;
    let mut beside = host::files_beside(&skill_file);
    beside.extend(crew_file.clone().map(|f| (f, host::crew_text())));
    Ok(Target::Folder {
        skill: skill.to_string(),
        skill_plan,
        beside: planned(beside)?,
        wiki_files: planned(wiki_files)?,
        skill_file,
        crew_file,
        shared_with,
    })
}

fn write_hosts(plans: &[HostPlan]) -> Result<Vec<HostRow>> {
    let mut rows = Vec::new();
    for p in plans {
        match &p.target {
            Target::Folder {
                skill_file,
                skill,
                skill_plan,
                beside,
                crew_file,
                wiki_files,
                shared_with,
            } => {
                let mut written = label(*skill_plan);
                if shared_with.is_none() {
                    write_own(skill_file, skill, *skill_plan)?;
                }
                let folder = beside.iter().filter(|_| shared_with.is_none());
                for (f, text, plan) in folder.chain(wiki_files) {
                    write_own(f, text, *plan)?;
                    if written == "unchanged" {
                        written = label(*plan);
                    }
                }
                if shared_with.is_some() {
                    written = "shared";
                }
                rows.push(HostRow {
                    host: p.host.id,
                    via: "folder",
                    skill: Some(display(skill_file)),
                    mcp_config: None,
                    crew_file: crew_file.as_deref().map(display),
                    wiki_files: wiki_files.iter().map(|(f, ..)| display(f)).collect(),
                    shared_with: *shared_with,
                    written,
                    steps: Vec::new(),
                });
            }
            Target::LeftOut(skill_file) => rows.push(left_out(p.host.id, skill_file)),
            Target::Mcp { config, roj, plan } => {
                // Read again right before writing: another program may have added an entry
                // since the plan, and the entry must be put into what is there now.
                let mut plan = *plan;
                if plan != Write::Same {
                    let old = mcp_config::read(config)?;
                    let text = mcp_config::with_entry(config, old.as_deref(), roj)?;
                    plan = if old.as_deref() == Some(text.as_str()) {
                        Write::Same
                    } else if old.is_some() {
                        Write::Replace
                    } else {
                        Write::New
                    };
                    if plan != Write::Same {
                        atomic_file::write_person_file(config, &text)?;
                    }
                }
                rows.push(HostRow {
                    host: p.host.id,
                    via: "mcp",
                    skill: None,
                    mcp_config: Some(display(config)),
                    crew_file: None,
                    wiki_files: Vec::new(),
                    shared_with: None,
                    written: label(plan),
                    steps: Vec::new(),
                });
            }
            Target::Upload {
                skill_file,
                skill,
                plan,
            } => {
                write_own(skill_file, skill, *plan)?;
                let folder = skill_file.parent().map(display).unwrap_or_default();
                rows.push(HostRow {
                    host: p.host.id,
                    via: "upload",
                    skill: Some(display(skill_file)),
                    mcp_config: None,
                    crew_file: None,
                    wiki_files: Vec::new(),
                    shared_with: None,
                    written: label(*plan),
                    steps: vec![
                        format!("zip the folder {folder}"),
                        "add the zip in Claude under Customize, Skills (where Claude shows Plugins instead: Plugins, Add, Upload plugin)".into(),
                    ],
                });
            }
        }
    }
    Ok(rows)
}

fn left_out(host: &'static str, skill_file: &std::path::Path) -> HostRow {
    HostRow {
        host,
        via: "folder",
        skill: Some(display(skill_file)),
        mcp_config: None,
        crew_file: None,
        wiki_files: Vec::new(),
        shared_with: None,
        written: LEFT_OUT,
        steps: Vec::new(),
    }
}

/// Writes one of Roj's own files as planned. It looks at the file again first: a person may have
/// put their own there since the plan, and Roj replaces no file it did not write.
fn write_own(file: &std::path::Path, text: &str, plan: Write) -> Result<()> {
    if plan != Write::Same && host::plan_write(file, text)? != Write::Same {
        atomic_file::write_atomic(file, text)?;
    }
    Ok(())
}

fn label(w: Write) -> &'static str {
    match w {
        Write::Same => "unchanged",
        Write::New => "new",
        Write::Replace => "replaced",
    }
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

fn twice_note(way_out: &str) -> String {
    format!(
        "Roj 0.2.1 or older wrote the line in this project too, so an app can read it twice; {way_out} leaves it in your own files alone"
    )
}

impl HostRow {
    /// A mark and what was done, the file it reached, and under it the steps only the person
    /// can do, numbered.
    fn row(&self) -> Row {
        let (mark, words) = match self.written {
            "new" => (Mark::Ok, "written".to_string()),
            "replaced" => (Mark::Ok, "updated".to_string()),
            "unchanged" => (Mark::Nothing, "already up to date".to_string()),
            LEFT_OUT => (
                Mark::Attention,
                "left out, because the folder is in this project".to_string(),
            ),
            _ => (
                Mark::Nothing,
                format!(
                    "shared with {}",
                    self.shared_with.unwrap_or("another agent")
                ),
            ),
        };
        let place = match (&self.skill, &self.mcp_config) {
            (Some(s), _) => friendly_path(s),
            (None, Some(c)) => format!("mcp entry in {}", friendly_path(c)),
            (None, None) => String::new(),
        };
        let mut detail: Vec<String> = Vec::new();
        if let Some(c) = &self.crew_file {
            detail.push(format!("crew file: {}", friendly_path(c)));
        }
        detail.extend(
            self.wiki_files
                .iter()
                .map(|f| format!("wiki helper: {}", friendly_path(f))),
        );
        detail.extend(
            self.steps
                .iter()
                .enumerate()
                .map(|(n, s)| format!("{}. {s}", n + 1)),
        );
        Row::new(vec![
            Cell::Mark(mark),
            Cell::name(self.host),
            Cell::dim(words),
            Cell::dim(place),
        ])
        .detail(detail)
    }
}

impl Report for SetupResult {
    fn view(&self, v: &mut View) {
        if self.hosts.is_empty() {
            v.answer(Mark::Attention, "No agent was found on this computer");
            let ids: Vec<&str> = crate::host::HOSTS.iter().map(|h| h.id).collect();
            v.paragraph(format!(
                "Name the agents with --hosts, one of: {}",
                ids.join(", ")
            ));
        } else {
            let todo = self.hosts.iter().filter(|h| !h.steps.is_empty()).count();
            let reached = self.hosts.iter().filter(|h| h.written != LEFT_OUT);
            let agents = reached.map(|h| h.host).collect::<BTreeSet<_>>().len();
            v.answer(
                if todo > 0 || agents == 0 {
                    Mark::Attention
                } else {
                    Mark::Ok
                },
                format!(
                    "Roj is set up for {agents} {}{}",
                    plural(agents, "agent", "agents"),
                    if todo > 0 {
                        format!("; {todo} {} steps from you", plural(todo, "needs", "need"))
                    } else {
                        String::new()
                    }
                ),
            );
            v.table(self.hosts.iter().map(HostRow::row).collect());
        }
        if self.start_line == "on" || !self.start_line_files.is_empty() {
            let mut pairs = vec![("Start line", self.start_line.to_string())];
            if !self.start_line_files.is_empty() {
                pairs.push((
                    "Changed",
                    self.start_line_files
                        .iter()
                        .map(|f| friendly_path(f))
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
            v.pairs(pairs);
        }
        if !self.start_line_skipped.is_empty() {
            v.section("Start line left out").table(
                self.start_line_skipped
                    .iter()
                    .map(|s| Row::new(vec![Cell::dim(s.clone())]))
                    .collect(),
            );
        }
        if let Some(way_out) = &self.start_line_way_out {
            v.section("Start line in this project too")
                .table(
                    self.start_line_twice
                        .iter()
                        .map(|f| Row::new(vec![Cell::dim(friendly_path(f))]))
                        .collect(),
                )
                .paragraph(twice_note(way_out));
        }
        if !self.checks_proposed.is_empty() {
            v.section(if self.checks_written {
                "Checks written to roj.toml"
            } else {
                "Checks found; --yes writes them"
            })
            .table(
                self.checks_proposed
                    .iter()
                    .map(|(n, c)| Row::new(vec![Cell::name(n.clone()), Cell::dim(c.clone())]))
                    .collect(),
            );
        }
        let mut facts = vec![
            format!("profile {}", self.profile),
            format!("memory {}", self.memory.name()),
        ];
        if let Some(r) = &self.remote {
            facts.push(format!("remote {r}"));
        }
        facts.push(friendly_path(&self.file));
        v.context(facts.join(" · "));
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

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
                    (Some(skill), _) if h.written == LEFT_OUT => format!(
                        "  {}  {LEFT_OUT}: {skill} is in this project, and a project's files get no skill",
                        h.host
                    ),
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
                for f in &h.wiki_files {
                    let _ = write!(line, "  wiki helper: {f}");
                }
                lines.push(line);
                for (n, step) in h.steps.iter().enumerate() {
                    lines.push(format!("    {}. {step}", n + 1));
                }
            }
        }
        lines.push(format!("start-line: {}", self.start_line));
        for f in &self.start_line_files {
            lines.push(format!("  changed: {f}"));
        }
        for s in &self.start_line_skipped {
            lines.push(format!("  {s}"));
        }
        for f in &self.start_line_twice {
            lines.push(format!("  also in: {f}"));
        }
        if let Some(way_out) = &self.start_line_way_out {
            lines.push(format!("  {}", twice_note(way_out)));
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

#[cfg(test)]
mod moved_apps_tests;

#[cfg(test)]
mod tests;
