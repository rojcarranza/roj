//! Shared fixtures: a real Git repository of real-shaped skills, and a scratch home.
// This file is a private module of the test binary, so `pub` here reaches no one else.
#![allow(unreachable_pub)]
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use std::process::Command as Std;
use tempfile::TempDir;

/// Gives a refresh longer than its five seconds, which a fetch that works can need on a busy
/// computer. A test about the limit removes it.
pub const REFRESH_LIMIT: &str = "ROJ_TEST_REFRESH_SECONDS";

pub struct Home {
    pub dir: TempDir,
}

impl Home {
    pub fn new() -> Home {
        Home {
            dir: TempDir::new().unwrap(),
        }
    }

    /// The program with the scratch home's environment, before any test adds to it.
    pub fn command(&self) -> std::process::Command {
        self.at_home(Std::new(assert_cmd::cargo::cargo_bin("roj")))
    }

    /// `roj` with `args` typed as a line in the shell an agent uses, so what that shell does to
    /// them shows. Single quotes in `args` are the shell's.
    pub fn typed(&self, args: &str) -> Command {
        self.line(&format!("roj {args}"))
    }

    /// A whole line typed in that shell, where `roj` is on the path.
    pub fn line(&self, line: &str) -> Command {
        let roj = assert_cmd::cargo::cargo_bin("roj");
        let path = std::env::var_os("PATH").unwrap();
        let dirs = std::iter::once(roj.parent().unwrap().to_path_buf())
            .chain(std::env::split_paths(&path));
        let mut cmd = Std::new(shell());
        cmd.args(["-c", line])
            .env("PATH", std::env::join_paths(dirs).unwrap());
        Command::from_std(self.at_home(cmd))
    }

    /// `cmd` with the scratch home's environment.
    pub fn at_home(&self, mut cmd: std::process::Command) -> std::process::Command {
        cmd.env("ROJ_HOME", self.dir.path().join("roj-home"))
            .env("HOME", self.dir.path())
            .env("USERPROFILE", self.dir.path())
            .env("ROJ_FORMAT", "json")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(REFRESH_LIMIT, "600")
            .current_dir(self.dir.path());
        // Each of these changes which file OpenCode reads the start line in.
        cmd.env_remove("OPENCODE_DISABLE_CLAUDE_CODE")
            .env_remove("OPENCODE_DISABLE_CLAUDE_CODE_PROMPT");
        // Each of these moves an app's folder out of the scratch home, to the developer's own.
        cmd.env_remove("XDG_CONFIG_HOME")
            .env_remove("CODEX_HOME")
            .env_remove("JUNIE_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("COPILOT_HOME")
            .env_remove("GEMINI_CLI_HOME");
        // A crew task's shell carries the first key and an agent's shell one of the others; a test
        // must not turn into either.
        cmd.env_remove("INFINITARY_AXI_KEY")
            .env_remove("CLAUDECODE")
            .env_remove("CODEX_THREAD_ID")
            .env_remove("GEMINI_CLI")
            .env_remove("OPENCODE")
            .envs(NO_GIT_SETTINGS);
        cmd
    }

    pub fn roj(&self) -> Command {
        Command::from_std(self.command())
    }

    /// `roj` with every `https://github.com/` address fetched from the folder `base` instead,
    /// so `owner/repo` is read from `<base>/owner/repo.git`.
    pub fn github_command(&self, base: &Path) -> std::process::Command {
        let mut cmd = self.command();
        cmd.envs(github_at(base));
        cmd
    }

    pub fn roj_github(&self, base: &Path) -> Command {
        Command::from_std(self.github_command(base))
    }

    pub fn data(&self) -> PathBuf {
        self.dir.path().join("roj-home").join("data")
    }

    pub fn config(&self) -> PathBuf {
        self.dir.path().join("roj-home").join("config")
    }

    pub fn work_copy(&self, source: &str, skill: &str) -> PathBuf {
        self.data()
            .join("store/work/machine")
            .join(source)
            .join(skill)
    }
}

/// The settings that make Git fetch every `https://github.com/` address from the folder `base`.
pub fn github_at(base: &Path) -> [(&'static str, String); 3] {
    [
        ("GIT_CONFIG_COUNT", "1".into()),
        (
            "GIT_CONFIG_KEY_0",
            format!("url.{}/.insteadOf", file_url(base)),
        ),
        ("GIT_CONFIG_VALUE_0", "https://github.com/".into()),
    ]
}

/// The steps a message ends with, from its first `roj remove`, with the person's yes to the
/// question about scripts.
pub fn told(said: &str) -> Vec<String> {
    let at = said.find("roj remove ").unwrap_or_else(|| panic!("{said}"));
    said[at..]
        .split(", then ")
        .map(|step| {
            let asks = step.starts_with("roj add ") || step.starts_with("roj update ");
            format!("{step}{}", if asks { " --yes" } else { "" })
        })
        .collect()
}

/// Git reads no system or personal settings, so a developer's hooks, default branch or line
/// endings cannot change a fixture or a fetch. Git for Windows reads `/dev/null` as `NUL`.
pub const NO_GIT_SETTINGS: [(&str, &str); 2] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
];

pub fn json(out: &[u8]) -> serde_json::Value {
    serde_json::from_slice(out)
        .unwrap_or_else(|e| panic!("not json ({e}): {}", String::from_utf8_lossy(out)))
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Std::new("git")
        .envs(NO_GIT_SETTINGS)
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A new repository of roj's own files as they are on disk, for a test of what Git says of them.
/// A copy of roj may have no repository around it, as in a gate that judges one.
pub fn own_repository() -> TempDir {
    let repository = TempDir::new().unwrap();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let root = path_arg(crates.parent().unwrap());
    let git = |args: &[&str]| git(repository.path(), args);
    git(&["init", "--quiet"]);
    git(&["config", "core.worktree", &root]);
    // Git for Windows sets this. Without it a file that a Windows checkout turned into CRLF would
    // count as committed that way.
    git(&["-c", "core.autocrlf=true", "add", "--all"]);
    repository
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn skill_md(name: &str, description: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nRead the failing test first.\n"
    )
}

/// A collection with the given skill folders, committed. Returns its folder.
pub fn collection(base: &Path, folder: &str, skills: &[(&str, &str)]) -> PathBuf {
    let dir = base.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    for (name, desc) in skills {
        write(
            &dir,
            &format!("skills/{name}/SKILL.md"),
            &skill_md(name, desc),
        );
    }
    write(&dir, "LICENSE", "MIT License\n\nCopyright (c) 2026 Test\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir
}

/// The `file://` address of a folder.
pub fn file_url(dir: &Path) -> String {
    let path = path_arg(dir);
    // A file URL needs three slashes before a Windows drive letter.
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

/// A clone of `origin` beside it, made with `--depth 1`.
pub fn shallow_clone(origin: &Path, folder: &str) -> PathBuf {
    let base = origin.parent().unwrap();
    // Git ignores --depth for a folder it can copy from, unless --no-local is given.
    git(
        base,
        &[
            "clone",
            "-q",
            "--no-local",
            "--depth",
            "1",
            &path_arg(origin),
            folder,
        ],
    );
    let clone = base.join(folder);
    assert_eq!(
        git(&clone, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    clone
}

/// A `GIT_SSH_COMMAND` that runs the server's side of Git on this machine, whatever host is named.
pub fn ssh_to_this_machine(base: &Path) -> String {
    // Git passes the server's command as the last argument.
    write(
        base,
        "ssh.sh",
        "for last; do :; done\nexec sh -c \"$last\"\n",
    );
    format!("sh '{}'", path_arg(&base.join("ssh.sh")))
}

/// The server's side of Git for every fetch from a remote named `origin`. It counts its starts
/// and refuses after ten, so a fetch that starts itself again ends on any version of Git.
pub struct CountedServer {
    starts: PathBuf,
    script: PathBuf,
}

impl CountedServer {
    pub fn new(base: &Path) -> CountedServer {
        let starts = base.join("server-starts");
        write(
            base,
            "server.sh",
            &format!(
                "echo start >> '{0}'\n[ $(wc -l < '{0}') -le 10 ] || exit 1\nexec git upload-pack \"$@\"\n",
                path_arg(&starts)
            ),
        );
        CountedServer {
            starts,
            script: base.join("server.sh"),
        }
    }

    pub fn settings(&self) -> [(&'static str, String); 3] {
        [
            ("GIT_CONFIG_COUNT", "1".into()),
            ("GIT_CONFIG_KEY_0", "remote.origin.uploadpack".into()),
            (
                "GIT_CONFIG_VALUE_0",
                format!("sh '{}'", path_arg(&self.script)),
            ),
        ]
    }

    pub fn starts(&self) -> usize {
        std::fs::read_to_string(&self.starts).map_or(0, |s| s.lines().count())
    }
}

pub fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

pub fn path_arg(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Every folder and file under `dir`, with each file's bytes, for "nothing changed" checks.
pub fn snapshot(dir: &Path) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut std::collections::BTreeMap<String, Option<Vec<u8>>>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let rel = path_arg(path.strip_prefix(root).unwrap());
            if rel.ends_with("registry.lock") {
                continue;
            }
            if path.is_dir() {
                out.insert(rel, None);
                walk(root, &path, out);
            } else {
                out.insert(rel, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    // The registry lock file is made by every command that changes the registry, and by recovery, and holds
    // nothing, so it is left out, and the folders made only to hold it count as not there.
    let mut holders: Vec<String> = out
        .keys()
        .filter(|rel| dir.join(rel).join("registry.lock").exists())
        .flat_map(|rel| {
            let mut chain = vec![rel.clone()];
            let mut up = rel.as_str();
            while let Some((parent, _)) = up.rsplit_once('/') {
                chain.push(parent.to_string());
                up = parent;
            }
            chain
        })
        .collect();
    holders.sort_by_key(|rel| std::cmp::Reverse(rel.len()));
    holders.dedup();
    for rel in holders {
        if !out.keys().any(|k| k.starts_with(&format!("{rel}/"))) {
            out.remove(&rel);
        }
    }
    out
}

/// Replaces the one place `from` appears in the file, so an edit cannot silently miss.
pub fn replace(file: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(
        text.matches(from).count(),
        1,
        "{from:?} in {}",
        file.display()
    );
    std::fs::write(file, text.replace(from, to)).unwrap();
}

/// Fails naming each folder or file that appeared, went or changed between two snapshots.
pub fn assert_unchanged(
    before: &std::collections::BTreeMap<String, Option<Vec<u8>>>,
    after: &std::collections::BTreeMap<String, Option<Vec<u8>>>,
) {
    let mut diff = Vec::new();
    for (k, v) in after {
        match before.get(k) {
            None => diff.push(format!("added {k}")),
            Some(old) if old != v => diff.push(format!("changed {k}")),
            _ => {}
        }
    }
    diff.extend(
        before
            .keys()
            .filter(|k| !after.contains_key(*k))
            .map(|k| format!("removed {k}")),
    );
    assert!(diff.is_empty(), "{}", diff.join("\n"));
}

/// A PATH of `first` and a folder holding only the installed git, so a test decides which
/// other programs are found. Git's own folder is often a shared one such as `/usr/bin` or a
/// system profile's `bin`, which can hold the very programs a test expects to be missing.
pub fn path_with_git(first: &Path) -> std::ffi::OsString {
    std::env::join_paths([first.to_path_buf(), git_only(first, &installed_git())]).unwrap()
}

/// The installed git, as a program that starts from anywhere.
pub fn real_git() -> PathBuf {
    let git = installed_git();
    #[cfg(windows)]
    let git = git_for_windows(&git).join("cmd/git.exe");
    git
}

fn installed_git() -> PathBuf {
    let git_name = if cfg!(windows) { "git.exe" } else { "git" };
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join(git_name))
        .find(|g| g.is_file())
        .expect("git on the PATH")
}

/// A folder beside `first` with a link to `git`.
#[cfg(unix)]
fn git_only(first: &Path, git: &Path) -> PathBuf {
    let dir = first.parent().unwrap().join("git-only");
    let link = dir.join("git");
    if !link.exists() {
        std::fs::create_dir_all(&dir).unwrap();
        // Tests run in parallel and share this folder: the link may appear between the check
        // and here.
        match std::os::unix::fs::symlink(git, &link) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => panic!("{e}"),
            _ => {}
        }
    }
    dir
}

/// Git for Windows' `git.exe` finds its installation from the folder it sits in, so a link
/// elsewhere would not start. The one in `cmd` also finds the `sh` a fetch starts, which the
/// one Git Bash has first on its PATH does not.
#[cfg(windows)]
fn git_only(_first: &Path, git: &Path) -> PathBuf {
    git_for_windows(git).join("cmd")
}

/// The folder Git for Windows is installed in, for any `git` in it.
#[cfg(windows)]
fn git_for_windows(git: &Path) -> &Path {
    git.ancestors()
        .find(|dir| dir.join("cmd/git.exe").is_file())
        .expect("git from Git for Windows")
}

/// The shell an agent types its commands in: Git Bash on Windows.
fn shell() -> PathBuf {
    #[cfg(windows)]
    return git_for_windows(&installed_git()).join("bin/bash.exe");
    #[cfg(not(windows))]
    "sh".into()
}

/// An empty program named `name` in `dir` that the PATH lookup finds.
pub fn fake_program(dir: &Path, name: &str) {
    let file = if cfg!(windows) {
        dir.join(format!("{name}.exe"))
    } else {
        dir.join(name)
    };
    write(dir, &path_arg(file.strip_prefix(dir).unwrap()), "");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A project folder `name` under the scratch home: a Git working copy, so `roj` finds its root.
pub fn project(h: &Home, name: &str) -> PathBuf {
    let dir = h.dir.path().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    dir
}

/// Registers `pack` for the machine, skills and all, without asking.
pub fn register(h: &Home, pack: &Path) {
    h.roj()
        .args(["add", &path_arg(pack), "--yes", "--scope", "machine"])
        .assert()
        .success();
}

/// A collection of real-shaped skills with the descriptions of well-known ones, so a plain
/// text match has real words to match.
pub fn real_pack(h: &Home) -> PathBuf {
    collection(
        h.dir.path(),
        "pack",
        &[
            (
                "systematic-debugging",
                "Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes",
            ),
            (
                "test-driven-development",
                "Use when implementing any feature or bugfix, before writing implementation code",
            ),
            (
                "brainstorming",
                "Explores user intent, requirements and design before any creative work such as an idea",
            ),
            (
                "requesting-code-review",
                "Use when completing tasks or implementing major features, before merging to verify work meets requirements",
            ),
            (
                "refactoring",
                "Use when restructuring existing code without changing behavior, cleaning up duplication",
            ),
            (
                "writing-plans",
                "Use when you have a spec or requirements for a multi-step task, before touching code",
            ),
        ],
    )
}

/// `roj` run inside `dir` as `profile`, printing JSON.
pub fn roj_in(h: &Home, dir: &Path, profile: &str) -> Command {
    let mut cmd = h.roj();
    cmd.current_dir(dir).env("ROJ_PROFILE", profile);
    cmd
}

/// Runs a command that must exit 0 and returns its JSON output.
pub fn ok_json(cmd: &mut Command) -> serde_json::Value {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "exit {:?}: {}{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    json(&out.stdout)
}

/// A real pseudo-terminal, so the program's own terminal check decides: the end a person's
/// screen and keyboard hold, and the end a program is given.
#[cfg(unix)]
pub fn pseudo_terminal() -> (std::fs::File, std::fs::File) {
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use std::os::unix::ffi::OsStrExt;
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("no pseudo-terminal");
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.to_bytes()))
        .unwrap();
    (master.into(), slave)
}

/// The lines of a JSON Lines file, each parsed, so a torn line fails the test.
pub fn journal_lines(file: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("torn line {l:?}: {e}")))
        .collect()
}

/// Adds `text` to the machine's `roj.toml`, which already holds the registered sources.
pub fn append_machine_config(h: &Home, text: &str) {
    let file = h.config().join("roj.toml");
    std::fs::create_dir_all(h.config()).unwrap();
    let mut now = std::fs::read_to_string(&file).unwrap_or_default();
    now.push_str(text);
    std::fs::write(file, now).unwrap();
}

/// A project folder with a `roj.toml` holding `[checks]` of the given names and commands.
pub fn project_with_checks(h: &Home, name: &str, checks: &[(&str, &str)]) -> PathBuf {
    let dir = project(h, name);
    let mut text = String::from("version = 1\n[checks]\n");
    for (n, c) in checks {
        let quoted = c.replace('\\', "\\\\").replace('"', "\\\"");
        text.push_str(n);
        text.push_str(" = \"");
        text.push_str(&quoted);
        text.push_str("\"\n");
    }
    write(&dir, "roj.toml", &text);
    dir
}

/// `roj ledger new` with the plan on standard input; returns its JSON.
pub fn ledger_new(h: &Home, dir: &Path, kind: &str, need: &str, plan: &str) -> serde_json::Value {
    ok_json(
        roj_in(h, dir, "work")
            .args(["ledger", "new", "--need", need, "--kind", kind])
            .write_stdin(plan),
    )
}

/// The need of the run `planned_at_work` makes.
pub const WORDS: &str = "Maven fails with java.lang.OutOfMemoryError: Java heap space";

/// A run planned in `work`, its search for a known fix approved and under way, that has no
/// journal line yet.
pub fn planned_at_work(h: &Home) -> (PathBuf, String) {
    register(h, &real_pack(h));
    roj_probe(h)
        .args(["tool", "add", "probe", "--use", "search the wiki"])
        .assert()
        .success();
    let dir = project(h, "app");
    let plan = r#"{"steps":[
        {"job":"known-fix","tool":"probe"},
        {"job":"debug","skill":"pack/systematic-debugging"}]}"#;
    let made = ledger_new(h, &dir, "bug", WORDS, plan);
    let id = made["id"].as_str().unwrap().to_string();
    for args in [
        &["approve", &id, "--rev", "1"][..],
        &["approve", &id, "--rev", "1", "--step", "1"],
        &["state", &id, "--to", "running"],
        &["step", &id, "1", "--state", "running"],
    ] {
        ok_json(roj_in(h, &dir, "work").arg("ledger").args(args));
    }
    (dir, id)
}

/// Runs a command that must fail and returns its exit code and the error JSON.
pub fn fails(cmd: &mut Command) -> (i32, serde_json::Value) {
    let out = cmd.output().unwrap();
    assert!(!out.status.success(), "expected a failure");
    (out.status.code().unwrap(), json(&out.stdout))
}

/// The ledger file an id names, wherever the scratch home keeps it.
pub fn ledger_file(h: &Home, id: &str) -> PathBuf {
    for project in std::fs::read_dir(h.data().join("ledgers")).unwrap() {
        let f = project.unwrap().path().join(format!("{id}.md"));
        if f.is_file() {
            return f;
        }
    }
    panic!("no ledger {id}");
}

/// Compiles a program of the tests into `folder` of the one cargo keeps for integration tests,
/// then lets `lay_out` put a command beside it.
///
/// A runner such as nextest starts every test in its own process, so the build is guarded by a
/// file lock and skipped when the program is newer than what it is made from: rewriting a
/// program that another test is running fails on Windows, and fails with "text file busy" on
/// Linux. A new file is written under another name and renamed, so a reader never sees half of
/// one, and the program comes last, so a build cut short is done again.
pub fn built(
    folder: &str,
    name: &str,
    made_from: &[&str],
    lay_out: impl Fn(&Path, &Path),
) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let lock = std::fs::File::create(dir.join("build.lock")).unwrap();
    lock.lock().unwrap();
    let exe = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let from: Vec<PathBuf> = made_from
        .iter()
        .map(|f| Path::new(env!("CARGO_MANIFEST_DIR")).join(f))
        .collect();
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let fresh = modified(&exe).is_some() && from.iter().all(|f| modified(&exe) >= modified(f));
    if !fresh {
        let building = dir.join(format!("{name}-new{}", std::env::consts::EXE_SUFFIX));
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let status = Std::new(rustc)
            .args(["--edition", "2021", "-O", "-o"])
            .arg(&building)
            .arg(&from[0])
            .status()
            .unwrap();
        assert!(status.success(), "{} did not compile", made_from[0]);
        lay_out(&dir, &exe);
        std::fs::rename(&building, &exe).unwrap();
    }
    dir
}

/// Writes a command file under another name, then moves it to its own.
fn put_command(file: &Path, text: &str) {
    let writing = file.with_extension("new");
    std::fs::write(&writing, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&writing, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::rename(&writing, file).unwrap();
}

/// The folder holding `probe`, a real program (see `probe_program.rs`), and `shim`, a command
/// that starts it.
pub fn probe_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        built(
            "probe",
            "probe",
            &["tests/cli/probe_program.rs"],
            |dir, exe| {
                if cfg!(windows) {
                    let text = format!("@echo off\r\n\"{}\" %*\r\n", exe.display());
                    put_command(&dir.join("shim.cmd"), &text);
                } else {
                    let text = format!("#!/bin/sh\nexec '{}' \"$@\"\n", exe.display());
                    put_command(&dir.join("shim"), &text);
                }
            },
        )
    })
}

/// The folder to put on the PATH for `confluence`, the wiki tool the lookup tests start (see
/// `confluence_program.rs`). On Windows it holds what npm puts there: a shell script under the
/// bare name, which Windows cannot start, beside the `.cmd` it can.
pub fn wiki_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let made_from = [
            "tests/cli/confluence_program.rs",
            "../../fixtures/lookup/wiki/search-hit.txt",
            "../../fixtures/lookup/wiki/search-miss.txt",
            "../../fixtures/lookup/wiki/page.md",
            "../../fixtures/lookup/wiki/page-storage.xml",
            "../../fixtures/lookup/wiki/info.json",
        ];
        let dir = built("wiki", "answers", &made_from, |dir, exe| {
            let bin = dir.join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            let script = format!("#!/bin/sh\nexec '{}' \"$@\"\n", path_arg(exe));
            put_command(&bin.join("confluence"), &script);
            if cfg!(windows) {
                let text = format!("@echo off\r\n\"{}\" %*\r\n", exe.display());
                put_command(&bin.join("confluence.cmd"), &text);
            }
        });
        dir.join("bin")
    })
}

/// The folder to put on the PATH for `gitleaks`, which looks through search lines and through a
/// space's copy (see `gitleaks_program.rs`).
pub fn gitleaks_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let made_from = ["tests/cli/gitleaks_program.rs"];
        built("gitleaks", "gitleaks", &made_from, |_, _| {})
    })
}

/// The folder to put on the PATH for `jira` (see `jira_program.rs`).
pub fn jira_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let made_from = [
            "tests/cli/jira_program.rs",
            "../../fixtures/tickets/data-center.json",
            "../../fixtures/tickets/cloud.json",
            "../../fixtures/tickets/cloud-comment.json",
            "../../fixtures/tickets/list.json",
        ];
        built("jira", "jira", &made_from, |_, _| {})
    })
}

/// The program that stands in for a newer roj (see `newer_program.rs`).
pub fn newer_roj() -> PathBuf {
    let made_from = ["tests/cli/newer_program.rs"];
    built("newer", "newer", &made_from, |_, _| {})
        .join(format!("newer{}", std::env::consts::EXE_SUFFIX))
}

/// `roj` with the probe program on its PATH, as a tool would be.
pub fn roj_probe(h: &Home) -> Command {
    let mut cmd = h.roj();
    cmd.env("PATH", path_with_git(probe_dir()));
    cmd
}

/// What starting the probe by hand gives, to compare with what `roj run` passes on.
pub fn direct_probe(args: &[&str]) -> std::process::Output {
    Std::new(probe_dir().join(if cfg!(windows) { "probe.exe" } else { "probe" }))
        .args(args)
        .output()
        .unwrap()
}

/// Opening either end of a named pipe blocks until the other end is opened too.
#[cfg(unix)]
pub fn named_pipe(h: &Home, name: &str) -> PathBuf {
    let path = h.dir.path().join(name);
    make_fifo(&path);
    path
}

#[cfg(unix)]
pub fn make_fifo(path: &Path) {
    let made = Std::new("mkfifo").arg(path).status().unwrap();
    assert!(made.success(), "mkfifo {}: {made}", path.display());
}
