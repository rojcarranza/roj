//! `roj update` (tech spec, `roj update`): brings upstream changes into each skill with a
//! three-way merge that keeps the user's edits (ADR-0007). A skill with a conflict is not
//! written at all, and everything one update writes is saved first, so one
//! `roj update --undo` takes it back.

mod undo;

use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::fsx;
use crate::fsx::{Moves, Scratch, batch_id};
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::merge::{self, Action, Clash, Resolve, Tree};
use crate::output::Output;
use crate::paths::{Scope, ScopeKind};
use crate::registry::{Ctx, SkillInfo, find, pristine_in_use, short, skills_in};
use crate::skill::{self, Found};
use crate::state::State;
use crate::store::Meta;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub struct UpdateArgs {
    /// A source, a `source/skill`, or every registered skill when `None`.
    pub target: Option<String>,
    pub undo: bool,
    pub strict: bool,
    pub resolve: Option<Resolve>,
    pub yes: bool,
    pub scope: Option<ScopeKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The user had not edited it: it took upstream.
    Updated,
    /// The user's edits and upstream's changes merged.
    Merged,
    /// Upstream did not change its files; only the commit it is locked at moves.
    Unchanged,
    /// A skill new to the lock.
    Added,
}

/// One skill's update, staged in the scratch folder and not yet written.
struct Planned {
    scope: usize,
    source: String,
    skill: String,
    before: Option<Entry>,
    after: Entry,
    outcome: Outcome,
    /// Holds `work`, the new working copy, and later `pristine`, the copy for the store.
    staged: PathBuf,
    /// The upstream folder, which becomes the untouched copy of the new commit.
    upstream: PathBuf,
    /// Files the update changes in the working copy.
    files: Vec<String>,
    /// Scripts upstream added or changed.
    scripts: Vec<String>,
    /// Files where `--resolve` picked a side.
    resolved: Vec<String>,
    /// The commits whose untouched copies the skill used before: its lock line's and
    /// the one its working copy was written from.
    old_commits: Vec<String>,
    size: u64,
}

impl Planned {
    fn name(&self) -> String {
        format!("{}/{}", self.source, self.skill)
    }
}

struct Conflicted {
    name: String,
    files: Vec<(String, Clash)>,
}

#[derive(Default)]
struct Plan {
    planned: Vec<Planned>,
    /// Skills already at the upstream commit: nothing to write.
    current: Vec<String>,
    conflicts: Vec<Conflicted>,
    /// Lock lines whose skill the source no longer has.
    gone: Vec<String>,
    skipped: Vec<(String, State)>,
    licences: Vec<(String, String)>,
}

/// A repository fetched at one revision into the scratch folder.
#[derive(Clone)]
struct Fetched {
    commit: String,
    root: PathBuf,
    found: Vec<Found>,
    licence: String,
}

type Fetches = HashMap<(String, String), Fetched>;

/// The scopes a command sees, each with its skills.
type Seen = [(Scope, Vec<SkillInfo>)];

/// What one manifest source in one scope asks the update to look at.
struct Group {
    scope: usize,
    source: Source,
    only: Option<String>,
}

pub fn update(
    ctx: &Ctx,
    args: &UpdateArgs,
    confirm: &mut dyn FnMut(&str) -> bool,
) -> Result<Output> {
    if args.undo {
        return undo::undo(ctx, args.scope);
    }
    if args.resolve.is_some() && !args.target.as_deref().is_some_and(|t| t.contains('/')) {
        return Err(
            Error::new(Kind::Usage, "--resolve settles one skill at a time")
                .next("roj update <source>/<skill> --resolve mine, or --resolve theirs"),
        );
    }
    let mut all = Vec::new();
    for scope in ctx.scopes() {
        if args.scope.is_none_or(|k| k == scope.kind) {
            let infos = skills_in(ctx, &scope)?;
            all.push((scope, infos));
        }
    }
    let groups = groups(&all, args.target.as_deref(), args.scope)?;
    let scratch = Scratch::new(&ctx.dirs.data, "update")?;
    let mut fetches = Fetches::new();
    let mut plan = Plan::default();
    for group in &groups {
        plan_group(
            ctx,
            &all,
            group,
            args.resolve,
            &scratch,
            &mut fetches,
            &mut plan,
        )?;
    }

    if !plan.conflicts.is_empty() && (args.strict || plan.planned.is_empty()) {
        return Err(conflict_error(
            &plan.conflicts,
            args.strict && !plan.planned.is_empty(),
        ));
    }
    let summary = trust_summary(&plan);
    let scripts: Vec<String> = plan
        .planned
        .iter()
        .flat_map(|p| p.scripts.iter().map(move |s| format!("{} {s}", p.name())))
        .collect();
    if !scripts.is_empty()
        && !args.yes
        && !confirm(&format!(
            "{summary}\nscripts changed: {}",
            scripts.join(", ")
        ))
    {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "changed scripts need your yes: {} ({summary})",
                scripts.join(", ")
            ),
        )
        .next("read the changed scripts, then run it again with --yes"));
    }
    if !plan.planned.is_empty() {
        let scopes: Vec<&Scope> = all.iter().map(|(s, _)| s).collect();
        apply(ctx, &scopes, &plan.planned)?;
    }
    Ok(output(&plan, &summary))
}

fn groups(all: &Seen, target: Option<&str>, only: Option<ScopeKind>) -> Result<Vec<Group>> {
    let mut out = Vec::new();
    if let Some(name) = target.filter(|t| t.contains('/')) {
        let (scope, info) = find(all, name, only)?;
        let covering = Manifest::load(&scope.manifest)?
            .source(&info.source)
            .filter(|s| s.covers(&info.skill));
        let Some(source) = covering.filter(|_| info.state != State::Unmanaged) else {
            return Err(
                Error::new(Kind::State, format!("{name} has no line in roj.toml"))
                    .next("roj doctor --fix"),
            );
        };
        let scope = all.iter().position(|(s, _)| s.id == scope.id).unwrap_or(0);
        out.push(Group {
            scope,
            source,
            only: Some(info.skill.clone()),
        });
        return Ok(out);
    }
    for (i, (scope, _)) in all.iter().enumerate() {
        for source in Manifest::load(&scope.manifest)?.sources() {
            if target.is_none_or(|t| t == source.name) {
                out.push(Group {
                    scope: i,
                    source,
                    only: None,
                });
            }
        }
    }
    if let Some(t) = target
        && out.is_empty()
    {
        return Err(Error::new(Kind::NotFound, format!("no source named {t}")).next("roj list"));
    }
    Ok(out)
}

fn plan_group(
    ctx: &Ctx,
    all: &Seen,
    group: &Group,
    resolve: Option<Resolve>,
    scratch: &Scratch,
    fetches: &mut Fetches,
    plan: &mut Plan,
) -> Result<()> {
    let (scope, infos) = &all[group.scope];
    let src = &group.source;
    let mut names = Vec::new();
    for info in infos.iter().filter(|i| i.source == src.name) {
        if group.only.as_ref().is_some_and(|k| *k != info.skill) {
            continue;
        }
        if info.state == State::Unmanaged {
            plan.skipped.push((info.name.clone(), info.state));
        } else if src.covers(&info.skill) {
            names.push(info.skill.clone());
        }
    }
    let rev = src.git_ref.as_deref().map_or(Rev::Default, Rev::Ref);
    let up = fetch_source(scratch, fetches, &src.repo, rev)?;
    if group.only.is_none() && src.skills.iter().any(|s| s == "*") {
        let unmanaged: Vec<&String> = plan.skipped.iter().map(|(n, _)| n).collect();
        names.extend(
            up.found
                .iter()
                .filter(|f| !unmanaged.contains(&&format!("{}/{}", src.name, f.name)))
                .map(|f| f.name.clone()),
        );
    }
    names.sort();
    names.dedup();
    let lock = Lock::load(&scope.lock)?;
    let before = plan.planned.len();
    for name in &names {
        plan_skill(
            ctx,
            group.scope,
            scope,
            src,
            &lock,
            &up,
            name,
            resolve,
            scratch,
            fetches,
            plan,
        )?;
    }
    if plan.planned.len() > before {
        plan.licences.push((src.name.clone(), up.licence.clone()));
    }
    Ok(())
}

// Each argument is a separate fact of one planning step; a bundle struct would only rename them.
#[allow(clippy::too_many_arguments)]
fn plan_skill(
    ctx: &Ctx,
    scope_index: usize,
    scope: &Scope,
    src: &Source,
    lock: &Lock,
    up: &Fetched,
    skill_name: &str,
    resolve: Option<Resolve>,
    scratch: &Scratch,
    fetches: &mut Fetches,
    plan: &mut Plan,
) -> Result<()> {
    let store = ctx.store();
    let name = format!("{}/{skill_name}", src.name);
    let before = lock.find(&name).cloned();
    let Some(found) = up.found.iter().find(|f| f.name == skill_name) else {
        plan.gone.push(name);
        return Ok(());
    };
    let after = Entry {
        name: name.clone(),
        repo: src.repo.clone(),
        git_ref: src.git_ref.clone(),
        commit: up.commit.clone(),
        path: found.rel.clone(),
        hash: skill::hash_dir(&found.dir)?,
    };
    let work = store.work(&scope.id, &src.name, skill_name);
    let has_work = work.is_dir();
    let meta = store.meta(&scope.id, &src.name, skill_name);
    if has_work
        && before.as_ref() == Some(&after)
        && meta.as_ref().is_some_and(|m| m.commit == after.commit)
    {
        plan.current.push(name);
        return Ok(());
    }
    // The base is the version the working copy was written from, so an old copy is merged
    // against its own version and old upstream text never looks like the user's edit.
    let base_commit = base_commit_of(meta.as_ref(), has_work, before.as_ref());
    let base = base_tree(
        ctx,
        scratch,
        fetches,
        src,
        before.as_ref(),
        &name,
        base_commit.as_deref(),
    )?;
    let theirs = merge::read_tree(&found.dir)?;
    // A missing copy has nothing of the user's to keep: it merges as an unedited one.
    let mine = if has_work {
        merge::read_tree(&work)?
    } else {
        base.clone()
    };
    let plans = merge::merge(
        &base,
        &mine,
        &theirs,
        resolve,
        &scratch.path().join("merge"),
    )?;
    let clashes = clashes_of(&plans);
    if !clashes.is_empty() {
        plan.conflicts.push(Conflicted {
            name,
            files: clashes,
        });
        return Ok(());
    }
    let result = merge::result_tree(&plans);
    let upstream_changed = merge::changed_paths(&base, &theirs);
    let outcome = if has_work {
        edited_outcome(
            upstream_changed.is_empty(),
            merge::changed_paths(&base, &mine).is_empty(),
        )
    } else if before.is_none() {
        Outcome::Added
    } else {
        Outcome::Updated
    };
    let files = if has_work {
        merge::changed_paths(&mine, &result)
    } else {
        result.keys().cloned().collect()
    };
    let scripts = upstream_scripts(&upstream_changed, &theirs);
    let resolved = resolved_paths(&plans);
    let staged = scratch.path().join(format!(
        "skill-{}",
        plan.planned.len() + plan.conflicts.len()
    ));
    merge::write_tree(&result, &staged.join("work"))?;
    let old_commits = old_commits_of(before.as_ref(), base_commit, &after.commit);
    plan.planned.push(Planned {
        scope: scope_index,
        source: src.name.clone(),
        skill: skill_name.to_string(),
        before,
        after,
        outcome,
        staged,
        upstream: found.dir.clone(),
        files,
        scripts,
        resolved,
        old_commits,
        size: theirs.values().map(|f| f.data.len() as u64).sum(),
    });
    Ok(())
}

fn base_commit_of(meta: Option<&Meta>, has_work: bool, before: Option<&Entry>) -> Option<String> {
    meta.filter(|_| has_work)
        .map(|m| m.commit.clone())
        .or_else(|| before.map(|e| e.commit.clone()))
}

/// What an update did to a skill whose working copy exists.
fn edited_outcome(upstream_unchanged: bool, mine_unchanged: bool) -> Outcome {
    if upstream_unchanged {
        Outcome::Unchanged
    } else if mine_unchanged {
        Outcome::Updated
    } else {
        Outcome::Merged
    }
}

fn upstream_scripts(upstream_changed: &[String], theirs: &Tree) -> Vec<String> {
    upstream_changed
        .iter()
        .filter(|p| theirs.contains_key(*p) && skill::is_script(Path::new(p)))
        .cloned()
        .collect()
}

fn resolved_paths(plans: &[merge::FilePlan]) -> Vec<String> {
    plans
        .iter()
        .filter(|p| p.action == Action::Resolved)
        .map(|p| p.path.clone())
        .collect()
}

/// The commits this update replaces, for the undo record.
fn old_commits_of(before: Option<&Entry>, base_commit: Option<String>, new: &str) -> Vec<String> {
    let mut old: Vec<String> = [before.map(|e| e.commit.clone()), base_commit]
        .into_iter()
        .flatten()
        .filter(|c| c != new)
        .collect();
    old.dedup();
    old
}

/// The files where both sides changed the same lines and no `--resolve` settled it.
fn clashes_of(plans: &[merge::FilePlan]) -> Vec<(String, Clash)> {
    plans
        .iter()
        .filter(|p| p.action == Action::Conflict)
        .filter_map(|p| p.clash.map(|c| (p.path.clone(), c)))
        .collect()
}

fn fetch_source(scratch: &Scratch, fetches: &mut Fetches, repo: &str, rev: Rev) -> Result<Fetched> {
    let (url, local) = fetch::address(repo);
    let key = (
        url.clone(),
        match rev {
            Rev::Default => String::new(),
            Rev::Ref(r) | Rev::Commit(r) => r.to_string(),
        },
    );
    if let Some(f) = fetches.get(&key) {
        return Ok(f.clone());
    }
    let root = scratch
        .path()
        .join(format!("fetch-{}", fetches.len()))
        .join("repo");
    let commit = fetch::fetch(&url, rev, &root, local)?;
    let found = skill::scan(&root, local)?;
    let mut seen = std::collections::HashSet::new();
    for f in &found {
        skill::ensure_clean_name(&f.name)?;
        if !seen.insert(f.name.clone()) {
            return Err(Error::new(
                Kind::Conflict,
                format!(
                    "{repo} has two skills named {} (second at {})",
                    f.name, f.rel
                ),
            ));
        }
    }
    let result = Fetched {
        commit,
        licence: skill::licence(&root),
        root,
        found,
    };
    fetches.insert(key, result.clone());
    Ok(result)
}

/// The untouched copy of `commit`, fetched again if the store no longer has it.
fn base_tree(
    ctx: &Ctx,
    scratch: &Scratch,
    fetches: &mut Fetches,
    src: &Source,
    before: Option<&Entry>,
    name: &str,
    commit: Option<&str>,
) -> Result<Tree> {
    let Some(commit) = commit else {
        return Ok(Tree::new());
    };
    let (source, skill_name) = name.split_once('/').unwrap_or((name, ""));
    let pristine = ctx.store().pristine(source, skill_name, commit);
    if pristine.is_dir() {
        return merge::read_tree(&pristine);
    }
    let missing = || {
        Error::new(
            Kind::State,
            format!(
                "{name}: the untouched copy at {} is gone and cannot be fetched again",
                short(commit)
            ),
        )
        .next(format!("roj remove {name}, then roj add it again"))
    };
    let Some(entry) = before else {
        return Err(missing());
    };
    let repo = if entry.repo.is_empty() {
        &src.repo
    } else {
        &entry.repo
    };
    let up = fetch_source(scratch, fetches, repo, Rev::Commit(commit))?;
    let dir = up.root.join(&entry.path);
    if !dir.is_dir() {
        return Err(missing());
    }
    merge::read_tree(&dir)
}

fn trust_summary(plan: &Plan) -> String {
    let mut licences: Vec<&(String, String)> = plan.licences.iter().collect();
    licences.dedup();
    let one = licences.first().map_or("none", |(_, l)| l.as_str());
    let licence = if licences.iter().all(|(_, l)| l == one) {
        one.to_string()
    } else {
        licences
            .iter()
            .map(|(s, l)| format!("{s} {l}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let scripts: usize = plan.planned.iter().map(|p| p.scripts.len()).sum();
    let size: u64 = plan.planned.iter().map(|p| p.size).sum();
    format!(
        "licence: {licence}  scripts: {scripts}  tools: 0  size: {} KiB",
        size.div_ceil(1024)
    )
}

fn conflict_error(conflicts: &[Conflicted], stopped: bool) -> Error {
    let mut message = conflicts
        .iter()
        .map(|c| {
            let files: Vec<String> = c
                .files
                .iter()
                .map(|(path, clash)| format!("{path} ({})", clash.describe()))
                .collect();
            format!("{}: {}", c.name, files.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ");
    message.push_str(if stopped {
        "; --strict stopped the whole update, so nothing was written"
    } else {
        "; nothing was written"
    });
    Error::new(Kind::Conflict, message).next(resolve_hint(conflicts))
}

fn resolve_hint(conflicts: &[Conflicted]) -> String {
    match conflicts {
        [one] => format!(
            "roj update {0} --resolve mine, or roj update {0} --resolve theirs",
            one.name
        ),
        _ => "roj update <skill> --resolve mine or theirs, one skill at a time".into(),
    }
}

fn undo_dir(ctx: &Ctx, scope: &Scope) -> PathBuf {
    ctx.dirs
        .data
        .join("undo")
        .join(format!("update-{}", scope.id))
}

#[derive(Serialize, Deserialize)]
struct Record {
    /// Shared by the records of one update, so one undo restores every scope it touched.
    batch: u128,
    items: Vec<Item>,
}

#[derive(Serialize, Deserialize)]
struct Item {
    source: String,
    skill: String,
    before: Option<Entry>,
    after: Entry,
    had_work: bool,
    had_meta: bool,
    /// The untouched copy of the new commit did not exist before this update.
    made_pristine: bool,
    /// Commits whose untouched copy nothing used after the update, kept in the record.
    kept_pristine: Vec<String>,
    /// The working copy's hash as the update wrote it, so undo can tell a later edit.
    written_hash: String,
}

/// What an update has done so far, so a failure part-way can put all of it back.
#[derive(Default)]
struct Rollback {
    moves: Moves,
    /// Old undo slots wait aside until the whole update has succeeded.
    parked: Vec<(PathBuf, PathBuf)>,
    created: Vec<PathBuf>,
    written: Vec<PathBuf>,
    /// Each lock as it stood before this update wrote it.
    saved: Vec<(PathBuf, Option<String>)>,
}

impl Rollback {
    fn undo_all(&mut self) {
        // New files first, so the moves back land where they started.
        for meta in &self.written {
            let _ = fsx::remove_file(meta);
        }
        self.moves.rollback();
        for (path, old) in self.saved.iter().rev() {
            let _ = match old {
                Some(text) => fsx::write(path, text),
                None => fsx::remove_file(path),
            };
        }
        for dir in &self.created {
            let _ = fsx::remove_dir_all(dir);
        }
        for (orig, aside) in self.parked.iter().rev() {
            let _ = fsx::rename(aside, orig);
        }
    }

    fn discard_parked(&self) {
        for (_, aside) in &self.parked {
            let _ = fsx::remove_dir_all(aside);
        }
    }
}

/// Writes every planned skill and the undo record; on any failure puts everything back.
fn apply(ctx: &Ctx, scopes: &[&Scope], planned: &[Planned]) -> Result<()> {
    let batch = batch_id();
    let mut rollback = Rollback::default();
    let mut scope_ids: Vec<usize> = planned.iter().map(|p| p.scope).collect();
    scope_ids.sort_unstable();
    scope_ids.dedup();
    for si in scope_ids {
        if let Err(e) = apply_scope(ctx, scopes[si], si, planned, batch, &mut rollback) {
            rollback.undo_all();
            return Err(e);
        }
    }
    rollback.discard_parked();
    Ok(())
}

fn apply_scope(
    ctx: &Ctx,
    scope: &Scope,
    si: usize,
    planned: &[Planned],
    batch: u128,
    rollback: &mut Rollback,
) -> Result<()> {
    let store = ctx.store();
    let mut lock = Lock::load(&scope.lock)?;
    let record_dir = undo_dir(ctx, scope);
    if record_dir.exists() {
        let aside = record_dir.with_extension(format!("old{batch}"));
        fsx::rename(&record_dir, &aside)?;
        rollback.parked.push((record_dir.clone(), aside));
    }
    rollback.created.push(record_dir.clone());
    let ours: Vec<&Planned> = planned.iter().filter(|p| p.scope == si).collect();
    let mut items = Vec::new();
    for (n, p) in ours.iter().enumerate() {
        let slot = record_dir.join("skills").join(n.to_string());
        fsx::create_dir_all(&slot)?;
        let work = store.work(&scope.id, &p.source, &p.skill);
        let meta = store.meta_file(&scope.id, &p.source, &p.skill);
        let had_work = work.is_dir();
        if had_work {
            rollback.moves.mv(&work, &slot.join("work"))?;
        }
        let had_meta = meta.is_file();
        if had_meta {
            rollback.moves.mv(&meta, &slot.join("meta.toml"))?;
        }
        rollback.moves.mv(&p.staged.join("work"), &work)?;
        let pristine = store.pristine(&p.source, &p.skill, &p.after.commit);
        let made_pristine = !pristine.exists();
        if made_pristine {
            let copy = p.staged.join("pristine");
            skill::copy_dir(&p.upstream, &copy)?;
            rollback.moves.mv(&copy, &pristine)?;
        }
        rollback.written.push(meta);
        store.write_meta(
            &scope.id,
            &p.source,
            &p.skill,
            &Meta {
                commit: p.after.commit.clone(),
                hash: p.after.hash.clone(),
            },
        )?;
        lock.put(p.after.clone());
        items.push(Item {
            source: p.source.clone(),
            skill: p.skill.clone(),
            before: p.before.clone(),
            after: p.after.clone(),
            had_work,
            had_meta,
            made_pristine,
            kept_pristine: Vec::new(),
            written_hash: skill::hash_dir(&work)?,
        });
    }
    // Only the lock with every new line can tell which old copies nothing uses.
    for (n, p) in ours.iter().enumerate() {
        for c in &p.old_commits {
            let old = store.pristine(&p.source, &p.skill, c);
            if old.is_dir() && !pristine_in_use(ctx, scope, &lock, &p.source, &p.skill, c) {
                let slot = record_dir.join("skills").join(n.to_string());
                rollback.moves.mv(&old, &slot.join("pristine").join(c))?;
                items[n].kept_pristine.push(c.clone());
            }
        }
    }
    let text = serde_json::to_string_pretty(&Record { batch, items })
        .map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
    crate::fsx::write_atomic(&record_dir.join("record.json"), &text)?;
    rollback
        .saved
        .push((scope.lock.clone(), fsx::read_to_string(&scope.lock).ok()));
    lock.save(&scope.lock)?;
    Ok(())
}

/// The titled lists of an update: what merged, resolved, was added, conflicted, changed
/// scripts, vanished upstream or was skipped.
fn detail_lines(plan: &Plan, merged: &[&Planned], added: &[&Planned]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut list = |title: &str, rows: Vec<String>| {
        if !rows.is_empty() {
            lines.push(format!("{title}[{}]:", rows.len()));
            lines.extend(rows.into_iter().map(|r| format!("  {r}")));
        }
    };
    list(
        "merged",
        merged
            .iter()
            .map(|p| format!("{}  files: {}", p.name(), p.files.join(", ")))
            .collect(),
    );
    list(
        "resolved",
        plan.planned
            .iter()
            .filter(|p| !p.resolved.is_empty())
            .map(|p| format!("{}  files: {}", p.name(), p.resolved.join(", ")))
            .collect(),
    );
    list("added", added.iter().map(|p| p.name()).collect());
    list(
        "conflicts",
        plan.conflicts
            .iter()
            .flat_map(|c| {
                c.files
                    .iter()
                    .map(move |(f, why)| format!("{}  {f}: {}", c.name, why.describe()))
            })
            .collect(),
    );
    list(
        "scripts-changed",
        plan.planned
            .iter()
            .flat_map(|p| p.scripts.iter().map(move |s| format!("{}  {s}", p.name())))
            .collect(),
    );
    list(
        "gone",
        plan.gone
            .iter()
            .map(|g| format!("{g}  no longer in its source; roj remove {g}"))
            .collect(),
    );
    list(
        "skipped",
        plan.skipped
            .iter()
            .map(|(n, s)| format!("{n}  {}; way out: {}", s.name(), s.way_out()))
            .collect(),
    );
    lines
}

fn output(plan: &Plan, summary: &str) -> Output {
    let of =
        |o: Outcome| -> Vec<&Planned> { plan.planned.iter().filter(|p| p.outcome == o).collect() };
    let (updated, merged, unchanged, added) = (
        of(Outcome::Updated),
        of(Outcome::Merged),
        of(Outcome::Unchanged),
        of(Outcome::Added),
    );
    let mut unchanged_names: Vec<String> = plan.current.clone();
    unchanged_names.extend(unchanged.iter().map(|p| p.name()));
    unchanged_names.sort();
    let mut head = format!(
        "updated: {}  merged: {}  unchanged: {}  conflicts: {}",
        updated.len(),
        merged.len(),
        unchanged_names.len(),
        plan.conflicts.len()
    );
    if !added.is_empty() {
        let _ = write!(head, "  added: {}", added.len());
    }
    let mut lines = vec![head];
    let wrote = !plan.planned.is_empty();
    if wrote {
        lines.push(summary.to_string());
    }
    lines.extend(detail_lines(plan, &merged, &added));
    if wrote {
        lines.push("undo: roj update --undo".into());
    }
    let names = |v: &[&Planned]| v.iter().map(|p| p.name()).collect::<Vec<_>>();
    let json = json!({
        "updated": names(&updated),
        "merged": merged.iter().map(|p| json!({"skill": p.name(), "files": p.files})).collect::<Vec<_>>(),
        "unchanged": unchanged_names,
        "added": names(&added),
        "resolved": plan.planned.iter().filter(|p| !p.resolved.is_empty())
            .map(|p| json!({"skill": p.name(), "files": p.resolved})).collect::<Vec<_>>(),
        "conflicts": plan.conflicts.iter().map(|c| json!({
            "skill": c.name,
            "files": c.files.iter().map(|(f, why)| json!({"path": f, "why": why.describe()})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "scripts_changed": plan.planned.iter().flat_map(|p| p.scripts.iter()
            .map(move |s| json!({"skill": p.name(), "file": s}))).collect::<Vec<_>>(),
        "gone": plan.gone,
        "skipped": plan.skipped.iter().map(|(n, s)| json!({"skill": n, "state": s.name(), "way_out": s.way_out()})).collect::<Vec<_>>(),
        "trust": if wrote { json!(summary) } else { json!(null) },
        "undo": if wrote { json!("roj update --undo") } else { json!(null) },
    });
    let out = Output::new(json, lines);
    if plan.conflicts.is_empty() {
        out.next("roj list")
    } else {
        // Some skills updated and some did not: the run is not a clean success.
        out.next(resolve_hint(&plan.conflicts))
            .exit(Kind::Conflict.exit_code())
    }
}
