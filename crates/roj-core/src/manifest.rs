//! `roj.toml`: what the user asked for. Edited through `toml_edit` so the
//! user's comments and unknown keys survive (tech spec, chapter 2).

use crate::atomic_file;
use crate::commands::load::KINDS;
use crate::error::{Error, Kind, Result};
use crate::lock::safe_address;
use crate::lookup::Lookup;
use crate::paths::display;
use crate::skill::ensure_clean_name;
use crate::tickets::Tickets;
use crate::wiki::Wiki;
use crate::wiki_copy;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike, value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub name: String,
    pub repo: String,
    pub git_ref: Option<String>,
    /// `["*"]` for all skills, or the skill names.
    pub skills: Vec<String>,
    /// Kept current as `/roj` routes, scripts included. Read only from the computer's own
    /// `roj.toml`, through `follow::sources`.
    pub follow: bool,
}

impl Source {
    pub(crate) fn covers(&self, skill: &str) -> bool {
        self.skills.iter().any(|s| s == "*" || s == skill)
    }

    pub(crate) fn whole(&self) -> bool {
        self.skills.iter().any(|s| s == "*")
    }
}

/// A `[[tool]]` entry: a program already on the machine, which Roj never installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolLine {
    /// The program's name, as it is started.
    pub name: String,
    /// What it does, in the person's words.
    pub use_line: String,
    /// A hint `roj doctor` prints when the program is missing; Roj never runs it.
    pub install: Option<String>,
    /// It acts outside the machine, so a run waits for a yes.
    pub outside: bool,
}

/// One line of a `[prefer]` table: the skill that does a job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreferLine {
    /// `[prefer]` or `[profiles.<name>.prefer]`.
    pub table: String,
    pub job: String,
    pub skill: String,
}

/// What a `[profiles.<name>]` table says about the profile's journal.
#[derive(Debug, Default, Clone)]
pub(crate) struct ProfileMemory {
    /// `local`, `sync` or `project`.
    pub memory: Option<String>,
    pub remote: Option<String>,
}

pub(crate) struct Manifest {
    path: PathBuf,
    doc: DocumentMut,
}

impl Manifest {
    /// A missing file is an empty manifest; an unreadable one is a `parse` error with its file.
    pub(crate) fn load(path: &Path) -> Result<Manifest> {
        let text = atomic_file::read_to_string_if_exists(path)?
            .unwrap_or_else(|| "version = 1\n".to_string());
        let doc = text
            .parse::<DocumentMut>()
            .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(path))))?;
        let manifest = Manifest {
            path: path.to_path_buf(),
            doc,
        };
        manifest
            .validate()
            .map_err(|m| Error::new(Kind::Parse, format!("{}: {m}", display(path))))?;
        Ok(manifest)
    }

    /// A manifest arrives with a cloned repository, so names and addresses are untrusted.
    fn validate(&self) -> std::result::Result<(), String> {
        for s in self.sources() {
            if ensure_clean_name(&s.name).is_err() {
                return Err(format!("source name {} is not safe", s.name));
            }
            if !safe_address(&s.repo) || s.git_ref.as_deref().is_some_and(|r| r.starts_with('-')) {
                return Err(format!("source {}: repo or ref is not safe", s.name));
            }
            if s.skills
                .iter()
                .any(|k| k != "*" && ensure_clean_name(k).is_err())
            {
                return Err(format!("source {}: a skill name is not safe", s.name));
            }
        }
        // A tool's name is the program that is started, so it may not be a path or an option.
        for t in self.tools() {
            if ensure_clean_name(&t.name).is_err() {
                return Err(format!("tool name {} is not safe", t.name));
            }
        }
        // A profile's name is also a file name in the data folder, and its remote is handed to Git.
        if let Some(p) = self.profile()
            && ensure_clean_name(&p).is_err()
        {
            return Err(format!("profile name {p} is not safe"));
        }
        for name in self.profile_names() {
            if ensure_clean_name(&name).is_err() {
                return Err(format!("profile name {name} is not safe"));
            }
            let mem = self.profile_memory(&name);
            if let Some(m) = &mem.memory
                && !matches!(m.as_str(), "local" | "sync" | "project")
            {
                return Err(format!(
                    "profile {name}: memory must be local, sync or project, not {m}"
                ));
            }
            if mem.remote.as_deref().is_some_and(|r| !safe_address(r)) {
                return Err(format!("profile {name}: remote is not safe"));
            }
        }
        for (label, item) in self.items_named("lookup") {
            check_lookup(item).map_err(|m| format!("[{label}]: {m}"))?;
        }
        for (label, item) in self.items_named("tickets") {
            read_tickets(item).map_err(|m| format!("[{label}]: {m}"))?;
        }
        for (profile, name, item) in self.wiki_items() {
            let label = format!("profiles.{profile}.wikis.{name}");
            // A wiki's name is also a file name in the data folder.
            if ensure_clean_name(name).is_err() {
                return Err(format!("[{label}]: the wiki's name is not safe"));
            }
            read_wiki(name, item).map_err(|m| format!("[{label}]: {m}"))?;
        }
        Ok(())
    }

    pub(crate) fn save(&self) -> Result<()> {
        crate::atomic_file::write_atomic(&self.path, &self.doc.to_string())
    }

    pub(crate) fn sources(&self) -> Vec<Source> {
        let Some(tables) = self.doc.get("source").and_then(Item::as_array_of_tables) else {
            return Vec::new();
        };
        tables.iter().filter_map(read_source).collect()
    }

    pub(crate) fn source(&self, name: &str) -> Option<Source> {
        self.sources().into_iter().find(|s| s.name == name)
    }

    /// Adds the source, or replaces the one with the same name in place.
    pub(crate) fn put_source(&mut self, source: &Source) -> Result<()> {
        let mut table = Table::new();
        table["name"] = value(source.name.clone());
        table["repo"] = value(source.repo.clone());
        if let Some(r) = &source.git_ref {
            table["ref"] = value(r.clone());
        }
        table["skills"] = value(source.skills.iter().collect::<Array>());
        if source.follow {
            table["follow"] = value(true);
        }
        let tables = self.source_tables()?;
        let existing = tables
            .iter()
            .position(|t| t.get("name").and_then(Item::as_str) == Some(source.name.as_str()));
        match existing {
            Some(i) => {
                if let Some(old) = tables.get_mut(i) {
                    // Keep comments and unknown keys of the user's own entry.
                    old["repo"] = table["repo"].clone();
                    match table.get("ref") {
                        Some(r) => old["ref"] = r.clone(),
                        None => {
                            old.remove("ref");
                        }
                    }
                    old["skills"] = table["skills"].clone();
                    match table.get("follow") {
                        Some(f) => old["follow"] = f.clone(),
                        None => {
                            old.remove("follow");
                        }
                    }
                }
            }
            None => tables.push(table),
        }
        Ok(())
    }

    /// Fails when `source` is not `[[source]]` tables, so a command can refuse before it
    /// changes anything.
    pub(crate) fn check_sources_editable(&mut self) -> Result<()> {
        self.source_tables().map(|_| ())
    }

    pub(crate) fn remove_source(&mut self, name: &str) -> Result<()> {
        let tables = self.source_tables()?;
        let keep: Vec<Table> = tables
            .iter()
            .filter(|t| t.get("name").and_then(Item::as_str) != Some(name))
            .cloned()
            .collect();
        let mut fresh = ArrayOfTables::new();
        for t in keep {
            fresh.push(t);
        }
        if fresh.is_empty() {
            self.doc.remove("source");
        } else {
            self.doc["source"] = Item::ArrayOfTables(fresh);
        }
        Ok(())
    }

    /// The `[[source]]` tables. Any other shape of `source` is the person's own and is never
    /// overwritten, so it is a `parse` error.
    fn source_tables(&mut self) -> Result<&mut ArrayOfTables> {
        let path = display(&self.path);
        match self
            .doc
            .entry("source")
            .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()))
        {
            Item::ArrayOfTables(tables) => Ok(tables),
            _ => Err(Error::new(
                Kind::Parse,
                format!("{path}: source is not a list of [[source]] tables"),
            )
            .next("write each source as a [[source]] table")),
        }
    }

    /// This machine's profile, from the top-level `profile` key.
    pub(crate) fn profile(&self) -> Option<String> {
        self.doc
            .get("profile")
            .and_then(Item::as_str)
            .map(str::to_string)
    }

    /// Sets the top-level `profile` key, which names this machine's profile.
    pub(crate) fn set_profile(&mut self, name: &str) {
        self.doc.insert("profile", value(name));
    }

    /// The profiles that have a `[profiles.<name>]` table.
    pub(crate) fn profile_names(&self) -> Vec<String> {
        self.doc
            .get("profiles")
            .and_then(Item::as_table_like)
            .map(|t| t.iter().map(|(k, _)| k.to_string()).collect())
            .unwrap_or_default()
    }

    /// Where the named profile keeps its journal, as its table says.
    pub(crate) fn profile_memory(&self, name: &str) -> ProfileMemory {
        let table = self
            .doc
            .get("profiles")
            .and_then(|p| p.get(name))
            .and_then(Item::as_table_like);
        let text = |key: &str| {
            table
                .and_then(|t| t.get(key))
                .and_then(Item::as_str)
                .map(str::to_string)
        };
        ProfileMemory {
            memory: text("memory"),
            remote: text("remote"),
        }
    }

    /// A project's own `[memory] store`, which beats every profile's choice.
    pub(crate) fn memory_store(&self) -> Option<String> {
        self.doc
            .get("memory")
            .and_then(|m| m.get("store"))
            .and_then(Item::as_str)
            .map(str::to_string)
    }

    /// Records where the named profile keeps its journal. Other keys of the profile's table,
    /// such as its `[profiles.<name>.prefer]`, stay as they are.
    pub(crate) fn put_profile_memory(
        &mut self,
        name: &str,
        memory: Option<&str>,
        remote: Option<&str>,
    ) -> Result<()> {
        let path = display(&self.path);
        let not_table = |what: &str| {
            Error::new(Kind::Parse, format!("{path}: {what} is not a table"))
                .next("write it as a table")
        };
        let profiles = self.doc.entry("profiles").or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        let profiles = profiles
            .as_table_like_mut()
            .ok_or_else(|| not_table("profiles"))?;
        if profiles.get(name).is_none() {
            let mut t = Table::new();
            t.set_implicit(true);
            profiles.insert(name, Item::Table(t));
        }
        let table = profiles
            .get_mut(name)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| not_table(&format!("profiles.{name}")))?;
        if let Some(m) = memory {
            table.insert("memory", value(m));
        }
        if let Some(r) = remote {
            table.insert("remote", value(r));
        }
        Ok(())
    }

    /// Every preference line: `[prefer]`, then each `[profiles.<name>.prefer]`.
    pub(crate) fn preferences(&self) -> Vec<PreferLine> {
        let mut lines = Vec::new();
        collect_prefer(self.doc.get("prefer"), "[prefer]", &mut lines);
        if let Some(profiles) = self.doc.get("profiles").and_then(Item::as_table_like) {
            for (profile, item) in profiles.iter() {
                let label = format!("[profiles.{profile}.prefer]");
                collect_prefer(item.get("prefer"), &label, &mut lines);
            }
        }
        lines
    }

    /// Records `job = "skill"` in `[prefer]`. A `prefer` that is not a table is the person's
    /// own and is never overwritten.
    pub(crate) fn put_prefer(&mut self, job: &str, skill: &str) -> Result<()> {
        let path = display(&self.path);
        let table = self
            .doc
            .entry("prefer")
            .or_insert_with(|| Item::Table(Table::new()));
        let Some(table) = table.as_table_like_mut() else {
            return Err(
                Error::new(Kind::Parse, format!("{path}: prefer is not a table"))
                    .next("write it as a [prefer] table of job = \"source/skill\" lines"),
            );
        };
        table.insert(job, value(skill));
        Ok(())
    }

    /// Every table called `key` as written, with its name: `lookup`, then
    /// `profiles.<name>.lookup`.
    fn items_named(&self, key: &str) -> Vec<(String, &Item)> {
        let mut out: Vec<(String, &Item)> = Vec::new();
        out.extend(self.doc.get(key).map(|i| (key.to_string(), i)));
        if let Some(profiles) = self.doc.get("profiles").and_then(Item::as_table_like) {
            for (profile, item) in profiles.iter() {
                out.extend(
                    item.get(key)
                        .map(|i| (format!("profiles.{profile}.{key}"), i)),
                );
            }
        }
        out
    }

    /// Every lookup this file sets, with the name of its table.
    pub(crate) fn lookups(&self) -> Vec<(String, Lookup)> {
        self.items_named("lookup")
            .into_iter()
            .filter_map(|(label, item)| Some((label, read_lookup(item)?)))
            .collect()
    }

    /// The named profile's own lookup, else the file's general one. A profile's table replaces
    /// the general one whole, so a space or a kind of one never mixes with the other's tool.
    pub(crate) fn lookup(&self, profile: &str) -> Option<Lookup> {
        own_or_general("lookup", profile, self.lookups())
    }

    /// Every `tickets` table of this file, with its name.
    pub(crate) fn all_tickets(&self) -> Vec<(String, Tickets)> {
        self.items_named("tickets")
            .into_iter()
            .filter_map(|(label, item)| Some((label, read_tickets(item).ok()?)))
            .collect()
    }

    /// The named profile's own tickets table, else the file's general one, each whole.
    pub(crate) fn tickets(&self, profile: &str) -> Option<Tickets> {
        own_or_general("tickets", profile, self.all_tickets())
    }

    /// Every wiki table as written, with its profile and name.
    fn wiki_items(&self) -> Vec<(&str, &str, &Item)> {
        let profiles = self.doc.get("profiles").and_then(Item::as_table_like);
        profiles
            .into_iter()
            .flat_map(|t| t.iter())
            .flat_map(|(profile, item)| {
                item.get("wikis")
                    .and_then(Item::as_table_like)
                    .into_iter()
                    .flat_map(|t| t.iter())
                    .map(move |(name, item)| (profile, name, item))
            })
            .collect()
    }

    /// The names of the profiles that have a wiki in this file.
    pub(crate) fn wiki_profiles(&self) -> BTreeSet<String> {
        self.wiki_items()
            .into_iter()
            .map(|(profile, ..)| profile.to_string())
            .collect()
    }

    /// The named profile's own wikis. There is no table for every profile: a page of one must
    /// never come up in another.
    pub(crate) fn wikis(&self, profile: &str) -> Vec<Wiki> {
        self.wiki_items()
            .into_iter()
            .filter(|(p, ..)| *p == profile)
            .filter_map(|(_, name, item)| read_wiki(name, item).ok())
            .collect()
    }

    pub(crate) fn put_wiki(&mut self, profile: &str, wiki: &Wiki) -> Result<()> {
        let mut table = Table::new();
        match &wiki.copy {
            None => table["folder"] = value(wiki.folder.clone()),
            Some(c) => {
                table["tool"] = value(c.tool.clone());
                table["space"] = value(c.space.clone());
                table["repo"] = value(c.repo.clone());
                table["offer_after_days"] = value(i64::from(c.offer_after_days));
                table["stop_after_days"] = value(i64::from(c.stop_after_days));
            }
        }
        self.wiki_table(profile)?
            .insert(&wiki.name, Item::Table(table));
        Ok(())
    }

    pub(crate) fn remove_wiki(&mut self, profile: &str, name: &str) -> Result<()> {
        let wikis = self.wiki_table(profile)?;
        wikis.remove(name);
        if wikis.is_empty()
            && let Some(table) = self.doc["profiles"][profile].as_table_like_mut()
        {
            table.remove("wikis");
        }
        Ok(())
    }

    fn wiki_table(&mut self, profile: &str) -> Result<&mut dyn TableLike> {
        let label = format!("{}: profiles.{profile}.wikis", display(&self.path));
        let not_table = || {
            Error::new(Kind::Parse, format!("{label} is not a table")).next("write it as a table")
        };
        let mut item = self.doc.as_item_mut();
        for key in ["profiles", profile, "wikis"] {
            let table = item.as_table_like_mut().ok_or_else(not_table)?;
            item = table.entry(key).or_insert_with(|| {
                let mut t = Table::new();
                t.set_implicit(true);
                Item::Table(t)
            });
        }
        item.as_table_like_mut().ok_or_else(not_table)
    }

    pub(crate) fn tools(&self) -> Vec<ToolLine> {
        let Some(tables) = self.doc.get("tool").and_then(Item::as_array_of_tables) else {
            return Vec::new();
        };
        tables.iter().filter_map(read_tool).collect()
    }

    pub(crate) fn tool(&self, name: &str) -> Option<ToolLine> {
        self.tools().into_iter().find(|t| t.name == name)
    }

    pub(crate) fn put_tool(&mut self, tool: &ToolLine) -> Result<()> {
        let mut table = Table::new();
        table["name"] = value(tool.name.clone());
        table["use"] = value(tool.use_line.clone());
        if let Some(i) = &tool.install {
            table["install"] = value(i.clone());
        }
        table["outside"] = value(tool.outside);
        self.tool_tables()?.push(table);
        Ok(())
    }

    pub(crate) fn remove_tool(&mut self, name: &str) -> Result<()> {
        let tables = self.tool_tables()?;
        tables.retain(|t| t.get("name").and_then(Item::as_str) != Some(name));
        if tables.is_empty() {
            self.doc.remove("tool");
        }
        Ok(())
    }

    fn tool_tables(&mut self) -> Result<&mut ArrayOfTables> {
        let path = display(&self.path);
        match self
            .doc
            .entry("tool")
            .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()))
        {
            Item::ArrayOfTables(tables) => Ok(tables),
            _ => Err(Error::new(
                Kind::Parse,
                format!("{path}: tool is not a list of [[tool]] tables"),
            )
            .next("write each tool as a [[tool]] table")),
        }
    }

    /// A string under a table, such as `[plan] review` or `[safety] approve`.
    pub(crate) fn string_in(&self, table: &str, key: &str) -> Option<String> {
        self.doc
            .get(table)
            .and_then(|t| t.get(key))
            .and_then(Item::as_str)
            .map(str::to_string)
    }

    /// The top-level `ask` setting: `chains`, `never` or `always`.
    pub(crate) fn ask(&self) -> Option<String> {
        self.doc
            .get("ask")
            .and_then(Item::as_str)
            .map(str::to_string)
    }

    /// This project's `[checks]`: a name and the command line, in the order written.
    pub(crate) fn checks(&self) -> Vec<(String, String)> {
        self.doc
            .get("checks")
            .and_then(Item::as_table_like)
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_str().map(|c| (k.to_string(), c.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Writes `[checks]`, which must not exist yet: a person's own commands are never replaced.
    pub(crate) fn put_checks(&mut self, checks: &[(String, String)]) -> Result<()> {
        if self.doc.get("checks").is_some() {
            return Err(Error::new(
                Kind::Conflict,
                format!("{} already has [checks]", display(&self.path)),
            ));
        }
        let mut table = Table::new();
        for (name, command) in checks {
            table.insert(name, value(command.as_str()));
        }
        self.doc.insert("checks", Item::Table(table));
        Ok(())
    }

    fn unknown_in(&self, key: &str, known: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        for (label, item) in self.items_named(key) {
            let keys = item.as_table_like().into_iter().flat_map(|t| t.iter());
            out.extend(
                keys.filter(|(k, _)| !known.contains(k))
                    .map(|(k, _)| format!("{label}.{k}")),
            );
        }
        out
    }

    pub(crate) fn unknown_keys(&self) -> Vec<String> {
        self.doc
            .iter()
            .map(|(k, _)| k.to_string())
            .filter(|k| !KNOWN_KEYS.contains(&k.as_str()))
            .chain(self.unknown_in("lookup", LOOKUP_KEYS))
            .chain(self.unknown_in("tickets", TICKETS_KEYS))
            .chain(
                self.wiki_items()
                    .into_iter()
                    .flat_map(|(profile, name, item)| {
                        item.as_table_like()
                            .into_iter()
                            .flat_map(|t| t.iter())
                            .filter(|(k, _)| !WIKI_KEYS.contains(k))
                            .map(|(k, _)| format!("profiles.{profile}.wikis.{name}.{k}"))
                            .collect::<Vec<_>>()
                    }),
            )
            .collect()
    }
}

const LOOKUP_KEYS: &[&str] = &["tool", "kinds", "spaces"];
const TICKETS_KEYS: &[&str] = &["tool", "criteria"];
const WIKI_KEYS: &[&str] = &[
    "folder",
    "tool",
    "space",
    "repo",
    "offer_after_days",
    "stop_after_days",
];

/// The table `[profiles.<profile>.<key>]`, else the general `[<key>]`.
fn own_or_general<T>(key: &str, profile: &str, mut all: Vec<(String, T)>) -> Option<T> {
    let own = format!("profiles.{profile}.{key}");
    let at = all
        .iter()
        .position(|(label, _)| *label == own)
        .or_else(|| all.iter().position(|(label, _)| label == key))?;
    Some(all.swap_remove(at).1)
}

/// The name of a registered tool, alone or as `source/tool`.
fn tool_name(table: &dyn TableLike, does: &str) -> std::result::Result<String, String> {
    let tool = table
        .get("tool")
        .and_then(Item::as_str)
        .ok_or(format!("tool names the registered tool that {does}"))?;
    if tool.split('/').count() > 2 || tool.split('/').any(|p| ensure_clean_name(p).is_err()) {
        return Err(format!("tool name {tool} is not safe"));
    }
    Ok(tool.to_string())
}

/// Refused whole when one value is bad, as a lookup is.
fn read_tickets(item: &Item) -> std::result::Result<Tickets, String> {
    const CRITERIA: &str = "criteria is a field's id, such as customfield_10035";
    let table = item.as_table_like().ok_or("write it as a table")?;
    let criteria = match table.get("criteria") {
        None => None,
        Some(v) => {
            let id = v.as_str().ok_or(CRITERIA)?;
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
            if id.is_empty() || !id.chars().all(plain) {
                return Err(CRITERIA.into());
            }
            Some(id.to_string())
        }
    };
    Ok(Tickets {
        tool: tool_name(table, "reads tickets")?,
        criteria,
    })
}

/// A lookup table with one bad value is refused whole: read past it, the search would run with
/// a setting the person did not write.
fn check_lookup(item: &Item) -> std::result::Result<(), String> {
    let table = item.as_table_like().ok_or("write it as a table")?;
    tool_name(table, "searches")?;
    for key in ["kinds", "spaces"] {
        let Some(item) = table.get(key) else { continue };
        let words = strings(item).ok_or(format!("{key} is a list of words in quotes"))?;
        for w in words {
            if key == "kinds" && !KINDS.contains(&w.as_str()) {
                return Err(format!(
                    "kinds holds {w}; a kind is one of {}",
                    KINDS.join(", ")
                ));
            }
            // A space's key goes into a search query, so it holds nothing a query gives meaning.
            let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '~' | '_' | '-' | '.');
            if key == "spaces" && (w.is_empty() || !w.chars().all(plain)) {
                return Err(format!(
                    "spaces holds {w:?}; a space is its key, as in the page's address"
                ));
            }
        }
    }
    Ok(())
}

/// Every string of a list; none when it is no list or holds anything else.
fn strings(item: &Item) -> Option<Vec<String>> {
    item.as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn read_lookup(item: &Item) -> Option<Lookup> {
    Some(Lookup {
        tool: item.get("tool")?.as_str()?.to_string(),
        kinds: item
            .get("kinds")
            .and_then(strings)
            .unwrap_or_else(|| vec!["bug".into()]),
        spaces: item.get("spaces").and_then(strings).unwrap_or_default(),
    })
}

/// A wiki is a folder of the person's own, or a space Roj copies, and never both.
fn read_wiki(name: &str, item: &Item) -> std::result::Result<Wiki, String> {
    let text = |key: &str| {
        let value = item.get(key)?.as_str()?.trim();
        (!value.is_empty()).then(|| value.to_string())
    };
    if item.get("space").is_none() {
        let folder = text("folder").ok_or("folder names the folder of Markdown files")?;
        return Ok(Wiki {
            name: name.to_string(),
            folder,
            copy: None,
        });
    }
    if item.get("folder").is_some() {
        return Err("give folder or space, not both: Roj keeps the copy of a space itself".into());
    }
    let space = text("space").ok_or("space is the space's key")?;
    if let Some(why) = wiki_copy::space_problem(&space) {
        return Err(why);
    }
    let tool = text("tool").ok_or("tool names the registered tool that reads the wiki")?;
    if tool.split('/').count() > 2 || tool.split('/').any(|p| ensure_clean_name(p).is_err()) {
        return Err(format!("tool name {tool} is not safe"));
    }
    let repo = text("repo").ok_or("repo is the address of the private repository for the copy")?;
    if let Some(why) = wiki_copy::address_problem(&repo) {
        return Err(why);
    }
    let days = |key: &str, usual: u32| match item.get(key) {
        None => Ok(usual),
        Some(v) => v
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(format!("{key} is a number of days")),
    };
    let source = wiki_copy::Source {
        tool,
        space,
        repo,
        offer_after_days: days("offer_after_days", wiki_copy::OFFER_AFTER)?,
        stop_after_days: days("stop_after_days", wiki_copy::STOP_AFTER)?,
    };
    Ok(Wiki {
        name: name.to_string(),
        folder: String::new(),
        copy: Some(source),
    })
}

fn collect_prefer(item: Option<&Item>, label: &str, out: &mut Vec<PreferLine>) {
    let Some(table) = item.and_then(Item::as_table_like) else {
        return;
    };
    for (job, v) in table.iter() {
        if let Some(skill) = v.as_str() {
            out.push(PreferLine {
                table: label.to_string(),
                job: job.to_string(),
                skill: skill.to_string(),
            });
        }
    }
}

fn read_tool(t: &Table) -> Option<ToolLine> {
    Some(ToolLine {
        name: t.get("name")?.as_str()?.to_string(),
        use_line: t
            .get("use")
            .and_then(Item::as_str)
            .unwrap_or_default()
            .to_string(),
        install: t.get("install").and_then(Item::as_str).map(str::to_string),
        outside: t.get("outside").and_then(Item::as_bool).unwrap_or_default(),
    })
}

fn read_source(t: &Table) -> Option<Source> {
    let name = t.get("name")?.as_str()?.to_string();
    let repo = t.get("repo")?.as_str()?.to_string();
    let git_ref = t.get("ref").and_then(Item::as_str).map(str::to_string);
    let skills = match t.get("skills").and_then(Item::as_array) {
        Some(a) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        None => vec!["*".to_string()],
    };
    let follow = t.get("follow").and_then(Item::as_bool).unwrap_or_default();
    Some(Source {
        name,
        repo,
        git_ref,
        skills,
        follow,
    })
}

const KNOWN_KEYS: &[&str] = &[
    "version", "ask", "profile", "source", "tool", "prefer", "profiles", "memory", "plan",
    "checks", "advise", "safety", "lookup", "tickets",
];
