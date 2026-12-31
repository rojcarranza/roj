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
/// no scripts or tools left out.
pub(crate) fn trust_words(licence: &str, scripts: usize, tools: usize, size: u64) -> String {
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
    parts.push(format!("{} KiB", size.div_ceil(1024)));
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

/// The most characters of a skill's text that `roj load` prints. Claude Code cuts a command's
/// output at 30,000, and a skill cut short would be followed without its end.
pub(crate) const TEXT_LIMIT: usize = 24_000;

/// What `SKILL.md` in `dir` says below its YAML header, or why it is not given.
///
/// Its line ends are read as LF, so a copy checked out on Windows has the same length.
pub(crate) fn text(dir: &Path) -> std::result::Result<String, String> {
    let bytes = atomic_file::read(dir.join("SKILL.md"))
        .map_err(|e| format!("SKILL.md cannot be read: {e}"))?;
    let page = String::from_utf8_lossy(&normalize_newlines(&bytes)).into_owned();
    let (_, body) = header_and_body(&page);
    let length = body.chars().count();
    if length > TEXT_LIMIT {
        return Err(format!(
            "{length} characters, more than the {TEXT_LIMIT} that roj load prints"
        ));
    }
    Ok(body.to_string())
}

/// The skills that `text` calls by the app's own Skill tool, in its order, such as `grilling` in
/// Matt Pocock's `Call the Skill tool with "grilling".`. That tool does not know a skill that only
/// Roj holds, so an agent that is left with these words gets no skill.
pub(crate) fn calls(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.split_once("Skill tool"))
        // Every second piece stood between two quotes.
        .flat_map(|(_, named)| named.split(['"', '`']).skip(1).step_by(2))
        .filter(|name| ensure_clean_name(name).is_ok() && !name.contains(' '))
        .collect()
}

/// The YAML header of a `SKILL.md`, if it has one, and the rest. Line ends are LF.
fn header_and_body(page: &str) -> (Option<&str>, &str) {
    let Some(rest) = page.strip_prefix("---\n") else {
        return (None, page);
    };
    let (yaml, close) = if rest.starts_with("---") {
        ("", rest)
    } else if let Some((yaml, _)) = rest.split_once("\n---") {
        (yaml, &rest[yaml.len() + 1..])
    } else {
        return (None, page);
    };
    (Some(yaml), close.split_once('\n').map_or("", |(_, b)| b))
}

/// What `T` reads from the YAML header of the skill in `dir`. A skill without a readable
/// header still registers, so that is `T`'s default and no error.
fn header<T: serde::de::DeserializeOwned + Default>(dir: &Path) -> T {
    let Ok(text) = atomic_file::read_to_string(dir.join("SKILL.md")) else {
        return T::default();
    };
    let text = text.replace("\r\n", "\n");
    let (Some(yaml), _) = header_and_body(&text) else {
        return T::default();
    };
    serde_saphyr::from_str(yaml).unwrap_or_default()
}

/// The `description` of a skill's YAML header, on one line.
pub(crate) fn description(dir: &Path) -> String {
    header::<Header>(dir)
        .description
        .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// The short names a skill declares, `metadata.roj-names` cut at spaces, in lower case. Whether
/// they count is the caller's to say (ADR-0045). A word with anything but letters, digits and
/// hyphens is left out: a name of hyphens alone has no words, so every ask would hold it.
pub(crate) fn declared_names(dir: &Path) -> Vec<String> {
    header::<Declared>(dir)
        .metadata
        .names
        .unwrap_or_default()
        .split_whitespace()
        .filter(|n| {
            n.starts_with(char::is_alphanumeric)
                && n.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
        .map(str::to_lowercase)
        .collect()
}

/// A short licence name for the files in `dir`, a folder of the repository at `repo_root`:
/// from the licence file nearest it, in `dir` or the first folder above it that holds one,
/// up to the root; `none` when no folder on the way does. A file nearer the skill wins over
/// the root's, because a collection may license one skill apart from the rest, and the
/// skill's folder is what Roj copies (anthropics/skills has no root licence at all).
pub(crate) fn licence(repo_root: &Path, dir: &Path) -> String {
    let mut at = Some(dir);
    while let Some(folder) = at.filter(|f| f.starts_with(repo_root)) {
        if let Some(name) = licence_in(folder) {
            return name;
        }
        at = folder.parent();
    }
    "none".into()
}

/// The short name of the licence file directly in `folder`, if it has one.
fn licence_in(folder: &Path) -> Option<String> {
    let entries = atomic_file::read_dir(folder).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("license") || name.starts_with("licence") || name == "copying" {
            let text = atomic_file::read_to_string(entry.path()).unwrap_or_default();
            let head: String = text.chars().take(600).collect();
            return Some(
                if head.contains("MIT License") || head.contains("Permission is hereby granted") {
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
                .into(),
            );
        }
    }
    None
}

/// The licence part of a trust summary, from one `(source, licence)` pair per skill or tool:
/// the licence when they all share one, else each licence once in the order met, led by its
/// source when the pairs name more than one source; `none` for no pairs.
pub(crate) fn licence_label(items: &[(&str, &str)]) -> String {
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for item in items {
        if !seen.contains(item) {
            seen.push(*item);
        }
    }
    let Some(&(source, first)) = seen.first() else {
        return "none".into();
    };
    if seen.iter().all(|&(_, l)| l == first) {
        return first.into();
    }
    let one_source = seen.iter().all(|&(s, _)| s == source);
    seen.iter()
        .map(|&(s, l)| {
            if one_source {
                l.to_string()
            } else {
                format!("{s} {l}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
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

/// Whether `dir` is a skill's folder: it holds a file named exactly `SKILL.md`. The name is
/// compared in the folder's listing, because macOS and Windows find `skill.md` under that name.
pub(crate) fn holds_skill(dir: &Path) -> bool {
    dir.join("SKILL.md").is_file()
        && atomic_file::read_dir(dir)
            .is_ok_and(|entries| entries.flatten().any(|e| e.file_name() == "SKILL.md"))
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<Found>) -> Result<()> {
    let depth = dir.strip_prefix(root).map_or(0, |p| p.components().count());
    if dir != root && holds_skill(dir) {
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

/// Read apart from `Header`, so that metadata in another shape never costs the description.
#[derive(Debug, Default, Deserialize)]
struct Declared {
    #[serde(default)]
    metadata: Metadata,
}

#[derive(Debug, Default, Deserialize)]
struct Metadata {
    #[serde(rename = "roj-names")]
    names: Option<String>,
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

    /// Source: ADR-0045, how a skill declares its short names. The first header is the one the
    /// `sb` skill ships; a header in another shape declares none and keeps its description.
    #[test]
    fn short_names_come_from_the_metadata_of_the_header() {
        let dir = tempfile::tempdir().unwrap();
        for (metadata, want) in [
            (
                "metadata:\n  roj-names: sb soundboard\n",
                &["sb", "soundboard"][..],
            ),
            ("metadata:\r\n  author: roj\r\n  roj-names: SB\r\n", &["sb"]),
            (
                "metadata:\n  roj-names: \"- /fix a:b test-again\"\n",
                &["test-again"],
            ),
            ("metadata:\n  roj-names: [sb]\n", &[]),
            ("metadata: sb\n", &[]),
            ("metadata:\n  author: roj\n", &[]),
            ("roj-names: sb\n", &[]),
            ("", &[]),
        ] {
            let page = format!("---\nname: sb\ndescription: The plan.\n{metadata}---\nbody\n");
            atomic_file::write(dir.path().join("SKILL.md"), page).unwrap();
            assert_eq!(declared_names(dir.path()), want, "{metadata:?}");
            assert_eq!(description(dir.path()), "The plan.", "{metadata:?}");
        }
    }

    /// Intent: issue #231: `roj load` gives the text below a skill's header, all of it and
    /// nothing else. A bounded check: every page of up to three header lines and three body
    /// lines from these, with either line end, and with and without a last line end. The body
    /// may hold `---` itself, as a rule between sections does.
    #[test]
    fn the_text_is_every_line_below_the_header() {
        fn lists(of: &[&str], most: usize) -> Vec<Vec<String>> {
            let mut all: Vec<Vec<String>> = vec![Vec::new()];
            let mut last = all.clone();
            for _ in 0..most {
                last = last
                    .iter()
                    .flat_map(|l| {
                        of.iter()
                            .map(|x| [l.as_slice(), &[(*x).to_string()]].concat())
                    })
                    .collect();
                all.extend(last.clone());
            }
            all
        }
        let headers = lists(&["name: tdd", "description: Use it -- first", ""], 3);
        let bodies = lists(&["# TDD", "---", "", "Run it\tnow"], 3);
        let dir = tempfile::tempdir().unwrap();
        let mut pages = 0;
        for body in &bodies {
            for end in ["", "\n"] {
                let body = body.join("\n") + end;
                for header in &headers {
                    let page = [
                        &["---".to_string()],
                        header.as_slice(),
                        &["---".into(), body.clone()],
                    ]
                    .concat()
                    .join("\n");
                    for page in [page.clone(), page.replace('\n', "\r\n")] {
                        atomic_file::write(dir.path().join("SKILL.md"), &page).unwrap();
                        assert_eq!(text(dir.path()), Ok(body.clone()), "{page:?}");
                        pages += 1;
                    }
                }
            }
        }
        // 40 headers and 85 bodies, each with two line ends and two last lines.
        assert_eq!(pages, 40 * 85 * 4);
    }

    /// Intent: issue #231: a `SKILL.md` with no header, or one that never closes, is all text.
    #[test]
    fn a_page_without_a_whole_header_is_given_whole() {
        let dir = tempfile::tempdir().unwrap();
        for page in ["# TDD\n---\nred\n", "---\nname: tdd\n# TDD\n", ""] {
            atomic_file::write(dir.path().join("SKILL.md"), page).unwrap();
            assert_eq!(text(dir.path()), Ok(page.to_string()));
        }
    }

    /// Source: the plan's quiet rule: the usual values (no scripts, no tools) are left out.
    #[test]
    fn trust_words_leave_out_no_scripts_and_no_tools() {
        assert_eq!(trust_words("MIT", 0, 0, 49 * 1024), "MIT · 49 KiB");
        assert_eq!(
            trust_words("Apache-2.0", 2, 1, 100),
            "Apache-2.0 · 2 scripts · 1 tool · 1 KiB"
        );
        assert_eq!(trust_words("none", 0, 0, 1), "no licence · 1 KiB");
    }

    /// Intent: the tech spec's trust summary for `roj add` and `roj update`: one licence when
    /// all match, each licence once when they differ, led by its source only when more than
    /// one source is named; a repeat further down the list is not named twice.
    #[test]
    fn the_trust_summary_names_each_licence_once() {
        let cases: [(&[(&str, &str)], &str); 5] = [
            (&[("superpowers", "MIT"), ("matt", "MIT")], "MIT"),
            (
                &[
                    ("awesome-copilot", "Apache-2.0"),
                    ("awesome-copilot", "MIT"),
                    ("awesome-copilot", "Apache-2.0"),
                ],
                "Apache-2.0, MIT",
            ),
            (
                &[("superpowers", "MIT"), ("anthropic", "Apache-2.0")],
                "superpowers MIT, anthropic Apache-2.0",
            ),
            (
                &[
                    ("superpowers", "MIT"),
                    ("anthropic", "Apache-2.0"),
                    ("superpowers", "MIT"),
                ],
                "superpowers MIT, anthropic Apache-2.0",
            ),
            (&[], "none"),
        ];
        for (items, want) in cases {
            assert_eq!(licence_label(items), want, "{items:?}");
        }
    }

    /// Intent: PRD piece 15, "a skill's own licence file in the trust summary": a skill's
    /// licence is the one in the licence file nearest its folder, up to the repository root,
    /// and none only when no folder on that way holds one. A bounded check: every placement
    /// of no file, an MIT file or an Apache file in the skill's folder, the folder between it
    /// and the root, the root, and the folder holding the repository (which never counts).
    #[test]
    fn the_nearest_licence_file_names_a_skills_licence() {
        const MIT: &str = "MIT License\n\nCopyright (c) 2026 Test\n";
        const APACHE: &str = "\n                                 Apache License\n                           Version 2.0, January 2004\n";
        let kinds = [None, Some(("MIT", MIT)), Some(("Apache-2.0", APACHE))];
        for outside in kinds {
            for root in kinds {
                for between in kinds {
                    for own in kinds {
                        let dir = tempfile::tempdir().unwrap();
                        let repo = dir.path().join("repo");
                        let skill = repo.join("skills").join("skill-creator");
                        atomic_file::create_dir_all(&skill).unwrap();
                        atomic_file::write(skill.join("SKILL.md"), "---\nname: x\n---\n").unwrap();
                        let levels = [
                            (dir.path().to_path_buf(), outside, "COPYING"),
                            (repo.clone(), root, "LICENSE"),
                            (repo.join("skills"), between, "LICENSE.md"),
                            (skill.clone(), own, "LICENSE.txt"),
                        ];
                        for (folder, kind, file) in &levels {
                            if let Some((_, text)) = kind {
                                atomic_file::write(folder.join(file), text).unwrap();
                            }
                        }
                        let want = [own, between, root]
                            .into_iter()
                            .flatten()
                            .next()
                            .map_or("none", |(name, _)| name);
                        assert_eq!(
                            licence(&repo, &skill),
                            want,
                            "outside {outside:?}, root {root:?}, between {between:?}, own {own:?}"
                        );
                    }
                }
            }
        }
    }
}
