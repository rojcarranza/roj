//! Intent: the registry survives two commands at once and a kill part-way (design-check
//! findings R1 and R2, ADR-0037): add, update, update --undo and remove that run together all
//! take effect, and a command killed part-way leaves nothing half done once the next command
//! has run. Each test names its source: a reproduction of the finding with the real program.
//! Layer: end to end, because each fact is about files two real programs write.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::Path;

fn listed(h: &Home) -> serde_json::Value {
    json(&h.roj().arg("list").assert().success().get_output().stdout)
}

fn skill(listed: &serde_json::Value, name: &str) -> Option<serde_json::Value> {
    listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .cloned()
}

fn add(h: &Home, c: &Path) {
    h.roj()
        .args(["add", &path_arg(c), "--yes"])
        .assert()
        .success();
}

fn moved(c: &Path, skill: &str, line: &str) -> String {
    write(
        c,
        &format!("skills/{skill}/SKILL.md"),
        &skill_md(skill, line),
    );
    git(c, &["commit", "-qam", line]);
    head(c)
}

/// Everything the registry is made of: files and their bytes, without scratch folders a killed
/// command may leave and without empty folders, which hold nothing to be half done.
fn registry(h: &Home) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    let mut all = snapshot(&h.config());
    for file in ["roj.toml", "roj.lock"] {
        // The project's own registry files, when it has them.
        all.insert(
            format!("project/{file}"),
            std::fs::read(h.dir.path().join(file)).ok(),
        );
    }
    all.extend(
        snapshot(&h.data())
            .into_iter()
            .filter(|(k, _)| !k.starts_with("tmp")),
    );
    let files: Vec<String> = all
        .iter()
        .filter(|(_, v)| v.is_some())
        .map(|(k, _)| k.clone())
        .collect();
    all.retain(|k, v| v.is_some() || files.iter().any(|f| f.starts_with(&format!("{k}/"))));
    all
}

#[cfg(unix)]
pub(super) mod concurrent {
    use super::*;
    use std::path::PathBuf;
    use std::process::Output;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Longer than the two minutes a command waits for the registry lock, so that its own error
    /// shows first. A command still running then is ended, and the test fails instead of
    /// holding up the whole gate.
    const LIMIT: Duration = Duration::from_secs(150);

    /// What the stand-in `git` does to be held: it says it is in its fetch and waits to be let
    /// go. Shell built-ins only, because another program may fail to start: without `cat` the
    /// command was not held, and the test waited forever for it to read the pipe.
    const HELD: &str =
        "echo > \"$ROJ_TEST_GATE/started\"\n  read -r _ < \"$ROJ_TEST_GATE/release\"";

    /// Names for the three named pipes the test and the commands signal through, so nobody
    /// polls or sleeps: the stand-in `git` says it is in its fetch, waits to be let go, and
    /// the second command says it is waiting for the registry lock.
    struct Gate {
        dir: PathBuf,
        /// The raced commands' `PATH`, the stand-in's folder first.
        path: String,
    }

    const NOT_HELD: &str = "the held command did not wait to be let go";
    const ENDED_EARLY: &str = "the held command ended before it reached its hold point";
    const NO_LINE: &str = "a command signalled without a line, which macOS can lose";

    impl Gate {
        fn pipe(&self, name: &str) -> PathBuf {
            self.dir.join(name)
        }
    }

    fn real_git() -> PathBuf {
        let found = String::from_utf8(
            std::process::Command::new("sh")
                .args(["-c", "command -v git"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        PathBuf::from(found.trim())
    }

    /// A `git` that runs `hold` on the first call of the command that carries `ROJ_TEST_GATE`,
    /// so one command is known to be in the middle of its fetch.
    fn shim(h: &Home, hold: &str) -> Gate {
        shim_around(h, hold, &real_git())
    }

    fn shim_around(h: &Home, hold: &str, real: &Path) -> Gate {
        use std::os::unix::fs::PermissionsExt;
        let bin = h.dir.path().join("shim");
        let dir = h.dir.path().join("gate");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["started", "release", "waiting"] {
            let made = std::process::Command::new("mkfifo")
                .arg(dir.join(name))
                .status()
                .unwrap();
            assert!(made.success());
        }
        // Under `set -C` a file that exists is not written over, so only the first call makes it.
        let script = format!(
            "#!/bin/sh\nset -C\nif [ -n \"$ROJ_TEST_GATE\" ] && {{ true > \"$ROJ_TEST_GATE/once\"; }} 2>/dev/null; then\n  {hold}\nfi\nexec '{}' \"$@\"\n",
            real.display()
        );
        std::fs::write(bin.join("git"), script).unwrap();
        std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        Gate {
            path: format!("{}:{path}", bin.display()),
            dir,
        }
    }

    fn command(h: &Home, args: &[&str], gate: &Gate) -> assert_cmd::Command {
        let mut cmd = h.roj();
        cmd.env("PATH", &gate.path).args(args).timeout(LIMIT);
        cmd
    }

    enum Event {
        Started(String),
        Waiting(String),
        First(Output),
        Second(Output),
    }

    type Signal = fn(String) -> Event;

    /// Where the first command is held.
    #[derive(Clone, Copy)]
    pub(crate) enum Hold {
        /// Inside its fetch, before it has any reason to take the registry lock.
        Fetch,
        /// At its n-th write of the intent file, which it makes while it holds the lock.
        Write(usize),
        /// After it planned and was told yes, just before it takes the lock.
        BeforeLock,
    }

    pub(crate) struct Raced {
        pub(super) first: Output,
        pub(super) second: Output,
        /// The second command had to wait for the registry lock.
        pub(super) waited: bool,
    }

    /// Runs `first_args` and, once that command is stopped at `hold`, `second_args`; then lets
    /// the first go on as soon as the second is either waiting for the registry lock or finished.
    pub(crate) fn race(h: &Home, first_args: &[&str], second_args: &[&str], hold: Hold) -> Raced {
        race_through(&shim(h, HELD), h, first_args, second_args, hold)
    }

    fn race_through(
        gate: &Gate,
        h: &Home,
        first_args: &[&str],
        second_args: &[&str],
        hold: Hold,
    ) -> Raced {
        let mut first = command(h, first_args, gate);
        match hold {
            Hold::Fetch => first.env("ROJ_TEST_GATE", &gate.dir),
            Hold::Write(n) => first
                .env("ROJ_TEST_PAUSE_DIR", &gate.dir)
                .env("ROJ_TEST_PAUSE_AT_INTENT_WRITE", n.to_string()),
            Hold::BeforeLock => first
                .env("ROJ_TEST_PAUSE_DIR", &gate.dir)
                .env("ROJ_TEST_PAUSE_BEFORE_LOCK", "1"),
        };
        let mut second = command(h, second_args, gate);
        second.env("ROJ_TEST_LOCK_WAITING", gate.pipe("waiting"));
        let (tx, rx) = mpsc::channel();
        let signals: [(&str, Signal); 2] =
            [("started", Event::Started), ("waiting", Event::Waiting)];
        let mut readers = Vec::new();
        for (name, event) in signals {
            let (tx, pipe) = (tx.clone(), gate.pipe(name));
            readers.push((
                name,
                std::thread::spawn(move || tx.send(event(signal(pipe))).unwrap()),
            ));
        }
        let tx1 = tx.clone();
        let t1 = std::thread::spawn(move || tx1.send(Event::First(first.output().unwrap())));
        loop {
            match rx.recv().unwrap() {
                Event::Started(line) => {
                    assert!(!line.is_empty(), "{NO_LINE}");
                    break;
                }
                Event::First(o) => panic!("{ENDED_EARLY}: {o:?}"),
                _ => {}
            }
        }
        let tx2 = tx.clone();
        let t2 = std::thread::spawn(move || tx2.send(Event::Second(second.output().unwrap())));
        let mut second_out = None;
        let mut waited = false;
        // The second command is waiting for the lock, or it did not need to.
        loop {
            match rx.recv().unwrap() {
                Event::Waiting(line) => {
                    assert!(!line.is_empty(), "{NO_LINE}");
                    waited = true;
                    break;
                }
                Event::Second(o) => {
                    second_out = Some(o);
                    break;
                }
                Event::First(o) => panic!("{NOT_HELD}: {o:?}"),
                Event::Started(_) => {}
            }
        }
        let release = let_go(gate.pipe("release"));
        let mut first_out = None;
        while first_out.is_none() || second_out.is_none() {
            match rx.recv().unwrap() {
                Event::First(o) => first_out = Some(o),
                Event::Second(o) => second_out = Some(o),
                _ => {}
            }
        }
        t1.join().unwrap().unwrap();
        t2.join().unwrap().unwrap();
        assert!(release.was_read(), "{NOT_HELD}");
        // A signal pipe nobody wrote to keeps its reader blocked; the test process ends it.
        drop(readers);
        Raced {
            first: first_out.unwrap(),
            second: second_out.unwrap(),
            waited,
        }
    }

    /// Runs `args` and, once that command has planned and is about to take the registry lock,
    /// does `meanwhile`, as a person or another program would, then lets it go on.
    pub(crate) fn while_held(h: &Home, args: &[&str], meanwhile: impl FnOnce()) -> Output {
        let gate = shim(h, HELD);
        let mut first = command(h, args, &gate);
        first
            .env("ROJ_TEST_PAUSE_DIR", &gate.dir)
            .env("ROJ_TEST_PAUSE_BEFORE_LOCK", "1");
        let (tx, rx) = mpsc::channel();
        let (started, pipe) = (tx.clone(), gate.pipe("started"));
        // Left blocked, and ended with the test process, when the command is never held.
        std::thread::spawn(move || started.send(Event::Started(signal(pipe))).unwrap());
        let run = std::thread::spawn(move || tx.send(Event::First(first.output().unwrap())));
        match rx.recv().unwrap() {
            Event::Started(line) => assert!(!line.is_empty(), "{NO_LINE}"),
            Event::First(o) => panic!("{ENDED_EARLY}: {o:?}"),
            Event::Waiting(_) | Event::Second(_) => unreachable!("only one command runs"),
        }
        meanwhile();
        let release = let_go(gate.pipe("release"));
        let Event::First(out) = rx.recv().unwrap() else {
            unreachable!("the command signals once");
        };
        run.join().unwrap().unwrap();
        assert!(release.was_read(), "{NOT_HELD}");
        out
    }

    pub(crate) fn both_ok(raced: &Raced) {
        for o in [&raced.first, &raced.second] {
            assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
        }
    }

    fn two_adds(h: &Home, gate: &Gate) -> Raced {
        let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
        let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
        race_through(
            gate,
            h,
            &["add", &path_arg(&alpha_repo), "--yes"],
            &["add", &path_arg(&beta_repo), "--yes"],
            Hold::Fetch,
        )
    }

    /// Source: issue #79, a race test that hung in a gate run: the stand-in `git` needed `mkdir`
    /// and `cat`, and nothing held the command when `cat` could not start. With only the
    /// stand-in on the path, a hold that needs another program breaks every time.
    #[test]
    fn a_command_is_held_without_starting_another_program() {
        let h = Home::new();
        let mut gate = shim(&h, HELD);
        gate.path = path_arg(&h.dir.path().join("shim"));
        let raced = two_adds(&h, &gate);
        both_ok(&raced);
        assert!(!raced.waited, "the first command was held past its fetch");
    }

    /// Source: issue #115: the stand-in cut the real git's path at a space in a folder name.
    #[test]
    fn the_stand_in_reaches_a_git_in_a_folder_with_a_space() {
        let h = Home::new();
        let spaced = h.dir.path().join("git with space");
        std::fs::create_dir(&spaced).unwrap();
        std::os::unix::fs::symlink(real_git(), spaced.join("git")).unwrap();
        shim_around(&h, HELD, &spaced.join("git"));
        let out = std::process::Command::new(h.dir.path().join("shim/git"))
            .arg("--version")
            .env_remove("ROJ_TEST_GATE")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(out.stdout.starts_with(b"git version "), "{out:?}");
    }

    /// Source: issue #79: the test waited forever to let go a command that was not held.
    #[test]
    #[should_panic(expected = "the held command did not wait to be let go")]
    fn a_command_that_is_not_held_fails_the_race_instead_of_hanging_it() {
        let h = Home::new();
        let gate = shim(&h, "echo > \"$ROJ_TEST_GATE/started\"");
        two_adds(&h, &gate);
    }
}

/// Source: design-check finding R1, `repro-add-add`: the slower add saved the lock it read before the
/// faster one finished, so the faster collection's skill was left unmanaged.
#[cfg(unix)]
#[test]
fn two_adds_at_once_register_both_collections() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    let raced = concurrent::race(
        &h,
        &["add", &path_arg(&alpha_repo), "--yes"],
        &["add", &path_arg(&beta_repo), "--yes"],
        concurrent::Hold::Fetch,
    );
    concurrent::both_ok(&raced);
    assert!(
        !raced.waited,
        "the second command waited for the lock during the first one's fetch"
    );
    let l = listed(&h);
    assert_eq!(skill(&l, "alpha/alpha-skill").unwrap()["state"], "current");
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    assert!(lock.contains("alpha/alpha-skill") && lock.contains("beta/beta-skill"));
}

/// Source: design-check finding R1, `repro-update-add`: an update that finished during a slow add was
/// overwritten, leaving the skill behind and its undo refused.
#[cfg(unix)]
#[test]
fn an_update_during_an_add_is_kept_and_can_be_undone() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    let new = moved(&alpha_repo, "alpha-skill", "First, reworded.");
    let raced = concurrent::race(
        &h,
        &["add", &path_arg(&beta_repo), "--yes"],
        &["update", "alpha", "--yes"],
        concurrent::Hold::Fetch,
    );
    concurrent::both_ok(&raced);
    assert!(
        !raced.waited,
        "the second command waited for the lock during the first one's fetch"
    );
    let l = listed(&h);
    let alpha = skill(&l, "alpha/alpha-skill").unwrap();
    assert_eq!(alpha["state"], "current");
    assert_eq!(alpha["commit"], new);
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
    h.roj().args(["update", "--undo"]).assert().success();
}

/// Source: design-check finding R1 (RemoveAdd): a removal during a slow add came back with the add's save.
#[cfg(unix)]
#[test]
fn a_removal_during_an_add_stays_removed() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    let raced = concurrent::race(
        &h,
        &["add", &path_arg(&beta_repo), "--yes"],
        &["remove", "alpha/alpha-skill"],
        concurrent::Hold::Fetch,
    );
    concurrent::both_ok(&raced);
    assert!(
        !raced.waited,
        "the second command waited for the lock during the first one's fetch"
    );
    let l = listed(&h);
    assert!(skill(&l, "alpha/alpha-skill").is_none(), "{l}");
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
    h.roj().args(["remove", "--undo"]).assert().success();
    assert!(skill(&listed(&h), "alpha/alpha-skill").is_some());
}

/// Source: design-check finding R1 (UndoAdd): an update undone during a slow add was written back.
#[cfg(unix)]
#[test]
fn an_update_undo_during_an_add_stays_undone() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    let old = head(&alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    h.roj()
        .args(["update", "alpha", "--yes"])
        .assert()
        .success();
    let raced = concurrent::race(
        &h,
        &["add", &path_arg(&beta_repo), "--yes"],
        &["update", "--undo"],
        concurrent::Hold::Fetch,
    );
    concurrent::both_ok(&raced);
    assert!(
        !raced.waited,
        "the second command waited for the lock during the first one's fetch"
    );
    let l = listed(&h);
    assert_eq!(skill(&l, "alpha/alpha-skill").unwrap()["commit"], old);
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
}

/// The program ended itself with `abort`: SIGABRT on Unix, a fast-fail exit code on Windows.
#[cfg(debug_assertions)]
fn aborted(out: &std::process::Output) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        out.status.signal() == Some(6)
    }
    #[cfg(windows)]
    {
        out.status.code() == Some(0xC000_0409_u32.cast_signed())
    }
}

/// Runs `args` killed after its 1st, 2nd, 3rd ... write of the intent record, until one run
/// ends on its own. After each kill the next command must find the registry as it was
/// before the command started (R2). Returns how many kills were tried.
#[cfg(debug_assertions)]
fn killed_everywhere(h: &Home, args: &[&str]) -> usize {
    let before = registry(h);
    let before_list = listed(h);
    for n in 1..60 {
        let out = h
            .roj()
            .env("ROJ_TEST_ABORT_AFTER_INTENT_WRITES", n.to_string())
            .args(args)
            .output()
            .unwrap();
        if out.status.success() {
            assert!(n > 3, "the command never reached its intent record");
            return n - 1;
        }
        assert!(aborted(&out), "failed instead of killed: {out:?}");
        let after_list = listed(h);
        assert_eq!(after_list, before_list, "after a kill at write {n}");
        assert_unchanged(&before, &registry(h));
    }
    panic!("never finished");
}

/// Source: design-check finding R2, `repro-crash-update`: a kill between install and lock save left the
/// skill behind with no undo record.
#[cfg(debug_assertions)]
#[test]
fn a_killed_update_is_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    killed_everywhere(&h, &["update", "alpha", "--yes"]);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
    h.roj().args(["update", "--undo"]).assert().success();
}

/// Source: the bug where recovery went on after a step it could not do: a folder that refused
/// the move back made it delete the undo folder, and the person's edited copy inside it.
#[cfg(all(unix, debug_assertions))]
#[test]
fn a_recovery_that_cannot_move_a_skill_back_keeps_the_persons_copy() {
    use std::os::unix::fs::PermissionsExt;
    let updated = || {
        let h = Home::new();
        let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
        add(&h, &alpha_repo);
        let work = h.work_copy("alpha", "alpha-skill");
        write(&work, "notes.md", "my own notes");
        moved(&alpha_repo, "alpha-skill", "First, reworded.");
        (h, work)
    };
    let update = ["update", "alpha", "--yes"];
    let kills = killed_everywhere(&updated().0, &update);
    let (h, work) = updated();
    let before = registry(&h);
    let out = h
        .roj()
        .env("ROJ_TEST_ABORT_AFTER_INTENT_WRITES", kills.to_string())
        .args(update)
        .output()
        .unwrap();
    assert!(aborted(&out), "{out:?}");

    let folder = work.parent().unwrap();
    let mode = |m| std::fs::set_permissions(folder, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let refused = h.roj().arg("list").output().unwrap();
    mode(0o755);
    let said = String::from_utf8_lossy(&refused.stdout) + String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success(), "{said}");
    assert!(said.contains("could not put back everything"), "{said}");

    listed(&h);
    assert_eq!(
        std::fs::read_to_string(work.join("notes.md")).unwrap(),
        "my own notes"
    );
    assert_unchanged(&before, &registry(&h));
}

/// Source: design-check finding R2 (CrashAdd): a kill after the copies were made left an unmanaged skill.
#[cfg(debug_assertions)]
#[test]
fn a_killed_add_is_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    killed_everywhere(&h, &["add", &path_arg(&alpha_repo), "--yes"]);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
}

/// Source: tech spec `roj add --adopt` with ADR-0037: a kill while adopting a working copy where
/// it is must roll back to the unmanaged copy and never delete the person's files.
#[cfg(debug_assertions)]
#[test]
fn a_killed_adopt_in_place_leaves_the_persons_copy() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let mine = skill_md("alpha-skill", "First, in my words.");
    write(
        &h.data(),
        "store/work/machine/alpha/alpha-skill/SKILL.md",
        &mine,
    );
    let work = h.work_copy("alpha", "alpha-skill");
    killed_everywhere(
        &h,
        &[
            "add",
            &path_arg(&alpha_repo),
            "--adopt",
            &path_arg(&work),
            "--yes",
        ],
    );
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "edited"
    );
    assert_eq!(
        std::fs::read_to_string(work.join("SKILL.md")).unwrap(),
        mine
    );
}

/// Source: design-check finding R2 (CrashRemove): a kill part-way left a skill missing from the store
/// but still in the lock.
#[cfg(debug_assertions)]
#[test]
fn a_killed_removal_and_its_undo_are_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    killed_everywhere(&h, &["remove", "alpha/alpha-skill"]);
    assert!(skill(&listed(&h), "alpha/alpha-skill").is_none());
    killed_everywhere(&h, &["remove", "--undo"]);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
}

/// Source: design-check finding R2 (the crash model of update, undo): an undo killed part-way must not half undo.
#[cfg(debug_assertions)]
#[test]
fn a_killed_update_undo_is_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    let old = head(&alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    h.roj()
        .args(["update", "alpha", "--yes"])
        .assert()
        .success();
    killed_everywhere(&h, &["update", "--undo"]);
    let alpha = skill(&listed(&h), "alpha/alpha-skill").unwrap();
    assert_eq!(
        (alpha["state"].as_str(), alpha["commit"].as_str()),
        (Some("current"), Some(old.as_str()))
    );
}

/// Source: ADR-0037 (an undo in two scopes is one all-or-nothing step, and a finished undo
/// leaves no record to use again): a kill part-way through an undo that spans the machine and
/// the project puts both back, and a second undo after a finished one finds nothing.
#[cfg(debug_assertions)]
#[test]
fn a_killed_undo_across_two_scopes_puts_both_back_and_a_finished_one_leaves_no_record() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    h.roj()
        .args(["add", &path_arg(&beta_repo), "--project", "--yes"])
        .assert()
        .success();
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    moved(&beta_repo, "beta-skill", "Second, reworded.");
    h.roj().args(["update", "--yes"]).assert().success();
    killed_everywhere(&h, &["update", "--undo"]);
    let out = h
        .roj()
        .args(["update", "--undo"])
        .assert()
        .failure()
        .get_output()
        .stdout
        .clone();
    assert_eq!(json(&out)["error"]["kind"], "not-found");
}

/// Source: ADR-0037, one registry lock: a command that holds the lock while it writes keeps a
/// second one out until it is done, so the second reads what the first saved.
#[cfg(unix)]
#[test]
fn a_command_in_the_middle_of_its_writes_keeps_another_one_waiting() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    let raced = concurrent::race(
        &h,
        &["add", &path_arg(&alpha_repo), "--yes"],
        &["add", &path_arg(&beta_repo), "--yes"],
        concurrent::Hold::Write(2),
    );
    concurrent::both_ok(&raced);
    assert!(raced.waited, "the second command did not wait for the lock");
    let l = listed(&h);
    assert_eq!(skill(&l, "alpha/alpha-skill").unwrap()["state"], "current");
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
}

#[cfg(unix)]
fn conflict(out: &std::process::Output) {
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(json(&out.stdout)["error"]["kind"], "conflict", "{out:?}");
}

/// Source: ADR-0037, re-read under the lock: an add that planned a new source finds it
/// registered by another command and refuses, instead of registering it twice.
#[cfg(unix)]
#[test]
fn an_add_whose_source_was_added_meanwhile_is_refused() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let raced = concurrent::race(
        &h,
        &["add", &path_arg(&alpha_repo), "--yes"],
        &["add", &path_arg(&alpha_repo), "--yes"],
        concurrent::Hold::BeforeLock,
    );
    assert!(raced.second.status.success());
    conflict(&raced.first);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
}

/// Source: ADR-0037, re-read under the lock: an update planned for a skill that another
/// command removed meanwhile is refused and the removal stays.
#[cfg(unix)]
#[test]
fn an_update_of_a_skill_removed_meanwhile_is_refused_and_the_removal_stays() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    let raced = concurrent::race(
        &h,
        &["update", "alpha", "--yes"],
        &["remove", "alpha/alpha-skill"],
        concurrent::Hold::BeforeLock,
    );
    assert!(raced.second.status.success());
    conflict(&raced.first);
    assert!(skill(&listed(&h), "alpha/alpha-skill").is_none());
}

/// Source: ADR-0037, re-read under the lock: skills the person said yes to for removal are
/// found again, and a removal that another command already made is refused.
#[cfg(unix)]
#[test]
fn an_unused_removal_of_a_skill_removed_meanwhile_is_refused() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    let raced = concurrent::race(
        &h,
        &["remove", "--unused", "--days", "1", "--yes"],
        &["remove", "alpha/alpha-skill"],
        concurrent::Hold::BeforeLock,
    );
    assert!(raced.second.status.success());
    conflict(&raced.first);
}
