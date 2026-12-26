//! Intent: ADR-0037's lock timing: the registry lock is never held across a question, so a
//! command waiting for a person's answer holds no other command (add, update and
//! remove --unused). Layer: unit, because the end-to-end tests cannot drive a terminal; the
//! answer here is scripted and checks the lock while the question is open.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::ask::Ask;
use crate::commands::add::{AddArgs, add};
use crate::commands::remove::{RemoveUnusedArgs, remove_unused};
use crate::commands::update::{UpdateArgs, update};
use crate::paths::Dirs;
use crate::registry::Ctx;
use crate::registry_lock::acquire_within;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Says yes to each question, after trying to take the registry lock while it is open.
struct Probe<'a> {
    dirs: &'a Dirs,
    asked: u32,
    lock_was_free: bool,
}

impl<'a> Probe<'a> {
    fn new(dirs: &'a Dirs) -> Self {
        Probe {
            dirs,
            asked: 0,
            lock_was_free: true,
        }
    }

    fn open(&mut self) {
        self.asked += 1;
        self.lock_was_free &= acquire_within(self.dirs, Duration::from_millis(50)).is_ok();
    }
}

impl Ask for Probe<'_> {
    fn confirm(&mut self, _summary: &str, _question: &str) -> bool {
        self.open();
        true
    }
    fn choose(&mut self, _question: &str, _options: &[String]) -> Option<usize> {
        self.open();
        None
    }
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

/// Fixture: a one-skill source with a shell script and no licence, so adding it, and
/// updating it after the script changes, each ask for a yes.
fn source(base: &Path) -> std::path::PathBuf {
    let dir = base.join("pack");
    std::fs::create_dir_all(dir.join("skills/alpha/scripts")).unwrap();
    git(&dir, &["init", "-q"]);
    std::fs::write(
        dir.join("skills/alpha/SKILL.md"),
        "---\nname: alpha\ndescription: Read the failing test first\n---\n\n# alpha\n",
    )
    .unwrap();
    std::fs::write(dir.join("skills/alpha/scripts/run.sh"), "echo one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir
}

fn ctx(base: &Path) -> Ctx {
    let home = base.join("home");
    Ctx {
        dirs: Dirs {
            config: home.join("config"),
            data: home.join("data"),
        },
        cwd: base.to_path_buf(),
        root_override: None,
        profile_override: None,
        folder_names_project: true,
        progress: crate::progress::FetchProgress::default(),
    }
}

fn add_args(pack: &Path, yes: bool) -> AddArgs {
    AddArgs {
        target: pack.to_string_lossy().into_owned(),
        project: false,
        git_ref: None,
        pin: None,
        skills: Vec::new(),
        prefer: Vec::new(),
        yes,
        follow: None,
        adopt: None,
    }
}

/// Source: ADR-0037, the lock is taken after the yes: `add` asks whether to register
/// a source with a script while another command can still take the lock.
#[test]
fn add_holds_no_lock_while_it_asks() {
    let tmp = tempfile::tempdir().unwrap();
    let pack = source(tmp.path());
    let ctx = ctx(tmp.path());
    let mut ask = Probe::new(&ctx.dirs);
    add(&ctx, &add_args(&pack, false), &mut ask).unwrap();
    assert!(ask.asked >= 1, "add asked nothing");
    assert!(ask.lock_was_free, "the lock was held while add asked");
}

/// Source: ADR-0037, the lock is taken after the yes: `update` asks about a changed script
/// while another command can still take the lock.
#[test]
fn update_holds_no_lock_while_it_asks() {
    let tmp = tempfile::tempdir().unwrap();
    let pack = source(tmp.path());
    let ctx = ctx(tmp.path());
    add(&ctx, &add_args(&pack, true), &mut Probe::new(&ctx.dirs)).unwrap();
    std::fs::write(pack.join("skills/alpha/scripts/run.sh"), "echo two\n").unwrap();
    git(&pack, &["commit", "-qam", "change the script"]);
    let args = UpdateArgs {
        target: None,
        strict: false,
        resolve: None,
        yes: false,
        scope: None,
    };
    let (mut asked, mut free) = (0, true);
    update(&ctx, &args, &mut |_| {
        asked += 1;
        free &= acquire_within(&ctx.dirs, Duration::from_millis(50)).is_ok();
        true
    })
    .unwrap();
    assert!(asked >= 1, "update asked nothing");
    assert!(free, "the lock was held while update asked");
}

/// Source: ADR-0037, the lock is taken after the yes: `remove --unused` asks before it
/// removes while another command can still take the lock.
#[test]
fn remove_unused_holds_no_lock_while_it_asks() {
    let tmp = tempfile::tempdir().unwrap();
    let pack = source(tmp.path());
    let ctx = ctx(tmp.path());
    add(&ctx, &add_args(&pack, true), &mut Probe::new(&ctx.dirs)).unwrap();
    let mut ask = Probe::new(&ctx.dirs);
    let args = RemoveUnusedArgs {
        days: 0,
        scope: None,
        yes: false,
    };
    let done = remove_unused(&ctx, &args, &mut ask).unwrap();
    assert_eq!(done.removed, ["pack/alpha"]);
    assert_eq!(ask.asked, 1);
    assert!(ask.lock_was_free, "the lock was held while remove asked");
}
