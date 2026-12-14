//! `roj.toml`: what the user asked for. Edited through `toml_edit` so the
//! user's comments and unknown keys survive (tech spec, chapter 2).

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::lock::safe_address;
use crate::paths::display;
use crate::skill::ensure_clean_name;
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub name: String,
    pub repo: String,
    pub git_ref: Option<String>,
    /// `["*"]` for all skills, or the skill names.
    pub skills: Vec<String>,
}

impl Source {
    pub(crate) fn covers(&self, skill: &str) -> bool {
        self.skills.iter().any(|s| s == "*" || s == skill)
    }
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

    /// The skills a `[prefer]` job names, for the remove guard.
    pub(crate) fn preferred_jobs_naming(&self, skill: &str) -> Vec<String> {
        let mut jobs = Vec::new();
        collect_prefer(self.doc.get("prefer"), skill, "[prefer]", &mut jobs);
        if let Some(profiles) = self.doc.get("profiles").and_then(Item::as_table_like) {
            for (profile, item) in profiles.iter() {
                let label = format!("[profiles.{profile}.prefer]");
                collect_prefer(item.get("prefer"), skill, &label, &mut jobs);
            }
        }
        jobs
    }

    pub(crate) fn unknown_keys(&self) -> Vec<String> {
        self.doc
            .iter()
            .map(|(k, _)| k.to_string())
            .filter(|k| !KNOWN_KEYS.contains(&k.as_str()))
            .collect()
    }
}

fn collect_prefer(item: Option<&Item>, skill: &str, label: &str, out: &mut Vec<String>) {
    let Some(table) = item.and_then(Item::as_table_like) else {
        return;
    };
    for (job, v) in table.iter() {
        if v.as_str() == Some(skill) {
            out.push(format!("{label} {job}"));
        }
    }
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
    Some(Source {
        name,
        repo,
        git_ref,
        skills,
    })
}

const KNOWN_KEYS: &[&str] = &[
    "version", "ask", "profile", "source", "tool", "prefer", "profiles", "memory", "plan",
    "checks", "advise", "safety",
];
