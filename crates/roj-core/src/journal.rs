//! The journal: one JSON line each time skills or tools are chosen, per profile
//! (tech spec, chapter 2 and chapter 5; ADR-0022).
//!
//! Every line is a full snapshot of its run, so a reader keeps the line with the highest
//! `seq` of each run id. Lines only gain, and `forget` removes whole lines.

use crate::atomic_file;
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::forgotten::{self, Rule};
use crate::lookup::Verdict;
use crate::paths::display;
use crate::profile::{Memory, StoreKind};
use crate::registry::Ctx;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolUse {
    pub name: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Line {
    pub id: String,
    pub seq: u64,
    pub t: String,
    pub project: String,
    pub host: String,
    pub profile: String,
    pub kind: String,
    pub need: String,
    pub playbook: Option<String>,
    pub mode: String,
    pub skills: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ToolUse>,
    /// `started` while the run is open, then `done`, `partial` or `dropped`.
    pub outcome: String,
    /// How the search for a known fix ended; one word, never what the wiki said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup: Option<Verdict>,
    /// Whether a page of the person's own wiki fitted; one word, never which page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wiki: Option<Verdict>,
    /// The words given to `roj done --note`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A run: its latest snapshot, and when it began.
#[derive(Debug, Clone)]
pub(crate) struct Run {
    pub latest: Line,
    /// The time of the run's first line.
    pub started: String,
}

#[derive(Debug, Default)]
pub(crate) struct Read {
    /// Oldest first.
    pub runs: Vec<Run>,
    /// `file:line` of each line that is not a journal line; they are skipped, never removed.
    pub bad: Vec<String>,
}

pub(crate) struct Journal {
    pub memory: Memory,
    /// The file this machine appends to.
    own: PathBuf,
    /// Every file a reader unions: the machine's own, and in a sync clone each machine's shard.
    readable: Vec<PathBuf>,
    locks: PathBuf,
    /// A project store also keeps a `.gitattributes` beside its file.
    project_dir: Option<PathBuf>,
    /// The forget rules this reader honours, from every computer's rule file.
    rules: Vec<Rule>,
    /// Where this machine records a forget; none for a local store, which edits its file.
    own_rules: Option<PathBuf>,
}

impl Journal {
    pub(crate) fn open(ctx: &Ctx, memory: &Memory) -> Result<Journal> {
        let data = &ctx.dirs.data;
        let (own, readable, project_dir, rule_files, own_rules) = match memory.kind {
            StoreKind::Local => {
                let own = data
                    .join("journal")
                    .join(format!("{}.jsonl", memory.profile));
                (own.clone(), vec![own], None, Vec::new(), None)
            }
            StoreKind::Sync => {
                let clone = sync_dir(ctx, &memory.profile);
                let dir = clone.join("journal");
                let machine = machine_id(ctx)?;
                let own = dir.join(format!("{machine}.jsonl"));
                let mut files = shards(&dir)?;
                if !files.contains(&own) {
                    files.push(own.clone());
                }
                let rules = shards(&clone.join(FORGET_DIR))?;
                let mine = clone.join(FORGET_DIR).join(format!("{machine}.jsonl"));
                (own, files, None, rules, Some(mine))
            }
            StoreKind::Project => {
                let root = ctx.project_root();
                let dir = root.join(".roj");
                let own = dir.join("journal.jsonl");
                let rules = dir.join(PROJECT_RULES);
                (
                    own.clone(),
                    vec![own],
                    Some(dir),
                    vec![rules.clone()],
                    Some(rules),
                )
            }
        };
        Ok(Journal {
            memory: memory.clone(),
            own,
            readable,
            locks: data.join("locks"),
            project_dir,
            rules: forgotten::read_rules(&rule_files),
            own_rules,
        })
    }

    pub(crate) fn own_path(&self) -> &Path {
        &self.own
    }

    /// Every run of this profile, each at its latest snapshot.
    pub(crate) fn read(&self) -> Result<Read> {
        self.read_files(true)
    }

    /// `read` for a caller that already holds this machine's lock: asking for the shared
    /// lock of the same file from the same process would wait forever.
    pub(crate) fn read_locked(&self) -> Result<Read> {
        self.read_files(false)
    }

    fn read_files(&self, take_locks: bool) -> Result<Read> {
        let mut lines: Vec<Line> = Vec::new();
        let mut bad = Vec::new();
        for file in &self.readable {
            let _guard = if take_locks {
                Some(self.lock(file, false)?)
            } else {
                None
            };
            let Some(text) = atomic_file::read_to_string_if_exists(file)? else {
                continue;
            };
            for (n, raw) in text.lines().enumerate() {
                if raw.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Line>(raw) {
                    Ok(line) if line.profile == self.memory.profile => lines.push(line),
                    Ok(_) => {}
                    Err(_) => bad.push(format!("{}:{}", display(file), n + 1)),
                }
            }
        }
        let mut runs = runs_of(lines);
        runs.retain(|r| !forgotten::any_covers(&self.rules, &self.memory.profile, &r.latest));
        Ok(Read { runs, bad })
    }

    /// Appends the next snapshot of a run, or the first line of a new one, under this file's
    /// lock. Finding the latest snapshot and writing the next `seq` happen under the same
    /// lock, so two writers never take the same `seq`.
    pub(crate) fn append(
        &self,
        run: Option<&str>,
        build: impl FnOnce(Option<&Line>) -> Result<Line>,
    ) -> Result<Line> {
        let _guard = self.lock(&self.own, true)?;
        let previous = match run {
            Some(id) => self.latest_in_own(id)?,
            None => None,
        };
        let line = build(previous.as_ref())?;
        if run.is_some() && forgotten::any_covers(&self.rules, &self.memory.profile, &line) {
            return Err(Error::new(
                Kind::Refused,
                format!("run {} was forgotten, so it cannot continue", line.id),
            )
            .next("roj load <skill> starts a new run"));
        }
        let mut bytes = Vec::new();
        // A crash in the middle of a line leaves no newline; the next line then starts on its own.
        if ends_without_newline(&self.own) {
            bytes.push(b'\n');
        }
        let json = serde_json::to_string(&line).map_err(|e| {
            Error::new(
                Kind::Internal,
                format!("cannot write the journal line: {e}"),
            )
        })?;
        bytes.extend_from_slice(json.as_bytes());
        bytes.push(b'\n');
        if let Some(parent) = self.own.parent() {
            atomic_file::create_dir_all(parent)?;
        }
        if let Some(dir) = &self.project_dir {
            ensure_gitattributes(dir)?;
        }
        atomic_file::append(&self.own, &bytes)?;
        Ok(line)
    }

    /// Whether this machine's own file has a line for the run, the file `append` continues.
    pub(crate) fn has_own_run(&self, id: &str) -> Result<bool> {
        Ok(self.latest_in_own(id)?.is_some())
    }

    /// Records how a run's search for a known fix ended, on the run's line or, for a run that
    /// has none yet, on `first`. The same verdict again writes nothing, so a step command that
    /// was cut short between the ledger and the journal can be given again.
    pub(crate) fn record_lookup(&self, first: Line, verdict: Verdict) -> Result<()> {
        let id = first.id.clone();
        if self
            .latest_in_own(&id)?
            .is_some_and(|l| l.lookup == Some(verdict))
        {
            return Ok(());
        }
        self.append(Some(&id), |previous| {
            let mut line = previous.map_or(first, |prev| Line {
                seq: prev.seq + 1,
                t: clock::now(),
                ..prev.clone()
            });
            line.lookup = Some(verdict);
            Ok(line)
        })?;
        Ok(())
    }

    /// The newest snapshot of `id` in this machine's own file.
    fn latest_in_own(&self, id: &str) -> Result<Option<Line>> {
        let Some(text) = atomic_file::read_to_string_if_exists(&self.own)? else {
            return Ok(None);
        };
        Ok(text
            .lines()
            .filter_map(|l| serde_json::from_str::<Line>(l).ok())
            .filter(|l| l.id == id && l.profile == self.memory.profile)
            .max_by_key(|l| l.seq))
    }

    /// Keeps the lines `keep` says yes to, in the file at `path`, and returns how many were
    /// removed. Whole lines only; a line that is not a journal line is never removed. The
    /// caller holds the lock.
    pub(crate) fn rewrite_locked(
        &self,
        path: &Path,
        drop_run: &dyn Fn(&str) -> bool,
    ) -> Result<usize> {
        let Some(text) = atomic_file::read_to_string_if_exists(path)? else {
            return Ok(0);
        };
        let mut kept = String::new();
        let mut removed = 0;
        for raw in text.lines() {
            let hit = serde_json::from_str::<Line>(raw)
                .is_ok_and(|l| l.profile == self.memory.profile && drop_run(&l.id));
            if hit {
                removed += 1;
            } else {
                kept.push_str(raw);
                kept.push('\n');
            }
        }
        if removed > 0 {
            atomic_file::write_atomic(path, &kept)?;
        }
        Ok(removed)
    }

    /// Records a forget in a project store, so a merge that brings the lines back leaves them
    /// hidden. A local store has no other reader, so it records nothing.
    pub(crate) fn record_forget(&self, rule: &Rule) -> Result<()> {
        if let (Some(dir), Some(file)) = (&self.project_dir, &self.own_rules) {
            ensure_gitattributes(dir)?;
            forgotten::append(file, rule)?;
        }
        Ok(())
    }

    pub(crate) fn readable(&self) -> &[PathBuf] {
        &self.readable
    }

    /// Takes the lock of one journal file. A separate lock file in the data folder, so the
    /// journal itself can be read and replaced by other programs (Git, an editor) while
    /// Windows holds the lock.
    pub(crate) fn lock(&self, file: &Path, exclusive: bool) -> Result<File> {
        atomic_file::create_dir_all(&self.locks)?;
        let key = crate::skill::hex(&Sha256::digest(display(file).as_bytes())[..8]);
        let path = self.locks.join(format!("{key}.lock"));
        let handle = atomic_file::open_lock_file(&path)?;
        let locked = if exclusive {
            handle.lock()
        } else {
            handle.lock_shared()
        };
        locked.map_err(|e| Error::io(format!("lock {}", display(&path)), &e))?;
        Ok(handle)
    }
}

/// Every run's latest snapshot: the highest `seq` of each id, oldest run first.
fn runs_of(lines: Vec<Line>) -> Vec<Run> {
    // `first` is the lowest `seq` seen, whose time is when the run began.
    let mut by_id: BTreeMap<String, (Run, u64)> = BTreeMap::new();
    for line in lines {
        match by_id.get_mut(&line.id) {
            None => {
                let first = line.seq;
                by_id.insert(
                    line.id.clone(),
                    (
                        Run {
                            started: line.t.clone(),
                            latest: line,
                        },
                        first,
                    ),
                );
            }
            Some((run, first)) => {
                if line.seq < *first {
                    *first = line.seq;
                    run.started.clone_from(&line.t);
                }
                if line.seq > run.latest.seq {
                    run.latest = line;
                }
            }
        }
    }
    let mut runs: Vec<Run> = by_id.into_values().map(|(run, _)| run).collect();
    runs.sort_by(|a, b| {
        clock::parse(&a.started)
            .cmp(&clock::parse(&b.started))
            .then_with(|| a.latest.id.cmp(&b.latest.id))
    });
    runs
}

fn ends_without_newline(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|b| b.last().is_some_and(|c| *c != b'\n'))
}

/// The folder of a sync clone that holds each machine's forget rules.
pub(crate) const FORGET_DIR: &str = "forget";
/// A project store's forget rules, beside its journal.
const PROJECT_RULES: &str = "forget.jsonl";

/// `.roj/.gitattributes` makes Git keep both sides when two branches each appended lines. The
/// rules file merges the same way: a rule only ever gains lines.
fn ensure_gitattributes(dir: &Path) -> Result<()> {
    let file = dir.join(".gitattributes");
    let text = atomic_file::read_to_string_if_exists(&file)?.unwrap_or_default();
    let wants = ["journal.jsonl merge=union", "forget.jsonl merge=union"];
    let missing: Vec<&str> = wants
        .into_iter()
        .filter(|w| !text.lines().any(|l| l.trim() == *w))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    atomic_file::create_dir_all(dir)?;
    let mut out = text;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for want in missing {
        out.push_str(want);
        out.push('\n');
    }
    atomic_file::write_atomic(&file, &out)
}

/// The clone of a profile's private repository.
pub(crate) fn sync_dir(ctx: &Ctx, profile: &str) -> PathBuf {
    ctx.dirs.data.join("sync").join(profile)
}

/// The `*.jsonl` shards in a sync clone's `journal` folder, sorted.
pub(crate) fn shards(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = atomic_file::read_dir(dir)?
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    files.sort();
    Ok(files)
}

/// A random id of this machine, made on first use. Each machine appends only to the shard
/// named by its id, so Git never has to merge ordinary writes.
pub(crate) fn machine_id(ctx: &Ctx) -> Result<String> {
    let file = ctx.dirs.data.join("machine-id");
    // An empty file, such as a power cut can leave, names no machine.
    let read = || -> Result<Option<String>> {
        let text = atomic_file::read_to_string_if_exists(&file)?;
        Ok(text
            .map(|t| t.trim().to_string())
            .filter(|id| !id.is_empty()))
    };
    if let Some(id) = read()? {
        return Ok(id);
    }
    atomic_file::create_dir_all(&ctx.dirs.data)?;
    // Held so that two first writers end up with one id.
    let lock_path = ctx.dirs.data.join("machine-id.lock");
    let lock = atomic_file::open_lock_file(&lock_path)?;
    lock.lock()
        .map_err(|e| Error::io(display(&lock_path), &e))?;
    if let Some(id) = read()? {
        return Ok(id);
    }
    let id = format!("{:016x}{:016x}", clock::random_u64(), clock::random_u64());
    atomic_file::write_atomic(&file, &id)?;
    Ok(id)
}

/// The project of a run from a host that has no project folder, such as a chat.
const NO_PROJECT: &str = "no-project";

/// How the journal names the project: `owner/repo` from the repository's `origin`, else
/// the folder's name, else `NO_PROJECT` where the folder is not the person's choice.
pub(crate) fn project_id(ctx: &Ctx) -> String {
    if !ctx.folder_names_project && !ctx.has_project_root() {
        return NO_PROJECT.into();
    }
    let root = ctx.project_root();
    if let Some(url) = origin_url(&root)
        && let Some(id) = owner_repo(&url)
    {
        return id;
    }
    root.file_name()
        .map_or_else(|| display(&root), |n| n.to_string_lossy().into_owned())
}

fn origin_url(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["config", "--get", "remote.origin.url"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|u| !u.is_empty())
}

/// `https://github.com/acme/web.git` and `git@github.com:acme/web.git` both give `acme/web`.
fn owner_repo(url: &str) -> Option<String> {
    let trimmed = url.trim_end_matches('/').trim_end_matches(".git");
    let tail = trimmed.rsplit([':', '/']).take(2).collect::<Vec<_>>();
    match tail.as_slice() {
        [repo, owner] if !repo.is_empty() && !owner.is_empty() && !owner.contains('@') => {
            Some(format!("{owner}/{repo}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    //! Intent: the journal names a project `owner/repo` as the spec's example lines do
    //! (tech spec, the journal), and a run's snapshots collapse to the highest `seq`.
    use super::*;

    #[test]
    fn owner_repo_reads_https_and_ssh_addresses() {
        assert_eq!(
            owner_repo("https://github.com/acme/web.git"),
            Some("acme/web".into())
        );
        assert_eq!(
            owner_repo("git@github.com:acme/web.git"),
            Some("acme/web".into())
        );
        assert_eq!(owner_repo("/srv/git/web"), Some("git/web".into()));
        assert_eq!(owner_repo("web"), None);
    }

    fn line(id: &str, seq: u64, t: &str, outcome: &str) -> Line {
        Line {
            id: id.into(),
            seq,
            t: t.into(),
            project: "acme/web".into(),
            host: "claude-code".into(),
            profile: "work".into(),
            kind: "bug".into(),
            need: "n".into(),
            playbook: None,
            mode: "direct".into(),
            skills: vec![],
            tools: vec![],
            outcome: outcome.into(),
            lookup: None,
            wiki: None,
            note: None,
        }
    }

    #[test]
    fn a_run_is_its_highest_seq_whatever_the_file_order() {
        let runs = runs_of(vec![
            line("A", 2, "2026-12-01T10:05:00Z", "done"),
            line("A", 1, "2026-12-01T10:00:00Z", "started"),
            line("B", 1, "2026-11-01T10:00:00Z", "started"),
        ]);
        let ids: Vec<&str> = runs.iter().map(|r| r.latest.id.as_str()).collect();
        assert_eq!(ids, ["B", "A"]);
        assert_eq!(runs[1].latest.outcome, "done");
        assert_eq!(runs[1].started, "2026-12-01T10:00:00Z");
    }
}
