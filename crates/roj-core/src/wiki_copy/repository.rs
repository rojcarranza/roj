//! The private Git repository a copy is kept in: one branch with one commit, replaced only
//! while it still is the commit Roj read (ADR-0049). Roj uses the installed Git and the sign-in
//! it already has, and keeps neither a token nor a clone.

use super::choose::Found;
use super::marker::Marker;
use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::fetch::{self, Raw, is_network_failure, quiet_git};
use crate::paths::display;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The branch Roj writes. The repository is made for this copy alone.
pub(crate) const BRANCH: &str = "refs/heads/main";
const READ: &str = "refs/roj/read";

/// Why Git may not take this address; none when it may.
pub(crate) fn address_problem(repo: &str) -> Option<String> {
    let say = |s: &str| Some(s.to_string());
    if repo.is_empty() || repo.starts_with('-') || repo.chars().any(|c| c.is_control() || c == ' ')
    {
        return say("repo is not an address Git can take");
    }
    if is_folder(repo) {
        return None;
    }
    if let Some((_, rest)) = repo
        .strip_prefix("https://")
        .or_else(|| repo.strip_prefix("http://"))
        .map(|r| ("", r))
    {
        let who = rest.split('/').next().unwrap_or_default();
        if who.rsplit_once('@').is_some_and(|(u, _)| u.contains(':')) {
            return say("repo holds a password or token; leave it out, Git has its own sign-in");
        }
        return None;
    }
    if repo.starts_with("ssh://") || (repo.starts_with("git@") && repo.contains(':')) {
        return None;
    }
    say(
        "repo must be an https:// or git@ address, or the whole path of a repository on this computer",
    )
}

fn is_folder(repo: &str) -> bool {
    repo.starts_with("file://") || Path::new(repo).is_absolute()
}

/// The web addresses a person with no sign-in could ask for the same repository.
fn web_addresses(repo: &str) -> Vec<String> {
    let without_user = |rest: &str| -> (String, String) {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
        (host.to_string(), path.trim_start_matches('/').to_string())
    };
    for scheme in ["https://", "http://"] {
        if let Some(rest) = repo.strip_prefix(scheme) {
            let (host, path) = without_user(rest);
            return vec![format!("{scheme}{host}/{path}")];
        }
    }
    let (host, path) = if let Some(rest) = repo.strip_prefix("ssh://") {
        let (host, path) = without_user(rest);
        // The port is the one for SSH.
        let host = host.split(':').next().unwrap_or_default().to_string();
        (host, path)
    } else if let Some((host, path)) = repo.strip_prefix("git@").and_then(|r| r.split_once(':')) {
        (host.to_string(), path.trim_start_matches('/').to_string())
    } else {
        return Vec::new();
    };
    // A company's own Bitbucket serves over the web below `scm/` what SSH serves without it.
    vec![
        format!("https://{host}/{path}"),
        format!("https://{host}/scm/{path}"),
    ]
}

/// Git's messages for "you must sign in".
fn wants_sign_in(stderr: &str) -> bool {
    let said = stderr.to_lowercase();
    [
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "authentication failed",
        "returned error: 401",
        "returned error: 403",
    ]
    .iter()
    .any(|m| said.contains(m))
}

/// Git's messages for "there is nothing here for you".
fn not_there(stderr: &str) -> bool {
    let said = stderr.to_lowercase();
    said.contains("returned error: 404") || said.contains("not found")
}

pub(crate) struct Repository {
    address: String,
    /// A bare repository of this command's own, gone when it ends.
    git: PathBuf,
    work: PathBuf,
}

/// What the branch holds, and the commit it was read at.
pub(crate) struct Remote {
    pub found: Found,
    pub commit: Option<String>,
    pub marker: Option<Marker>,
}

impl Repository {
    pub(crate) fn open(address: &str, work: &Path) -> Result<Repository> {
        let work = work.join("git");
        let git = work.join("repo");
        atomic_file::create_dir_all(work.join("home"))?;
        atomic_file::create_dir_all(work.join("hooks"))?;
        atomic_file::create_dir_all(&git)?;
        let r = Repository {
            address: address.to_string(),
            git,
            work,
        };
        r.must(&r.work, &["init", "-q", "--bare", "."], true)?;
        // First in Git's order, so no setting or file changes a page's letters on the way.
        atomic_file::create_dir_all(r.git.join("info"))?;
        atomic_file::write(
            r.git.join("info").join("attributes"),
            "* -text -eol -filter -ident -working-tree-encoding\n",
        )?;
        Ok(r)
    }

    fn command(&self, tree: &Path, args: &[&str], init: bool) -> std::process::Command {
        let hooks = format!("core.hooksPath={}", display(&self.work.join("hooks")));
        let mut all = vec![
            "-c",
            &hooks,
            "-c",
            "core.symlinks=false",
            "-c",
            "core.excludesFile=",
            "-c",
            "core.safecrlf=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "gc.auto=0",
            "-c",
            "protocol.ext.allow=never",
        ];
        let git_dir = format!("--git-dir={}", display(&self.git));
        let work_tree = format!("--work-tree={}", display(tree));
        if !init {
            all.extend([git_dir.as_str(), work_tree.as_str()]);
        }
        all.extend(args);
        let mut command = quiet_git(if init { &self.git } else { tree }, &all);
        // A hook or an editor that started Roj may have set these for a repository of its own.
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_NAMESPACE",
            "GIT_ATTR_SOURCE",
        ] {
            command.env_remove(name);
        }
        // The messages this module reads are Git's English ones.
        command.env("LC_ALL", "C");
        command
    }

    fn git(&self, tree: &Path, args: &[&str]) -> Result<Raw> {
        fetch::raw(self.command(tree, args, false))
    }

    fn must(&self, tree: &Path, args: &[&str], init: bool) -> Result<String> {
        let raw = fetch::raw(self.command(tree, args, init))?;
        if raw.ok {
            Ok(raw.out)
        } else {
            Err(self.failed(&raw.err))
        }
    }

    fn failed(&self, stderr: &str) -> Error {
        let line = stderr
            .lines()
            .map(str::trim)
            .find(|l| {
                ["fatal:", "error:", "remote:"]
                    .iter()
                    .any(|m| l.starts_with(m))
            })
            .unwrap_or("git failed");
        if wants_sign_in(stderr)
            || not_there(stderr)
            || stderr.to_lowercase().contains("permission denied")
        {
            return Error::new(
                Kind::Git,
                format!("Git is not signed in to the repository, or it is not there: {line}"),
            )
            .next(format!(
                "make the empty private repository first, and check that git ls-remote {} works",
                self.address
            ));
        }
        if is_network_failure(stderr) {
            return Error::new(
                Kind::Network,
                format!("cannot reach the repository: {line}"),
            )
            .next("run it again once the connection is back");
        }
        Error::new(Kind::Git, line.to_string())
    }

    /// Refuses a repository anyone can read. Only a server that asks for a sign-in shows that it
    /// is not: "not found" may be the answer to a wrong guess of the address. A folder on this
    /// computer is asked nothing.
    pub(crate) fn refuse_public(&self) -> Result<()> {
        if is_folder(&self.address) {
            return Ok(());
        }
        let mut private = false;
        let mut said = String::from("it has no https address to ask");
        for web in web_addresses(&self.address) {
            let raw = self.without_sign_in(&web)?;
            if raw.ok {
                return Err(Error::new(
                    Kind::Refused,
                    "the repository answers without a sign-in, so anyone could read the copy",
                )
                .next("make it private, or use another repository"));
            }
            private = private || wants_sign_in(&raw.err);
            said = raw.err.lines().last().unwrap_or("git failed").trim().into();
        }
        if private {
            return Ok(());
        }
        Err(cannot_tell(&said))
    }

    /// Asks `web` for its branches as a person without any sign-in would.
    fn without_sign_in(&self, web: &str) -> Result<Raw> {
        let home = self.work.join("home");
        // Git's own settings stay, for a proxy or a certificate; every sign-in is taken out: the
        // helpers, a header with a token, and the `.netrc` in the person's folder.
        let mut settings = String::new();
        for file in settings_files() {
            let path = display(&file).replace('\\', "/").replace('"', "\\\"");
            let _ = write!(settings, "[include]\n\tpath = \"{path}\"\n");
        }
        atomic_file::write(home.join("settings"), settings)?;
        // The longest match wins, so an address the person has Git rewrite is asked as it is.
        let as_is = format!("url.{web}.insteadOf={web}");
        let no_header = format!("http.{web}.extraHeader=");
        let args = [
            "-c",
            "credential.helper=",
            "-c",
            "http.extraHeader=",
            "-c",
            &no_header,
            "-c",
            &as_is,
            "-c",
            "http.emptyAuth=false",
            "ls-remote",
            "--",
            web,
        ];
        let mut command = self.command(&home, &args, false);
        command
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("GIT_CONFIG_GLOBAL", home.join("settings"))
            .env_remove("SSH_ASKPASS");
        fetch::raw(command)
    }

    /// Reads what the branch holds, into this command's own repository.
    pub(crate) fn read(&self) -> Result<Remote> {
        let listed = self.must(&self.work, &["ls-remote", "--", &self.address], false)?;
        let refs: Vec<(&str, &str)> = listed
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .filter(|(_, name)| *name != "HEAD")
            .collect();
        let nothing = |found| Remote {
            found,
            commit: None,
            marker: None,
        };
        if refs.is_empty() {
            return Ok(nothing(Found::Nothing));
        }
        if !refs.iter().any(|(_, name)| *name == BRANCH) {
            return Ok(nothing(Found::OtherBranches));
        }
        let spec = format!("+{BRANCH}:{READ}");
        self.must(
            &self.work,
            &[
                "fetch",
                "-q",
                "--no-tags",
                "--depth=1",
                "--",
                &self.address,
                &spec,
            ],
            false,
        )?;
        let commit = self.must(&self.work, &["rev-parse", READ], false)?;
        let shown = self.git(&self.work, &["show", &format!("{READ}:{}", super::MARKER)])?;
        let marker = Marker::parse(&shown.out).filter(|_| shown.ok);
        Ok(Remote {
            found: marker.as_ref().map_or(Found::NoMarker, |m| Found::Marker {
                space: m.space.clone(),
                site: m.site.clone(),
            }),
            commit: Some(commit),
            marker,
        })
    }

    /// Writes the files of the branch as it was read into the empty folder `to`.
    pub(crate) fn check_out(&self, to: &Path) -> Result<()> {
        atomic_file::create_dir_all(to)?;
        self.must(to, &["read-tree", READ], false)?;
        self.must(to, &["checkout-index", "-q", "-a", "-f"], false)
            .map(|_| ())
    }

    /// One commit, with no commit before it, of exactly `files` as they are in `folder`.
    pub(crate) fn commit(&self, folder: &Path, files: &BTreeSet<String>) -> Result<String> {
        self.must(folder, &["read-tree", "--empty"], false)?;
        self.must(folder, &["add", "-A", "-f", "--", "."], false)?;
        let tree = self.must(folder, &["write-tree"], false)?;
        let held = self.must(
            folder,
            &["ls-tree", "-r", "-z", "--name-only", &tree],
            false,
        )?;
        let held: BTreeSet<&str> = held.split('\0').filter(|n| !n.is_empty()).collect();
        if held != files.iter().map(String::as_str).collect() {
            return Err(Error::new(
                Kind::Internal,
                "Git took other files than the ones that were checked",
            ));
        }
        self.must(
            folder,
            &[
                "-c",
                "user.name=roj",
                "-c",
                "user.email=roj@localhost",
                "commit-tree",
                "--no-gpg-sign",
                "-m",
                "Copy of a wiki space, made by roj wiki update",
                &tree,
            ],
            false,
        )
    }

    /// Replaces the branch with `commit`, only while it still is at `read`, or still missing.
    pub(crate) fn publish(&self, commit: &str, read: Option<&str>) -> Result<()> {
        let lease = format!("--force-with-lease={BRANCH}:{}", read.unwrap_or_default());
        let spec = format!("{commit}:{BRANCH}");
        let args = [
            "push",
            "-q",
            "--no-verify",
            &lease,
            "--",
            &self.address,
            &spec,
        ];
        let pushed = self.git(&self.work, &args)?;
        if pushed.ok {
            return Ok(());
        }
        // A connection can break after the server took the commit and before it said so.
        let now = self.git(&self.work, &["ls-remote", "--", &self.address, BRANCH])?;
        let at = now.out.split('\t').next().unwrap_or_default();
        if now.ok && at == commit {
            return Ok(());
        }
        if now.ok && at != read.unwrap_or_default() {
            return Err(Error::new(
                Kind::Conflict,
                "another computer updated the repository meanwhile; its copy stays",
            )
            .next("run it again, which starts from that copy"));
        }
        let said = pushed.err.to_lowercase();
        if said.contains("rejected") || said.contains("declined") || said.contains("denied") {
            return Err(Error::new(
                Kind::Git,
                "the repository does not let Roj replace the commit of its main branch",
            )
            .next("in the repository's settings, allow rewriting the history of main, then run it again"));
        }
        Err(self.failed(&pushed.err))
    }
}

fn cannot_tell(why: &str) -> Error {
    Error::new(
        Kind::Refused,
        format!("cannot tell whether the repository answers without a sign-in: {why}"),
    )
    .next("use the repository's https address, and check the connection")
}

/// The files Git reads the person's own settings from.
fn settings_files() -> Vec<PathBuf> {
    if let Some(one) = std::env::var_os("GIT_CONFIG_GLOBAL") {
        return vec![PathBuf::from(one)];
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let shared = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".config")));
    [
        shared.map(|d| d.join("git").join("config")),
        home.map(|h| h.join(".gitconfig")),
    ]
    .into_iter()
    .flatten()
    .filter(|f| f.is_file())
    .collect()
}

#[cfg(test)]
mod tests {
    //! Intent: Roj never writes to a repository "that answers without a sign-in" (the approved
    //! plan's part 3), which it can only see when it asks the right web address.
    //! Layer: unit, because no test reaches a server by its SSH address.
    use super::web_addresses;

    #[test]
    fn a_repository_is_asked_for_at_each_web_address_it_may_have() {
        for (repo, web) in [
            (
                "https://someone@git.example.com/scm/docs/wiki.git",
                vec!["https://git.example.com/scm/docs/wiki.git"],
            ),
            (
                "ssh://git@git.example.com:7999/docs/wiki.git",
                vec![
                    "https://git.example.com/docs/wiki.git",
                    "https://git.example.com/scm/docs/wiki.git",
                ],
            ),
            (
                "git@git.example.com:docs/wiki.git",
                vec![
                    "https://git.example.com/docs/wiki.git",
                    "https://git.example.com/scm/docs/wiki.git",
                ],
            ),
        ] {
            assert_eq!(web_addresses(repo), web, "{repo}");
        }
    }
}
