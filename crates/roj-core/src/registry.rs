//! What is registered in a scope, with each skill's derived state.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::index;
use crate::lock::Lock;
use crate::manifest::Manifest;
use crate::paths::{Dirs, Scope, ScopeKind, find_project_root};
use crate::skill;
use crate::state::{Facts, LockFact, ManifestFact, State, WorkFact, derive};
use crate::store::Store;
use std::path::PathBuf;

/// Where commands run: the folders on this machine and the project, if any.
pub struct Ctx {
    pub(crate) dirs: Dirs,
    pub(crate) cwd: PathBuf,
    pub(crate) root_override: Option<PathBuf>,
    /// `--profile` or `ROJ_PROFILE`: the profile this command runs as, whatever the files say.
    pub(crate) profile_override: Option<String>,
    /// Whether a current folder with no project root above it still names the project. Not under
    /// `roj mcp`: there the host picked the folder, not the person.
    pub(crate) folder_names_project: bool,
    /// Where fetches are named while they run; silent unless the program sets a hook.
    pub(crate) progress: crate::progress::FetchProgress,
}

impl Ctx {
    /// Also deletes the folders of skills tried more than a day ago (`roj try`).
    pub fn new(root_override: Option<PathBuf>, profile_override: Option<String>) -> Result<Ctx> {
        let dirs = Dirs::discover()?;
        crate::registry_lock::recover_if_needed(&dirs)?;
        crate::commands::r#try::sweep(&dirs);
        Ok(Ctx {
            dirs,
            cwd: std::env::current_dir().map_err(|e| Error::io("the current folder", &e))?,
            root_override,
            profile_override: profile_override.filter(|p| !p.is_empty()),
            folder_names_project: true,
            progress: crate::progress::FetchProgress::default(),
        })
    }

    /// Sends the names of this command's fetches to `hook`, for the program to show.
    #[must_use]
    pub fn with_progress(mut self, hook: Box<dyn crate::progress::Progress>) -> Ctx {
        self.progress = crate::progress::FetchProgress::with_hook(hook);
        self
    }

    /// Held while a command writes, after it has read the registry again and checked that what it planned from is unchanged.
    pub(crate) fn registry_lock(&self) -> Result<crate::registry_lock::RegistryLock> {
        crate::registry_lock::acquire(&self.dirs)
    }

    /// `registry_lock`, giving up after `wait`, for a command that must not hang on another.
    pub(crate) fn registry_lock_within(
        &self,
        wait: std::time::Duration,
    ) -> Result<crate::registry_lock::RegistryLock> {
        crate::registry_lock::acquire_within(&self.dirs, wait)
    }

    /// Where this command writes down its steps so a kill can be rolled back.
    pub(crate) fn rollback(&self) -> atomic_file::Rollback {
        atomic_file::Rollback::begin(crate::registry_lock::intent_file(&self.dirs))
    }

    pub(crate) fn store(&self) -> Store {
        Store::new(&self.dirs)
    }

    pub(crate) fn machine(&self) -> Scope {
        Scope::machine(&self.dirs)
    }

    /// The project scope, if the project has a root. `create` allows a folder with no
    /// `roj.toml` yet (for `add --project`).
    pub(crate) fn project(&self, create: bool) -> Option<Scope> {
        let root = match &self.root_override {
            Some(r) => r.clone(),
            None => find_project_root(&self.cwd).or_else(|| create.then(|| self.cwd.clone()))?,
        };
        // Canonical, so `--root ..`, a symbolic link or another drive-letter case gives the same scope id.
        let root = atomic_file::canonicalize(&root)
            .or_else(|_| std::path::absolute(&root))
            .unwrap_or(root);
        let scope = Scope::project(&root);
        (create || scope.manifest.is_file() || scope.lock.is_file()).then_some(scope)
    }

    /// The project's root folder: `--root`, else the nearest ancestor with `roj.toml` or
    /// `.git`, else the current folder.
    pub(crate) fn project_root(&self) -> PathBuf {
        let root = match &self.root_override {
            Some(r) => r.clone(),
            None => find_project_root(&self.cwd).unwrap_or_else(|| self.cwd.clone()),
        };
        atomic_file::canonicalize(&root)
            .or_else(|_| std::path::absolute(&root))
            .unwrap_or(root)
    }

    /// Whether a project folder was named or found, as opposed to falling back on the
    /// current folder.
    pub(crate) fn has_project_root(&self) -> bool {
        self.root_override.is_some() || find_project_root(&self.cwd).is_some()
    }

    pub(crate) fn scopes(&self) -> Vec<Scope> {
        let mut scopes = Vec::new();
        if let Some(p) = self.project(false) {
            scopes.push(p);
        }
        scopes.push(self.machine());
        scopes
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SkillInfo {
    pub name: String,
    pub source: String,
    pub skill: String,
    pub scope: ScopeKind,
    pub repo: String,
    pub commit: Option<String>,
    pub state: State,
    /// The working copy differs from the stored copy of the version it was written from,
    /// whatever the state shows first: a drifted copy can be edited too.
    pub edited: bool,
    pub description: String,
    /// The short names the skill declares, when it is one of Roj's own collection (ADR-0045).
    pub short_names: Vec<String>,
    pub work_dir: PathBuf,
}

pub(crate) fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

pub(crate) fn skills_in(ctx: &Ctx, scope: &Scope) -> Result<Vec<SkillInfo>> {
    let manifest = Manifest::load(&scope.manifest)?;
    let lock = Lock::load(&scope.lock)?;
    let store = ctx.store();
    let sources = manifest.sources();

    let mut names: Vec<String> = lock.entries.iter().map(|e| e.name.clone()).collect();
    names.extend(store.working_copies(&scope.id));
    for s in &sources {
        names.extend(
            s.skills
                .iter()
                .filter(|k| *k != "*")
                .map(|k| format!("{}/{k}", s.name)),
        );
    }
    names.sort();
    names.dedup();

    let mut out = Vec::new();
    for name in names {
        let Some((source, skill_name)) = name.split_once('/') else {
            continue;
        };
        let covering = sources
            .iter()
            .find(|s| s.name == source && s.covers(skill_name));
        let entry = lock.find(&name);
        let work_dir = store.work(&scope.id, source, skill_name);
        let work = if work_dir.is_dir() {
            let meta = store.meta(&scope.id, source, skill_name);
            let current_hash = skill::hash_dir(&work_dir)?;
            Some(match meta {
                Some(m) => WorkFact {
                    edited: current_hash != m.hash,
                    from_commit: m.commit,
                },
                None => WorkFact {
                    from_commit: String::new(),
                    edited: true,
                },
            })
        } else {
            None
        };
        let edited = work.as_ref().is_some_and(|w| w.edited);
        // A copy written from another commit than the lock's may come from another repository:
        // a project's roj.lock changes with a pull, and the copy only with an update.
        let own = entry.is_some_and(|e| {
            index::is_own(&e.repo) && work.as_ref().is_some_and(|w| w.from_commit == e.commit)
        });
        let facts = Facts {
            manifest: covering.map(|s| ManifestFact {
                repo: s.repo.clone(),
                git_ref: s.git_ref.clone(),
            }),
            lock: entry.map(|e| LockFact {
                repo: e.repo.clone(),
                git_ref: e.git_ref.clone(),
                commit: e.commit.clone(),
            }),
            work,
            conflicted: false,
        };
        let Some(state) = derive(&facts) else {
            continue;
        };
        out.push(SkillInfo {
            name: name.clone(),
            source: source.into(),
            skill: skill_name.into(),
            scope: scope.kind,
            repo: entry
                .map(|e| e.repo.clone())
                .or_else(|| covering.map(|s| s.repo.clone()))
                .unwrap_or_default(),
            commit: entry.map(|e| e.commit.clone()),
            state,
            edited,
            description: if work_dir.is_dir() {
                skill::description(&work_dir)
            } else {
                String::new()
            },
            short_names: if own {
                skill::declared_names(&work_dir)
            } else {
                Vec::new()
            },
            work_dir,
        });
    }
    Ok(out)
}

/// Whether any lock line in any scope, or a working copy in another scope, still names
/// this untouched copy. `kept` is the scope's lock as it will be saved.
pub(crate) fn pristine_in_use(
    ctx: &Ctx,
    skip: &Scope,
    kept: &Lock,
    source: &str,
    skill: &str,
    commit: &str,
) -> bool {
    let name = format!("{source}/{skill}");
    let names = |l: &Lock| {
        l.entries
            .iter()
            .any(|e| e.name == name && e.commit == commit)
    };
    names(kept)
        || ctx.store().used_outside(&skip.id, source, skill, commit)
        || ctx
            .scopes()
            .iter()
            .filter(|s| s.id != skip.id)
            .any(|s| Lock::load(&s.lock).is_ok_and(|l| names(&l)))
}

/// Finds one skill by `source/skill` in the scopes a command may touch.
pub(crate) fn find<'a>(
    all: &'a [(Scope, Vec<SkillInfo>)],
    name: &str,
    only: Option<ScopeKind>,
) -> Result<(&'a Scope, &'a SkillInfo)> {
    let hits: Vec<_> = all
        .iter()
        .filter(|(s, _)| only.is_none_or(|k| k == s.kind))
        .flat_map(|(s, infos)| infos.iter().filter(|i| i.name == name).map(move |i| (s, i)))
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(Error::new(Kind::NotFound, format!("{name} is not registered")).next("roj list")),
        _ => Err(Error::new(
            Kind::Usage,
            format!("{name} is registered in the machine and the project"),
        )
        .next("add --scope machine or --scope project")),
    }
}
