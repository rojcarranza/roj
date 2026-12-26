//! Intent: ADR-0046's rules for the search of the person's wiki, tried in every order of
//! the commands that move a run or its steps, start its tool or run its checks, with the plan
//! changed at most once: the search never starts
//! without the yes given to it as it now stands; and what the wiki said is never in the
//! journal, nor in the run's file once the search or the run is over.
//! A bounded check: it walks every state those commands reach, however long the order, so
//! nothing is sampled.
//! Layer: unit, on the commands themselves, because the end-to-end tests start the program once
//! per command and the walk gives thousands.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::ask::Ask;
use crate::commands::check::{CheckArgs, check};
use crate::commands::done::{DoneArgs, done};
use crate::commands::ledger::{
    LedgerApproveArgs, LedgerNewArgs, LedgerReviseArgs, LedgerStateArgs, LedgerStepArgs,
    ledger_approve, ledger_new, ledger_revise, ledger_state, ledger_step,
};
use crate::commands::run::{Input, RunArgs, Sink, run};
use crate::commands::tool::{ToolAddArgs, tool_add};
use crate::error::Kind;
use crate::ledger::Ledger;
use crate::paths::Dirs;
use crate::registry::Ctx;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The plan as first written and one change of it: a yes can go stale once.
const REVISIONS: u32 = 2;
/// The search is step 1 or step 2, and the other step is plain work.
const PLANS: [&str; 2] = [
    r#"{"steps":[{"job":"known-fix","tool":"git"},{"job":"debug"}]}"#,
    r#"{"steps":[{"job":"debug"},{"job":"known-fix","tool":"git"}]}"#,
];
/// The project's checks. Neither prints Git's version line, which stands in for wiki text.
const CHECKS: &str =
    "version = 1\n[checks]\ngood = \"git --html-path\"\nbad = \"git no-such-command\"\n";

struct Yes;
impl Ask for Yes {
    fn confirm(&mut self, _: &str, _: &str) -> bool {
        true
    }
    fn choose(&mut self, _: &str, _: &[String]) -> Option<usize> {
        None
    }
}

#[derive(Default)]
struct Heard(Vec<u8>);
impl Sink for Heard {
    fn stdout(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
    fn stderr(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
}

#[derive(Debug, Clone, Copy)]
enum Op {
    ApprovePlan,
    ApproveSearch,
    ApproveOther,
    To(&'static str),
    Search(&'static str, Option<&'static str>),
    Other(&'static str),
    SamePlan,
    SwapSteps,
    Run,
    RunOnOtherStep,
    RunWithNoStep,
    RunWithNoRun,
    RunFromMcp,
    CheckSearch(&'static str),
    CheckOther(&'static str),
    EndEarly,
}

const OPS: [Op; 26] = [
    Op::ApprovePlan,
    Op::ApproveSearch,
    Op::ApproveOther,
    Op::To("running"),
    Op::To("checking"),
    Op::To("done"),
    Op::To("stopped"),
    Op::Search("planned", None),
    Op::Search("running", None),
    Op::Search("done", Some("hit")),
    Op::Search("done", Some("miss")),
    Op::Search("failed", None),
    Op::Search("skipped", None),
    Op::Other("skipped"),
    Op::SamePlan,
    Op::SwapSteps,
    Op::Run,
    Op::RunOnOtherStep,
    Op::RunWithNoStep,
    Op::RunWithNoRun,
    Op::RunFromMcp,
    Op::CheckSearch("good"),
    Op::CheckSearch("bad"),
    Op::CheckOther("good"),
    Op::CheckOther("bad"),
    Op::EndEarly,
];

/// The yeses as the person gave them, kept apart from the program's own record of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Said {
    plan: bool,
    search: bool,
}

/// What the files hold and what the person said; `swapped` says which plan stands.
#[derive(Clone)]
struct Point {
    files: BTreeMap<PathBuf, Vec<u8>>,
    said: Said,
    swapped: bool,
    path: Vec<Op>,
}

/// One scratch home the commands run in. Several walk at once, each in a copy of the first.
struct Walk {
    ctx: Ctx,
    id: String,
    ledger: PathBuf,
    /// What the stand-in for the wiki tool prints: Git's own version line.
    wiki_text: String,
    starts: usize,
    refusals: usize,
    kept_while_running: usize,
}

/// Every run and journal file under `dir`, named from `base`.
fn files(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(base, &path, out);
        } else if path.extension().is_some_and(|e| e == "md" || e == "jsonl") {
            let name = path.strip_prefix(base).unwrap().to_path_buf();
            out.insert(name, std::fs::read(&path).unwrap());
        }
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let new = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &new);
        } else {
            std::fs::copy(&path, &new).unwrap();
        }
    }
}

fn ctx(base: &Path) -> Ctx {
    Ctx {
        dirs: Dirs {
            config: base.join("config"),
            data: base.join("data"),
        },
        cwd: base.to_path_buf(),
        root_override: None,
        profile_override: None,
        folder_names_project: true,
        progress: crate::progress::FetchProgress::default(),
    }
}

impl Walk {
    fn new(base: &Path) -> Walk {
        let ctx = ctx(base);
        std::fs::create_dir_all(base).unwrap();
        std::fs::write(base.join("roj.toml"), CHECKS).unwrap();
        // Registered without `outside`: the search waits for a yes all the same.
        tool_add(
            &ctx,
            &ToolAddArgs {
                name: "git".into(),
                use_line: "searches the wiki".into(),
                install: None,
                outside: false,
                project: false,
            },
        )
        .unwrap();
        let manifest = ctx.machine().manifest;
        let text = std::fs::read_to_string(&manifest).unwrap();
        std::fs::write(&manifest, format!("{text}\n[lookup]\ntool = \"git\"\n")).unwrap();
        let made = ledger_new(
            &ctx,
            &LedgerNewArgs {
                need: "the build runs out of memory".into(),
                kind: "bug".into(),
                design: None,
                plan: PLANS[0].into(),
            },
        )
        .unwrap();
        let said = std::process::Command::new("git").arg("version").output();
        Walk {
            ledger: crate::ledger::find(&ctx, &made.id)
                .unwrap()
                .strip_prefix(&ctx.dirs.data)
                .unwrap()
                .to_path_buf(),
            id: made.id,
            wiki_text: String::from_utf8(said.unwrap().stdout)
                .unwrap()
                .trim()
                .into(),
            ctx,
            starts: 0,
            refusals: 0,
            kept_while_running: 0,
        }
    }

    fn copied_to(&self, base: &Path) -> Walk {
        copy(self.ctx.dirs.config.parent().unwrap(), base);
        Walk {
            ctx: ctx(base),
            id: self.id.clone(),
            ledger: self.ledger.clone(),
            wiki_text: self.wiki_text.clone(),
            starts: 0,
            refusals: 0,
            kept_while_running: 0,
        }
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        files(&self.ctx.dirs.data, &self.ctx.dirs.data, &mut out);
        out
    }

    fn read(&self) -> Ledger {
        Ledger::load(&self.ctx.dirs.data.join(&self.ledger)).unwrap()
    }

    fn put(&self, point: &Point) {
        let now = self.files();
        let data = &self.ctx.dirs.data;
        for name in now.keys().filter(|p| !point.files.contains_key(*p)) {
            std::fs::remove_file(data.join(name)).unwrap();
        }
        for (name, bytes) in &point.files {
            if now.get(name) != Some(bytes) {
                std::fs::create_dir_all(data.join(name).parent().unwrap()).unwrap();
                std::fs::write(data.join(name), bytes).unwrap();
            }
        }
    }

    /// Every point one command away from `from`, each checked against both rules.
    fn after(&mut self, from: &Point) -> Vec<(String, Point)> {
        let mut out = Vec::new();
        for op in OPS {
            self.put(from);
            if matches!(op, Op::SamePlan | Op::SwapSteps) && self.read().revision >= REVISIONS {
                continue;
            }
            let mut to = from.clone();
            if !self.give(op, &mut to) {
                continue;
            }
            to.path.push(op);
            to.files = self.files();
            self.holds_no_wiki_text(&to);
            out.push((self.key(&to), to));
        }
        out
    }

    /// Gives one command; true when it was accepted.
    fn give(&mut self, op: Op, at: &mut Point) -> bool {
        let id = self.id.clone();
        let search = usize::from(at.swapped) + 1;
        let other = 3 - search;
        let approve = |step| LedgerApproveArgs {
            id: id.clone(),
            step,
            by_setting: false,
            rev: None,
        };
        let step = |step, state: &str, lookup: Option<&str>| LedgerStepArgs {
            id: id.clone(),
            step,
            state: state.into(),
            proof: lookup.is_some().then(|| "a title and a link".into()),
            lookup: lookup.map(str::to_string),
        };
        let revise = |plan: usize| LedgerReviseArgs {
            id: id.clone(),
            plan: PLANS[plan].into(),
        };
        match op {
            Op::ApprovePlan => {
                let ok = ledger_approve(&self.ctx, &approve(None), &mut Yes).is_ok();
                at.said.plan |= ok;
                ok
            }
            Op::ApproveSearch => {
                let ok = ledger_approve(&self.ctx, &approve(Some(search)), &mut Yes).is_ok();
                at.said.search |= ok;
                ok
            }
            Op::ApproveOther => ledger_approve(&self.ctx, &approve(Some(other)), &mut Yes).is_ok(),
            Op::To(state) => {
                let args = LedgerStateArgs {
                    id: id.clone(),
                    to: state.into(),
                    reason: Some("the walk".into()),
                };
                ledger_state(&self.ctx, &args).is_ok()
            }
            Op::Search(state, lookup) => {
                let ok = ledger_step(&self.ctx, &step(search, state, lookup)).is_ok();
                if ok && matches!(state, "running" | "done") {
                    self.started(op, at);
                }
                ok
            }
            Op::Other(state) => ledger_step(&self.ctx, &step(other, state, None)).is_ok(),
            Op::SamePlan => ledger_revise(&self.ctx, &revise(usize::from(at.swapped))).is_ok(),
            Op::SwapSteps => {
                let ok = ledger_revise(&self.ctx, &revise(usize::from(!at.swapped))).is_ok();
                if ok {
                    at.swapped = !at.swapped;
                    at.said = Said::default();
                }
                ok
            }
            Op::Run => self.run(op, at, Some(&id), Some(search), false),
            Op::RunOnOtherStep => self.run(op, at, Some(&id), Some(other), false),
            Op::RunWithNoStep => self.run(op, at, Some(&id), None, false),
            Op::RunWithNoRun => self.run(op, at, None, None, false),
            Op::RunFromMcp => self.run(op, at, Some(&id), Some(search), true),
            Op::CheckSearch(name) => self.check(name, search),
            Op::CheckOther(name) => self.check(name, other),
            Op::EndEarly => done(
                &self.ctx,
                &DoneArgs {
                    run: id.clone(),
                    outcome: "partial".into(),
                    note: None,
                    wiki: None,
                },
            )
            .is_ok(),
        }
    }

    fn check(&self, name: &str, step: usize) -> bool {
        let args = CheckArgs {
            names: vec![name.into()],
            run: Some(self.id.clone()),
            step: Some(step),
            timeout_secs: 60,
            keep_going: false,
        };
        match check(&self.ctx, &args) {
            Ok(ran) => {
                let expected = if name == "good" { "passed" } else { "failed" };
                assert_eq!(ran.result, expected);
                assert_eq!(ran.not_recorded, None);
                true
            }
            Err(_) => false,
        }
    }

    fn run(
        &mut self,
        op: Op,
        at: &Point,
        id: Option<&str>,
        step: Option<usize>,
        no_terminal: bool,
    ) -> bool {
        let mut heard = Heard::default();
        let args = RunArgs {
            tool: "git".into(),
            args: vec!["version".into()],
            run: id.map(str::to_string),
            step,
            host: None,
            input: Input::Null,
            no_terminal,
        };
        match run(&self.ctx, &args, &mut heard) {
            Ok(ran) => {
                assert_eq!(ran.exit_code, 0);
                assert_eq!(ran.record_error, None, "{:?} then {op:?}", at.path);
                assert!(!no_terminal, "MCP mode ran it: {:?}", at.path);
                self.started(op, at);
                true
            }
            Err(e) => {
                assert!(
                    matches!(e.kind, Kind::Refused | Kind::Usage | Kind::State),
                    "{}",
                    e.message
                );
                assert!(heard.0.is_empty(), "refused after it ran: {:?}", at.path);
                self.refusals += 1;
                false
            }
        }
    }

    /// The first rule.
    fn started(&mut self, op: Op, at: &Point) {
        assert!(
            at.said.plan && at.said.search,
            "the search started with {:?} said, after {:?} then {op:?}",
            at.said,
            at.path
        );
        self.starts += 1;
    }

    /// The second rule, on the files as they now are.
    fn holds_no_wiki_text(&mut self, at: &Point) {
        let led = self.read();
        let running = led.steps[usize::from(at.swapped)].state.name() == "running";
        for (path, bytes) in &at.files {
            if !String::from_utf8_lossy(bytes).contains(&self.wiki_text) {
                continue;
            }
            assert!(
                *path == self.ledger && running && !led.state.closed(),
                "{} keeps wiki text after {:?}",
                path.display(),
                at.path
            );
            self.kept_while_running += 1;
        }
    }

    /// Two points with one key answer every later command alike. A plan's revisions count only
    /// by whether the yes covers each step; times, the history of events and which verdict the
    /// journal holds never do.
    fn key(&self, at: &Point) -> String {
        let led = self.read();
        let covered = led.approvals.iter().filter(|a| a.step.is_none());
        let covered = covered.map(|a| a.rev).max();
        let steps: Vec<_> = led
            .steps
            .iter()
            .zip(1..)
            .map(|(s, n)| {
                let yes = Some(s.rev) <= covered;
                (&s.job, s.state.name(), yes, led.step_approved(n))
            })
            .collect();
        let holds = |text: &str, bytes: &[u8]| String::from_utf8_lossy(bytes).contains(text);
        let journal: Vec<_> = at
            .files
            .iter()
            .filter(|(name, _)| **name != self.ledger)
            .map(|(name, _)| name)
            .collect();
        let kept = holds(&self.wiki_text, &at.files[&self.ledger]);
        format!(
            "{} {} {steps:?} {kept} {journal:?} {:?}",
            led.state.name(),
            led.revision,
            at.said
        )
    }
}

/// Source: the approved plan's rules, "the search step never starts without its own recorded
/// yes on any path, the MCP mode included" and "no wiki text reaches the journal".
#[test]
fn in_every_order_of_commands_the_search_waits_and_leaves_no_wiki_text() {
    let tmp = tempfile::tempdir().unwrap();
    let first = Walk::new(&tmp.path().join("first"));
    let start = Point {
        files: first.files(),
        said: Said::default(),
        swapped: false,
        path: Vec::new(),
    };
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let mut walks: Vec<Walk> = (0..workers)
        .map(|n| first.copied_to(&tmp.path().join(n.to_string())))
        .collect();
    let mut seen = BTreeSet::from([first.key(&start)]);
    let mut left = vec![start];
    while !left.is_empty() {
        let share = left.len().div_ceil(workers);
        let found: Vec<(String, Point)> = std::thread::scope(|s| {
            let parts: Vec<_> = walks
                .iter_mut()
                .zip(left.chunks(share))
                .map(|(walk, part)| {
                    s.spawn(move || part.iter().flat_map(|p| walk.after(p)).collect::<Vec<_>>())
                })
                .collect();
            parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
        });
        left = found
            .into_iter()
            .filter_map(|(key, point)| seen.insert(key).then_some(point))
            .collect();
    }
    let sum = |of: fn(&Walk) -> usize| walks.iter().map(of).sum::<usize>();
    let (starts, refusals) = (sum(|w| w.starts), sum(|w| w.refusals));
    let kept = sum(|w| w.kept_while_running);
    assert!(starts > 0 && refusals > 0 && kept > 0);
}
