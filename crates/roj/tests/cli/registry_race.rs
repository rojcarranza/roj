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

pub(super) mod concurrent {
    use super::super::held::*;
    use super::*;
    use std::ffi::OsString;
    use std::process::Output;
    use std::sync::mpsc;

    /// `PATH` with the stand-in `git` first.
    fn stand_in_first() -> OsString {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let dirs =
            std::iter::once(stand_in_dir().to_path_buf()).chain(std::env::split_paths(&path));
        std::env::join_paths(dirs).unwrap()
    }

    /// A command whose `git` is the stand-in, which is `real` but for the call it is held at.
    fn command(h: &Home, args: &[&str], path: &OsString, real: &Path) -> assert_cmd::Command {
        let mut cmd = h.roj();
        cmd.env("PATH", path)
            .env("ROJ_TEST_REAL_GIT", real)
            .args(args)
            .timeout(LIMIT);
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
        let command = |args| command(h, args, &stand_in_first(), &real_git());
        race_through(
            Gate::new(h),
            command(first_args),
            command(second_args),
            hold,
        )
    }

    fn race_through(
        gate: Gate,
        mut first: assert_cmd::Command,
        mut second: assert_cmd::Command,
        hold: Hold,
    ) -> Raced {
        match hold {
            Hold::Fetch => gate.holds_what_it_starts(&mut first),
            Hold::Write(n) => {
                gate.holds_itself(&mut first);
                first.env("ROJ_TEST_PAUSE_AT_INTENT_WRITE", n.to_string());
            }
            Hold::BeforeLock => {
                gate.holds_itself(&mut first);
                first.env("ROJ_TEST_PAUSE_BEFORE_LOCK", "1");
            }
        }
        second.env("ROJ_TEST_LOCK_WAITING", gate.waiting.path());
        let (tx, rx) = mpsc::channel();
        let signals: [(Pipe, Signal); 2] = [
            (gate.started, Event::Started),
            (gate.waiting, Event::Waiting),
        ];
        for (pipe, event) in signals {
            let tx = tx.clone();
            // A signal pipe nobody writes to keeps its reader blocked; the test process ends it.
            std::thread::spawn(move || tx.send(event(pipe.line())));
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
        let release = gate.release.let_go();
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
        Raced {
            first: first_out.unwrap(),
            second: second_out.unwrap(),
            waited,
        }
    }

    /// Runs `args` and, once that command has planned and is about to take the registry lock,
    /// does `meanwhile`, as a person or another program would, then lets it go on.
    pub(crate) fn while_held(h: &Home, args: &[&str], meanwhile: impl FnOnce()) -> Output {
        let gate = Gate::new(h);
        let mut command = h.roj();
        command.args(args).env("ROJ_TEST_PAUSE_BEFORE_LOCK", "1");
        gate.holds_itself(&mut command);
        gate.hold(command, meanwhile)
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

    fn two_adds(h: &Home, gate: Gate, path: &OsString) -> Raced {
        let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
        let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
        let add = |repo| {
            let args = ["add", &path_arg(repo), "--yes"];
            command(h, &args, path, &real_git())
        };
        race_through(gate, add(&alpha_repo), add(&beta_repo), Hold::Fetch)
    }

    /// Source: issue #79, a race test that hung in a gate run: the stand-in `git` needed `mkdir`
    /// and `cat`, and nothing held the command when `cat` could not start. With only the
    /// stand-in on the path, a hold that needs another program breaks every time.
    #[test]
    fn a_command_is_held_without_starting_another_program() {
        let h = Home::new();
        let raced = two_adds(&h, Gate::new(&h), &stand_in_dir().into());
        both_ok(&raced);
        assert!(!raced.waited, "the first command was held past its fetch");
    }

    /// Source: issue #115: the stand-in cut the real git's path at a space in a folder name.
    #[cfg(unix)]
    #[test]
    fn the_stand_in_reaches_a_git_in_a_folder_with_a_space() {
        let h = Home::new();
        let spaced = h.dir.path().join("git with space");
        std::fs::create_dir(&spaced).unwrap();
        std::os::unix::fs::symlink(real_git(), spaced.join("git")).unwrap();
        let out = std::process::Command::new(stand_in())
            .arg("--version")
            .env("ROJ_TEST_REAL_GIT", spaced.join("git"))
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
        two_adds(&h, Gate::that_does_not_hold(&h), &stand_in_first());
    }
}

/// Source: design-check finding R1, `repro-add-add`: the slower add saved the lock it read before the
/// faster one finished, so the faster collection's skill was left unmanaged.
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

fn conflict(out: &std::process::Output) {
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(json(&out.stdout)["error"]["kind"], "conflict", "{out:?}");
}

/// Source: ADR-0037, re-read under the lock: an add that planned a new source finds it
/// registered by another command and refuses, instead of registering it twice.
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
