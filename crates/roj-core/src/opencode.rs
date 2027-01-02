//! The `instructions` list of `OpenCode`'s own config, which names files it reads beside the
//! person's rules. The start line's file goes in that list and not in a global `AGENTS.md`:
//! once that file is there, even empty, `OpenCode` stops reading `~/.claude/CLAUDE.md`.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::display;
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstArray, CstInputValue, CstNode, CstObject, CstRootNode};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// `OpenCode` reads each of these, and a list in a later one replaces a list in an earlier one.
const CONFIGS: [&str; 3] = ["config.json", "opencode.json", "opencode.jsonc"];
/// The file `OpenCode` makes itself when there is none.
const NEW: &str = "opencode.jsonc";
const EMPTY: &str = "{\n  \"$schema\": \"https://opencode.ai/config.json\"\n}\n";
const LIST: &str = "instructions";
/// Roj's file, beside the configs.
pub(crate) const FILE: &str = "roj.md";

/// One folder of configs, and Roj's file as a list there can name it.
pub(crate) struct Configs {
    folder: PathBuf,
    own: String,
    /// Roj's file in each other folder `OpenCode` may read. A config copied from there still names
    /// it, and the person would get the line twice.
    others: Vec<String>,
}

impl Configs {
    pub(crate) fn new(folder: &Path, others: &[PathBuf], home: &Path) -> Configs {
        let name = |folder: &Path| {
            let file = folder.join(FILE);
            // `OpenCode` puts the home folder in the place of `~`.
            file.strip_prefix(home)
                .map_or_else(|_| display(&file), |below| format!("~/{}", display(below)))
        };
        Configs {
            folder: folder.to_path_buf(),
            own: name(folder),
            others: others.iter().map(|f| name(f)).collect(),
        }
    }
}

/// Each of these, when on, stops `OpenCode` reading `~/.claude/CLAUDE.md`.
const CLAUDE_OFF: [&str; 2] = [
    "OPENCODE_DISABLE_CLAUDE_CODE",
    "OPENCODE_DISABLE_CLAUDE_CODE_PROMPT",
];
/// The values `OpenCode` takes for on. With a value it does not know, it does not start.
const ON: [&str; 5] = ["1", "true", "yes", "on", "y"];

/// Whether the person told `OpenCode` to leave Claude's files alone.
pub(crate) fn leaves_claude_out(variable: impl Fn(&str) -> Option<OsString>) -> bool {
    CLAUDE_OFF
        .iter()
        .filter_map(|name| variable(name))
        .any(|value| ON.iter().any(|on| value == *on))
}

/// The config to write so that `OpenCode` reads Roj's file; none when it already does. The list
/// in use is the one that grows, because a list in a later config would hide the person's.
pub(crate) fn listed(configs: &Configs) -> Result<Option<(PathBuf, String)>> {
    let mut target = None;
    for name in CONFIGS {
        let file = configs.folder.join(name);
        let Some(text) = atomic_file::read_to_string_if_exists(&file)? else {
            continue;
        };
        let (root, top) = parse(&file, &text)?;
        let list = list_of(&file, &top)?;
        if list.is_some() || !matches!(target, Some((_, _, _, Some(_)))) {
            target = Some((file, root, top, list));
        }
    }
    let (file, root, top, list) = if let Some(found) = target {
        found
    } else {
        let file = configs.folder.join(NEW);
        let (root, top) = parse(&file, EMPTY)?;
        (file, root, top, None)
    };
    let entry = CstInputValue::from(configs.own.as_str());
    match list {
        Some(list) => {
            let others = named(&list, &configs.others);
            let there = !named(&list, std::slice::from_ref(&configs.own)).is_empty();
            if there && others.is_empty() {
                return Ok(None);
            }
            others.into_iter().for_each(CstNode::remove);
            if !there {
                list.append(entry);
            }
        }
        None => {
            top.append(LIST, CstInputValue::Array(vec![entry]));
        }
    }
    Ok(Some((file, root.to_string())))
}

/// The configs that name Roj's file, each as it is without it.
pub(crate) fn unlisted(configs: &Configs) -> Result<Vec<(PathBuf, String)>> {
    let mut edits = Vec::new();
    for name in CONFIGS {
        let file = configs.folder.join(name);
        let Some(text) = atomic_file::read_to_string_if_exists(&file)?.filter(|t| t.contains(FILE))
        else {
            continue;
        };
        let (root, top) = parse(&file, &text)?;
        let Some(list) = list_of(&file, &top)? else {
            continue;
        };
        let mut ours = named(&list, std::slice::from_ref(&configs.own));
        ours.extend(named(&list, &configs.others));
        if ours.is_empty() {
            continue;
        }
        if ours.len() == list.elements().len() {
            // An empty list left here would hide one the person writes in an earlier config.
            if let Some(whole) = top.get(LIST) {
                whole.remove();
            }
        } else {
            ours.into_iter().for_each(CstNode::remove);
        }
        edits.push((file, root.to_string()));
    }
    Ok(edits)
}

fn parse(file: &Path, text: &str) -> Result<(CstRootNode, CstObject)> {
    // OpenCode reads a blank config as one that sets nothing.
    let text = if text.trim().is_empty() { EMPTY } else { text };
    let root = CstRootNode::parse(text, &ParseOptions::default())
        .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(file))).next(FIX_IT))?;
    let top = root
        .object_value()
        .ok_or_else(|| refused(file, "the file is not a JSON object"))?;
    Ok((root, top))
}

fn list_of(file: &Path, top: &CstObject) -> Result<Option<CstArray>> {
    top.get(LIST)
        .map(|list| {
            list.array_value()
                .ok_or_else(|| refused(file, "instructions is not a list"))
        })
        .transpose()
}

/// The entries of a list that are one of these names.
fn named(list: &CstArray, names: &[String]) -> Vec<CstNode> {
    let is_one = |node: &CstNode| {
        node.as_string_lit()
            .and_then(|s| s.decoded_value().ok())
            .is_some_and(|s| names.contains(&s))
    };
    list.elements().into_iter().filter(is_one).collect()
}

const FIX_IT: &str = "fix or move the file, then run roj setup again";

fn refused(file: &Path, why: &str) -> Error {
    Error::new(Kind::Refused, format!("{}: {why}", display(file))).next(FIX_IT)
}

#[cfg(test)]
mod tests;
