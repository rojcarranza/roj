//! Intent: ADR-0014, "each has its own journal": a run's words reach only the journal of the
//! profile that made its plan, whichever command names the run. A bounded check: every pair of
//! the profile that planned and the one the command runs in, with each way to name a profile,
//! each kind of journal and each start the run's record can have. With no profile named (issue
//! #220, ADR-0050) the run names its own, and the words still reach no other journal.
//! Layer: unit, on the commands themselves, because the end-to-end tests start the program once
//! per case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::cheap_child::{Git, ran_cheaply};
use super::known_fix_waits::Heard;
use super::named_is_the_plan::{Yes, register};
use crate::commands::done::{DoneArgs, done};
use crate::commands::ledger::{
    LedgerApproveArgs, LedgerNewArgs, LedgerStateArgs, LedgerStepArgs, ledger_approve, ledger_new,
    ledger_state, ledger_step,
};
use crate::commands::load::{LoadArgs, load};
use crate::commands::run::{Input, RunArgs, run};
use crate::commands::tool::{ToolAddArgs, tool_add};
use crate::error::{Kind, Result};
use crate::journal::{Journal, Line};
use crate::ledger;
use crate::paths::Dirs;
use crate::profile::{self, Named as Holds, RunCommand};
use crate::registry::Ctx;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub(super) const WORDS: &str = "the payroll export fails for one customer";
const PLAN: &str = r#"{"steps":[{"job":"known-fix","tool":"git"},{"job":"debug"}]}"#;
pub(super) const ENDED: &str = "miss";
const PROFILES: [&str; 2] = ["work", "personal"];

/// Where the two profiles keep their journals: each its own, or both in the project's.
const STORES: [[&str; 2]; 5] = [
    ["local", "local"],
    ["local", "sync"],
    ["sync", "local"],
    ["sync", "sync"],
    ["project", "project"],
];

/// What names the profile a command runs in. Every setting with less say names the other one.
#[derive(Debug, Clone, Copy)]
enum Named {
    Flag,
    Project,
    Machine,
    /// Nothing does, so the run's own profile is found from its id.
    Nobody,
}

/// What the journals hold of the run before the command.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Start {
    Nothing,
    OwnLine,
    /// A line that a 1.x build wrote to the other profile's journal.
    LeakedLine,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Command {
    Step(&'static str, Option<&'static str>),
    /// The word of a search that ended, given again: the command that ended it was killed after
    /// it saved the run and before the journal had the word.
    Again(&'static str),
    Load,
    Run,
    Done(Option<&'static str>),
}

pub(super) const COMMANDS: [Command; 8] = [
    Command::Step("done", Some("hit")),
    Command::Step("done", Some("miss")),
    Command::Step("skipped", None),
    Command::Again(ENDED),
    Command::Load,
    Command::Run,
    Command::Done(None),
    Command::Done(Some("hit")),
];

pub(super) type Files = BTreeMap<String, Vec<u8>>;

/// Every file under `dir` but the empty lock files, named from `base` with forward slashes.
fn files(base: &Path, dir: &Path, out: &mut Files) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(base, &path, out);
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let empty_lock = bytes.is_empty() && path.extension().is_some_and(|e| e == "lock");
        if !empty_lock {
            let name = path.strip_prefix(base).unwrap().to_string_lossy();
            out.insert(name.replace('\\', "/"), bytes);
        }
    }
}

pub(super) fn read(home: &Path) -> Files {
    let mut out = Files::new();
    files(home, home, &mut out);
    out
}

/// Makes `home`, which holds `now`, hold `next`. Only what differs is written: a whole copy for
/// each case took minutes on GitHub's Windows runner.
pub(super) fn turn(home: &Path, now: &Files, next: &Files) {
    for name in now.keys().filter(|n| !next.contains_key(*n)) {
        std::fs::remove_file(home.join(name)).unwrap();
    }
    for (name, bytes) in next.iter().filter(|(n, b)| now.get(*n) != Some(*b)) {
        let file = home.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
}

fn ctx(home: &Path, flag: Option<&str>) -> Ctx {
    ctx_in(home, &home.join("project"), flag)
}

pub(super) fn ctx_in(home: &Path, folder: &Path, flag: Option<&str>) -> Ctx {
    Ctx {
        dirs: Dirs {
            config: home.join("config"),
            data: home.join("data"),
        },
        cwd: folder.into(),
        root_override: Some(folder.into()),
        profile_override: flag.map(str::to_string),
        folder_names_project: true,
        progress: crate::progress::FetchProgress::default(),
    }
}

fn other(profile: &str) -> &'static str {
    if profile == PROFILES[0] {
        PROFILES[1]
    } else {
        PROFILES[0]
    }
}

/// Writes who names `profile`, in the two files or by the flag this returns.
fn name_it(
    home: &Path,
    project: &str,
    named: Named,
    profile: &'static str,
) -> Option<&'static str> {
    let away = other(profile);
    let (flag, in_project, in_machine) = match named {
        Named::Flag => (Some(profile), Some(away), away),
        Named::Project => (None, Some(profile), away),
        Named::Machine => (None, None, profile),
        Named::Nobody => return None,
    };
    let line = |p: &str| format!("profile = \"{p}\"\n");
    let in_project = in_project.map(line).unwrap_or_default();
    std::fs::write(home.join("project/roj.toml"), in_project + project).unwrap();
    let machine = home.join("config/roj.toml");
    let text = std::fs::read_to_string(&machine).unwrap();
    std::fs::write(&machine, line(in_machine) + &text).unwrap();
    flag
}

/// A run planned in `profile` with its search under way, and the id it has.
fn plan(home: &Path, profile: &str, start: Start) -> String {
    let ctx = ctx(home, Some(profile));
    let id = planned(&ctx);
    match start {
        Start::Nothing => {}
        Start::OwnLine => give(&ctx, &id, Command::Load).unwrap(),
        Start::LeakedLine => {
            let led = ledger::find_ledger(&ctx, &id).unwrap().unwrap();
            let own = profile::memory(&ctx, profile).unwrap();
            let mut line = led.first_line(&ctx, &own, None).unwrap();
            line.profile = other(profile).into();
            let memory = profile::memory(&ctx, other(profile)).unwrap();
            let journal = Journal::open(&ctx, &memory).unwrap();
            journal.append(Some(&id), |_| Ok(line)).unwrap();
        }
    }
    id
}

/// A run planned at `ctx` with its search under way and no journal line, and the id it has.
pub(super) fn planned(ctx: &Ctx) -> String {
    let args = LedgerNewArgs {
        need: WORDS.into(),
        kind: "bug".into(),
        design: None,
        plan: PLAN.into(),
    };
    let id = ledger_new(ctx, &args).unwrap().id;
    for step in [None, Some(1)] {
        let args = LedgerApproveArgs {
            id: id.clone(),
            step,
            by_setting: false,
            rev: Some(1),
        };
        ledger_approve(ctx, &args, &mut Yes).unwrap();
    }
    let args = LedgerStateArgs {
        id: id.clone(),
        to: "running".into(),
        reason: None,
    };
    ledger_state(ctx, &args).unwrap();
    give(ctx, &id, Command::Step("running", None)).unwrap();
    id
}

fn step_one(
    ctx: &Ctx,
    id: &str,
    state: &str,
    proof: Option<String>,
    lookup: Option<&str>,
) -> Result<()> {
    let args = LedgerStepArgs {
        id: id.into(),
        step: 1,
        state: state.into(),
        proof,
        lookup: lookup.map(str::to_string),
    };
    ledger_step(ctx, &args).map(drop)
}

/// Gives one command as the program does, which first lets a run that is named pick the profile.
fn give_as_typed(ctx: &mut Ctx, id: &str, command: Command) -> Result<()> {
    let by = match command {
        Command::Step(..) | Command::Again(_) => RunCommand::Step,
        Command::Load => RunCommand::Load,
        Command::Run => RunCommand::Run,
        Command::Done(_) => RunCommand::Done,
    };
    ctx.find_profile(Holds::Run(id, by), "again")?;
    give(ctx, id, command)
}

/// Gives one command; a tool that was refused must not have started.
pub(super) fn give(ctx: &Ctx, id: &str, command: Command) -> Result<()> {
    match command {
        Command::Step(state, lookup) => {
            let proof = lookup.map(|_| "a title and a link".into());
            step_one(ctx, id, state, proof, lookup)
        }
        Command::Again(word) => step_one(ctx, id, "done", None, Some(word)),
        Command::Load => {
            let args = LoadArgs {
                names: vec!["pack/review".into()],
                scope: None,
                run: Some(id.into()),
                need: None,
                kind: None,
                host: None,
                playbook: None,
                mode: None,
            };
            load(ctx, &args).map(drop)
        }
        Command::Run => {
            let args = RunArgs {
                tool: "git".into(),
                args: vec!["version".into()],
                run: Some(id.into()),
                step: Some(1),
                host: None,
                input: Input::Null,
                no_terminal: false,
            };
            let mut heard = Heard::default();
            let ran = run(ctx, &args, &mut heard);
            assert_eq!(ran.is_ok(), !heard.0.is_empty(), "refused after it started");
            ran.map(|r| assert_eq!(r.record_error, None))
        }
        Command::Done(wiki) => {
            let args = DoneArgs {
                run: id.into(),
                outcome: "partial".into(),
                note: None,
                wiki: wiki.map(str::to_string),
            };
            done(ctx, &args).map(drop)
        }
    }
}

/// The lines with the run's words that `after` has more than `before`: file and profile.
pub(super) fn gained(before: &Files, after: &Files) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, bytes) in after {
        // The run's own file holds its words, and is no journal.
        if name.starts_with("data/ledgers/") {
            continue;
        }
        let text = String::from_utf8_lossy(bytes);
        let had = before
            .get(name)
            .map_or(0, |b| String::from_utf8_lossy(b).lines().count());
        for line in text.lines().skip(had).filter(|l| l.contains(WORDS)) {
            let line: Line = serde_json::from_str(line).unwrap();
            out.push((name.clone(), line.profile));
        }
    }
    out
}

/// The files of a computer that has one skill and one tool registered, to start each case from.
pub(super) fn first_home(base: &Path) -> Files {
    let home = base.join("first");
    let args = ToolAddArgs {
        name: "git".into(),
        use_line: "searches the wiki".into(),
        install: None,
        outside: false,
        project: false,
    };
    tool_add(&register(&home, &["review"]), &args).unwrap();
    // A synced journal names this once per computer, whichever command comes first.
    std::fs::write(home.join("data/machine-id"), "0f2a9c4e7b1d3856").unwrap();
    let mut all = read(&home);
    all.retain(|name, _| !name.starts_with("pack/"));
    all
}

#[test]
fn a_run_s_words_reach_only_the_journal_of_the_profile_that_planned_it() {
    let test = "commands::run_words_stay_apart::a_run_s_words_reach_only_the_journal_of_the_profile_that_planned_it";
    if ran_cheaply(test, Git::Found) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let first = first_home(tmp.path());
    let (accepted, refused) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for (n, stores) in STORES.iter().enumerate() {
            for planned in PROFILES {
                let (first, base) = (&first, tmp.path().join(format!("{n}-{planned}")));
                let (accepted, refused) = (&accepted, &refused);
                s.spawn(move || {
                    let (yes, no) = cases(first, &base, stores, planned);
                    accepted.fetch_add(yes, Relaxed);
                    refused.fetch_add(no, Relaxed);
                });
            }
        }
    });
    // Eight commands in five stores, two profiles and three ways to name one. In its own profile
    // a run takes each from three starts; in the other it is refused them all, but for the two
    // done commands left out after a leak. With no profile named it takes each once more.
    let round = STORES.len() * 2;
    assert_eq!(accepted.into_inner(), round * (3 + 1) * 8 * 3);
    assert_eq!(refused.into_inner(), round * 3 * (8 * 3 - 2));
}

/// Every case of one pair of stores and one profile that plans, each from the same files.
/// Returns how many commands were accepted and how many refused.
fn cases(first: &Files, base: &Path, stores: &[&str; 2], planned: &'static str) -> (usize, usize) {
    let shared = stores[0] == "project";
    let in_project = if shared {
        "[memory]\nstore = \"project\"\n"
    } else {
        ""
    };
    let (mut accepted, mut refused) = (0, 0);
    for start in [Start::Nothing, Start::OwnLine, Start::LeakedLine] {
        let home = base.join(format!("{start:?}"));
        turn(&home, &Files::new(), first);
        std::fs::create_dir_all(home.join("project")).unwrap();
        std::fs::write(home.join("project/roj.toml"), in_project).unwrap();
        if !shared {
            let machine = home.join("config/roj.toml");
            let mut text = std::fs::read_to_string(&machine).unwrap();
            for (profile, store) in PROFILES.iter().zip(stores) {
                write!(text, "[profiles.{profile}]\nmemory = \"{store}\"\n").unwrap();
            }
            std::fs::write(machine, text).unwrap();
        }
        let id = plan(&home, planned, start);
        let ready = read(&home);
        give(
            &ctx(&home, Some(planned)),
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
        for current in PROFILES {
            for named in [Named::Flag, Named::Project, Named::Machine, Named::Nobody] {
                if matches!(named, Named::Nobody) && current != planned {
                    continue;
                }
                for command in COMMANDS {
                    let own = current == planned;
                    // Ending a run its own journal knows is `roj done`'s older rule.
                    if !own && start == Start::LeakedLine && matches!(command, Command::Done(_)) {
                        continue;
                    }
                    let at = format!(
                        "{stores:?}: planned in {planned}, {start:?}, {command:?} in {current} by {named:?}"
                    );
                    let again = matches!(command, Command::Again(_));
                    let mut before = if again { &killed } else { &ready }.clone();
                    turn(&home, &now, &before);
                    let flag = name_it(&home, in_project, named, current);
                    for settings in ["config/roj.toml", "project/roj.toml"] {
                        let bytes = std::fs::read(home.join(settings)).unwrap();
                        before.insert(settings.into(), bytes);
                    }
                    let result = give_as_typed(&mut ctx(&home, flag), &id, command);
                    let after = read(&home);
                    if own {
                        result.unwrap_or_else(|e| panic!("{at}: {}", e.message));
                        let gained = gained(&before, &after);
                        assert_eq!(gained.len(), 1, "{at}: {gained:?}");
                        let (file, profile) = &gained[0];
                        let mine = match stores[usize::from(planned == PROFILES[1])] {
                            "local" => format!("data/journal/{planned}.jsonl"),
                            "sync" => format!("data/sync/{planned}/journal/"),
                            _ => "project/.roj/journal.jsonl".into(),
                        };
                        assert!(
                            file.starts_with(&mine) && profile == planned,
                            "{at}: {gained:?}"
                        );
                        accepted += 1;
                    } else {
                        let kind = result.expect_err(&at).kind;
                        let done = matches!(command, Command::Done(_));
                        assert_eq!(
                            kind,
                            if done { Kind::NotFound } else { Kind::Refused },
                            "{at}"
                        );
                        assert!(before == after, "{at}: a refusal changed a file");
                        refused += 1;
                    }
                    now = after;
                }
            }
        }
    }
    (accepted, refused)
}
