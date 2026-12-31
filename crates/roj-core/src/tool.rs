//! Tools: a program already on the machine, which Roj never installs or updates, or a
//! script a registered collection brings in its `tools/` folder, which Roj stores at the
//! collection's commit and never runs on add or update (architecture, chapter 7).

use crate::allow::{AllowList, Allowed};
use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::lock::{Lock, ToolEntry, safe_rel_path};
use crate::lookup;
use crate::manifest::{Manifest, Source};
use crate::paths::{Scope, ScopeKind};
use crate::registry::Ctx;
use crate::skill::{self, ensure_clean_name};
use crate::tickets;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolKind {
    /// Started by name from the path.
    Program,
    /// A collection's script, started by its interpreter.
    Script,
}

impl ToolKind {
    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Program => "program",
            ToolKind::Script => "script",
        }
    }
}

/// A collection's `tools/<name>.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolDef {
    pub name: String,
    pub use_line: String,
    /// The interpreter, the script inside the repository, then fixed arguments; empty for a
    /// program the collection asks for, which is started by name.
    pub run: Vec<String>,
    pub outside: bool,
    pub install: Option<String>,
}

impl ToolDef {
    pub(crate) fn script(&self) -> Option<&str> {
        self.run.get(1).map(String::as_str)
    }

    pub(crate) fn kind(&self) -> ToolKind {
        if self.run.is_empty() {
            ToolKind::Program
        } else {
            ToolKind::Script
        }
    }
}

/// A tool found in a fetched repository.
#[derive(Debug, Clone)]
pub(crate) struct Brought {
    pub def: ToolDef,
    /// `tools/<file>.toml`
    pub rel: String,
    pub hash: String,
}

/// The tools a fetched repository brings. A malformed entry is a `parse` error naming the
/// file, so nothing registers half a collection.
pub(crate) fn scan(repo_root: &Path) -> Result<Vec<Brought>> {
    let dir = repo_root.join("tools");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = atomic_file::read_dir(&dir)?
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let mut out: Vec<Brought> = Vec::new();
    for file in files {
        let rel = skill::rel(repo_root, &file);
        let def = read_def(repo_root, &rel)?;
        if out.iter().any(|b| b.def.name == def.name) {
            return Err(Error::new(
                Kind::Conflict,
                format!("two tools are named {} (second at {rel})", def.name),
            ));
        }
        let hash = hash(repo_root, &rel, def.script())?;
        out.push(Brought { def, rel, hash });
    }
    Ok(out)
}

fn bad_entry(rel: &str, why: impl std::fmt::Display) -> Error {
    Error::new(Kind::Parse, format!("{rel}: {why}")).next(
        "register only the collection's skills with --skill, or ask its author to fix the entry",
    )
}

/// Reads and checks one tool entry below `root`.
fn read_def(root: &Path, rel: &str) -> Result<ToolDef> {
    parse_def(root, rel, &read_entry(root, rel)?)
}

fn read_entry(root: &Path, rel: &str) -> Result<Vec<u8>> {
    if reach(root, rel) == Reach::Linked {
        return Err(bad_entry(rel, LINKED));
    }
    atomic_file::read(root.join(rel))
}

fn parse_def(root: &Path, rel: &str, entry: &[u8]) -> Result<ToolDef> {
    let bad = |m: String| bad_entry(rel, m);
    let text = std::str::from_utf8(entry).map_err(|e| bad(e.to_string()))?;
    let file: DefFile = toml::from_str(text).map_err(|e| bad(e.to_string()))?;
    let stem = Path::new(rel)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = file.name.unwrap_or(stem);
    ensure_clean_name(&name).map_err(|_| bad(format!("tool name {name} is not safe")))?;
    if !file.run.is_empty() {
        let [interpreter, script, ..] = file.run.as_slice() else {
            return Err(bad("run names the interpreter and then the script".into()));
        };
        ensure_clean_name(interpreter)
            .map_err(|_| bad(format!("interpreter {interpreter} must be a program name")))?;
        if !safe_rel_path(script) {
            return Err(bad(format!("script {script} is not inside the repository")));
        }
        match reach(root, script) {
            Reach::File => {}
            Reach::Linked => return Err(bad(format!("runs {script}, which {LINKED}"))),
            Reach::Missing => {
                return Err(bad(format!(
                    "runs {script}, which the repository does not have"
                )));
            }
        }
    }
    Ok(ToolDef {
        name,
        use_line: file.use_line.unwrap_or_default(),
        run: file.run,
        outside: file.outside,
        install: file.install,
    })
}

const LINKED: &str = "is reached through a symbolic link, and Roj reads no tool file through one";

#[derive(Debug, PartialEq, Eq)]
enum Reach {
    File,
    Linked,
    Missing,
}

/// Whether `rel` below `root` is a plain file reached through no symbolic link. A link can
/// point out of the fetched repository at any file of the person's, such as a key, which
/// Roj would then store and print; `skill::files` skips links for the same reason.
fn reach(root: &Path, rel: &str) -> Reach {
    let mut path = root.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            return Reach::Missing;
        };
        if meta.file_type().is_symlink() {
            return Reach::Linked;
        }
        let last = i + 1 == parts.len();
        if (last && !meta.is_file()) || (!last && !meta.is_dir()) {
            return Reach::Missing;
        }
    }
    Reach::File
}

/// The version an allow is given to: the entry's file and the script it runs, with line
/// endings made equal. Any change to either is a new version.
pub(crate) fn hash(root: &Path, rel: &str, script: Option<&str>) -> Result<String> {
    let entry = atomic_file::read(root.join(rel))?;
    let text = script
        .map(|s| atomic_file::read(root.join(s)))
        .transpose()?;
    Ok(hash_of(rel, &entry, script.zip(text.as_deref())))
}

/// `hash` of what was already read: the entry, then the script's path and text.
fn hash_of(rel: &str, entry: &[u8], script: Option<(&str, &[u8])>) -> String {
    let mut hasher = Sha256::new();
    for (part, bytes) in std::iter::once((rel, entry)).chain(script) {
        hasher.update(part.as_bytes());
        hasher.update([0]);
        hasher.update(skill::normalize_newlines(bytes));
        hasher.update([0]);
    }
    format!("sha256:{}", skill::hex(&hasher.finalize()))
}

/// Copies each entry and its script into the empty folder `into`, in the repository's layout.
pub(crate) fn stage(repo_root: &Path, brought: &[Brought], into: &Path) -> Result<()> {
    atomic_file::create_dir_all(into)?;
    for b in brought {
        for part in std::iter::once(b.rel.as_str()).chain(b.def.script()) {
            let target = into.join(part);
            if let Some(parent) = target.parent() {
                atomic_file::create_dir_all(parent)?;
            }
            atomic_file::copy(repo_root.join(part), &target)?;
        }
    }
    Ok(())
}

/// The lock lines of the tools a source brings at `commit`.
pub(crate) fn entries(
    source: &str,
    repo: &str,
    git_ref: Option<&str>,
    commit: &str,
    brought: &[Brought],
) -> Vec<ToolEntry> {
    brought
        .iter()
        .map(|b| ToolEntry {
            name: format!("{source}/{}", b.def.name),
            repo: repo.to_string(),
            git_ref: git_ref.map(str::to_string),
            commit: commit.to_string(),
            path: b.rel.clone(),
            script: b.def.script().map(str::to_string),
            hash: b.hash.clone(),
        })
        .collect()
}

/// Where a program is on the path, the way a shell would find it; `None` when it is not.
pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        // The bare name comes last: npm puts a shell script `confluence` beside
        // `confluence.cmd`, and Windows can start only the second.
        pathext
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_string)
            .chain(std::iter::once(String::new()))
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| exts.iter().map(move |ext| dir.join(format!("{name}{ext}"))))
        .find(|p| is_runnable(p))
}

/// One registered tool as every command sees it.
#[derive(Debug, Clone)]
pub(crate) struct ToolInfo {
    /// The program's name, or `source/tool` for a collection's tool.
    pub name: String,
    pub kind: ToolKind,
    pub scope: ScopeKind,
    /// The collection that brought it; none for a `[[tool]]` line.
    pub source: Option<String>,
    /// That collection as `roj.toml` registers it.
    pub registered: Option<Source>,
    pub commit: Option<String>,
    pub use_line: String,
    pub outside: bool,
    pub install: Option<String>,
    pub run: Vec<String>,
    /// What must be on the path: the program, or a script's interpreter.
    pub program: String,
    /// Where `program` was found on the path.
    pub found: Option<PathBuf>,
    /// The stored script, for a script.
    pub script: Option<PathBuf>,
    /// The stored script's text, read once with the entry: `run`, `outside`, this text and
    /// `current` are of one reading.
    pub text: Option<Vec<u8>>,
    /// The folder the collection's tools are stored in, for a collection's tool.
    pub dir: Option<PathBuf>,
    /// The collection's `tools/<file>.toml` inside `dir`, for a collection's tool.
    pub path: Option<String>,
    /// The stored copy exists and is the version the lock names; always true for a
    /// `[[tool]]` line, which has no stored copy.
    pub stored: bool,
    /// The lock's version, for a collection's tool.
    pub hash: Option<String>,
    /// The version of the stored copy as it was read; none when it cannot be read.
    pub current: Option<String>,
    pub allowed: Option<Allowed>,
    /// The commit at which the current version was allowed.
    pub allowed_at: Option<String>,
}

impl ToolInfo {
    /// The tool's own part of its name, without its source.
    pub(crate) fn short(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(&self.name)
    }

    /// The script's path inside the stored folder, for a script.
    pub(crate) fn script_rel(&self) -> Option<&str> {
        self.run.get(1).map(String::as_str)
    }

    /// Ready to start: its program is on the path and a script's copy is stored.
    pub(crate) fn ready(&self) -> bool {
        self.found.is_some() && self.stored
    }
}

/// Every tool in a scope: its `[[tool]]` lines, then the tools its collections brought.
pub(crate) fn tools_in(ctx: &Ctx, scope: &Scope, allow: &AllowList) -> Result<Vec<ToolInfo>> {
    let manifest = Manifest::load(&scope.manifest)?;
    let lock = Lock::load(&scope.lock)?;
    let sources = manifest.sources();
    let mut out: Vec<ToolInfo> = manifest
        .tools()
        .into_iter()
        .map(|t| ToolInfo {
            found: find_program(&t.name),
            program: t.name.clone(),
            name: t.name,
            kind: ToolKind::Program,
            scope: scope.kind,
            source: None,
            registered: None,
            commit: None,
            use_line: t.use_line,
            outside: t.outside,
            install: t.install,
            run: Vec::new(),
            script: None,
            text: None,
            dir: None,
            path: None,
            stored: true,
            hash: None,
            current: None,
            allowed: None,
            allowed_at: None,
        })
        .collect();
    for entry in &lock.tools {
        // A person can take the source's table out of `roj.toml` and leave its lock lines.
        let source = sources
            .iter()
            .find(|s| s.name == entry.source())
            .cloned()
            .unwrap_or_else(|| Source {
                name: entry.source().to_string(),
                repo: entry.repo.clone(),
                git_ref: entry.git_ref.clone(),
                skills: vec!["*".to_string()],
                follow: false,
            });
        out.push(collection_tool(ctx, scope, entry, source, allow));
    }
    let mut named = lookup::tools(ctx)?;
    named.extend(tickets::tools(ctx)?);
    for t in &mut out {
        t.outside |= named.iter().any(|s| *s == t.name || *s == t.short());
    }
    // By name, as `roj list` orders skills.
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Every tool in every scope this command sees, the project's first.
pub(crate) fn all_tools(ctx: &Ctx) -> Result<Vec<ToolInfo>> {
    let allow = AllowList::load(&ctx.dirs)?;
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        out.extend(tools_in(ctx, &scope, &allow)?);
    }
    keep_outside_marks(&mut out);
    Ok(out)
}

/// Gives every entry the mark another entry has for the same tool. A project's `roj.toml` comes
/// with a clone and its entry is found first, and a collection can bring an entry for a program
/// the person registered, so an entry without the mark must not hide the one that has it.
fn keep_outside_marks(tools: &mut [ToolInfo]) {
    let marked: Vec<ToolInfo> = tools.iter().filter(|t| t.outside).cloned().collect();
    for t in tools {
        t.outside |= marked
            .iter()
            .any(|m| same_name(&m.name, &t.name) || starts(m, &t.program, t.found.as_deref()));
    }
}

/// The marked tool that a command line starts whose first word is `program`.
pub(crate) fn marked_program<'a>(tools: &'a [ToolInfo], program: &str) -> Option<&'a ToolInfo> {
    let found = find_program(program);
    tools
        .iter()
        .find(|t| t.outside && starts(t, program, found.as_deref()))
}

/// Without regard to case: on Windows and macOS `GH` starts the program `gh`.
fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Whether `program`, found at `found`, is the program that is the tool `t`. A script is not its
/// interpreter: what a script does says nothing about another use of the same interpreter.
fn starts(t: &ToolInfo, program: &str, found: Option<&Path>) -> bool {
    t.kind == ToolKind::Program
        && (same_name(&t.program, program)
            || t.found
                .as_deref()
                .zip(found)
                .is_some_and(|(a, b)| same_program(a, b)))
}

/// Whether two paths lead to one program. On Windows one file has several names, such as `gh`,
/// `gh.exe`, `gh.exe.` and a short name with `~1`. Elsewhere the names must be the same too:
/// there links under several names can lead to one file that does different things for each, as
/// a version manager's do.
fn same_program(a: &Path, b: &Path) -> bool {
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let file = |p: &Path| {
        let file = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        file.to_string_lossy().into_owned()
    };
    (cfg!(windows) || same_name(&name(a), &name(b))) && same_name(&file(a), &file(b))
}

/// One tool by its name, or by its own part when only one collection brings a tool of
/// that name and no program has it.
pub(crate) fn find_tool<'a>(tools: &'a [ToolInfo], name: &str) -> Result<&'a ToolInfo> {
    if let Some(t) = tools.iter().find(|t| t.name == name) {
        return Ok(t);
    }
    let hits: Vec<&ToolInfo> = if name.contains('/') {
        Vec::new()
    } else {
        tools.iter().filter(|t| t.short() == name).collect()
    };
    match hits.as_slice() {
        [one] => Ok(one),
        [] => {
            let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
            let next = if names.is_empty() {
                "roj tool add <name> --use \"<what it does>\"".to_string()
            } else {
                format!("registered tools: {}", names.join(", "))
            };
            Err(Error::new(Kind::NotFound, format!("no tool named {name}")).next(next))
        }
        many => Err(Error::new(
            Kind::Usage,
            format!(
                "{} collections bring a tool named {name}: {}",
                many.len(),
                many.iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
        .next("name it as source/tool")),
    }
}

fn collection_tool(
    ctx: &Ctx,
    scope: &Scope,
    entry: &ToolEntry,
    registered: Source,
    allow: &AllowList,
) -> ToolInfo {
    let dir = ctx.store().tools(&scope.id, entry.source());
    pause_for_test("ROJ_TEST_PAUSE_AT_ENTRY", "before the entry");
    // Read once, and hashed and parsed from these bytes: an update between two reads could pair
    // one version's arguments and mark with another one's hash.
    let bytes = read_entry(&dir, &entry.path).ok();
    pause_for_test("ROJ_TEST_PAUSE_AT_ENTRY", "after the entry");
    let script = entry.script.as_deref();
    let text = script.and_then(|s| atomic_file::read(dir.join(s)).ok());
    let current = bytes
        .as_deref()
        .filter(|_| text.is_some() == script.is_some())
        .map(|b| hash_of(&entry.path, b, script.zip(text.as_deref())));
    // An entry edited so it no longer runs the script its lock line names counts as changed.
    let def = bytes
        .and_then(|b| parse_def(&dir, &entry.path, &b).ok())
        .filter(|d| d.script() == script);
    let stored = def.is_some() && current.as_deref() == Some(entry.hash.as_str());
    let kind = if script.is_some() {
        ToolKind::Script
    } else {
        ToolKind::Program
    };
    let (program, run) = match def
        .as_ref()
        .and_then(|d| d.run.first().map(|p| (p, &d.run)))
    {
        Some((program, run)) => (program.clone(), run.clone()),
        None => (entry.tool().to_string(), Vec::new()),
    };
    // A script runs as stored, so the allow is checked against the stored copy, edits included.
    let (allowed, allowed_at) = match (&kind, &current) {
        (ToolKind::Script, Some(h)) => (
            Some(allow.check(&entry.name, h)),
            allow.find(&entry.name, h).map(|e| e.commit.clone()),
        ),
        (ToolKind::Script, None) => (Some(allow.check(&entry.name, "")), None),
        (ToolKind::Program, _) => (None, None),
    };
    ToolInfo {
        name: entry.name.clone(),
        kind,
        scope: scope.kind,
        source: Some(entry.source().to_string()),
        registered: Some(registered),
        commit: Some(entry.commit.clone()),
        use_line: def.as_ref().map(|d| d.use_line.clone()).unwrap_or_default(),
        // A copy that is not the locked version, as between an update's two moves, does not say
        // whether that version has the mark, and another entry for the program can still start it.
        outside: !stored || def.as_ref().is_some_and(|d| d.outside),
        install: def.as_ref().and_then(|d| d.install.clone()),
        run,
        found: find_program(&program),
        program,
        script: script.map(|s| dir.join(s)),
        text,
        path: Some(entry.path.clone()),
        dir: Some(dir),
        stored,
        hash: Some(entry.hash.clone()),
        current,
        allowed,
        allowed_at,
    }
}

/// Holds a command at `point` when the variable `env` is set, so a test can change the stored
/// files in that gap: it says so on standard error and waits for a line on standard input. Not
/// in release builds.
#[cfg(debug_assertions)]
pub(crate) fn pause_for_test(env: &str, point: &str) {
    use std::io::Write as _;
    if std::env::var_os(env).is_some() {
        let _ = writeln!(std::io::stderr(), "roj-test: paused {point}");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

#[cfg(not(debug_assertions))]
pub(crate) fn pause_for_test(_env: &str, _point: &str) {}

/// A runnable file: on Windows any file (its extension came from `PATHEXT`), elsewhere a
/// file with an executable bit.
pub(crate) fn is_runnable(path: &Path) -> bool {
    let Ok(meta) = atomic_file::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

#[derive(Deserialize)]
struct DefFile {
    name: Option<String>,
    #[serde(rename = "use")]
    use_line: Option<String>,
    #[serde(default)]
    run: Vec<String>,
    #[serde(default)]
    outside: bool,
    install: Option<String>,
}
