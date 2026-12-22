//! `roj tool add`, `list`, `remove` and `allow` (tech spec, `roj tool`). Roj records that a
//! program exists and what it is for; it never installs, updates or runs one here.

use crate::allow::{AllowEntry, AllowList, Allowed, now_utc};
use crate::commands::add::yes_no;
use crate::error::{Error, Kind, Result};
use crate::manifest::{Manifest, ToolLine};
use crate::output::Report;
use crate::paths::{ScopeKind, display};
use crate::registry::{Ctx, short};
use crate::skill::ensure_clean_name;
use crate::tool::{self, ToolInfo, ToolKind};
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::fmt::Write as _;

pub struct ToolAddArgs {
    pub name: String,
    pub use_line: String,
    pub install: Option<String>,
    pub outside: bool,
    pub project: bool,
}

pub fn tool_add(ctx: &Ctx, args: &ToolAddArgs) -> Result<ToolAddResult> {
    if ensure_clean_name(&args.name).is_err() {
        return Err(
            Error::new(Kind::Usage, format!("{} is not a program name", args.name))
                .next("name the program as it is started, such as chrome-devtools-axi"),
        );
    }
    let use_line = args.use_line.trim();
    if use_line.is_empty() {
        return Err(
            Error::new(Kind::Usage, "say what the tool does with --use").next(format!(
                "roj tool add {} --use \"<what it does>\"",
                args.name
            )),
        );
    }
    let _registry = ctx.registry_lock()?;
    let scope = crate::commands::add::target_scope(ctx, args.project)?;
    let line = ToolLine {
        name: args.name.clone(),
        use_line: use_line.to_string(),
        install: args
            .install
            .as_deref()
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .map(str::to_string),
        outside: args.outside,
    };
    let mut manifest = Manifest::load(&scope.manifest)?;
    let already = match manifest.tool(&args.name) {
        Some(old) if old == line => true,
        Some(_) => {
            return Err(Error::new(
                Kind::Conflict,
                format!(
                    "tool {} is already registered in {} with other details",
                    args.name,
                    display(&scope.manifest)
                ),
            )
            .next(format!("roj tool remove {}, then add it again", args.name)));
        }
        None => false,
    };
    if !already {
        manifest.put_tool(&line)?;
        manifest.save()?;
    }
    Ok(ToolAddResult {
        found: tool::find_program(&line.name).map(|p| display(&p)),
        help: format!("{} --help", line.name),
        name: line.name,
        scope: scope.kind,
        outside: line.outside,
        install: line.install,
        already,
    })
}

#[derive(Debug, Serialize)]
pub struct ToolAddResult {
    pub name: String,
    pub scope: ScopeKind,
    /// Where the program is on the path; none when it is not installed.
    pub found: Option<String>,
    pub outside: bool,
    pub install: Option<String>,
    /// The same entry was already registered, so nothing was written.
    pub already: bool,
    /// How the agent reads the tool's own help when Roj picks it.
    pub help: String,
}

impl Report for ToolAddResult {
    fn view(&self, v: &mut View) {
        if self.already {
            v.answer(
                Mark::Nothing,
                format!("{} is already registered; nothing changed", self.name),
            );
        } else {
            v.answer(Mark::Ok, format!("Registered tool {}", self.name));
        }
        if self.found.is_none()
            && let Some(i) = &self.install
        {
            v.pairs(vec![("Install", format!("{i}  (Roj does not run it)"))]);
        }
        let mut facts: Vec<String> = Vec::new();
        if self.scope == ScopeKind::Project {
            facts.push("project scope".into());
        }
        facts.push(match &self.found {
            Some(p) => format!("found at {}", crate::view::friendly_path(p)),
            None => "not found on the path".into(),
        });
        if self.outside {
            facts.push("asks first".into());
        }
        v.context(facts.join(" · "));
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "{}: {}  scope: {}  found: {}  outside: {}",
            if self.already {
                "already registered"
            } else {
                "registered tool"
            },
            self.name,
            self.scope.name(),
            yes_no(self.found.is_some()),
            yes_no(self.outside)
        )];
        if self.found.is_none()
            && let Some(i) = &self.install
        {
            lines.push(format!("install: {i}  (Roj does not run it)"));
        }
        lines.push(format!("help: {}", self.help));
        lines
    }

    fn next(&self) -> Option<String> {
        Some(match (&self.found, &self.install) {
            (Some(_), _) => self.help.clone(),
            (None, Some(i)) => i.clone(),
            (None, None) => format!("install {}, then roj doctor", self.name),
        })
    }
}

pub struct ToolListArgs {
    pub scope: Option<ScopeKind>,
}

pub fn tool_list(ctx: &Ctx, args: &ToolListArgs) -> Result<ToolListResult> {
    let tools = tool::all_tools(ctx)?
        .iter()
        .filter(|t| args.scope.is_none_or(|k| k == t.scope))
        .map(ToolRow::of)
        .collect();
    Ok(ToolListResult { tools })
}

#[derive(Debug, Serialize)]
pub struct ToolListResult {
    pub tools: Vec<ToolRow>,
}

/// One registered tool, as `roj tool list` and `roj list --tools` show it.
#[derive(Debug, Serialize)]
pub struct ToolRow {
    pub name: String,
    pub kind: ToolKind,
    pub scope: ScopeKind,
    /// The collection that brought it; none for a program registered with `roj tool add`.
    pub source: Option<String>,
    /// Its program, or a script's interpreter, is on the path.
    pub found: bool,
    pub outside: bool,
    /// For a script: whether this version is allowed to run.
    pub allowed: Option<Allowed>,
    #[serde(rename = "use")]
    pub use_line: String,
    pub install: Option<String>,
}

impl ToolRow {
    pub(crate) fn of(t: &ToolInfo) -> ToolRow {
        ToolRow {
            name: t.name.clone(),
            kind: t.kind,
            scope: t.scope,
            source: t.source.clone(),
            found: t.ready(),
            outside: t.outside,
            allowed: t.allowed,
            use_line: t.use_line.clone(),
            install: t.install.clone(),
        }
    }

    /// The tool is missing, or a script that is not allowed to run, or changed since it was.
    fn needs_you(&self) -> bool {
        !self.found || matches!(self.allowed, Some(Allowed::NotAllowed | Allowed::Changed))
    }

    /// The row a person reads: a mark, the name, what needs saying, then what it is for.
    pub(crate) fn row(&self) -> Row {
        let mut notes: Vec<&str> = Vec::new();
        if self.kind == ToolKind::Script {
            notes.push("script");
        }
        match self.allowed {
            Some(Allowed::NotAllowed) => notes.push("not allowed yet"),
            Some(Allowed::Changed) => notes.push("changed since allowed"),
            _ => {}
        }
        if !self.found {
            notes.push("not found");
        }
        if self.outside {
            notes.push("asks first");
        }
        let mark = if self.needs_you() {
            Mark::Attention
        } else {
            Mark::Ok
        };
        Row::new(vec![
            Cell::Mark(mark),
            Cell::name(self.name.clone()),
            Cell::dim(notes.join(", ")),
            Cell::prose(self.use_line.clone()),
        ])
    }

    pub(crate) fn line(&self) -> String {
        let mut line = format!(
            "  {}  {}  {}  {}  outside: {}",
            self.name,
            self.kind.name(),
            self.scope.name(),
            if self.found { "found" } else { "missing" },
            yes_no(self.outside)
        );
        if let Some(a) = self.allowed {
            let _ = write!(line, "  allowed: {}", a.name());
        }
        if !self.use_line.is_empty() {
            let _ = write!(line, "  {}", self.use_line);
        }
        line
    }
}

impl Report for ToolListResult {
    fn view(&self, v: &mut View) {
        let attention = self.tools.iter().filter(|t| t.needs_you()).count();
        if self.tools.is_empty() {
            v.answer(Mark::Nothing, "No tools are registered");
        } else {
            let mut answer = format!(
                "{} {}",
                self.tools.len(),
                plural(self.tools.len(), "tool", "tools")
            );
            if attention > 0 {
                let _ = write!(answer, " · {attention} need you");
            }
            v.answer(
                if attention > 0 {
                    Mark::Attention
                } else {
                    Mark::Plain
                },
                answer,
            );
        }
        v.table(self.tools.iter().map(ToolRow::row).collect());
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("tools[{}]:", self.tools.len())];
        lines.extend(self.tools.iter().map(ToolRow::line));
        lines
    }

    fn next(&self) -> Option<String> {
        if self.tools.is_empty() {
            return Some("roj tool add <name> --use \"<what it does>\"".into());
        }
        self.tools
            .iter()
            .find(|t| t.allowed.is_some_and(|a| a != Allowed::Allowed))
            .map(|t| {
                format!(
                    "roj show {0}, then roj tool allow {0} --version <the version it printed>",
                    t.name
                )
            })
    }
}

pub struct ToolRemoveArgs {
    pub name: String,
    pub scope: Option<ScopeKind>,
}

pub fn tool_remove(ctx: &Ctx, args: &ToolRemoveArgs) -> Result<ToolRemoveResult> {
    let _registry = ctx.registry_lock()?;
    let tools: Vec<ToolInfo> = tool::all_tools(ctx)?
        .into_iter()
        .filter(|t| args.scope.is_none_or(|k| k == t.scope))
        .collect();
    let mine: Vec<&ToolInfo> = tools.iter().filter(|t| t.name == args.name).collect();
    let t = match mine.as_slice() {
        [one] => *one,
        [] => tool::find_tool(&tools, &args.name)?,
        _ => {
            return Err(Error::new(
                Kind::Usage,
                format!("{} is registered in the machine and the project", args.name),
            )
            .next("add --scope machine or --scope project"));
        }
    };
    if let Some(source) = &t.source {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "{} comes with the collection {source} and goes when the collection does",
                t.name
            ),
        )
        .next(format!("roj remove {source}")));
    }
    let scope = ctx
        .scopes()
        .into_iter()
        .find(|s| s.kind == t.scope)
        .ok_or_else(|| Error::new(Kind::Internal, "the tool's scope is gone"))?;
    let mut manifest = Manifest::load(&scope.manifest)?;
    manifest.remove_tool(&t.name)?;
    manifest.save()?;
    Ok(ToolRemoveResult {
        removed: t.name.clone(),
        scope: t.scope,
    })
}

#[derive(Debug, Serialize)]
pub struct ToolRemoveResult {
    pub removed: String,
    pub scope: ScopeKind,
}

impl Report for ToolRemoveResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Ok, format!("Removed tool {}", self.removed))
            .context(if self.scope == ScopeKind::Project {
                "project scope · the program itself is untouched"
            } else {
                "the program itself is untouched"
            });
    }

    fn lines(&self) -> Vec<String> {
        vec![format!(
            "removed tool: {}  scope: {}  the program itself is untouched",
            self.removed,
            self.scope.name()
        )]
    }
}

pub struct ToolAllowArgs {
    pub name: String,
    /// The version `roj show` printed when the person read the script. When given, the allow
    /// is refused if the stored script is another version by now.
    pub version: Option<String>,
}

/// Allows the stored version of a collection's script. The allow names that version by its
/// hash, so any later change, upstream or by hand, needs a new allow.
pub fn tool_allow(ctx: &Ctx, args: &ToolAllowArgs) -> Result<ToolAllowResult> {
    // Held so an update cannot move the stored script between the check and the allow, and
    // so an update's undo and an allow do not save the allow list over each other.
    let _registry = ctx.registry_lock()?;
    let tools = tool::all_tools(ctx)?;
    let t = tool::find_tool(&tools, &args.name)?;
    let (ToolKind::Script, Some(source), Some(commit), Some(hash)) =
        (t.kind, &t.source, &t.commit, &t.hash)
    else {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "{} is a program on the path; only a collection's script needs an allow",
                t.name
            ),
        )
        .next("roj tool list"));
    };
    if !t.stored {
        return Err(Error::new(
            Kind::State,
            format!(
                "the stored copy of {} is missing or differs from the version the lock names",
                t.name
            ),
        )
        .next(format!(
            "roj remove {source}, then roj add {source} to store it again"
        )));
    }
    if let Some(read) = &args.version
        && read != hash
    {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "{} is not the version you read: the stored script changed since",
                t.name
            ),
        )
        .next(format!(
            "roj show {}, read it, then allow it with its new --version",
            t.name
        )));
    }
    let script = t.script.as_ref().map(|p| display(p)).unwrap_or_default();
    let text = t
        .script
        .as_ref()
        .and_then(|p| crate::atomic_file::read(p).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let mut allow = AllowList::load(&ctx.dirs)?;
    let already = allow.check(&t.name, hash) == Allowed::Allowed;
    if !already {
        allow.put(AllowEntry {
            name: t.name.clone(),
            commit: commit.clone(),
            hash: hash.clone(),
            allowed: now_utc(),
        });
        allow.save()?;
    }
    Ok(ToolAllowResult {
        tool: t.name.clone(),
        commit: commit.clone(),
        version: hash.clone(),
        run: t.run.clone(),
        script,
        script_lines: text.lines().map(str::to_string).collect(),
        already,
    })
}

#[derive(Debug, Serialize)]
pub struct ToolAllowResult {
    pub tool: String,
    pub commit: String,
    /// The hash of the entry and script: the one version this allow covers.
    pub version: String,
    /// The interpreter, the script and its fixed arguments.
    pub run: Vec<String>,
    /// The stored script, ready to read.
    pub script: String,
    /// What was allowed, line by line.
    pub script_lines: Vec<String>,
    /// This version was already allowed, so nothing was written.
    pub already: bool,
}

impl Report for ToolAllowResult {
    fn view(&self, v: &mut View) {
        if self.already {
            v.answer(
                Mark::Nothing,
                format!(
                    "{} is already allowed at this version; nothing changed",
                    self.tool
                ),
            );
        } else {
            v.answer(Mark::Ok, format!("Allowed {} to run", self.tool));
        }
        v.pairs(vec![
            ("Runs", self.run.join(" ")),
            ("Script", crate::view::friendly_path(&self.script)),
        ])
        .section("What was allowed")
        .raw(self.script_lines.iter().map(|l| format!("  {l}")).collect())
        .context(format!(
            "commit {} · version {}",
            short(&self.commit),
            self.version.get(..19).unwrap_or(&self.version)
        ));
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!(
                "{}: {}  commit: {}  version: {}",
                if self.already {
                    "already allowed"
                } else {
                    "allowed"
                },
                self.tool,
                short(&self.commit),
                self.version.get(..19).unwrap_or(&self.version)
            ),
            format!("runs: {}  script: {}", self.run.join(" "), self.script),
            format!("script[{}]:", self.script_lines.len()),
        ];
        lines.extend(self.script_lines.iter().map(|l| format!("  {l}")));
        lines
    }

    fn next(&self) -> Option<String> {
        Some("roj tool list".into())
    }
}
