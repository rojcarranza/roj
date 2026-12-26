//! `roj add`: register a source, a collection or one skill (tech spec, `roj add`), with the
//! tools a collection registered whole brings, and record which skill does a job.

mod adopt;
mod prefer;
mod steps;

use crate::ask::Ask;
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Rev};
use crate::follow;
use crate::index;
use crate::lock::Lock;
use crate::manifest::{Manifest, Source};
use crate::output::Report;
use crate::paths::Scope;
use crate::registry::{Ctx, short, skills_in};
use crate::skill::{self, Found};
use crate::state::State;
use crate::tool::{self, Brought};
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub use adopt::Adopted;
pub use prefer::{PreferArgs, PreferResult, Preferred, prefer};

pub struct AddArgs {
    pub target: String,
    pub project: bool,
    pub git_ref: Option<String>,
    /// A full commit to fetch when the source has no lock line yet, without following it:
    /// the manifest records `git_ref` only, so `roj update` can still move the source on.
    pub pin: Option<String>,
    pub skills: Vec<String>,
    /// `job=source/skill` lines to record in `[prefer]` with the registration.
    pub prefer: Vec<String>,
    pub yes: bool,
    /// Follow the source (`true`), stop following it (`false`), or leave that as it is.
    pub follow: Option<bool>,
    /// A folder of one skill's files to use as that skill's working copy.
    pub adopt: Option<PathBuf>,
}

/// The registry is read and the source fetched and asked about without the registry lock, so
/// a slow fetch or an open question holds no other command; the lock is taken for the writes,
/// after reading again what they depend on.
pub fn add(ctx: &Ctx, args: &AddArgs, ask: &mut dyn Ask) -> Result<AddResult> {
    let target = index::parse_target(ctx, &args.target)?;
    let asked_prefs = prefer::parse_all(&args.prefer)?;
    skill::ensure_clean_name(&target.name)?;
    if !crate::lock::safe_address(&target.repo) {
        return Err(Error::new(Kind::Usage, "an address may not start with '-'"));
    }
    let scope = target_scope(ctx, args.project)?;
    let mut manifest = Manifest::load(&scope.manifest)?;
    manifest.check_sources_editable()?;
    let lock = Lock::load(&scope.lock)?;
    let existing = manifest.source(&target.name);
    if let Some(e) = &existing {
        steps::check_same_source(e, &target, args.git_ref.as_ref())?;
    }
    let mut wanted: Vec<String> = args.skills.clone();
    wanted.extend(target.skill.clone());
    let adopt = match &args.adopt {
        Some(path) => Some(adopt::parse(ctx, path, &mut wanted)?),
        None => None,
    };
    let listed = skills_list(existing.as_ref(), &wanted, args.follow);
    let whole_line = listed.iter().any(|s| s == "*");
    let follow = follow_after(ctx, args, &target, existing.as_ref(), whole_line)?;
    if let Some(a) = &adopt {
        adopt::check_not_registered(a, &target, existing.as_ref(), &lock)?;
    }

    let git_ref = args
        .git_ref
        .clone()
        .or_else(|| existing.as_ref().and_then(|e| e.git_ref.clone()));
    let stage = steps::stage_dir(ctx)?;
    let repo_dir = stage.0.join("repo");
    let (commit, local) = fetch_source(ctx, &lock, &target, git_ref.as_deref(), args, &repo_dir)?;

    let found = steps::scan_clean(&repo_dir, local, &target)?;
    let explicit = !wanted.is_empty();
    steps::check_wanted(&found, &wanted, &target)?;
    let adopting = adopt.as_ref().map(|a| a.skill.as_str());
    let fresh = steps::pick_fresh(&found, &wanted, &listed, &lock, &target.name, adopting);
    steps::check_no_stray_copies(
        ctx,
        &scope,
        &target,
        git_ref.as_deref(),
        &fresh,
        adopt.as_ref(),
    )?;
    let whole = !explicit && whole_line;
    let brought = brought_tools(&repo_dir, whole, &lock, &target.name)?;

    let copied = copied_from(&fresh, adopt.as_ref());
    let trust = Trust::of(&repo_dir, &fresh, &copied, &brought)?;
    if !(fresh.is_empty() && brought.is_empty()) {
        trust.confirm(&target.name, args.yes, ask)?;
    }

    let new_names = full_names(&target.name, &fresh);
    let mut overlaps = overlaps(ctx, &target.name, &fresh)?;
    let preferred = prefer::decide(ctx, &asked_prefs, &new_names, &mut overlaps, ask)?;

    let planned = Planned {
        scope: &scope,
        target: &target,
        all: &found,
        found: &fresh,
        wanted: &wanted,
        listed: &listed,
        existing: existing.as_ref(),
        locked_commit: lock
            .entries
            .iter()
            .find(|e| e.source() == target.name)
            .map(|e| e.commit.clone()),
        pinned: steps::Pinned {
            commit: &commit,
            git_ref: git_ref.as_deref(),
            repo: &repo_dir,
        },
        repo_dir: &repo_dir,
        brought: &brought,
        preferred: &preferred,
        adopt: adopt.as_ref(),
        follow,
    };
    let adopted = write_registration(ctx, &planned)?;
    let widened = whole_line && existing.as_ref().is_some_and(|e| !e.whole());
    let was_followed = existing.as_ref().is_some_and(|e| e.follow);

    Ok(AddResult {
        registered: fresh.len(),
        source: target.name.clone(),
        repo: target.repo,
        commit,
        licence: trust.licence.clone(),
        scripts: trust.scripts,
        size_bytes: trust.size,
        skills: new_names,
        tools: AddedTool::all(&target.name, &brought),
        overlaps,
        preferred,
        adopted,
        widened,
        // A project's `follow` line stays as it was written and does nothing.
        follow: follow && !args.project,
        follow_changed: follow != was_followed && !args.project,
    })
}

/// What the source's line says of following once this add is done.
fn follow_after(
    ctx: &Ctx,
    args: &AddArgs,
    target: &index::Target,
    existing: Option<&Source>,
    whole: bool,
) -> Result<bool> {
    if args.follow.is_some() && args.project {
        return Err(Error::new(
            Kind::Usage,
            "only the computer's own roj.toml can follow a source, not a project's",
        )
        .next(format!(
            "{}, without --project",
            follow::command(&args.target, args.git_ref.as_deref())
        )));
    }
    if args.follow == Some(true) && !whole {
        let next = if let Some(partial) = existing.filter(|e| !e.whole()) {
            follow::again(ctx, partial)
        } else {
            format!(
                "{}, with no skill named",
                follow::command(&target.repo, args.git_ref.as_deref())
            )
        };
        return Err(Error::new(
            Kind::Usage,
            format!(
                "following {} needs the whole collection, so that a new skill arrives",
                target.name
            ),
        )
        .next(next));
    }
    // A line left partial by a removal keeps its `follow` but is not followed. Making it whole
    // must not follow it again: that would take its scripts without the person asking.
    Ok(whole
        && args
            .follow
            .unwrap_or_else(|| existing.is_some_and(|e| e.follow && e.whole())))
}

/// What `add` decided without the lock, and what it read to decide it.
struct Planned<'a> {
    scope: &'a Scope,
    target: &'a index::Target,
    all: &'a [Found],
    found: &'a [&'a Found],
    wanted: &'a [String],
    /// The skills the source's line names once this add is done.
    listed: &'a [String],
    existing: Option<&'a Source>,
    locked_commit: Option<String>,
    pinned: steps::Pinned<'a>,
    repo_dir: &'a Path,
    brought: &'a [Brought],
    preferred: &'a [Preferred],
    adopt: Option<&'a adopt::Adopt>,
    follow: bool,
}

/// Takes the lock, reads the registry again and writes the registration, or refuses when
/// what the plan was made from has moved: another command registered, changed or removed
/// the same source meanwhile.
fn write_registration(ctx: &Ctx, p: &Planned<'_>) -> Result<Option<Adopted>> {
    let _registry = ctx.registry_lock()?;
    let mut manifest = Manifest::load(&p.scope.manifest)?;
    let mut lock = Lock::load(&p.scope.lock)?;
    let name = &p.target.name;
    let still = manifest.source(name).as_ref() == p.existing
        && lock
            .entries
            .iter()
            .find(|e| e.source() == name)
            .map(|e| &e.commit)
            == p.locked_commit.as_ref();
    let adopting = p.adopt.map(|a| a.skill.as_str());
    let now: Vec<&str> = steps::pick_fresh(p.all, p.wanted, p.listed, &lock, name, adopting)
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    let planned: Vec<&str> = p.found.iter().map(|f| f.name.as_str()).collect();
    if !still || now != planned {
        return Err(Error::new(
            Kind::Conflict,
            format!("{name} was changed by another roj command while this one ran"),
        )
        .next(format!("roj add {}", p.target.repo)));
    }
    if let Some(a) = p.adopt {
        adopt::check_not_registered(a, p.target, manifest.source(name).as_ref(), &lock)?;
    }
    steps::check_no_stray_copies(ctx, p.scope, p.target, p.pinned.git_ref, p.found, p.adopt)?;
    for pref in p.preferred {
        manifest.put_prefer(&pref.job, &pref.skill)?;
    }
    let (adopted_found, copied): (Vec<&Found>, Vec<&Found>) = p
        .found
        .iter()
        .partition(|f| adopting == Some(f.name.as_str()));
    let mut rollback = ctx.rollback();
    let mut adopted = None;
    let saved = (|| {
        let mut entries =
            steps::install_copies(ctx, p.scope, p.target, &copied, &p.pinned, &mut rollback)?;
        if let (Some(a), Some(f)) = (p.adopt, adopted_found.first()) {
            let (entry, result) =
                adopt::install(ctx, p.scope, p.target, f, a, &p.pinned, &mut rollback)?;
            entries.push(entry);
            adopted = Some(result);
        }
        steps::install_tools(ctx, p.scope, p.repo_dir, name, p.brought, &mut rollback)?;
        let source = Source {
            name: name.clone(),
            repo: p.target.repo.clone(),
            git_ref: p.pinned.git_ref.map(str::to_string),
            skills: p.listed.to_vec(),
            follow: p.follow,
        };
        let tools = tool_lines(p.target, p.pinned.git_ref, p.pinned.commit, p.brought);
        steps::register(&mut manifest, &mut lock, &source, entries, tools)?;
        steps::save(p.scope, &mut lock, &manifest, &mut rollback)
    })();
    if let Err(e) = saved {
        let _ = rollback.undo_all();
        return Err(e);
    }
    rollback.commit();
    Ok(adopted)
}

/// Fetches the source at the commit its lock lines name, else at the pin, else at the ref it follows, else at
/// the repository's default branch. Returns the commit and whether the source is a folder.
fn fetch_source(
    ctx: &Ctx,
    lock: &Lock,
    target: &index::Target,
    git_ref: Option<&str>,
    args: &AddArgs,
    into: &Path,
) -> Result<(String, bool)> {
    let locked = lock.entries.iter().find(|e| e.source() == target.name);
    let rev = match (locked, args.pin.as_deref(), git_ref) {
        (Some(e), _, _) => Rev::Commit(&e.commit),
        (None, Some(c), _) => Rev::Commit(c),
        (None, None, Some(r)) => Rev::Ref(r),
        (None, None, None) => Rev::Default,
    };
    let (url, local) = fetch::address(&target.repo);
    let local = local || target.local;
    let commit = ctx
        .progress
        .fetching(&target.name, || fetch::fetch(&url, rev, into, local))?;
    Ok((commit, local))
}

/// Tools come with a collection registered whole, once: a source that already has tool lines
/// keeps them until `roj update`, and one skill brings none.
fn brought_tools(repo_dir: &Path, whole: bool, lock: &Lock, source: &str) -> Result<Vec<Brought>> {
    if whole && lock.tools_of(source).is_empty() {
        tool::scan(repo_dir)
    } else {
        Ok(Vec::new())
    }
}

/// The tool lines of a collection registered whole, none when it brings no tools.
fn tool_lines(
    target: &index::Target,
    git_ref: Option<&str>,
    commit: &str,
    brought: &[Brought],
) -> Option<Vec<crate::lock::ToolEntry>> {
    (!brought.is_empty())
        .then(|| tool::entries(&target.name, &target.repo, git_ref, commit, brought))
}

fn full_names(source: &str, fresh: &[&Found]) -> Vec<String> {
    fresh
        .iter()
        .map(|f| format!("{source}/{}", f.name))
        .collect()
}

/// The machine's scope, or with `--project` the project's, made if it has no file yet.
pub(crate) fn target_scope(ctx: &Ctx, project: bool) -> Result<Scope> {
    if project {
        ctx.project(true)
            .ok_or_else(|| Error::new(Kind::Usage, "no project folder"))
    } else {
        Ok(ctx.machine())
    }
}

/// The manifest's skills for the source: all when the call names none, else the skills it
/// listed plus the ones asked for. A call that asks about following a registered source leaves
/// its list alone, so ending a follow registers nothing and starting one is refused while partial.
fn skills_list(
    existing: Option<&Source>,
    wanted: &[String],
    asked_follow: Option<bool>,
) -> Vec<String> {
    let mut list = existing.map(|e| e.skills.clone()).unwrap_or_default();
    if wanted.is_empty() && (existing.is_none() || asked_follow.is_none()) {
        return vec!["*".into()];
    }
    if !list.iter().any(|s| s == "*") {
        for w in wanted {
            if !list.contains(w) {
                list.push(w.clone());
            }
        }
    }
    list
}

#[derive(Debug, Serialize)]
pub struct AddResult {
    pub registered: usize,
    pub source: String,
    pub repo: String,
    pub commit: String,
    pub licence: String,
    /// Scripts in the new skills and the scripts the new tools run.
    pub scripts: usize,
    pub size_bytes: u64,
    pub skills: Vec<String>,
    /// The tools the collection brings, stored and not run.
    pub tools: Vec<AddedTool>,
    pub overlaps: Vec<Overlap>,
    /// The `[prefer]` lines this call wrote, from `--prefer` or the person's pick.
    pub preferred: Vec<Preferred>,
    /// The skill `--adopt` registered from the person's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopted: Option<Adopted>,
    /// The source was registered in part before this call and is registered whole now.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub widened: bool,
    /// The source is followed: `roj route --refresh` keeps it current, scripts included.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
    /// This call started or stopped following it.
    #[serde(skip)]
    follow_changed: bool,
}

const WIDENED: &str = "now the whole collection: roj update also brings its new skills";

/// What following means, said wherever it starts.
const FOLLOWING: &str = "followed: roj route --refresh takes its changes, scripts included";
const UNFOLLOWED: &str = "no longer followed: roj update brings its changes";

#[derive(Debug, Serialize)]
pub struct AddedTool {
    pub name: String,
    pub kind: tool::ToolKind,
    pub script: Option<String>,
    pub outside: bool,
}

impl AddedTool {
    fn all(source: &str, brought: &[Brought]) -> Vec<AddedTool> {
        brought
            .iter()
            .map(|b| AddedTool {
                name: format!("{source}/{}", b.def.name),
                kind: b.def.kind(),
                script: b.def.script().map(str::to_string),
                outside: b.def.outside,
            })
            .collect()
    }
}

/// A new skill whose name another registered source also ships: the two can do one job.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Overlap {
    pub skill: String,
    pub also_in: String,
    pub job: String,
    /// The skill a `[prefer]` line names for the job; none until one does.
    pub preferred: Option<String>,
}

impl AddResult {
    /// The answer line for a source that was registered before this call.
    fn already_registered(&self, v: &mut View, at: &str) {
        // A source registered before can still gain tools or `[prefer]` lines in this call.
        let mut done: Vec<String> = Vec::new();
        if !self.tools.is_empty() {
            done.push(format!(
                "stored {} {}",
                self.tools.len(),
                plural(self.tools.len(), "tool", "tools")
            ));
        }
        if !self.preferred.is_empty() {
            done.push(format!(
                "saved {} {}",
                self.preferred.len(),
                plural(self.preferred.len(), "preference", "preferences")
            ));
        }
        if self.widened {
            done.push("now registered whole".to_string());
        }
        if self.follow_changed {
            done.push(
                if self.follow {
                    "now follows it"
                } else {
                    "stopped following it"
                }
                .to_string(),
            );
        }
        if done.is_empty() {
            v.answer(
                Mark::Nothing,
                format!(
                    "{} is already registered at {at}; nothing changed",
                    self.source
                ),
            );
        } else {
            v.answer(
                Mark::Ok,
                format!(
                    "{} is already registered at {at}; {}",
                    self.source,
                    done.join(" and ")
                ),
            );
        }
    }
}

impl Report for AddResult {
    fn view(&self, v: &mut View) {
        let at = short(&self.commit);
        let mut facts: Option<String> = None;
        if self.registered == 0 && self.adopted.is_none() {
            self.already_registered(v, at);
        } else if let Some(a) = &self.adopted {
            v.answer(
                Mark::Ok,
                format!(
                    "Adopted {} from your folder as part of {}",
                    a.skill, self.source
                ),
            );
            facts = Some(format!(
                "recorded as written from {} · {}",
                short(&a.base),
                a.state.name()
            ));
        } else {
            v.answer(
                Mark::Ok,
                format!(
                    "Registered {} {} from {} at {at}",
                    self.registered,
                    plural(self.registered, "skill", "skills"),
                    self.source
                ),
            );
            v.groups(vec![("Skills".into(), self.skills.clone())]);
            facts = Some(skill::trust_words(
                &self.licence,
                self.scripts,
                self.tools.len(),
                self.size_bytes,
            ));
        }
        if !self.tools.is_empty() {
            v.section("Tools stored, not run").table(
                self.tools
                    .iter()
                    .map(|t| {
                        let mut notes = vec![match &t.script {
                            Some(s) => format!("script {s}"),
                            None => t.kind.name().to_string(),
                        }];
                        if t.outside {
                            notes.push("asks first".into());
                        }
                        Row::new(vec![
                            Cell::name(t.name.clone()),
                            Cell::dim(notes.join(", ")),
                        ])
                    })
                    .collect(),
            );
        }
        if !self.overlaps.is_empty() {
            v.section("Skills that can do one job").table(
                self.overlaps
                    .iter()
                    .map(|o| {
                        Row::new(vec![
                            Cell::name(format!("{}/{}", self.source, o.skill)),
                            Cell::dim(format!("also in {}", o.also_in)),
                            Cell::name_noted(
                                o.job.clone(),
                                o.preferred
                                    .as_deref()
                                    .map_or("no pick yet".to_string(), |p| format!("prefers {p}")),
                            ),
                        ])
                    })
                    .collect(),
            );
        }
        if !self.preferred.is_empty() {
            v.section("Preferred").pairs(
                self.preferred
                    .iter()
                    .map(|p| (p.job.as_str(), p.skill.clone()))
                    .collect(),
            );
        }
        if let Some(f) = facts {
            v.context(f);
        }
        if self.widened {
            v.context(WIDENED);
        }
        if self.follow {
            v.context(FOLLOWING);
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!(
                "registered: {} skills  source: {}  repo: {}  commit: {}",
                self.registered,
                self.source,
                self.repo,
                short(&self.commit)
            ),
            skill::trust_line(
                &self.licence,
                self.scripts,
                self.tools.len(),
                self.size_bytes,
            ),
        ];
        if let Some(a) = &self.adopted {
            lines.push(format!(
                "adopted: {}  from: {}  base: {}  state: {}",
                a.skill,
                a.from,
                short(&a.base),
                a.state.name()
            ));
        }
        if !self.tools.is_empty() {
            lines.push(format!("tools[{}]:", self.tools.len()));
            for t in &self.tools {
                lines.push(format!(
                    "  {}  {}{}  outside: {}  not run",
                    t.name,
                    t.kind.name(),
                    t.script
                        .as_ref()
                        .map(|s| format!(" {s}"))
                        .unwrap_or_default(),
                    yes_no(t.outside)
                ));
            }
        }
        if !self.overlaps.is_empty() {
            lines.push(format!("overlaps[{}]:", self.overlaps.len()));
            for o in &self.overlaps {
                lines.push(format!(
                    "  {}/{}  also in {}  job: {}  preferred: {}",
                    self.source,
                    o.skill,
                    o.also_in,
                    o.job,
                    o.preferred.as_deref().unwrap_or("none")
                ));
            }
        }
        if self.widened {
            lines.push(WIDENED.into());
        }
        if self.follow {
            lines.push(FOLLOWING.into());
        } else if self.follow_changed {
            lines.push(UNFOLLOWED.into());
        }
        if !self.preferred.is_empty() {
            lines.push(format!("preferred[{}]:", self.preferred.len()));
            lines.extend(
                self.preferred
                    .iter()
                    .map(|p| format!("  {} = {}", p.job, p.skill)),
            );
        }
        lines
    }

    fn next(&self) -> Option<String> {
        let behind = self
            .adopted
            .as_ref()
            .filter(|a| matches!(a.state, State::Behind | State::EditedBehind));
        Some(
            match (self.overlaps.iter().find(|o| o.preferred.is_none()), behind) {
                (Some(o), _) => format!("roj add --prefer {}={}/{}", o.job, self.source, o.skill),
                (None, Some(a)) => format!("roj update {}", a.skill),
                (None, None) => "roj list".into(),
            },
        )
    }
}

pub(crate) fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// The folder each new skill's working copy is made from: the adopted skill's is the
/// person's folder, so the trust summary counts what is actually installed.
fn copied_from<'a>(fresh: &[&'a Found], adopt: Option<&'a adopt::Adopt>) -> Vec<&'a Path> {
    fresh
        .iter()
        .map(|f| match adopt {
            Some(a) if a.skill == f.name => a.from.as_path(),
            _ => f.dir.as_path(),
        })
        .collect()
}

/// What the person is asked to trust before the skills are registered (PRD REG-8).
struct Trust {
    /// The licences of the new skills and tools; with none new, the repository root's.
    licence: String,
    /// Some new skill or tool has no licence file between its folder and the root.
    unlicensed: bool,
    scripts: usize,
    tools: usize,
    size: u64,
}

impl Trust {
    /// `fresh`: the new skills in the fetched repository, whose folders hold their licences.
    /// `copied`: the folder each new skill's working copy is made from, counted for scripts
    /// and size.
    fn of(
        repo_dir: &Path,
        fresh: &[&Found],
        copied: &[&Path],
        brought: &[Brought],
    ) -> Result<Trust> {
        let mut licences: Vec<String> = fresh
            .iter()
            .map(|f| skill::licence(repo_dir, &f.dir))
            .collect();
        let mut size = 0;
        let mut scripts = 0;
        for dir in copied {
            let (s, c) = skill::size_and_scripts(dir)?;
            size += s;
            scripts += c;
        }
        for b in brought {
            let entry = repo_dir.join(&b.rel);
            licences.push(skill::licence(repo_dir, entry.parent().unwrap_or(repo_dir)));
            for part in std::iter::once(b.rel.as_str()).chain(b.def.script()) {
                size += crate::atomic_file::metadata(repo_dir.join(part))?.len();
            }
            scripts += usize::from(b.def.script().is_some());
        }
        // One source, so the label never needs to name it.
        let pairs: Vec<(&str, &str)> = licences.iter().map(|l| ("", l.as_str())).collect();
        let licence = if pairs.is_empty() {
            skill::licence(repo_dir, repo_dir)
        } else {
            skill::licence_label(&pairs)
        };
        Ok(Trust {
            licence,
            unlicensed: licences.iter().any(|l| l == "none"),
            scripts,
            tools: brought.len(),
            size,
        })
    }

    fn summary(&self) -> String {
        skill::trust_line(&self.licence, self.scripts, self.tools, self.size)
    }

    /// Scripts, or anything new with no licence, need the person's yes: `--yes`, or a yes on
    /// the terminal.
    fn confirm(&self, source: &str, yes: bool, ask: &mut dyn Ask) -> Result<()> {
        if (self.scripts == 0 && !self.unlicensed)
            || yes
            || ask.confirm(&self.summary(), &format!("Register {source} anyway?"))
        {
            return Ok(());
        }
        Err(Error::new(
            Kind::Refused,
            format!("{source} needs your yes ({})", self.summary()),
        )
        .next("run it again with --yes after reading the scripts"))
    }
}

/// Skills of the new source whose name another registered source also ships.
fn overlaps(ctx: &Ctx, source: &str, fresh: &[&Found]) -> Result<Vec<Overlap>> {
    let mut out = Vec::new();
    for scope in ctx.scopes() {
        for info in skills_in(ctx, &scope)? {
            if info.source != source && fresh.iter().any(|f| f.name == info.skill) {
                out.push(Overlap {
                    skill: info.skill.clone(),
                    also_in: info.name.clone(),
                    job: info.skill.clone(),
                    preferred: None,
                });
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    //! Intent: a bug found running a plain `roj starter` on a terminal: its three trust
    //! questions showed only the summary, so a person could not tell which collection each
    //! one was about. Layer: unit, because the end-to-end tests cannot drive a terminal; the
    //! answer here is scripted.
    use super::Trust;
    use crate::ask::Ask;

    /// Says no to every question and keeps each question it was asked.
    struct Refuses {
        questions: Vec<String>,
    }

    impl Ask for Refuses {
        fn confirm(&mut self, _summary: &str, question: &str) -> bool {
            self.questions.push(question.to_string());
            false
        }
        fn choose(&mut self, _question: &str, _options: &[String]) -> Option<usize> {
            None
        }
    }

    /// Fixture: kun's summary at the starter pack's commit: no licence, no scripts, 2 KiB.
    #[test]
    fn the_trust_question_names_the_collection_it_is_about() {
        let trust = Trust {
            licence: "none".into(),
            unlicensed: true,
            scripts: 0,
            tools: 0,
            size: 2048,
        };
        let mut ask = Refuses {
            questions: Vec::new(),
        };
        assert!(trust.confirm("kun", false, &mut ask).is_err());
        assert_eq!(ask.questions, ["Register kun anyway?"]);
    }

    /// Source: the review's finding that "nothing changed" must be true: a source registered
    /// before whose tools are stored by this call answers with what it stored.
    #[test]
    fn a_registered_source_that_stores_a_tool_says_so_and_not_nothing_changed() {
        let result = super::AddResult {
            registered: 0,
            source: "pack".into(),
            repo: "/src/pack".into(),
            commit: "522986dabe61efd8bee711a6ffe30df679cf6195".into(),
            licence: "none".into(),
            scripts: 1,
            size_bytes: 1024,
            skills: Vec::new(),
            tools: vec![super::AddedTool {
                name: "pack/pr-checks".into(),
                kind: crate::tool::ToolKind::Script,
                script: Some("tools/pr-checks.sh".into()),
                outside: false,
            }],
            overlaps: Vec::new(),
            preferred: Vec::new(),
            adopted: None,
            widened: false,
            follow: false,
            follow_changed: false,
        };
        let out = crate::output::Output::of(&result).unwrap();
        let text = crate::view::plain(&out.text_lines(80));
        assert_eq!(
            text.lines().next().unwrap(),
            "\u{2713} pack is already registered at 522986d; stored 1 tool"
        );
        assert!(
            text.contains("Tools stored, not run\n  pack/pr-checks  script tools/pr-checks.sh\n"),
            "{text}"
        );
    }

    /// Intent: the tech spec's `roj add` refusal, "licence is `none` and the source is not
    /// `--yes`", per skill since PRD piece 15: an add of skills with no scripts asks for a yes
    /// exactly when one of them has no licence file between its folder and the root. A bounded
    /// check: two skills, every placement of no file, an MIT file or an Apache file in each
    /// skill's folder and at the root.
    #[test]
    fn a_yes_is_asked_exactly_when_a_new_skill_has_no_licence() {
        const MIT: &str = "MIT License\n\nCopyright (c) 2026 Test\n";
        const APACHE: &str = "\n                                 Apache License\n                           Version 2.0, January 2004\n";
        let kinds = [None, Some(MIT), Some(APACHE)];
        for root in kinds {
            for first in kinds {
                for second in kinds {
                    let dir = tempfile::tempdir().unwrap();
                    let repo = dir.path().to_path_buf();
                    if let Some(text) = root {
                        crate::atomic_file::write(repo.join("LICENSE"), text).unwrap();
                    }
                    let mut found = Vec::new();
                    for (name, own) in [("grill-me", first), ("handoff", second)] {
                        let rel = format!("skills/{name}");
                        let skill = repo.join(&rel);
                        crate::atomic_file::create_dir_all(&skill).unwrap();
                        crate::atomic_file::write(skill.join("SKILL.md"), "---\nname: x\n---\n")
                            .unwrap();
                        if let Some(text) = own {
                            crate::atomic_file::write(skill.join("LICENSE.txt"), text).unwrap();
                        }
                        found.push(crate::skill::Found {
                            name: name.into(),
                            rel,
                            dir: skill,
                        });
                    }
                    let fresh: Vec<&crate::skill::Found> = found.iter().collect();
                    let dirs: Vec<&std::path::Path> =
                        found.iter().map(|f| f.dir.as_path()).collect();
                    let trust = Trust::of(&repo, &fresh, &dirs, &[]).unwrap();
                    let mut ask = Refuses {
                        questions: Vec::new(),
                    };
                    let refused = trust.confirm("pack", false, &mut ask).is_err();
                    let want = first.or(root).is_none() || second.or(root).is_none();
                    let case = format!("root {root:?}, first {first:?}, second {second:?}");
                    assert_eq!(ask.questions.len(), usize::from(want), "{case}");
                    assert_eq!(refused, want, "{case}");
                }
            }
        }
    }
}
