//! The start line of `roj setup`: which files of the person's own it goes into or comes out of,
//! decided before anything is written and again at each write.

use super::{SetupArgs, chosen_hosts};
use crate::atomic_file;
use crate::error::{Kind, Result};
use crate::host::{self, Folders, Host, Reads};
use crate::opencode::{self, Configs};
use crate::paths::display;
use crate::registry::Ctx;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// One instruction file the start line is added to or taken out of.
pub(super) struct LineEdit {
    pub(super) file: PathBuf,
    pub(super) intent: Intent,
    /// The configs whose list has to name the file, for an app that reads no other way.
    pub(super) listed_in: Option<Configs>,
    /// A project's file, where only an earlier Roj wrote the line.
    pub(super) of_project: bool,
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
/// `variable` reads the person's environment.
pub(super) fn plan_start_line(
    ctx: &Ctx,
    args: &SetupArgs,
    folders: &Folders,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<(Vec<LineEdit>, Vec<String>)> {
    let project = ctx.has_project_root().then(|| ctx.project_root());
    let mut edits: Vec<LineEdit> = Vec::new();
    let mut skipped = Vec::new();
    // Hosts share instruction files, and a file is edited once. A file that cannot be read is
    // refused now, before anything is written.
    let mut plan = |file: PathBuf, intent: Intent, listed_in: Option<Configs>| {
        atomic_file::read_to_string_if_exists(&file)?;
        if !edits.iter().any(|e| e.file == file) {
            edits.push(LineEdit {
                file,
                intent,
                listed_in,
                of_project: false,
            });
        }
        Ok(())
    };
    let elsewhere = if args.remove_start_line {
        Intent::Remove
    } else {
        Intent::Keep
    };
    let chosen = chosen_hosts(args, folders)?;
    for h in &chosen {
        let mut on_already = false;
        if let Some(file) = h.earlier_start_line(&folders.home) {
            on_already = has_line(&file)?;
            plan(file, elsewhere, None)?;
        }
        let places = h.personal_places(folders, !args.hosts.is_empty());
        if args.start_line && !args.hosts.is_empty() && !places.iter().any(|p| p.here) {
            skipped.extend(h.apps().map(|apps| {
                format!(
                    "{}: {apps} has no folder here yet, so start the app once and run this again",
                    h.id
                )
            }));
        }
        let of_opencode: Vec<PathBuf> = places
            .iter()
            .filter(|p| matches!(p.reads, Reads::WhenListed { .. }))
            .map(|p| p.folder.clone())
            .collect();
        for place in places {
            let shared = place.moved
                && project
                    .as_deref()
                    .is_some_and(|p| is_shared(&place.folder, p, &folders.home));
            if args.start_line && place.here && shared {
                skipped.push(format!(
                    "{}: {} is in this project, and a project's files get no line",
                    h.id,
                    display(&place.folder)
                ));
            }
            let add = args.start_line && place.here && !on_already && !shared;
            let or_elsewhere = |intent| if add { intent } else { elsewhere };
            let mut intent = or_elsewhere(Intent::Add);
            let mut listed_in = None;
            match place.reads {
                Reads::Always => {}
                Reads::UnlessText(other) => {
                    let other = place.folder.join(other);
                    plan(other, or_elsewhere(Intent::AddToText), None)?;
                }
                Reads::WhenListed { also, hidden_by } => {
                    let also = folders.home.join(also);
                    let read = !place.folder.join(hidden_by).exists()
                        && !opencode::leaves_claude_out(&variable);
                    if add && read && has_line(&also)? {
                        intent = Intent::ReadElsewhere;
                        // Named in the plan, so the run says that the line is on.
                        plan(also, Intent::Keep, None)?;
                    }
                    let mut others = of_opencode.clone();
                    others.retain(|f| *f != place.folder);
                    let configs = Configs::new(&place.folder, &others, &folders.home);
                    edit_list(&configs, intent)?;
                    listed_in = Some(configs);
                }
            }
            plan(place.file, intent, listed_in)?;
        }
    }
    if let Some(project) = project {
        plan_project(&mut edits, args, &chosen, &project, elsewhere)?;
    }
    Ok((edits, skipped))
}

/// The project's files that an earlier Roj wrote the line to. They come after the personal files,
/// because the project can be an app's own folder, or the dotfiles a personal file links to.
fn plan_project(
    edits: &mut Vec<LineEdit>,
    args: &SetupArgs,
    chosen: &[Host],
    project: &Path,
    intent: Intent,
) -> Result<()> {
    // Apps read each other's project files, so with no host named, the file of one that is not
    // here counts too.
    let hosts = if args.hosts.is_empty() {
        &host::HOSTS[..]
    } else {
        chosen
    };
    for file in hosts.iter().filter_map(|h| h.earlier_in_project(project)) {
        atomic_file::read_to_string_if_exists(&file)?;
        if !edits.iter().any(|e| real(&e.file) == real(&file)) {
            edits.push(LineEdit {
                file,
                intent,
                listed_in: None,
                of_project: true,
            });
        }
    }
    Ok(())
}

/// The configs an intent changes, each with its new text.
fn edit_list(configs: &Configs, intent: Intent) -> Result<Vec<(PathBuf, String)>> {
    match intent {
        Intent::Add | Intent::AddToText => Ok(opencode::listed(configs)?.into_iter().collect()),
        Intent::ReadElsewhere | Intent::Remove => opencode::unlisted(configs),
        Intent::Keep => Ok(Vec::new()),
    }
}

/// The file a path leads to, with links resolved, also when it is not there yet.
fn real(file: &Path) -> PathBuf {
    let folder = || {
        Some(
            atomic_file::canonicalize(file.parent()?)
                .ok()?
                .join(file.file_name()?),
        )
    };
    atomic_file::canonicalize(file)
        .ok()
        .or_else(folder)
        .unwrap_or_else(|| file.to_path_buf())
}

/// Whether the project's other people get this folder too. Not when it is the project itself: then
/// the person made the project their app's own. Nor when their whole home is in the project.
fn is_shared(folder: &Path, project: &Path, home: &Path) -> bool {
    let (folder, project) = (real(folder), real(project));
    folder != project && folder.starts_with(&project) && !real(home).starts_with(&project)
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

impl LineEdit {
    /// Makes the edit, names each file it changed, and says whether the line is on.
    fn apply(&self, changed: &mut Vec<String>) -> Result<bool> {
        if let Some(configs) = &self.listed_in {
            for (config, text) in edit_list(configs, self.intent)? {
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

/// What the start line flags did.
pub(super) struct Applied {
    pub(super) state: &'static str,
    /// The files changed.
    pub(super) files: Vec<String>,
    pub(super) skipped: Vec<String>,
    /// The project's files that hold the line beside a file of the person's own.
    pub(super) twice: Vec<String>,
}

pub(super) fn apply_start_line(plan: &(Vec<LineEdit>, Vec<String>)) -> Result<Applied> {
    let (edits, mut skipped) = (&plan.0, plan.1.clone());
    let mut files = Vec::new();
    let mut in_project = Vec::new();
    let mut in_own = false;
    for e in edits {
        match e.apply(&mut files) {
            Ok(true) if e.of_project => in_project.push(display(&e.file)),
            Ok(on) => in_own |= on,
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
    let on = in_own || !in_project.is_empty();
    Ok(Applied {
        state: if on { "on" } else { "off" },
        files,
        skipped,
        twice: if in_own { in_project } else { Vec::new() },
    })
}

/// The commands that take the line out of the project and leave it in the person's own files.
pub(super) fn way_out(hosts: &[String]) -> String {
    let setup = if hosts.is_empty() {
        "roj setup".to_string()
    } else {
        format!("roj setup --hosts {}", hosts.join(","))
    };
    format!("{setup} --remove-start-line, then {setup} --start-line")
}

#[cfg(test)]
mod hidden_rules_tests;
