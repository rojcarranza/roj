//! `roj sync`: a profile's journal in a private Git repository (tech spec, chapter 5;
//! ADR-0015). It uses the installed Git and the machine's own sign-in and stores no token.
//!
//! Each machine appends only to its own shard, `journal/<machine-id>.jsonl`, so ordinary
//! writes never conflict, and a reader unions every shard and keeps each run's highest `seq`.

use crate::atomic_file;
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Raw, git_raw};
use crate::forgotten;
use crate::journal::{self, Journal};
use crate::paths::display;
use crate::profile::{Memory, StoreKind};
use crate::registry::Ctx;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The branch every machine pushes. A private memory repository is made for Roj alone.
const BRANCH: &str = "main";

#[derive(Debug, Serialize)]
pub(crate) struct Outcome {
    /// Lines other machines wrote that this machine now has.
    pub pulled: usize,
    /// How many other machines' shards the clone holds.
    pub from_machines: usize,
    /// Lines of this machine's shard that went to the repository.
    pub pushed: usize,
    /// Why nothing was synced, when the remote could not be reached.
    pub skipped: Option<String>,
}

/// What the address in `remote` means: `github.com/<you>/<repo>` and `owner/repo` are GitHub,
/// a folder or another address is handed to Git as it is.
pub(crate) fn remote_url(remote: &str) -> String {
    if let Some(path) = remote
        .strip_prefix("github.com/")
        .filter(|_| !remote.contains("://"))
    {
        return format!("https://github.com/{}", with_git_suffix(path));
    }
    fetch::address(remote).0
}

fn with_git_suffix(path: &str) -> String {
    if std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("git"))
    {
        path.to_string()
    } else {
        format!("{path}.git")
    }
}

fn remote_of(mem: &Memory) -> Result<String> {
    mem.remote.clone().ok_or_else(|| {
        Error::new(
            Kind::State,
            format!(
                "profile {} syncs but names no remote repository",
                mem.profile
            ),
        )
        .next(format!(
            "roj setup --profile {} --memory sync --remote github.com/<you>/roj-memory",
            mem.profile
        ))
    })
}

/// Turns what Git said into one of Roj's failures.
fn classify(remote: &str, stderr: &str) -> Error {
    let lower = stderr.to_lowercase();
    let line = stderr
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("fatal:") || l.starts_with("error:") || l.starts_with("remote:"))
        .or_else(|| stderr.lines().rev().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("git failed");
    let auth = [
        "authentication failed",
        "could not read username",
        "terminal prompts disabled",
        "permission denied",
        "error: 403",
        "error: 401",
        "returned error: 40",
    ];
    if auth.iter().any(|m| lower.contains(m)) {
        return Error::new(Kind::Git, format!("not signed in or not allowed: {line}"))
            .next("sign in to Git on this machine (for GitHub: gh auth login), then roj sync");
    }
    if lower.contains("repository not found")
        || lower.contains("does not appear to be a git repository")
        || lower.contains("does not exist")
    {
        return Error::new(
            Kind::NotFound,
            format!("the memory repository {remote} does not exist, or you cannot see it"),
        )
        .next("create the private repository first, then roj sync");
    }
    if fetch::is_network_failure(stderr) {
        return Error::new(Kind::Network, format!("cannot reach the remote: {line}"));
    }
    Error::new(Kind::Git, line.to_string())
}

struct Repo {
    remote: String,
    dir: PathBuf,
    /// This machine's shard, relative to the clone.
    shard: String,
    /// This machine's forget rules, relative to the clone.
    rules: String,
    profile: String,
}

impl Repo {
    fn open(ctx: &Ctx, mem: &Memory) -> Result<Repo> {
        let remote = remote_of(mem)?;
        let dir = journal::sync_dir(ctx, &mem.profile);
        atomic_file::create_dir_all(&dir)?;
        let machine = journal::machine_id(ctx)?;
        Ok(Repo {
            remote,
            dir,
            shard: format!("journal/{machine}.jsonl"),
            rules: format!("{}/{machine}.jsonl", journal::FORGET_DIR),
            profile: mem.profile.clone(),
        })
    }

    fn git(&self, args: &[&str]) -> Result<Raw> {
        git_raw(&self.dir, args)
    }

    /// Git that must succeed; a failure is classified.
    fn must(&self, args: &[&str]) -> Result<String> {
        let raw = self.git(args)?;
        if raw.ok {
            Ok(raw.out)
        } else {
            Err(classify(&self.remote, &raw.err))
        }
    }

    /// The clone is made in place so shards written before the first sync are kept.
    fn init(&self) -> Result<()> {
        let url = remote_url(&self.remote);
        if !self.dir.join(".git").exists() {
            self.must(&["init", "-q"])?;
            self.must(&["symbolic-ref", "HEAD", &format!("refs/heads/{BRANCH}")])?;
        }
        if self.git(&["remote", "get-url", "origin"])?.ok {
            self.must(&["remote", "set-url", "origin", "--", &url])?;
        } else {
            self.must(&["remote", "add", "origin", "--", &url])?;
        }
        Ok(())
    }

    /// The lines of this machine's shard at `rev`, none when that revision does not exist
    /// or has no shard yet.
    fn lines_at(&self, rev: &str) -> BTreeSet<String> {
        match self.git(&["show", &format!("{rev}:{}", self.shard)]) {
            Ok(raw) if raw.ok => raw.out.lines().map(str::to_string).collect(),
            _ => BTreeSet::new(),
        }
    }

    /// Lines this machine wrote that the repository's last known branch does not have yet.
    fn pending_lines(&self) -> usize {
        let known = self.lines_at(&format!("origin/{BRANCH}"));
        self.own_lines()
            .iter()
            .filter(|l| !known.contains(*l))
            .count()
    }

    fn own_lines(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join(&self.shard))
            .map(|t| t.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }

    fn mark_synced(&self) -> Result<()> {
        atomic_file::write_atomic(
            &self.dir.join(".git").join("roj-synced"),
            &clock::now_secs().to_string(),
        )
    }

    fn remote_has_branch(&self) -> Result<bool> {
        Ok(self
            .git(&["rev-parse", "--verify", "-q", &format!("origin/{BRANCH}")])?
            .ok)
    }

    /// Lines in every other machine's shard, and how many shards there are.
    fn others(&self) -> Result<(usize, usize)> {
        let own = self.dir.join(&self.shard);
        let mut lines = 0;
        let mut files = 0;
        for f in journal::shards(&self.dir.join("journal"))? {
            if f == own {
                continue;
            }
            files += 1;
            lines += atomic_file::read_to_string(&f)?.lines().count();
        }
        Ok((lines, files))
    }

    fn fetch(&self) -> Result<()> {
        self.must(&["fetch", "-q", "origin"]).map(|_| ())
    }

    fn commit_all(&self) -> Result<()> {
        self.must(&[
            "-c",
            "user.name=roj",
            "-c",
            "user.email=roj@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "roj sync",
        ])
        .map(|_| ())
    }

    /// Commits this machine's shard and the notes files, if they changed, and puts them on top
    /// of the remote's history. Rules the fetch brought are applied first, so a late line of a
    /// forgotten run never reaches the repository. The caller holds the machine's journal lock,
    /// since this rewrites files.
    fn commit_and_rebase(&self) -> Result<()> {
        self.apply_rules()?;
        let mut paths = vec![self.shard.clone(), self.rules.clone()];
        paths.extend(crate::notes::synced_names());
        paths.retain(|p| self.dir.join(p).is_file());
        if !paths.is_empty() {
            let mut add = vec!["add", "--"];
            add.extend(paths.iter().map(String::as_str));
            self.must(&add)?;
            let mut status = vec!["status", "--porcelain", "--"];
            status.extend(paths.iter().map(String::as_str));
            if !self.must(&status)?.is_empty() {
                self.commit_all()?;
            }
        }
        // A rebase that fails moves the branch to the remote's, which would discard any change
        // that is not Roj's own files.
        if !self
            .must(&["status", "--porcelain", "--untracked-files=no"])?
            .is_empty()
        {
            return Err(Error::new(
                Kind::State,
                format!(
                    "the sync clone {} holds changes Roj did not make",
                    display(&self.dir)
                ),
            )
            .next("look at them with git status in that folder, then commit or undo them"));
        }
        if !self.remote_has_branch()? {
            return Ok(());
        }
        let origin = format!("origin/{BRANCH}");
        if !self.git(&["rev-parse", "--verify", "-q", "HEAD"])?.ok {
            // Nothing of ours is committed: take the remote's branch as it is.
            self.must(&["checkout", "-q", "-B", BRANCH, &origin])?;
            return Ok(());
        }
        let rebase = self.git(&[
            "-c",
            "user.name=roj",
            "-c",
            "user.email=roj@localhost",
            "-c",
            "commit.gpgsign=false",
            "rebase",
            &origin,
        ])?;
        if !rebase.ok {
            let _ = self.git(&["rebase", "--abort"]);
            self.merge_notes_from_remote()?;
        }
        Ok(())
    }

    /// Every forget rule this machine has seen: the clone's rule files and the fetched branch's.
    fn all_rules(&self) -> Result<Vec<forgotten::Rule>> {
        let files = journal::shards(&self.dir.join(journal::FORGET_DIR))?;
        let mut rules = forgotten::read_rules(&files);
        if self.remote_has_branch()? {
            let origin = format!("origin/{BRANCH}");
            let listed = self.git(&[
                "ls-tree",
                "-r",
                "--name-only",
                &origin,
                "--",
                journal::FORGET_DIR,
            ])?;
            for name in listed.out.lines().filter(|n| {
                std::path::Path::new(n)
                    .extension()
                    .is_some_and(|x| x == "jsonl")
            }) {
                let shown = self.git(&["show", &format!("{origin}:{name}")])?;
                if shown.ok {
                    rules.extend(forgotten::parse_rules(&shown.out));
                }
            }
        }
        Ok(rules)
    }

    /// Drops from this machine's shard every run a forget rule of any machine covers. Each
    /// machine edits only its own shard, so a machine still writing a run never has it
    /// brought back by another machine's edit.
    fn apply_rules(&self) -> Result<usize> {
        let shard = self.dir.join(&self.shard);
        let Some(text) = atomic_file::read_to_string_if_exists(&shard)? else {
            return Ok(0);
        };
        let rules = self.all_rules()?;
        if rules.is_empty() {
            return Ok(0);
        }
        let (kept, removed) = forgotten::drop_covered(&text, &self.profile, &rules);
        if removed > 0 {
            atomic_file::write_atomic(&shard, &kept)?;
        }
        Ok(removed)
    }

    /// The rebase conflicts only when both machines changed the same notes file. Start from the
    /// remote's branch and merge each notes file by line against the commit both sides share:
    /// the lines this machine added stay, the lines it deleted stay deleted, and so do the
    /// lines the other machine deleted. This machine's shard and rule file are its own, so they are kept as they are.
    /// The clone holds no uncommitted change here (`commit_and_rebase` checked), so moving the
    /// branch loses nothing.
    fn merge_notes_from_remote(&self) -> Result<()> {
        let origin = format!("origin/{BRANCH}");
        let base = self
            .must(&["merge-base", "HEAD", &origin])
            .unwrap_or_default();
        let base = base.trim();
        let at_base = |name: &str| -> String {
            if base.is_empty() {
                return String::new();
            }
            self.git(&["show", &format!("{base}:{name}")])
                .ok()
                .filter(|r| r.ok)
                .map(|r| r.out)
                .unwrap_or_default()
        };
        // This machine's own files: nothing else writes them, so the remote's copies are older.
        let own_files: Vec<(&String, String)> = [&self.shard, &self.rules]
            .into_iter()
            .filter_map(|name| {
                let text = atomic_file::read_to_string_if_exists(self.dir.join(name))
                    .ok()
                    .flatten()?;
                Some((name, text))
            })
            .collect();
        let ours: Vec<(String, String, String)> = crate::notes::synced_names()
            .into_iter()
            .filter_map(|name| {
                let text = atomic_file::read_to_string_if_exists(self.dir.join(&name))
                    .ok()
                    .flatten()?;
                let before = at_base(&name);
                Some((name, before, text))
            })
            .collect();
        self.must(&["checkout", "-q", "-B", BRANCH, &origin])?;
        let mut changed = Vec::new();
        for (name, before, mine) in &ours {
            let path = self.dir.join(name);
            let theirs = atomic_file::read_to_string_if_exists(&path)?.unwrap_or_default();
            let merged = crate::notes::merge_lines(before, mine, &theirs);
            if merged != theirs {
                atomic_file::write_person_file(&path, &merged)?;
                changed.push(name.clone());
            }
        }
        for (name, text) in own_files {
            atomic_file::write_atomic(&self.dir.join(name), &text)?;
            changed.push(name.clone());
        }
        if changed.is_empty() {
            return Ok(());
        }
        let mut add = vec!["add", "--"];
        add.extend(changed.iter().map(String::as_str));
        self.must(&add)?;
        if !self
            .must(&["status", "--porcelain", "--untracked-files=no"])?
            .is_empty()
        {
            self.commit_all()?;
        }
        Ok(())
    }

    /// Pushes; `true` when the host rejected it because the remote moved on.
    fn push(&self) -> Result<bool> {
        if !self.git(&["rev-parse", "--verify", "-q", "HEAD"])?.ok {
            return Ok(false);
        }
        let raw = self.git(&["push", "-q", "origin", &format!("HEAD:{BRANCH}")])?;
        if raw.ok {
            return Ok(false);
        }
        let lower = raw.err.to_lowercase();
        if lower.contains("rejected")
            || lower.contains("fetch first")
            || lower.contains("non-fast-forward")
        {
            return Ok(true);
        }
        Err(classify(&self.remote, &raw.err))
    }

    /// One full round: fetch, commit and rebase under the journal lock, push, and again
    /// once when the push lost a race with another machine.
    fn round(&self, journal: &Journal, locked: bool) -> Result<()> {
        for attempt in 0..2 {
            self.fetch()?;
            {
                let _guard = if locked {
                    None
                } else {
                    Some(journal.lock(journal.own_path(), true)?)
                };
                self.commit_and_rebase()?;
            }
            if !self.push()? {
                return Ok(());
            }
            if attempt == 1 {
                break;
            }
        }
        Err(Error::new(
            Kind::Git,
            "the remote kept changing during the push; run roj sync again",
        ))
    }
}

/// `roj sync` for one profile whose store is `sync`.
pub(crate) fn run(ctx: &Ctx, mem: &Memory, dry_run: bool) -> Result<Outcome> {
    let clone = Repo::open(ctx, mem)?;
    let journal = Journal::open(ctx, mem)?;
    let (before, _) = if clone.dir.join(".git").exists() {
        clone.others()?
    } else {
        (0, 0)
    };
    let pending = clone.pending_lines();
    if dry_run {
        let (_, machines) = if clone.dir.join("journal").is_dir() {
            clone.others()?
        } else {
            (0, 0)
        };
        return Ok(Outcome {
            pulled: 0,
            from_machines: machines,
            pushed: pending,
            skipped: None,
        });
    }
    clone.init()?;
    let round = ctx
        .progress
        .fetching("the sync repository", || clone.round(&journal, false));
    match round {
        Ok(()) => {}
        Err(e) if e.kind == Kind::Network => {
            return Ok(Outcome {
                pulled: 0,
                from_machines: clone.others().map_or(0, |o| o.1),
                pushed: 0,
                skipped: Some(format!("offline: {}", e.message)),
            });
        }
        Err(e) => return Err(e),
    }
    let (after, machines) = clone.others()?;
    clone.mark_synced()?;
    Ok(Outcome {
        pulled: after.saturating_sub(before),
        from_machines: machines,
        pushed: pending,
        skipped: None,
    })
}

/// What `roj done` does after a run: sync when the profile syncs, and say why when it could
/// not. A failure here never fails the command that ended the run.
pub(crate) fn after_run(ctx: &Ctx, mem: &Memory) -> Option<String> {
    if mem.kind != StoreKind::Sync {
        return None;
    }
    Some(match run(ctx, mem, false) {
        Ok(o) => match o.skipped {
            Some(why) => format!("sync skipped: {why}"),
            None => format!("synced: pushed {}, pulled {}", o.pushed, o.pulled),
        },
        Err(e) => format!("sync skipped: {}", e.message),
    })
}

/// `roj forget` on a sync profile: pulls, writes a forget rule into this machine's rule file
/// and drops the matching runs from this machine's own shard, then pushes, holding this
/// machine's journal lock from the first Git call to the last. Every other machine drops its
/// own lines when it next syncs, so a machine still writing a run is never overwritten and a
/// run not yet pushed is covered too. `project` and `before` choose the runs; they are looked
/// for after the pull, so runs other machines pushed count. Returns how many lines it removed
/// from this machine's shard and how many runs the rule covers.
pub(crate) fn forget_everywhere(
    ctx: &Ctx,
    mem: &Memory,
    project: Option<&str>,
    before: Option<i64>,
) -> Result<(usize, usize)> {
    let clone = Repo::open(ctx, mem)?;
    let held = Journal::open(ctx, mem)?;
    let _guard = held.lock(held.own_path(), true)?;
    clone.init()?;
    clone.round(&held, true)?;
    // Opened again: the pull may have brought shards and rules of machines not seen before.
    let journal = Journal::open(ctx, mem)?;
    let rule = forgotten::Rule::now(&mem.profile, project.map(str::to_string), before);
    let runs = forgotten::matching(&journal.read_locked()?, &rule).len();
    // Written even when this computer sees no match: a run another computer has not pushed yet
    // began before this moment and is covered when that computer syncs.
    forgotten::append(&clone.dir.join(&clone.rules), &rule)?;
    let removed = clone.apply_rules()?;
    clone.round(&held, true).map_err(|e| {
        Error::new(
            e.kind,
            format!(
                "the forget is recorded and this machine's lines are removed, but it was not pushed: {}",
                e.message
            ),
        )
        .next("roj sync sends it")
    })?;
    clone.mark_synced()?;
    Ok((removed, runs))
}

/// When the clone last pushed or pulled, for `roj doctor`.
pub(crate) fn last_synced(ctx: &Ctx, profile: &str) -> Option<i64> {
    let file = journal::sync_dir(ctx, profile)
        .join(".git")
        .join("roj-synced");
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}
