//! `roj update` (tech spec, `roj update`): brings upstream changes into each skill with a
//! three-way merge that keeps the user's edits (ADR-0007). A skill with a conflict is not
//! written at all, and everything one update writes is saved first, so one
//! `roj update --undo` takes it back.

pub(crate) mod result;
pub(crate) mod tools;
pub(crate) mod undo;

use crate::atomic_file;
use crate::atomic_file::{Scratch, batch_id};
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::follow;
use crate::lock::{Entry, Lock};
use crate::manifest::{Manifest, Source};
use crate::merge::{self, Action, Clash, Resolve, Tree};
use crate::paths::{Scope, ScopeKind};
use crate::registry::{Ctx, SkillInfo, find, pristine_in_use, short, skills_in};
use crate::skill::{self, Found};
use crate::state::State;
use crate::store::Meta;
use result::UpdateResult;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct UpdateArgs {
    /// A source, a `source/skill`, or every registered skill when `None`.
    pub target: Option<String>,
    pub strict: bool,
    pub resolve: Option<Resolve>,
    pub yes: bool,
    pub scope: Option<ScopeKind>,
}

pub fn update(
    ctx: &Ctx,
    args: &UpdateArgs,
    confirm: &mut dyn FnMut(&str) -> bool,
) -> Result<UpdateResult> {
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
    ctx.progress.expect(groups.len());
    let mut planner = Planner::new(ctx, args.resolve, None)?;
    for group in &groups {
        planner.plan_group(&all, group)?;
    }
    let plan = &planner.plan;

    if !plan.conflicts.is_empty() && (args.strict || plan.planned.is_empty()) {
        return Err(conflict_error(
            &plan.conflicts,
            args.strict && !plan.planned.is_empty(),
        ));
    }
    let (summary, words) = trust_summary(plan);
    let mut scripts: Vec<String> = plan
        .planned
        .iter()
        .flat_map(|p| p.scripts.iter().map(move |s| format!("{} {s}", p.name())))
        .collect();
    scripts.extend(
        plan.tools
            .iter()
            .flat_map(|t| &t.changes)
            .filter(|c| c.needs_yes())
            .map(|c| format!("{} {}", c.tool, c.script.as_deref().unwrap_or_default())),
    );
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
    if !plan.planned.is_empty() || !plan.tools.is_empty() {
        let scopes: Vec<&Scope> = all.iter().map(|(s, _)| s).collect();
        // Planned, fetched and confirmed without the lock; written under it.
        let _registry = ctx.registry_lock()?;
        still_current(ctx, &scopes, plan)?;
        apply(ctx, &scopes, plan)?;
    }
    Ok(result::from_plan(plan, &summary, words))
}

/// `update` of the followed sources as a route runs it: scripts are accepted, and fetching and
/// the wait for the registry lock end at `deadline`. A source that cannot be fetched or planned
/// leaves the others to update; one changed by someone else before the write stops them all.
/// The line says what changed or was left alone, if anything.
pub(crate) fn refresh(ctx: &Ctx, followed: &[Source], deadline: Instant) -> Result<Option<String>> {
    let scope = ctx.machine();
    let infos = skills_in(ctx, &scope)?;
    let all = [(scope, infos)];
    let mut planner = Planner::new(ctx, None, Some(deadline))?;
    let mut said = Vec::new();
    for source in followed {
        let group = Group {
            scope: 0,
            source: source.clone(),
            only: None,
        };
        let before = (
            planner.plan.planned.len(),
            planner.plan.conflicts.len(),
            planner.plan.tools.len(),
        );
        let gone = planner.plan.gone.len();
        match planner.plan_group(&all, &group) {
            Ok(()) => said.extend(gone_words(source, &planner.plan.gone[gone..])),
            Err(e) => {
                // A source planned by half is not written at all.
                planner.plan.planned.truncate(before.0);
                planner.plan.conflicts.truncate(before.1);
                planner.plan.tools.truncate(before.2);
                planner.plan.gone.truncate(gone);
                said.push(follow::not_refreshed(&source.name, &e));
            }
        }
    }
    let plan = &planner.plan;
    if brings_a_change(plan, &all[0].1) {
        let scopes: Vec<&Scope> = all.iter().map(|(s, _)| s).collect();
        let _registry =
            ctx.registry_lock_within(deadline.saturating_duration_since(Instant::now()))?;
        still_current(ctx, &scopes, plan)?;
        apply(ctx, &scopes, plan)?;
    }
    said.splice(0..0, refreshed_words(plan));
    Ok((!said.is_empty()).then(|| said.join("; ")))
}

/// Whether writing `plan` changes what a route finds. A new commit alone does not, and writing
/// it would use up the undo record of the refresh before, with nothing said.
fn brings_a_change(plan: &Plan, now: &[SkillInfo]) -> bool {
    let settled = |name: &str| {
        now.iter()
            .any(|i| i.name == name && matches!(i.state, State::Current | State::Edited))
    };
    plan.planned
        .iter()
        .any(|p| p.outcome != Outcome::Unchanged || !settled(&p.name()))
        || plan.tools.iter().any(|t| !t.changes.is_empty())
}

/// The skills `source` no longer has. `roj remove` of one would end the follow, so the way out
/// takes the whole source.
fn gone_words(source: &Source, gone: &[String]) -> Option<String> {
    let name = &source.name;
    let at = source
        .git_ref
        .as_ref()
        .map_or_else(String::new, |r| format!(" --ref {r}"));
    (!gone.is_empty()).then(|| {
        format!(
            "no longer in their source, so the old copy here is used: {}; to drop it and keep following: roj remove {name}, then roj add {}{at} --follow",
            gone.join(", "),
            source.repo
        )
    })
}

fn refreshed_words(plan: &Plan) -> Vec<String> {
    let mut changes: Vec<String> = plan
        .planned
        .iter()
        .filter_map(|p| {
            let did = match p.outcome {
                Outcome::Added => "added",
                Outcome::Updated => "updated",
                Outcome::Merged => "merged with your edits",
                Outcome::Unchanged => return None,
            };
            Some(format!("{} {did}", p.name()))
        })
        .collect();
    changes.extend(
        plan.tools
            .iter()
            .flat_map(|t| &t.changes)
            .map(|c| format!("tool {} {}", c.tool, c.change)),
    );
    let scripts: Vec<String> = plan
        .planned
        .iter()
        .flat_map(|p| p.scripts.iter().map(move |s| format!("{} {s}", p.name())))
        .collect();
    let mut said = Vec::new();
    if !changes.is_empty() {
        let mut line = format!("refreshed: {}", changes.join(", "));
        if !scripts.is_empty() {
            let _ = write!(line, "; new or changed scripts: {}", scripts.join(", "));
        }
        line.push_str(
            "; take it back with roj update --undo, and the next refresh brings it again unless following ends (roj add <source> --no-follow)",
        );
        said.push(line);
    }
    said.extend(plan.conflicts.iter().map(|c| {
        format!(
            "kept your copy of {}, because your edit and upstream's change clash: roj update {}",
            c.name, c.name
        )
    }));
    said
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
    /// The source's line this was planned from.
    registered: Source,
    /// The working copy's hash as it was merged, `None` when there was none.
    work_hash: Option<String>,
    /// The upstream folder, which becomes the untouched copy of the new commit.
    upstream: PathBuf,
    /// Files the update changes in the working copy.
    files: Vec<String>,
    /// Scripts upstream added or changed.
    scripts: Vec<String>,
    /// Files upstream changed since the version the copy was written from.
    upstream_files: Vec<String>,
    /// The skill's licence at the new commit, from the licence file nearest its folder.
    licence: String,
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
    tools: Vec<tools::ToolPlan>,
}

/// A repository fetched at one revision into the scratch folder.
#[derive(Clone)]
struct Fetched {
    commit: String,
    root: PathBuf,
    found: Vec<Found>,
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

/// The inputs every step of planning shares: where to fetch into, what was fetched, the
/// `--resolve` choice, and the plan being built.
struct Planner<'a> {
    ctx: &'a Ctx,
    resolve: Option<Resolve>,
    scratch: Scratch,
    fetches: Fetches,
    /// Folders staged so far: a dropped source's folders stay, so a count of the plan's
    /// entries could name one twice.
    staged: usize,
    deadline: Option<Instant>,
    plan: Plan,
}

impl<'a> Planner<'a> {
    fn new(ctx: &'a Ctx, resolve: Option<Resolve>, deadline: Option<Instant>) -> Result<Self> {
        Ok(Planner {
            ctx,
            resolve,
            scratch: Scratch::new(&ctx.dirs.data, "update")?,
            fetches: Fetches::new(),
            staged: 0,
            deadline,
            plan: Plan::default(),
        })
    }

    fn stage(&mut self, kind: &str) -> PathBuf {
        self.staged += 1;
        self.scratch.path().join(format!("{kind}-{}", self.staged))
    }

    fn plan_group(&mut self, all: &Seen, group: &Group) -> Result<()> {
        let (scope, infos) = &all[group.scope];
        let src = &group.source;
        let mut names = Vec::new();
        for info in infos.iter().filter(|i| i.source == src.name) {
            if group.only.as_ref().is_some_and(|k| *k != info.skill) {
                continue;
            }
            if info.state == State::Unmanaged {
                self.plan.skipped.push((info.name.clone(), info.state));
            } else if src.covers(&info.skill) {
                names.push(info.skill.clone());
            }
        }
        let rev = src.git_ref.as_deref().map_or(Rev::Default, Rev::Ref);
        let up = self.fetch_source(&src.name, &src.repo, rev)?;
        if group.only.is_none() && src.skills.iter().any(|s| s == "*") {
            let unmanaged: Vec<&String> = self.plan.skipped.iter().map(|(n, _)| n).collect();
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
        for name in &names {
            self.plan_skill(group.scope, scope, src, &lock, &up, name)?;
        }
        if group.only.is_none() && src.whole() {
            let staged = self.stage("tools");
            let planned = tools::plan(self.ctx, group.scope, scope, src, &lock, &up, staged)?;
            self.plan.tools.extend(planned);
        }
        Ok(())
    }

    fn plan_skill(
        &mut self,
        scope_index: usize,
        scope: &Scope,
        src: &Source,
        lock: &Lock,
        up: &Fetched,
        skill_name: &str,
    ) -> Result<()> {
        let store = self.ctx.store();
        let name = format!("{}/{skill_name}", src.name);
        let before = lock.find(&name).cloned();
        let Some(found) = up.found.iter().find(|f| f.name == skill_name) else {
            self.plan.gone.push(name);
            return Ok(());
        };
        let after = Entry {
            name: name.clone(),
            repo: src.repo.clone(),
            git_ref: src.git_ref.clone(),
            commit: up.commit.clone(),
            path: found.rel.clone(),
            hash: skill::hash_dir(&found.dir)?,
            copied: match &before {
                Some(b) if b.commit == up.commit => b.copied.clone(),
                _ => Some(crate::clock::today()),
            },
        };
        let work = store.work(&scope.id, &src.name, skill_name);
        let has_work = work.is_dir();
        // Read before the merge reads the copy, so no later edit goes unseen.
        let work_hash = has_work.then(|| skill::hash_dir(&work)).transpose()?;
        let meta = store.meta(&scope.id, &src.name, skill_name);
        if has_work
            && before.as_ref() == Some(&after)
            && meta.as_ref().is_some_and(|m| m.commit == after.commit)
        {
            self.plan.current.push(name);
            return Ok(());
        }
        // The base is the version the working copy was written from, so an old copy is merged
        // against its own version and old upstream text never looks like the user's edit.
        let base_commit = base_commit_of(meta.as_ref(), has_work, before.as_ref());
        let base = self.base_tree(src, before.as_ref(), &name, base_commit.as_deref())?;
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
            self.resolve,
            &self.scratch.path().join("merge"),
        )?;
        let clashes = clashes_of(&plans);
        if !clashes.is_empty() {
            self.plan.conflicts.push(Conflicted {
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
        let upstream_files = if has_work || before.is_some() {
            upstream_changed.clone()
        } else {
            Vec::new()
        };
        let resolved = resolved_paths(&plans);
        let staged = self.stage("skill");
        merge::write_tree(&result, &staged.join("work"))?;
        let old_commits = old_commits_of(before.as_ref(), base_commit, &after.commit);
        self.plan.planned.push(Planned {
            scope: scope_index,
            source: src.name.clone(),
            skill: skill_name.to_string(),
            before,
            after,
            outcome,
            staged,
            registered: src.clone(),
            work_hash,
            upstream: found.dir.clone(),
            files,
            scripts,
            upstream_files,
            licence: skill::licence(&up.root, &found.dir),
            resolved,
            old_commits,
            size: theirs.values().map(|f| f.data.len() as u64).sum(),
        });
        Ok(())
    }

    fn fetch_source(&mut self, source: &str, repo: &str, rev: Rev) -> Result<Fetched> {
        let (url, local) = fetch::address(repo);
        let key = (
            url.clone(),
            match rev {
                Rev::Default => String::new(),
                Rev::Ref(r) | Rev::Commit(r) => r.to_string(),
            },
        );
        if let Some(f) = self.fetches.get(&key) {
            return Ok(f.clone());
        }
        let root = self.stage("fetch").join("repo");
        let commit = self.ctx.progress.fetching(source, || {
            fetch::fetch_by(&url, rev, &root, local, self.deadline)
        })?;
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
            root,
            found,
        };
        self.fetches.insert(key, result.clone());
        Ok(result)
    }

    /// The untouched copy of `commit`, fetched again if the store no longer has it.
    fn base_tree(
        &mut self,
        src: &Source,
        before: Option<&Entry>,
        name: &str,
        commit: Option<&str>,
    ) -> Result<Tree> {
        let Some(commit) = commit else {
            return Ok(Tree::new());
        };
        let (source, skill_name) = name.split_once('/').unwrap_or((name, ""));
        let pristine = self.ctx.store().pristine(source, skill_name, commit);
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
        let up = self.fetch_source(&src.name, repo, Rev::Commit(commit))?;
        let dir = up.root.join(&entry.path);
        if !dir.is_dir() {
            return Err(missing());
        }
        merge::read_tree(&dir)
    }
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

/// The trust line, and the same facts said for a person.
fn trust_summary(plan: &Plan) -> (String, String) {
    let licences: Vec<(&str, &str)> = plan
        .planned
        .iter()
        .map(|p| (p.source.as_str(), p.licence.as_str()))
        .chain(
            plan.tools
                .iter()
                .map(|t| (t.source.as_str(), t.licence.as_str())),
        )
        .collect();
    let licence = skill::licence_label(&licences);
    let changed_tools: Vec<&tools::ToolChange> = plan
        .tools
        .iter()
        .flat_map(|t| &t.changes)
        .filter(|c| c.change != "gone")
        .collect();
    let scripts: usize = plan.planned.iter().map(|p| p.scripts.len()).sum::<usize>()
        + changed_tools.iter().filter(|c| c.needs_yes()).count();
    let size: u64 = plan.planned.iter().map(|p| p.size).sum();
    (
        skill::trust_line(&licence, scripts, changed_tools.len(), size),
        skill::trust_words(&licence, scripts, changed_tools.len(), size),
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
    Error::new(Kind::Conflict, message).next(resolve_hint(
        &conflicts
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
    ))
}

fn resolve_hint(skills: &[&str]) -> String {
    match skills {
        [one] => format!("roj update {one} --resolve mine, or roj update {one} --resolve theirs"),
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
    #[serde(default)]
    tools: Vec<tools::ToolItem>,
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

/// Refuses to write a plan made from a source line, a lock line or a working copy that has
/// changed since: another command ran, or the person edited the skill.
fn still_current(ctx: &Ctx, scopes: &[&Scope], plan: &Plan) -> Result<()> {
    let moved = |what: &str| {
        Error::new(
            Kind::Conflict,
            format!("{what} was changed by another roj command while this update ran"),
        )
        .next("roj update")
    };
    for p in &plan.planned {
        let scope = scopes[p.scope];
        let lock = Lock::load(&scope.lock)?;
        if lock.find(&p.name()) != p.before.as_ref() {
            return Err(moved(&p.name()));
        }
        // Following can end, and a source can be removed, while the fetch runs.
        if Manifest::load(&scope.manifest)?.source(&p.source).as_ref() != Some(&p.registered) {
            return Err(moved(&format!("the source {}", p.source)));
        }
        let work = ctx.store().work(&scope.id, &p.source, &p.skill);
        let hash = work.is_dir().then(|| skill::hash_dir(&work)).transpose()?;
        if hash != p.work_hash {
            return Err(Error::new(
                Kind::Conflict,
                format!("{} was edited while this update ran", p.name()),
            )
            .next("roj update"));
        }
    }
    for t in &plan.tools {
        if Manifest::load(&scopes[t.scope].manifest)?
            .source(&t.source)
            .as_ref()
            != Some(&t.registered)
        {
            return Err(moved(&format!("the source {}", t.source)));
        }
        let lock = Lock::load(&scopes[t.scope].lock)?;
        if lock.tools_of(&t.source) != t.before {
            return Err(moved(&format!("the tools of {}", t.source)));
        }
    }
    Ok(())
}

/// Writes every planned skill and the undo record; on any failure puts everything back.
fn apply(ctx: &Ctx, scopes: &[&Scope], plan: &Plan) -> Result<()> {
    let batch = batch_id();
    let mut rollback = ctx.rollback();
    let mut scope_ids: Vec<usize> = plan.planned.iter().map(|p| p.scope).collect();
    scope_ids.extend(plan.tools.iter().map(|t| t.scope));
    scope_ids.sort_unstable();
    scope_ids.dedup();
    for si in scope_ids {
        if let Err(e) = apply_scope(ctx, scopes[si], si, plan, batch, &mut rollback) {
            let _ = rollback.undo_all();
            return Err(e);
        }
    }
    rollback.commit();
    Ok(())
}

fn apply_scope(
    ctx: &Ctx,
    scope: &Scope,
    si: usize,
    plan: &Plan,
    batch: u128,
    rollback: &mut atomic_file::Rollback,
) -> Result<()> {
    let store = ctx.store();
    let mut lock = Lock::load(&scope.lock)?;
    let record_dir = undo_dir(ctx, scope);
    if record_dir.exists() {
        let aside = record_dir.with_extension(format!("old{batch}"));
        rollback.park(&record_dir, &aside)?;
    }
    rollback.will_create(&record_dir)?;
    let ours: Vec<&Planned> = plan.planned.iter().filter(|p| p.scope == si).collect();
    let mut items = Vec::new();
    for (n, p) in ours.iter().enumerate() {
        let slot = record_dir.join("skills").join(n.to_string());
        atomic_file::create_dir_all(&slot)?;
        let work = store.work(&scope.id, &p.source, &p.skill);
        let meta = store.meta_file(&scope.id, &p.source, &p.skill);
        let had_work = work.is_dir();
        if had_work {
            rollback.mv(&work, &slot.join("work"))?;
        }
        let had_meta = meta.is_file();
        if had_meta {
            rollback.mv(&meta, &slot.join("meta.toml"))?;
        }
        rollback.mv(&p.staged.join("work"), &work)?;
        let pristine = store.pristine(&p.source, &p.skill, &p.after.commit);
        let made_pristine = !pristine.exists();
        if made_pristine {
            let copy = p.staged.join("pristine");
            skill::copy_dir(&p.upstream, &copy)?;
            rollback.mv(&copy, &pristine)?;
        }
        rollback.will_write(&meta)?;
        store.write_meta(
            &scope.id,
            &p.source,
            &p.skill,
            &Meta {
                commit: p.after.commit.clone(),
                hash: p.after.hash.clone(),
                licence: Some(p.licence.clone()),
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
                rollback.mv(&old, &slot.join("pristine").join(c))?;
                items[n].kept_pristine.push(c.clone());
            }
        }
    }
    let mut tool_items = Vec::new();
    for t in plan.tools.iter().filter(|t| t.scope == si) {
        tool_items.push(tools::apply(
            ctx,
            scope,
            t,
            &record_dir,
            &mut lock,
            rollback,
        )?);
    }
    let text = serde_json::to_string_pretty(&Record {
        batch,
        items,
        tools: tool_items,
    })
    .map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
    crate::atomic_file::write_atomic(&record_dir.join("record.json"), &text)?;
    rollback.will_save(&scope.lock)?;
    lock.save(&scope.lock)?;
    Ok(())
}
