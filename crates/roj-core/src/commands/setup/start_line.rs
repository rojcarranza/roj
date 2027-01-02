//! The start line of `roj setup`: which files of the person's own it goes into or comes out of,
//! decided before anything is written and again at each write.

use super::{SetupArgs, chosen_hosts};
use crate::atomic_file;
use crate::error::{Kind, Result};
use crate::host::{self, Reads};
use crate::opencode;
use crate::paths::display;
use crate::registry::Ctx;
use std::path::{Path, PathBuf};

/// One instruction file the start line is added to or taken out of.
pub(super) struct LineEdit {
    pub(super) file: PathBuf,
    pub(super) intent: Intent,
    /// The folder of the config whose list has to name the file, for an app that reads no other way.
    pub(super) listed_in: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Add,
    /// Add the line only where the person's own text is: this file hides another one, and with
    /// the line alone in it, it would hide that one for nothing.
    AddToText,
    /// The app reads the line in another file already, so this one goes without it.
    ReadElsewhere,
    Remove,
    Keep,
}

/// Whether to write, whether the line is on afterwards, and the file as it will be (none
/// removes it), for the file as it is now.
fn decide(intent: Intent, old: Option<&str>) -> (bool, bool, Option<String>) {
    match (intent, old) {
        (Intent::Add, _) => {
            let text = host::with_start_line(old.unwrap_or_default());
            (old != Some(text.as_str()), true, Some(text))
        }
        (Intent::AddToText, Some(text)) if has_other_text(text) => decide(Intent::Add, old),
        (Intent::AddToText | Intent::ReadElsewhere | Intent::Remove, Some(old)) => {
            let text = host::without_start_line(old);
            (text != old, false, (!text.is_empty()).then_some(text))
        }
        _ => (
            false,
            old.is_some_and(host::has_start_line),
            old.map(String::from),
        ),
    }
}

fn has_line(file: &Path) -> Result<bool> {
    let text = atomic_file::read_to_string_if_exists(file)?;
    Ok(text.is_some_and(|t| host::has_start_line(&t)))
}

fn has_other_text(text: &str) -> bool {
    !host::without_start_line(text).trim().is_empty()
}

/// What the start line flags would do, with nothing written. Nothing touches an instruction
/// file unless the person asks with a flag, and no flag adds the line to a project's file.
pub(super) fn plan_start_line(
    ctx: &Ctx,
    args: &SetupArgs,
    home: &Path,
) -> Result<(Vec<LineEdit>, Vec<String>)> {
    let project = ctx.has_project_root().then(|| ctx.project_root());
    let mut edits: Vec<LineEdit> = Vec::new();
    let mut skipped = Vec::new();
    // Hosts share instruction files, and a file is edited once. A file that cannot be read is
    // refused now, before anything is written.
    let mut plan = |file: PathBuf, intent: Intent, listed_in: Option<PathBuf>| {
        atomic_file::read_to_string_if_exists(&file)?;
        if !edits.iter().any(|e| e.file == file) {
            edits.push(LineEdit {
                file,
                intent,
                listed_in,
            });
        }
        Ok(())
    };
    let elsewhere = if args.remove_start_line {
        Intent::Remove
    } else {
        Intent::Keep
    };
    for h in chosen_hosts(args, home)? {
        let mut on_already = false;
        if let Some((file, every_project)) = h.earlier_start_line(home, project.as_deref()) {
            on_already = every_project && has_line(&file)?;
            plan(file, elsewhere, None)?;
        }
        let places = h.personal_places(home, !args.hosts.is_empty());
        if args.start_line && !args.hosts.is_empty() && !places.iter().any(|p| p.here) {
            skipped.extend(h.apps().map(|apps| {
                format!(
                    "{}: {apps} has no folder here yet, so start the app once and run this again",
                    h.id
                )
            }));
        }
        for place in places {
            let add = args.start_line && place.here && !on_already;
            let or_elsewhere = |intent| if add { intent } else { elsewhere };
            let mut intent = or_elsewhere(Intent::Add);
            let mut listed_in = None;
            match place.reads {
                Reads::Always => {}
                Reads::UnlessText(other) => {
                    plan(home.join(other), or_elsewhere(Intent::AddToText), None)?;
                }
                Reads::WhenListed {
                    folder,
                    also,
                    hidden_by,
                } => {
                    let also = home.join(also);
                    if add && !home.join(hidden_by).exists() && has_line(&also)? {
                        intent = Intent::ReadElsewhere;
                        // Named in the plan, so the run says that the line is on.
                        plan(also, Intent::Keep, None)?;
                    }
                    let folder = home.join(folder);
                    edit_list(&folder, intent)?;
                    listed_in = Some(folder);
                }
            }
            plan(place.file, intent, listed_in)?;
        }
    }
    Ok((edits, skipped))
}

/// The configs an intent changes, each with its new text.
fn edit_list(folder: &Path, intent: Intent) -> Result<Vec<(PathBuf, String)>> {
    match intent {
        Intent::Add | Intent::AddToText => Ok(opencode::listed(folder)?.into_iter().collect()),
        Intent::ReadElsewhere | Intent::Remove => opencode::unlisted(folder),
        Intent::Keep => Ok(Vec::new()),
    }
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

impl LineEdit {
    /// Makes the edit, names each file it changed, and says whether the line is on.
    fn apply(&self, changed: &mut Vec<String>) -> Result<bool> {
        if let Some(folder) = &self.listed_in {
            for (config, text) in edit_list(folder, self.intent)? {
                atomic_file::write_person_file(&config, &text)?;
                changed.push(display(&config));
            }
        }
        // Read again just before writing: the plan may be seconds old, and an edit made since
        // must be kept, not overwritten with the plan's copy.
        let old = atomic_file::read_to_string_if_exists(&self.file)?;
        let (write, on, text) = decide(self.intent, old.as_deref());
        if write {
            match &text {
                // Written through a link, so a linked instruction file stays linked.
                Some(text) => atomic_file::write_person_file(&self.file, text)?,
                // A link is emptied through, never deleted: its target is the person's file.
                None if is_link(&self.file) => atomic_file::write_person_file(&self.file, "")?,
                None => atomic_file::remove_file(&self.file)?,
            }
            changed.push(display(&self.file));
        }
        Ok(on)
    }
}

pub(super) fn apply_start_line(
    plan: &(Vec<LineEdit>, Vec<String>),
) -> Result<(&'static str, Vec<String>, Vec<String>)> {
    let (edits, mut skipped) = (&plan.0, plan.1.clone());
    let mut files = Vec::new();
    let mut on = false;
    for e in edits {
        match e.apply(&mut files) {
            Ok(line_on) => on |= line_on,
            // A dotfiles tool often keeps such a file read-only. Its app goes without the line,
            // and the others still get theirs.
            Err(err) if err.kind == Kind::Io && e.intent != Intent::Remove => {
                skipped.push(format!(
                    "{}: left as it is, because Roj cannot write it",
                    display(&e.file)
                ));
            }
            Err(err) => return Err(err),
        }
    }
    Ok((if on { "on" } else { "off" }, files, skipped))
}

#[cfg(test)]
mod hidden_rules_tests;
