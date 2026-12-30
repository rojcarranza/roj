//! `roj show`: one skill or tool in detail (tech spec, `roj show`).

use crate::allow::Allowed;
use crate::commands::add::yes_no;
use crate::error::{Error, Kind, Result};
use crate::jobs;
use crate::lock::Lock;
use crate::output::Report;
use crate::paths::{ScopeKind, display};
use crate::registry::{Ctx, SkillInfo, short, skills_in};
use crate::skill;
use crate::state::State;
use crate::tool::{self, ToolInfo, ToolKind};
use crate::view::{View, friendly_date, friendly_path, plural};
use serde::Serialize;

pub struct ShowArgs {
    pub name: String,
    pub files: bool,
    pub scope: Option<ScopeKind>,
}

/// A script tool's text is printed whole up to this size, so the person reads it before an
/// allow; a larger one is named by path only.
const MAX_SCRIPT_BYTES: usize = 64 * 1024;

pub fn show(ctx: &Ctx, args: &ShowArgs) -> Result<ShowResult> {
    let mut skills: Vec<(SkillInfo, crate::paths::Scope)> = Vec::new();
    for scope in ctx.scopes() {
        if args.scope.is_none_or(|k| k == scope.kind) {
            skills.extend(
                skills_in(ctx, &scope)?
                    .into_iter()
                    .map(|i| (i, scope.clone())),
            );
        }
    }
    if let Some((info, scope)) = skills.iter().find(|(i, _)| i.name == args.name) {
        let all: Vec<SkillInfo> = skills.iter().map(|(i, _)| i.clone()).collect();
        return Ok(ShowResult::Skill(show_skill(
            ctx, info, scope, &all, args.files,
        )?));
    }
    let tools: Vec<ToolInfo> = tool::all_tools(ctx)?
        .into_iter()
        .filter(|t| args.scope.is_none_or(|k| k == t.scope))
        .collect();
    if let Ok(t) = tool::find_tool(&tools, &args.name) {
        return Ok(ShowResult::Tool(show_tool(t)));
    }
    let tail = args.name.rsplit('/').next().unwrap_or(&args.name);
    let mut near: Vec<&str> = skills
        .iter()
        .map(|(i, _)| i.name.as_str())
        .chain(tools.iter().map(|t| t.name.as_str()))
        .filter(|n| n.contains(tail))
        .collect();
    if near.is_empty() {
        near = skills
            .iter()
            .take(5)
            .map(|(i, _)| i.name.as_str())
            .collect();
    }
    let next = if near.is_empty() {
        format!("roj search {tail} --known")
    } else {
        format!("registered: {}", near.join(", "))
    };
    Err(Error::new(
        Kind::NotFound,
        format!("no skill or tool named {}", args.name),
    )
    .next(next))
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ShowResult {
    Skill(SkillDetail),
    Tool(ToolDetail),
}

#[derive(Debug, Serialize)]
pub struct SkillDetail {
    pub name: String,
    pub kind: &'static str,
    pub scope: ScopeKind,
    pub source: String,
    pub repo: String,
    pub commit: Option<String>,
    /// The day this commit was copied to this machine, when the lock records it.
    pub copied: Option<String>,
    pub state: State,
    /// The skill's licence at the commit, as recorded when it was stored; `unknown` for a
    /// copy stored before Roj recorded it.
    pub licence: String,
    /// Script files in the skill, by path inside it.
    pub scripts: Vec<String>,
    /// The tools its collection brings.
    pub tools: Vec<String>,
    /// Other registered skills its files name, as `source/skill` or `source:skill`.
    pub requires: Vec<String>,
    /// The job it fills: the job a `[prefer]` line gives it, else its own name.
    pub job: String,
    /// Preference lines and playbooks that name it.
    pub named_by: Vec<String>,
    /// Its text tells the agent to use the host's own skill loader to reach other skills.
    pub host_loader: bool,
    pub description: String,
    pub path: String,
    /// With `--files`, every file below `path`.
    pub files: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct ToolDetail {
    pub name: String,
    pub kind: ToolKind,
    pub scope: ScopeKind,
    pub source: Option<String>,
    pub commit: Option<String>,
    #[serde(rename = "use")]
    pub use_line: String,
    pub outside: bool,
    pub install: Option<String>,
    /// The program, or a script's interpreter, and where it is on the path.
    pub program: String,
    pub found: Option<String>,
    pub run: Vec<String>,
    pub script: Option<String>,
    /// The stored copy matches the version the lock names.
    pub stored: bool,
    /// The version of the entry and text printed here, which an allow names; the lock's when
    /// no text is printed.
    pub version: Option<String>,
    pub allowed: Option<Allowed>,
    /// The commit at which this exact version was allowed.
    pub allowed_at: Option<String>,
    /// The script's text, to read before `roj tool allow`.
    pub script_lines: Option<Vec<String>>,
}

fn show_skill(
    ctx: &Ctx,
    info: &SkillInfo,
    scope: &crate::paths::Scope,
    all: &[SkillInfo],
    with_files: bool,
) -> Result<SkillDetail> {
    let dir = &info.work_dir;
    let files = if dir.is_dir() {
        skill::file_list(dir)?
    } else {
        Vec::new()
    };
    let mut text = String::new();
    let markdown = |f: &&String| {
        std::path::Path::new(f.as_str())
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
    };
    for f in files.iter().filter(markdown) {
        if let Ok(t) = crate::atomic_file::read_to_string(dir.join(f)) {
            text.push_str(&t);
            text.push('\n');
        }
    }
    let mut requires: Vec<String> = all
        .iter()
        .filter(|o| o.name != info.name)
        .filter(|o| text.contains(&o.name) || text.contains(&format!("{}:{}", o.source, o.skill)))
        .map(|o| o.name.clone())
        .collect();
    requires.sort();
    requires.dedup();
    let prefs = jobs::preferences(ctx)?;
    let lock = Lock::load(&scope.lock)?;
    Ok(SkillDetail {
        name: info.name.clone(),
        kind: "skill",
        scope: info.scope,
        source: info.source.clone(),
        repo: info.repo.clone(),
        commit: info.commit.clone(),
        copied: lock.find(&info.name).and_then(|e| e.copied.clone()),
        state: info.state,
        licence: ctx
            .store()
            .meta(&scope.id, &info.source, &info.skill)
            .and_then(|m| m.licence)
            .unwrap_or_else(|| "unknown".into()),
        scripts: files
            .iter()
            .filter(|f| skill::is_script(std::path::Path::new(f)))
            .cloned()
            .collect(),
        tools: lock
            .tools_of(&info.source)
            .into_iter()
            .map(|t| t.name)
            .collect(),
        requires,
        job: jobs::job_of(&prefs, &info.name),
        named_by: jobs::named_by(ctx, &info.name)?
            .iter()
            .map(jobs::NamedBy::describe)
            .collect(),
        host_loader: text.to_lowercase().contains("skill tool"),
        description: info.description.clone(),
        path: display(dir),
        files: with_files.then_some(files),
    })
}

fn show_tool(t: &ToolInfo) -> ToolDetail {
    let script_lines = t.script.as_ref().map(|_| match &t.text {
        Some(b) if b.len() <= MAX_SCRIPT_BYTES => String::from_utf8_lossy(b)
            .lines()
            .map(str::to_string)
            .collect(),
        Some(b) => vec![format!("({} bytes; read it at the script path)", b.len())],
        None => vec!["(the stored copy is missing)".to_string()],
    });
    // With text but no version of its own, the lock's would name text that is not this one.
    let lock_version = t.hash.as_ref().filter(|_| t.text.is_none());
    ToolDetail {
        name: t.name.clone(),
        kind: t.kind,
        scope: t.scope,
        source: t.source.clone(),
        commit: t.commit.clone(),
        use_line: t.use_line.clone(),
        outside: t.outside,
        install: t.install.clone(),
        program: t.program.clone(),
        found: t.found.as_ref().map(|p| display(p)),
        run: t.run.clone(),
        script: t.script.as_ref().map(|p| display(p)),
        stored: t.stored,
        version: t.current.as_ref().or(lock_version).cloned(),
        allowed: t.allowed,
        allowed_at: t.allowed_at.clone(),
        script_lines,
    }
}

impl Report for ShowResult {
    fn view(&self, v: &mut View) {
        match self {
            ShowResult::Skill(s) => s.view(v),
            ShowResult::Tool(t) => t.view(v),
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        match self {
            ShowResult::Skill(s) => s.lines(),
            ShowResult::Tool(t) => t.lines(),
        }
    }

    fn next(&self) -> Option<String> {
        match self {
            ShowResult::Skill(s) => Some(format!("roj load {}", s.name)),
            ShowResult::Tool(t) => match (t.kind, t.allowed, &t.found) {
                (_, _, None) => Some(
                    t.install
                        .clone()
                        .unwrap_or_else(|| format!("install {}", t.program)),
                ),
                (ToolKind::Script, Some(a), _) if a != Allowed::Allowed => Some(format!(
                    "roj tool allow {}{}",
                    t.name,
                    t.version
                        .as_ref()
                        .map_or(String::new(), |v| format!(" --version {v}"))
                )),
                _ => None,
            },
        }
    }
}

impl SkillDetail {
    fn view(&self, v: &mut View) {
        v.title(self.name.clone())
            .paragraph(self.description.clone());
        let mut pairs = vec![(
            "Source",
            format!(
                "{} · {} at {}",
                self.source,
                self.repo,
                self.commit.as_deref().map_or("-", short)
            ),
        )];
        let mut contents = vec![format!("licence {}", self.licence)];
        contents.push(match self.scripts.len() {
            0 => "no scripts".to_string(),
            n => format!(
                "{n} {} ({})",
                plural(n, "script", "scripts"),
                self.scripts.join(", ")
            ),
        });
        contents.push(match self.tools.len() {
            0 => "no tools".to_string(),
            n => format!(
                "{n} {} ({})",
                plural(n, "tool", "tools"),
                self.tools.join(", ")
            ),
        });
        pairs.push(("Contents", contents.join(" · ")));
        if self.state != State::Current {
            pairs.push((
                "State",
                format!("{} · way out: {}", self.state.name(), self.state.way_out()),
            ));
        }
        if self.scope == ScopeKind::Project {
            pairs.push(("Scope", "project".to_string()));
        }
        pairs.push(("Job", self.job.clone()));
        if !self.named_by.is_empty() {
            pairs.push(("Named by", self.named_by.join(" · ")));
        }
        if !self.requires.is_empty() {
            pairs.push(("Requires", self.requires.join(", ")));
        }
        if self.host_loader {
            pairs.push((
                "Loader",
                "its text tells the agent to use the host's skill loader".into(),
            ));
        }
        if let Some(d) = &self.copied {
            pairs.push(("Copied", friendly_date(d)));
        }
        pairs.push(("Path", friendly_path(&self.path)));
        v.pairs(pairs);
        if let Some(files) = &self.files {
            v.section("Files")
                .raw(files.iter().map(|f| format!("  {f}")).collect());
        }
    }
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!(
                "name: {}  scope: {}  commit: {}  state: {}",
                self.name,
                self.scope.name(),
                self.commit.as_deref().map_or("-", short),
                self.state.name()
            ),
            format!(
                "source: {}  repo: {}  licence: {}{}",
                self.source,
                self.repo,
                self.licence,
                self.copied
                    .as_ref()
                    .map_or_else(String::new, |d| format!("  copied: {d}"))
            ),
            format!(
                "scripts: {}  tools: {}  job: {}  named-by: {}",
                list_or_count(&self.scripts),
                list_or_count(&self.tools),
                self.job,
                if self.named_by.is_empty() {
                    "nothing".to_string()
                } else {
                    self.named_by.join(", ")
                }
            ),
            format!(
                "requires: {}  host-loader: {}",
                if self.requires.is_empty() {
                    "none".to_string()
                } else {
                    self.requires.join(", ")
                },
                yes_no(self.host_loader)
            ),
            format!("description: {}", self.description),
            format!("path: {}", self.path),
        ];
        if let Some(files) = &self.files {
            lines.push(format!("files[{}]:", files.len()));
            lines.extend(files.iter().map(|f| format!("  {f}")));
        }
        lines
    }
}

impl ToolDetail {
    fn view(&self, v: &mut View) {
        v.title(self.name.clone()).paragraph(self.use_line.clone());
        let mut kind = format!("{} · {}", self.kind.name(), self.scope.name());
        if self.outside {
            kind.push_str(" · asks first, it acts outside this machine");
        }
        let mut pairs = vec![("Kind", kind)];
        if let Some(s) = &self.source {
            pairs.push((
                "Source",
                format!("{s} at {}", self.commit.as_deref().map_or("-", short)),
            ));
        }
        pairs.push((
            "Program",
            match &self.found {
                Some(p) => format!("{} · found at {}", self.program, friendly_path(p)),
                None => format!("{} · not found", self.program),
            },
        ));
        if let Some(i) = &self.install {
            pairs.push(("Install", format!("{i} (Roj does not run it)")));
        }
        if let Some(script) = &self.script {
            pairs.push((
                "Runs",
                format!("{} · script {}", self.run.join(" "), friendly_path(script)),
            ));
            if !self.stored {
                pairs.push((
                    "Stored",
                    "the stored copy does not match the locked version".into(),
                ));
            }
            if let Some(ver) = &self.version {
                pairs.push(("Version", ver.clone()));
            }
            pairs.push((
                "Allowed",
                match (self.allowed, &self.allowed_at) {
                    (Some(a), Some(c)) => format!("{} at {}", a.name(), short(c)),
                    (Some(a), None) => a.name().to_string(),
                    _ => "-".into(),
                },
            ));
        }
        v.pairs(pairs);
        if let Some(text) = &self.script_lines {
            v.section("Script")
                .raw(text.iter().map(|l| format!("  {l}")).collect());
        }
    }
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "name: {}  kind: {}  scope: {}  outside: {}",
            self.name,
            self.kind.name(),
            self.scope.name(),
            yes_no(self.outside)
        )];
        if let Some(s) = &self.source {
            lines.push(format!(
                "source: {s}  commit: {}",
                self.commit.as_deref().map_or("-", short)
            ));
        }
        lines.push(format!("use: {}", self.use_line));
        lines.push(format!(
            "program: {}  found: {}",
            self.program,
            self.found.as_deref().unwrap_or("no")
        ));
        if let Some(i) = &self.install {
            lines.push(format!("install: {i}  (Roj does not run it)"));
        }
        if let Some(script) = &self.script {
            lines.push(format!(
                "runs: {}  script: {script}  stored: {}",
                self.run.join(" "),
                yes_no(self.stored)
            ));
            if let Some(v) = &self.version {
                lines.push(format!("version: {v}"));
            }
            lines.push(format!(
                "allowed: {}{}",
                self.allowed.map_or("-", Allowed::name),
                self.allowed_at
                    .as_deref()
                    .map(|c| format!(" at {}", short(c)))
                    .unwrap_or_default()
            ));
        }
        if let Some(text) = &self.script_lines {
            lines.push(format!("script[{}]:", text.len()));
            lines.extend(text.iter().map(|l| format!("  {l}")));
        }
        lines
    }
}

fn list_or_count(items: &[String]) -> String {
    if items.is_empty() {
        "0".into()
    } else {
        format!("{} ({})", items.len(), items.join(", "))
    }
}
