//! The commands Roj prints to register a source again, the way out when a stored copy is gone.
//! The first of them takes the source out, so a second that failed, or forgot the ref, would
//! leave a person worse off than the missing copy did.

use crate::error::Kind;
use crate::index;
use crate::jobs;
use crate::manifest::Source;
use crate::paths::{Scope, ScopeKind, display};
use crate::registry::{Ctx, skills_in};
use std::path::Path;

/// `roj add` of `repo`. It names the ref, because without one the source would move to the
/// default branch and take its scripts.
pub(crate) fn add(repo: &str, git_ref: Option<&str>) -> String {
    let at = git_ref.map_or_else(String::new, |r| format!(" --ref {}", word(r)));
    format!("roj add {}{at}", word(repo))
}

/// The commands that register `source` again, whole.
pub(crate) fn whole(ctx: &Ctx, scope: &Scope, source: &Source, follow: bool) -> String {
    if !add_finds(ctx, scope, source, None) {
        return by_hand(ctx, scope, source, None, follow);
    }
    let follow = if follow { " --follow" } else { "" };
    format!(
        "{}, then {}{}{follow}",
        remove(ctx, scope, source, None),
        add(&source.repo, source.git_ref.as_deref()),
        project_flag(scope)
    )
}

/// The commands that store the tools of `source` again. Only a collection registered whole
/// brings its tools, so a partly registered one comes back whole.
pub(crate) fn for_tool(ctx: &Ctx, kind: ScopeKind, source: &Source) -> String {
    let scope = ctx
        .scopes()
        .into_iter()
        .find(|s| s.kind == kind)
        .unwrap_or_else(|| ctx.machine());
    let steps = whole(ctx, &scope, source, is_followed(&scope, source));
    let folder = Path::new(&source.repo);
    if folder.is_absolute() && !folder.is_dir() {
        format!("first bring back its folder {}, then {steps}", source.repo)
    } else {
        steps
    }
}

/// The commands that store one skill of `source` again. Taking one skill out of a whole source
/// ends its follow and its new skills, so the whole source goes, unless that would take out
/// other copies the person edited and there is no follow to keep.
pub(crate) fn for_skill(ctx: &Ctx, scope: &Scope, source: &Source, skill: &str) -> String {
    let followed = is_followed(scope, source);
    let others_edited = || {
        skills_in(ctx, scope)
            .unwrap_or_default()
            .iter()
            .any(|i| i.source == source.name && i.skill != skill && i.edited)
    };
    if !add_finds(ctx, scope, source, Some(skill)) {
        by_hand(ctx, scope, source, Some(skill), false)
    } else if source.whole() && (followed || !others_edited()) {
        whole(ctx, scope, source, followed)
    } else {
        format!(
            "{}, then {} --skill {}{}",
            remove(ctx, scope, source, Some(skill)),
            add(&source.repo, source.git_ref.as_deref()),
            word(skill),
            project_flag(scope)
        )
    }
}

fn is_followed(scope: &Scope, source: &Source) -> bool {
    scope.kind == ScopeKind::Machine && source.follow && source.whole()
}

fn project_flag(scope: &Scope) -> &'static str {
    match scope.kind {
        ScopeKind::Project => " --project",
        ScopeKind::Machine => "",
    }
}

/// Whether `roj add` of its address registers `source` as it is. It does not when the person gave
/// the source a name of their own in `roj.toml`, when the address is also a folder below the
/// current one, or when the address's owner is also a source's name, since `roj add` then reads
/// `owner/repo` as one skill of that source.
fn add_finds(ctx: &Ctx, scope: &Scope, source: &Source, skill: Option<&str>) -> bool {
    // Taking out one of several skills leaves the source, and with it the name `roj add` keeps.
    let source_stays = skill.is_some_and(|k| {
        skills_in(ctx, scope)
            .unwrap_or_default()
            .iter()
            .any(|i| i.source == source.name && i.skill != k)
    });
    let target = if source_stays {
        index::parse_target(ctx, &source.repo)
    } else {
        index::parse_target_without(ctx, &source.repo, scope)
    };
    let target = match target {
        Ok(target) => target,
        Err(e) => return e.kind != Kind::Conflict,
    };
    // The source's own name is no owner once the whole source is out of every scope.
    let stays = skill.is_some() || elsewhere(ctx, scope, source, None);
    target.name == source.name && target.repo == source.repo && !(target.skill.is_some() && stays)
}

/// Whether another scope has the source, or that one skill of it.
fn elsewhere(ctx: &Ctx, scope: &Scope, source: &Source, skill: Option<&str>) -> bool {
    ctx.scopes()
        .iter()
        .filter(|s| s.id != scope.id)
        .flat_map(|s| skills_in(ctx, s).unwrap_or_default())
        .any(|i| i.source == source.name && skill.is_none_or(|k| k == i.skill))
}

/// The way out for a source `roj add` cannot name: its table goes back as it is, and an update
/// fetches what the table asks for.
fn by_hand(ctx: &Ctx, scope: &Scope, source: &Source, skill: Option<&str>, follow: bool) -> String {
    let mut changes = Vec::new();
    if skill.is_none() && !source.whole() {
        changes.push("skills = [\"*\"]");
    }
    if follow && !source.follow {
        changes.push("follow = true");
    }
    let whole = if changes.is_empty() {
        String::new()
    } else {
        format!(" but with {}", changes.join(" and "))
    };
    format!(
        "{}, then put the [[source]] table of {name} back in {} as it is now{whole}, then roj update {name}",
        remove(ctx, scope, source, skill),
        display(&scope.manifest),
        name = word(&source.name),
    )
}

/// `roj remove` of a source, or of one skill of it, with the flags without which it would refuse.
/// A file that cannot be read adds no flag: the command itself then says what is wrong with it.
fn remove(ctx: &Ctx, scope: &Scope, source: &Source, skill: Option<&str>) -> String {
    let target = skill.map_or_else(|| source.name.clone(), |k| format!("{}/{k}", source.name));
    let mut command = format!("roj remove {}", word(&target));
    if elsewhere(ctx, scope, source, skill) {
        command = format!("{command} --scope {}", scope.kind.name());
    }
    let named = skills_in(ctx, scope).unwrap_or_default().iter().any(|i| {
        i.source == source.name
            && skill.is_none_or(|k| k == i.skill)
            && jobs::named_by(ctx, &i.name).is_ok_and(|n| !n.is_empty())
    });
    // What names the skill keeps naming it, and the next command brings the skill back.
    if named {
        command.push_str(" --force");
    }
    command
}

/// `text` as one word of a shell line. A project's `roj.toml` arrives with cloned code, so a
/// name or an address in it must not become a command when a person or an agent runs the line.
pub(crate) fn word(text: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-:@+=,%".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}
