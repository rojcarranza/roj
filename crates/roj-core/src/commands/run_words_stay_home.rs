//! Intent: ADR-0015, "a project store shares needs with everyone who reads the repository": a
//! run's words reach a journal kept in a project's repository only when that project planned
//! the run, whichever command names it, and any other journal takes the run from every folder.
//! A bounded check: every way the current folder can relate to the plan's own, with each way to
//! keep a journal and with and without a line of the run in it.
//! Layer: unit, on the commands themselves, because the end-to-end tests start the program once
//! per case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::cheap_child::{Git, ran_cheaply};
use super::run_words_stay_apart::{
    COMMANDS, Command, ENDED, Files, WORDS, ctx_in, first_home, gained, give, planned, read, turn,
};
use crate::error::Kind;
use crate::journal::Journal;
use crate::ledger;
use crate::profile::{self, Memory, StoreKind};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const PROFILE: &str = "work";
const ADDRESS: &str = "https://github.com/acme/app.git";

/// The folder a command is given in, beside the one the run was planned in, which is `a/app`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Here {
    ItsOwn,
    /// A step of the plan gave the project its address, and with it another id.
    ItsOwnNowWithAnAddress,
    /// Another working copy of the repository, in a folder of another name.
    AClone,
    /// The project's folder, moved since; it has no address.
    MovedAway,
    AnotherProject,
    /// Another repository, in a folder of the same name.
    AnotherAddress,
    /// Another folder of the same name, neither with an address.
    ANamesake,
    /// As above, for a plan that a 1.x build made, which does not say its folder.
    ItsOwnByOldPlan,
    ACloneByOldPlan,
    AnotherProjectByOldPlan,
}

/// Each folder, and whether it is the project that planned the run.
const FOLDERS: [(Here, bool); 10] = [
    (Here::ItsOwn, true),
    (Here::ItsOwnNowWithAnAddress, true),
    (Here::AClone, true),
    (Here::MovedAway, true),
    (Here::AnotherProject, false),
    (Here::AnotherAddress, false),
    (Here::ANamesake, false),
    (Here::ItsOwnByOldPlan, true),
    (Here::ACloneByOldPlan, true),
    (Here::AnotherProjectByOldPlan, false),
];

/// Where the current folder's journal is kept, and which file says so.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Store {
    Local,
    Sync,
    SharedByTheProject,
    SharedByTheMachine,
    SharedByTheProfile,
}

const STORES: [Store; 5] = [
    Store::Local,
    Store::Sync,
    Store::SharedByTheProject,
    Store::SharedByTheMachine,
    Store::SharedByTheProfile,
];

impl Store {
    fn shared(self) -> bool {
        !matches!(self, Store::Local | Store::Sync)
    }

    /// What the project's `roj.toml` and the machine's say.
    fn settings(self) -> [&'static str; 2] {
        match self {
            Store::Local => ["", ""],
            Store::Sync => ["", "[profiles.work]\nmemory = \"sync\"\n"],
            Store::SharedByTheProject => ["[memory]\nstore = \"project\"\n", ""],
            Store::SharedByTheMachine => ["", "[memory]\nstore = \"project\"\n"],
            Store::SharedByTheProfile => ["", "[profiles.work]\nmemory = \"project\"\n"],
        }
    }
}

fn repository(folder: &Path, address: &str) {
    for args in [
        &["init", "-q", "--template="][..],
        &["remote", "add", "origin", address],
    ] {
        let out = process::Command::new("git")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .current_dir(folder)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
}

/// Plans a run in `a/app`, then makes the folder the commands are given in. Returns the run's
/// id, that folder and one that is the plan's own project.
fn plan_and_go(home: &Path, here: Here) -> (String, PathBuf, PathBuf) {
    let own = home.join("a/app");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(home.join("b")).unwrap();
    if matches!(
        here,
        Here::AClone | Here::ACloneByOldPlan | Here::AnotherAddress
    ) {
        repository(&own, ADDRESS);
    }
    let id = planned(&ctx_in(home, &own, Some(PROFILE)));
    let folder = match here {
        Here::ItsOwn | Here::ItsOwnByOldPlan | Here::ItsOwnNowWithAnAddress => own.clone(),
        Here::MovedAway | Here::AnotherAddress | Here::ANamesake => home.join("b/app"),
        Here::AClone | Here::ACloneByOldPlan => home.join("b/app-2"),
        Here::AnotherProject | Here::AnotherProjectByOldPlan => home.join("b/api"),
    };
    if here == Here::MovedAway {
        std::fs::rename(&own, &folder).unwrap();
        return (id, folder.clone(), folder);
    }
    std::fs::create_dir_all(&folder).unwrap();
    match here {
        Here::ItsOwnNowWithAnAddress | Here::AClone | Here::ACloneByOldPlan => {
            repository(&folder, ADDRESS);
        }
        Here::AnotherAddress => repository(&folder, "https://github.com/globex/app.git"),
        _ => {}
    }
    if matches!(
        here,
        Here::ItsOwnByOldPlan | Here::ACloneByOldPlan | Here::AnotherProjectByOldPlan
    ) {
        let ctx = ctx_in(home, &own, None);
        let file = ledger::find(&ctx, &id).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let old: Vec<&str> = text.lines().filter(|l| !l.starts_with("root: ")).collect();
        assert_eq!(old.len() + 1, text.lines().count());
        std::fs::write(&file, old.join("\n") + "\n").unwrap();
    }
    (id, folder, own)
}

#[test]
fn a_shared_journal_takes_only_the_runs_its_own_project_planned() {
    let test = "commands::run_words_stay_home::a_shared_journal_takes_only_the_runs_its_own_project_planned";
    if ran_cheaply(test, Git::Found) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let first = first_home(tmp.path());
    let (accepted, refused) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for (here, its_own) in FOLDERS {
            for store in STORES {
                let base = tmp.path().join(format!("{here:?}-{store:?}"));
                let (first, accepted, refused) = (&first, &accepted, &refused);
                s.spawn(move || {
                    let (yes, no) = cases(first, &base, here, its_own, store);
                    accepted.fetch_add(yes, Relaxed);
                    refused.fetch_add(no, Relaxed);
                });
            }
        }
    });
    // Eight commands, each from two starts. Four folders of another project are refused them
    // all in the three shared stores; every other pair takes them, but a plain done of a run
    // with no line yet, which no journal takes.
    let (others, shared) = (4, 3);
    let taken = FOLDERS.len() * STORES.len() - others * shared;
    assert_eq!(accepted.into_inner(), taken * (8 * 2 - 1));
    assert_eq!(refused.into_inner(), others * shared * 8 * 2 + taken);
}

/// Every case of one folder and one store, each from the same files. Returns how many commands
/// were accepted and how many refused.
fn cases(first: &Files, base: &Path, here: Here, its_own: bool, store: Store) -> (usize, usize) {
    let (mut accepted, mut refused) = (0, 0);
    for has_line in [false, true] {
        let home = base.join(format!("{has_line}"));
        turn(&home, &Files::new(), first);
        let [in_project, in_machine] = store.settings();
        let machine = home.join("config/roj.toml");
        let text = std::fs::read_to_string(&machine).unwrap();
        std::fs::write(&machine, text + in_machine).unwrap();
        let (id, folder, own) = plan_and_go(&home, here);
        std::fs::write(folder.join("roj.toml"), in_project).unwrap();
        let ctx = ctx_in(&home, &folder, Some(PROFILE));
        let led = ledger::find_ledger(&ctx, &id).unwrap().unwrap();
        let memory = profile::memory(&ctx, PROFILE).unwrap();
        if has_line {
            // As an older Roj wrote it, whichever project the journal is of.
            let local = Memory {
                kind: StoreKind::Local,
                ..memory.clone()
            };
            let line = led.first_line(&ctx, &local, None).unwrap();
            let journal = Journal::open(&ctx, &memory).unwrap();
            journal.append(Some(&id), |_| Ok(line)).unwrap();
        }
        let ready = read(&home);
        give(
            &ctx_in(&home, &own, Some(PROFILE)),
            &id,
            Command::Step("done", Some(ENDED)),
        )
        .unwrap();
        let mut now = read(&home);
        let mut killed = ready.clone();
        killed.extend(
            now.clone()
                .into_iter()
                .filter(|(n, _)| n.starts_with("data/ledgers/")),
        );
        for command in COMMANDS {
            let at = format!("{here:?}, {store:?}, a line: {has_line}, {command:?}");
            let again = matches!(command, Command::Again(_));
            let before = if again { &killed } else { &ready };
            turn(&home, &now, before);
            let result = give(&ctx, &id, command);
            let after = read(&home);
            let kept_out = store.shared() && !its_own;
            if kept_out || (command == Command::Done(None) && !has_line) {
                let kind = result.expect_err(&at).kind;
                let expected = if kept_out {
                    Kind::Refused
                } else {
                    Kind::NotFound
                };
                assert_eq!(kind, expected, "{at}");
                assert!(*before == after, "{at}: a refusal changed a file");
                refused += 1;
            } else {
                result.unwrap_or_else(|e| panic!("{at}: {}", e.message));
                let gained = gained(before, &after);
                assert_eq!(gained.len(), 1, "{at}: {WORDS} in {gained:?}");
                let folder = folder.strip_prefix(&home).unwrap().to_string_lossy();
                let mine = match store {
                    Store::Local => "data/journal/work.jsonl".into(),
                    Store::Sync => "data/sync/work/journal/".into(),
                    _ => format!("{}/.roj/journal.jsonl", folder.replace('\\', "/")),
                };
                assert!(gained[0].0.starts_with(&mine), "{at}: {gained:?}");
                accepted += 1;
            }
            now = after;
        }
    }
    (accepted, refused)
}
