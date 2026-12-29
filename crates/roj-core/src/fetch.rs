//! Fetching a source with the installed `git`, at one pinned commit.
//! The machine's own sign-in, proxy and certificates are reused (ADR-0012).

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::process::{self, StopSignals};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Rev<'a> {
    /// The repository's default branch.
    Default,
    Ref(&'a str),
    /// A full commit id. The fetched checkout must be exactly this commit.
    Commit(&'a str),
}

/// Lets a folder that is itself a `--depth` clone be fetched. Without it Git only warns, exits 0
/// and leaves `FETCH_HEAD` empty.
const FROM_SHALLOW: &str = "--update-shallow";

/// Git's number for a depth without limit. Asking for a depth makes the server say where its own
/// history stops, so in protocol 2 Git does not look for the commits beyond.
const WHOLE_HISTORY: &str = "--depth=2147483647";

const NO_CONTENTS: &str = "--filter=blob:none";

/// Keeps Git from fetching an object it misses. A server that answers in protocol 0 names its own
/// shallow commits before the fetch, whatever depth is asked, and a filtered fetch looks each one
/// up by starting itself again, without end.
const NO_LAZY_FETCH: &str = "--no-lazy-fetch";

/// The first Git that knows `NO_LAZY_FETCH`.
const NO_LAZY_FETCH_SINCE: (u32, u32) = (2, 45);

pub(crate) fn is_full_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Fetches `url` at `rev` into the empty folder `into` and returns the commit checked out.
pub(crate) fn fetch(url: &str, rev: Rev, into: &Path, local: bool) -> Result<String> {
    fetch_by(url, rev, into, local, None)
}

/// `fetch`, stopping Git and what it started once `deadline` passes. With a deadline, `into`
/// needs a parent folder of its own, where what Git prints is kept.
pub(crate) fn fetch_by(
    url: &str,
    rev: Rev,
    into: &Path,
    local: bool,
    deadline: Option<Instant>,
) -> Result<String> {
    let spec_text = match rev {
        Rev::Default => "HEAD",
        Rev::Ref(r) | Rev::Commit(r) => r,
    };
    if url.starts_with('-') || spec_text.starts_with('-') {
        return Err(Error::new(
            Kind::Usage,
            "an address or ref may not start with '-'",
        ));
    }
    atomic_file::create_dir_all(into)?;
    let run = |args: &[&str]| run_by(into, args, deadline);
    run(&["init", "-q"])?;
    let mut args = vec!["fetch", "-q"];
    if local {
        args.push(FROM_SHALLOW);
    } else {
        args.extend(["--depth", "1"]);
    }
    // `--` keeps an address or ref from being read as a git option.
    args.extend(["--", url, spec_text]);
    run(&args)?;
    run(&[
        "-c",
        "advice.detachedHead=false",
        "checkout",
        "-q",
        "--detach",
        "FETCH_HEAD",
    ])?;
    let head = run(&["rev-parse", "HEAD"])?;
    if let Rev::Commit(want) = rev
        && !head.eq_ignore_ascii_case(want)
    {
        return Err(Error::new(
            Kind::Git,
            format!("fetched {head} but the lock pins {want}"),
        ));
    }
    Ok(head)
}

/// The address `git` fetches for a saved `repo` value, and whether it is a folder on this machine.
/// `owner/repo` means GitHub, and nothing here looks for a folder of that name: `roj` runs in any
/// folder, and a saved address must mean the same in all of them. `index::parse_target` reads what
/// a person typed, and saves a folder as its path from the root. A path from the root, or one with
/// a leading `.`, stays a folder when there is none, so its fetch fails here instead of asking
/// GitHub for a made-up name.
pub(crate) fn address(repo: &str) -> (String, bool) {
    let local = Path::new(repo).has_root() || repo.starts_with('.');
    if local || repo.contains("://") || repo.starts_with("git@") {
        (repo.to_string(), local)
    } else {
        (format!("https://github.com/{repo}.git"), false)
    }
}

/// Fetches the commits and folders of `rev` without file contents into the empty folder
/// `into`, for counting what changed upstream, and returns the commit at its tip.
pub(crate) fn fetch_history(url: &str, rev: Rev, into: &Path, local: bool) -> Result<String> {
    let spec = match rev {
        Rev::Default => "HEAD",
        Rev::Ref(r) | Rev::Commit(r) => r,
    };
    if url.starts_with('-') || spec.starts_with('-') {
        return Err(Error::new(
            Kind::Usage,
            "an address or ref may not start with '-'",
        ));
    }
    atomic_file::create_dir_all(into)?;
    run(into, &["init", "-q", "--bare"])?;
    // A named remote, because older Git refuses a partial fetch from a bare address.
    run(into, &["remote", "add", "origin", url])?;
    // A filtered fetch asks for commits it lacks, and from a shallow repository that asking starts
    // itself again without end. `address` leaves a `file://` source out of `local`.
    let mut args = if local || url.starts_with("file://") {
        vec!["fetch", "-q", FROM_SHALLOW]
    } else if git_version().is_some_and(|v| is_since(&v, NO_LAZY_FETCH_SINCE)) {
        vec![NO_LAZY_FETCH, "fetch", "-q", WHOLE_HISTORY, NO_CONTENTS]
    } else if over_http(into)? {
        // Git's HTTP helper never fetches a missing object in protocol 0.
        vec!["fetch", "-q", WHOLE_HISTORY, NO_CONTENTS]
    } else {
        // Takes the file contents too: nothing on this Git makes a filtered fetch safe here.
        vec!["fetch", "-q", FROM_SHALLOW]
    };
    args.extend(["--", "origin", spec]);
    run(into, &args)?;
    // An annotated tag fetches as a tag object; the commit it names is what update locks.
    run(into, &["rev-parse", "FETCH_HEAD^{commit}"])
}

/// Whether `origin` is fetched over HTTP, once the person's `insteadOf` settings are applied.
fn over_http(dir: &Path) -> Result<bool> {
    let url = run(dir, &["remote", "get-url", "origin"])?;
    Ok(url.starts_with("https://") || url.starts_with("http://"))
}

/// Whether what `git --version` printed names `least` or a later version. Text it cannot read
/// counts as older.
fn is_since(version: &str, least: (u32, u32)) -> bool {
    let number = version.trim_start_matches("git version ");
    let mut parts = number.split('.').map(|p| p.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor)) => (major, minor) >= least,
        _ => false,
    }
}

/// Commits from `old` up to `new` in a fetched history; `None` when `old` is not in it,
/// as after a force push.
pub(crate) fn commits_between(dir: &Path, old: &str, new: &str) -> Option<u64> {
    // Asking Git about a commit the history lacks would make a partial clone fetch it,
    // and then its parents one by one; so look for it among the fetched commits first.
    let history = run(dir, &["rev-list", new]).ok()?;
    if !history.lines().any(|c| c.eq_ignore_ascii_case(old)) {
        return None;
    }
    run(dir, &["rev-list", "--count", &format!("{old}..{new}")])
        .ok()?
        .parse()
        .ok()
}

/// Files below `paths` that differ between two commits of a fetched history; `old` must
/// be in it (see `commits_between`).
pub(crate) fn changed_files(
    dir: &Path,
    old: &str,
    new: &str,
    paths: &[&str],
) -> Option<Vec<String>> {
    let mut args = vec!["diff", "--name-only", "--no-renames", old, new, "--"];
    args.extend(paths);
    let out = run(dir, &args).ok()?;
    Some(out.lines().map(str::to_string).collect())
}

pub(crate) fn git_version() -> Option<String> {
    let out = Command::new("git").arg("--version").output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        // No prompt: an agent has no terminal, so a missing sign-in must fail, not hang.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_ASKPASS", "")
        .args(["-c", "core.autocrlf=false", "-c", "core.longpaths=true"])
        .args(args);
    command
}

/// What a command printed, or `None` when it was stopped at the deadline. Told to stop meanwhile, Roj
/// stops it and ends. It prints to files, not pipes: a helper it leaves behind would hold a
/// pipe open and the wait with it.
pub(crate) fn output_by(
    mut command: Command,
    keep: &Path,
    deadline: Instant,
) -> std::io::Result<Option<std::process::Output>> {
    let (out, err) = (keep.join("git.out"), keep.join("git.err"));
    let file = |path: &Path| {
        atomic_file::create_output_file(path)
            .map(Stdio::from)
            .map_err(|e| std::io::Error::other(e.to_string()))
    };
    let read =
        |path: &Path| atomic_file::read(path).map_err(|e| std::io::Error::other(e.to_string()));
    command
        .stdin(Stdio::null())
        .stdout(file(&out)?)
        .stderr(file(&err)?);
    process::own_group(&mut command);
    let signals = StopSignals::hold();
    let ended = command
        .spawn()
        .and_then(|child| wait_by(child, &signals, deadline));
    signals.let_go();
    let Some(status) = ended? else {
        return Ok(None);
    };
    Ok(Some(std::process::Output {
        status,
        stdout: read(&out)?,
        stderr: read(&err)?,
    }))
}

/// `None` when the command had to be stopped, with everything it started.
fn wait_by(
    mut child: Child,
    signals: &StopSignals,
    deadline: Instant,
) -> std::io::Result<Option<ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if signals.came() || Instant::now() >= deadline || time_is_up() {
            process::kill_tree(&mut child);
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Lets a test say that a command's time is up, without waiting for it: once the file
/// `ROJ_TEST_TIME_IS_UP` names is there. It is taken away, so that it ends one command. Not in
/// release builds.
#[cfg(debug_assertions)]
fn time_is_up() -> bool {
    std::env::var_os("ROJ_TEST_TIME_IS_UP").is_some_and(|file| std::fs::remove_file(file).is_ok())
}

#[cfg(not(debug_assertions))]
fn time_is_up() -> bool {
    false
}

fn run(dir: &Path, args: &[&str]) -> Result<String> {
    run_by(dir, args, None)
}

fn run_by(dir: &Path, args: &[&str], deadline: Option<Instant>) -> Result<String> {
    let mut command = git_command(dir, args);
    let out = match deadline {
        None => command.output().map(Some),
        Some(by) => output_by(command, dir.parent().unwrap_or(dir), by),
    };
    let out = out.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::new(Kind::Git, "git is not installed or not on the path")
                .next("install Git, then run the command again")
        } else {
            Error::io("git", &e)
        }
    })?;
    let Some(out) = out else {
        return Err(Error::new(Kind::Git, "its fetch did not finish in time"));
    };
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    Err(classify(&String::from_utf8_lossy(&out.stderr)))
}

/// Starts a Git command that only reads the repository `dir` is in: it takes no lock, writes no
/// index and starts no file watcher the repository names. None when Git cannot be started.
pub(crate) fn read_only(dir: &Path, args: &[&str]) -> Option<Child> {
    Command::new("git")
        .current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["--literal-pathspecs", "-c", "core.fsmonitor=false"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// What a command started with `read_only` printed; none when it failed.
pub(crate) fn printed(child: Child) -> Option<String> {
    let out = child.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What a Git command printed and whether it succeeded, for a caller that reads a failing
/// exit as an answer (`git diff --quiet`) or classifies the message itself.
pub(crate) struct Raw {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

/// `git` in `dir`, with no prompt. A transfer that stalls for 20 seconds is given up, so a
/// dead connection ends a sync instead of holding the command that ran it.
pub(crate) fn quiet_git(dir: &Path, args: &[&str]) -> Command {
    let mut command = git_command(dir, args);
    command
        .env("GIT_HTTP_LOW_SPEED_LIMIT", "1000")
        .env("GIT_HTTP_LOW_SPEED_TIME", "20");
    command
}

/// Runs `git` in `dir` as `quiet_git` starts it.
pub(crate) fn git_raw(dir: &Path, args: &[&str]) -> Result<Raw> {
    raw(quiet_git(dir, args))
}

pub(crate) fn raw(mut command: Command) -> Result<Raw> {
    let out = command.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::new(Kind::Git, "git is not installed or not on the path")
                .next("install Git, then run the command again")
        } else {
            Error::io("git", &e)
        }
    })?;
    Ok(Raw {
        ok: out.status.success(),
        out: String::from_utf8_lossy(&out.stdout).trim().to_string(),
        err: String::from_utf8_lossy(&out.stderr).trim().to_string(),
    })
}

/// Whether Git's message says the remote could not be reached at all.
pub(crate) fn is_network_failure(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    [
        "could not resolve host",
        "timed out",
        "connection",
        "unable to access",
        "network is unreachable",
        "operation too slow",
    ]
    .iter()
    .any(|m| lower.contains(m))
}

/// Says whether a fetch failed on authentication, the network or a missing ref.
/// Every failure is kind `git` with the cause named, as the spec's `roj add` says.
fn classify(stderr: &str) -> Error {
    let lower = stderr.to_lowercase();
    let line = stderr
        .lines()
        .map(str::trim)
        .find(|l| {
            l.starts_with("fatal:")
                || l.starts_with("error:")
                || l.starts_with("ERROR:")
                || l.starts_with("remote:")
        })
        .or_else(|| stderr.lines().rev().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("");
    if lower.contains("authentication failed")
        || lower.contains("could not read username")
        || lower.contains("terminal prompts disabled")
        || lower.contains("permission denied")
        || lower.contains("repository not found")
        || lower.contains("error: 403")
        || lower.contains("error: 401")
        || lower.contains("requested url returned error: 40")
    {
        Error::new(
            Kind::Git,
            format!("authentication failed or the repository is private: {line}"),
        )
        .next("sign in to Git on this machine (for GitHub: gh auth login), then run it again")
    } else if lower.contains("couldn't find remote ref") || lower.contains("not our ref") {
        Error::new(Kind::Git, format!("missing ref or commit: {line}"))
            .next("check the --ref value")
    } else if lower.contains("could not resolve host")
        || lower.contains("unable to access")
        || lower.contains("timed out")
        || lower.contains("connection")
    {
        Error::new(
            Kind::Git,
            format!("network: cannot reach the source: {line}"),
        )
    } else {
        Error::new(Kind::Git, line.to_string())
    }
}

#[cfg(test)]
mod tests {
    //! Intent: `roj outdated` ends with Ubuntu's Git 2.43, which lacks `--no-lazy-fetch`, so the
    //! version Git prints decides how the history is fetched.
    //! Layer: unit, because one computer has one Git.
    use super::*;

    #[test]
    fn only_git_that_knows_no_lazy_fetch_is_asked_for_it() {
        for (printed, knows) in [
            ("git version 2.39.5", false),
            ("git version 2.43.0", false),
            ("git version 2.45.0", true),
            ("git version 2.50.1 (Apple Git-155)", true),
            ("git version 2.54.0.windows.1", true),
            ("git version 3.0.0", true),
            ("git version unknown", false),
        ] {
            assert_eq!(is_since(printed, NO_LAZY_FETCH_SINCE), knows, "{printed}");
        }
    }
}
