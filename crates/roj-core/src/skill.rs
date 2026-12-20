//! Finding skills in a fetched repository, hashing them, reading their headers.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub name: String,
    /// Folder inside the repository, forward slashes.
    pub rel: String,
    pub dir: PathBuf,
}

/// The skills a repository offers. A Claude plugin repository names its skill
/// folders in `.claude-plugin/`; only those register, so work-in-progress
/// folders of such a repository stay out (the old tool's behaviour, kept as the
/// reference). A local repository's installed copies are not sources.
pub(crate) fn scan(root: &Path, local: bool) -> Result<Vec<Found>> {
    let mut found = Vec::new();
    walk(root, root, &mut found)?;
    found.sort_by(|a, b| a.rel.cmp(&b.rel));
    if local {
        found.retain(|f| {
            let p = format!("/{}/", f.rel);
            !p.contains("/.claude/skills/") && !p.contains("/.github/skills/")
        });
    }
    if let Some(roots) = plugin_roots(root) {
        let kept: Vec<Found> = found
            .iter()
            .filter(|f| {
                roots
                    .iter()
                    .any(|r| f.rel == *r || f.rel.starts_with(&format!("{r}/")))
            })
            .cloned()
            .collect();
        if !kept.is_empty() {
            return Ok(kept);
        }
    }
    Ok(found)
}

pub(crate) fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in atomic_file::read_dir(&d)? {
            let entry = entry.map_err(|e| Error::io(crate::paths::display(&d), &e))?;
            let path = entry.path();
            let ty = entry
                .file_type()
                .map_err(|e| Error::io(crate::paths::display(&entry.path()), &e))?;
            if ty.is_dir() {
                if path.file_name().and_then(|n| n.to_str()) != Some(".git") {
                    stack.push(path);
                }
            } else if ty.is_file() {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The files of a skill as paths below it, with forward slashes, for `roj load`.
pub(crate) fn file_list(dir: &Path) -> Result<Vec<String>> {
    Ok(files(dir)?.iter().map(|f| rel(dir, f)).collect())
}

pub(crate) fn rel(dir: &Path, file: &Path) -> String {
    file.strip_prefix(dir)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The line a person reads before trusting skills: licence, scripts, tools asked for and
/// size (PRD REG-8).
pub(crate) fn trust_line(licence: &str, scripts: usize, tools: usize, size: u64) -> String {
    format!(
        "licence: {licence}  scripts: {scripts}  tools: {tools}  size: {} KiB",
        size.div_ceil(1024)
    )
}

/// The same facts as `trust_line`, said for a person: `MIT · 2 scripts · 1 tool · 49 KiB`, with
/// no scripts or tools left out. A line that is not a trust line comes back as it was.
pub(crate) fn trust_words(line: &str) -> String {
    let field = |key: &str| {
        line.split("  ")
            .find_map(|part| part.strip_prefix(key))
            .map(str::trim)
    };
    let (Some(licence), Some(scripts), Some(tools), Some(size)) = (
        field("licence: "),
        field("scripts: ").and_then(|n| n.parse::<usize>().ok()),
        field("tools: ").and_then(|n| n.parse::<usize>().ok()),
        field("size: "),
    ) else {
        return line.to_string();
    };
    let mut parts = vec![if licence == "none" {
        "no licence".to_string()
    } else {
        licence.to_string()
    }];
    if scripts > 0 {
        parts.push(format!(
            "{scripts} {}",
            if scripts == 1 { "script" } else { "scripts" }
        ));
    }
    if tools > 0 {
        parts.push(format!(
            "{tools} {}",
            if tools == 1 { "tool" } else { "tools" }
        ));
    }
    parts.push(size.to_string());
    parts.join(" · ")
}

/// Lowercase hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Hash of a skill's files: paths and contents, with CRLF read as LF so a copy
/// checked out on Windows hashes like the same copy on Linux.
pub(crate) fn hash_dir(dir: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    for file in files(dir)? {
        let bytes = atomic_file::read(&file)?;
        hasher.update(rel(dir, &file).as_bytes());
        hasher.update([0]);
        hasher.update(normalize_newlines(&bytes));
        hasher.update([0]);
    }
    let digest = hasher.finalize();
    Ok(format!("sha256:{}", hex(&digest)))
}

pub(crate) fn normalize_newlines(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    atomic_file::create_dir_all(to)?;
    for file in files(from)? {
        let target = to.join(rel(from, &file));
        if let Some(parent) = target.parent() {
            atomic_file::create_dir_all(parent)?;
        }
        atomic_file::copy(&file, &target)?;
    }
    Ok(())
}

/// A file the trust summary counts as a script, by its extension.
pub(crate) fn is_script(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    matches!(
        ext,
        "sh" | "bash" | "ps1" | "bat" | "cmd" | "py" | "js" | "mjs" | "ts"
    )
}

pub(crate) fn size_and_scripts(dir: &Path) -> Result<(u64, usize)> {
    let mut size = 0;
    let mut scripts = 0;
    for file in files(dir)? {
        size += atomic_file::metadata(&file)?.len();
        if is_script(&file) {
            scripts += 1;
        }
    }
    Ok((size, scripts))
}

/// The `description` of a skill's YAML header. A skill without a readable header
/// has no description; it still registers.
pub(crate) fn description(dir: &Path) -> String {
    let Ok(text) = atomic_file::read_to_string(dir.join("SKILL.md")) else {
        return String::new();
    };
    let text = text.replace("\r\n", "\n");
    let Some(rest) = text.strip_prefix("---\n") else {
        return String::new();
    };
    let Some((yaml, _)) = rest.split_once("\n---") else {
        return String::new();
    };
    match serde_saphyr::from_str::<Header>(yaml) {
        Ok(h) => h
            .description
            .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// A short licence name from the repository's `LICENSE` file, `none` when absent.
pub(crate) fn licence(repo_root: &Path) -> String {
    let Ok(entries) = atomic_file::read_dir(repo_root) else {
        return "none".into();
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("license") || name.starts_with("licence") || name == "copying" {
            let text = atomic_file::read_to_string(entry.path()).unwrap_or_default();
            let head: String = text.chars().take(600).collect();
            return if head.contains("MIT License") || head.contains("Permission is hereby granted") {
                "MIT"
            } else if head.contains("Apache License") {
                "Apache-2.0"
            } else if head.contains("GNU GENERAL PUBLIC") {
                "GPL"
            } else if head.contains("BSD") || head.contains("Redistribution and use") {
                "BSD"
            } else if head.contains("Mozilla Public") {
                "MPL-2.0"
            } else {
                "other"
            }
            .into();
        }
    }
    "none".into()
}

pub(crate) fn ensure_clean_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.contains(['/', '\\', ':'])
        || name.starts_with('-')
        || name == "."
        || name == ".."
    {
        return Err(Error::new(Kind::Usage, format!("not a safe name: {name}")));
    }
    Ok(())
}

/// How deep below the repository root a skill folder may sit (the old tool's limit).
const MAX_DEPTH: usize = 4;

#[derive(Deserialize, Default)]
struct PluginManifest {
    #[serde(default)]
    skills: StringList,
    #[serde(default)]
    plugins: Vec<PluginEntry>,
}

#[derive(Deserialize)]
struct PluginEntry {
    #[serde(default)]
    source: serde_json::Value,
    #[serde(default)]
    skills: StringList,
}

/// A plugin's `skills` is one path or a list; anything else is ignored.
#[derive(Default)]
struct StringList(Vec<String>);

impl<'de> Deserialize<'de> for StringList {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(StringList(match v {
            serde_json::Value::String(s) => vec![s],
            serde_json::Value::Array(a) => a
                .into_iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }))
    }
}

fn clean_rel(p: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.trim_start_matches("./").split('/') {
        match seg {
            "" | "." => {}
            ".." => return None,
            s => parts.push(s),
        }
    }
    (!parts.is_empty() && !p.starts_with('/')).then(|| parts.join("/"))
}

fn skill_roots(dir: &str, skills: &StringList) -> Vec<String> {
    let join = |a: &str, b: &str| {
        if a.is_empty() {
            b.to_string()
        } else {
            format!("{a}/{b}")
        }
    };
    if skills.0.is_empty() {
        return vec![join(dir, "skills")];
    }
    skills
        .0
        .iter()
        .filter_map(|s| clean_rel(s))
        .map(|r| join(dir, &r))
        .collect()
}

/// The folders a plugin repository says hold its skills; `None` for any other repository.
fn plugin_roots(root: &Path) -> Option<Vec<String>> {
    let read = |name: &str| -> Option<PluginManifest> {
        let text = atomic_file::read_to_string(root.join(".claude-plugin").join(name)).ok()?;
        serde_json::from_str(&text).ok()
    };
    if let Some(m) = read("plugin.json") {
        return Some(skill_roots("", &m.skills));
    }
    let m = read("marketplace.json")?;
    let mut roots = Vec::new();
    for p in &m.plugins {
        let Some(src) = p.source.as_str() else {
            continue;
        };
        let dir = clean_rel(src).unwrap_or_default();
        if dir.is_empty() && !matches!(src, "" | "./" | ".") {
            continue;
        }
        roots.extend(skill_roots(&dir, &p.skills));
    }
    Some(roots)
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<Found>) -> Result<()> {
    let depth = dir.strip_prefix(root).map_or(0, |p| p.components().count());
    if dir.join("SKILL.md").is_file() && dir != root {
        let rel = dir.strip_prefix(root).unwrap_or(dir);
        found.push(Found {
            name: dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            rel: rel.to_string_lossy().replace('\\', "/"),
            dir: dir.to_path_buf(),
        });
        return Ok(());
    }
    if depth >= MAX_DEPTH {
        return Ok(());
    }
    let mut children: Vec<PathBuf> = atomic_file::read_dir(dir)?
        .filter_map(std::result::Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| {
            !matches!(
                p.file_name().and_then(|n| n.to_str()),
                Some(".git" | "node_modules")
            )
        })
        .collect();
    children.sort();
    for child in children {
        walk(root, &child, found)?;
    }
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
struct Header {
    description: Option<String>,
}

#[cfg(test)]
mod tests {
    //! Intent: the old tool's fixture "Windows line endings pass": the same skill
    //! checked out with CRLF is not an edit. Layer: unit, a scratch folder.
    use super::*;

    #[test]
    fn crlf_and_lf_copies_hash_alike_and_a_real_edit_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let (lf, crlf, edit) = (
            dir.path().join("lf"),
            dir.path().join("crlf"),
            dir.path().join("edit"),
        );
        for d in [&lf, &crlf, &edit] {
            atomic_file::create_dir_all(d).unwrap();
        }
        atomic_file::write(lf.join("SKILL.md"), "---\ndescription: x\n---\nbody\n").unwrap();
        atomic_file::write(
            crlf.join("SKILL.md"),
            "---\r\ndescription: x\r\n---\r\nbody\r\n",
        )
        .unwrap();
        atomic_file::write(
            edit.join("SKILL.md"),
            "---\ndescription: x\n---\nbody changed\n",
        )
        .unwrap();
        assert_eq!(hash_dir(&lf).unwrap(), hash_dir(&crlf).unwrap());
        assert_ne!(hash_dir(&lf).unwrap(), hash_dir(&edit).unwrap());
    }

    #[test]
    fn the_description_comes_from_the_yaml_header() {
        let dir = tempfile::tempdir().unwrap();
        atomic_file::write(
            dir.path().join("SKILL.md"),
            "---\nname: tdd\ndescription: >\n  Write the test\n  first.\n---\nbody\n",
        )
        .unwrap();
        assert_eq!(description(dir.path()), "Write the test first.");
    }

    /// Source: the plan's quiet rule, usual values (no scripts, no tools) left out; the
    /// line it reads is `trust_line`'s own.
    #[test]
    fn trust_words_leave_out_no_scripts_and_no_tools() {
        assert_eq!(
            trust_words(&trust_line("MIT", 0, 0, 49 * 1024)),
            "MIT · 49 KiB"
        );
        assert_eq!(
            trust_words(&trust_line("Apache-2.0", 2, 1, 100)),
            "Apache-2.0 · 2 scripts · 1 tool · 1 KiB"
        );
        assert_eq!(
            trust_words(&trust_line("none", 0, 0, 1)),
            "no licence · 1 KiB"
        );
        assert_eq!(trust_words("not a trust line"), "not a trust line");
    }
}
