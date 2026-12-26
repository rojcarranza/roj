//! The run ledger: one Markdown file per multi-step run (tech spec, "The ledger").
//! The front matter is what the program reads; the words, the design and each step's proof sit
//! between marker comments so a design that has headings of its own cannot be mistaken for the
//! file's.

use crate::again;
use crate::atomic_file;
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::infinitary;
use crate::journal::{self, Line};
use crate::lookup::{self, Verdict};
use crate::paths::display;
use crate::profile::{Memory, StoreKind};
use crate::registry::Ctx;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::fs::File;
use std::path::{Path, PathBuf};

/// Proof kept for one step, from its end: a failure is at the end of the output.
pub(crate) const PROOF_CAP: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RunState {
    Planned,
    Approved,
    Running,
    Checking,
    Done,
    Stopped,
}

impl RunState {
    pub(crate) const ALL: [RunState; 6] = [
        RunState::Planned,
        RunState::Approved,
        RunState::Running,
        RunState::Checking,
        RunState::Done,
        RunState::Stopped,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            RunState::Planned => "planned",
            RunState::Approved => "approved",
            RunState::Running => "running",
            RunState::Checking => "checking",
            RunState::Done => "done",
            RunState::Stopped => "stopped",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<RunState> {
        RunState::ALL.into_iter().find(|s| s.name() == text)
    }

    /// The moves the run-state table allows (flows, "Run states").
    pub(crate) fn next(self) -> &'static [RunState] {
        match self {
            RunState::Planned => &[RunState::Approved, RunState::Stopped],
            RunState::Approved => &[RunState::Running, RunState::Stopped],
            RunState::Running => &[RunState::Checking, RunState::Stopped],
            RunState::Checking => &[RunState::Done, RunState::Running, RunState::Stopped],
            RunState::Done | RunState::Stopped => &[],
        }
    }

    pub(crate) fn closed(self) -> bool {
        matches!(self, RunState::Done | RunState::Stopped)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum StepState {
    Planned,
    Running,
    Done,
    Failed,
    Skipped,
}

impl StepState {
    pub(crate) fn name(self) -> &'static str {
        match self {
            StepState::Planned => "planned",
            StepState::Running => "running",
            StepState::Done => "done",
            StepState::Failed => "failed",
            StepState::Skipped => "skipped",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<StepState> {
        [
            StepState::Planned,
            StepState::Running,
            StepState::Done,
            StepState::Failed,
            StepState::Skipped,
        ]
        .into_iter()
        .find(|s| s.name() == text)
    }

    pub(crate) fn finished(self) -> bool {
        matches!(self, StepState::Done | StepState::Skipped)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Step {
    pub job: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The `[checks]` names a verify step runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    #[serde(default)]
    pub crew: bool,
    /// Signs in, sends, pays or deletes, or hands work to another system: it waits for its
    /// own yes whatever the setting says.
    #[serde(default)]
    pub outside: bool,
    pub state: StepState,
    /// The plan revision in which the step was added or last changed. A yes covers a step
    /// only when it was given at this revision or a later one.
    #[serde(default = "first_revision")]
    pub rev: u32,
}

fn first_revision() -> u32 {
    1
}

impl Step {
    /// What the step uses, for a person reading the plan.
    pub(crate) fn target(&self) -> String {
        if let Some(s) = &self.skill {
            s.clone()
        } else if let Some(t) = &self.tool {
            format!("tool {t}")
        } else if !self.checks.is_empty() {
            format!("checks: {}", self.checks.join(", "))
        } else {
            "-".into()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Approval {
    /// `user` for a yes, `setting` for a plan the settings let start with none.
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    pub t: String,
    /// The plan revision the yes was given for.
    #[serde(default = "first_revision")]
    pub rev: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Event {
    /// A run state, or a plain event such as `plan revised`.
    pub what: String,
    pub t: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Ledger {
    pub id: String,
    pub project: String,
    /// The project's folder when the plan was made; Roj 1.3.0 and older kept none.
    pub root: Option<String>,
    pub profile: String,
    pub kind: String,
    pub mode: String,
    pub state: RunState,
    pub revision: u32,
    pub created: String,
    pub steps: Vec<Step>,
    pub touches: Vec<String>,
    pub approvals: Vec<Approval>,
    pub history: Vec<Event>,
    pub words: String,
    pub design: String,
    /// One entry per step, by position; empty when the step has no proof yet.
    pub proofs: Vec<String>,
    pub path: PathBuf,
}

impl Ledger {
    pub(crate) fn outside(&self) -> bool {
        self.steps.iter().any(|s| s.outside)
    }

    /// The first step that is not done or skipped, as its 1-based number.
    pub(crate) fn next_step(&self) -> Option<usize> {
        self.steps
            .iter()
            .position(|s| !s.state.finished())
            .map(|i| i + 1)
    }

    /// Whether step `n` is still the step read as `opened`, in everything but its state: a
    /// revision that replaced it meanwhile gives it a later `rev`, and a result earned by the
    /// old step must not land on the new one.
    pub(crate) fn step_is(&self, n: usize, opened: &Step) -> bool {
        self.steps.get(n.wrapping_sub(1)).is_some_and(|s| {
            Step {
                state: opened.state,
                ..s.clone()
            } == *opened
        })
    }

    pub(crate) fn step_approved(&self, n: usize) -> bool {
        self.approvals.iter().any(|a| a.step == Some(n))
    }

    /// The first step the run's yes does not cover, because it was added or changed in a
    /// later plan revision than the one the user said yes to.
    pub(crate) fn step_without_yes(&self) -> Option<usize> {
        let said = self
            .approvals
            .iter()
            .filter(|a| a.step.is_none())
            .map(|a| a.rev)
            .max()?;
        self.steps.iter().position(|s| s.rev > said).map(|i| i + 1)
    }

    pub(crate) fn run_approved(&self) -> bool {
        self.approvals.iter().any(|a| a.step.is_none())
    }

    pub(crate) fn push_event(&mut self, what: &str, reason: Option<&str>) {
        self.history.push(Event {
            what: what.to_string(),
            t: clock::now(),
            reason: reason.map(str::to_string),
        });
    }

    /// The first journal line of this run, for a command that finds none in the journal
    /// `memory` names. The line holds the person's words, so every profile but the one that made
    /// the plan is refused (ADR-0014), and so is another project's shared journal. A command
    /// that saves or starts something asks for the line before it does.
    pub(crate) fn first_line(
        &self,
        ctx: &Ctx,
        memory: &Memory,
        host: Option<&str>,
    ) -> Result<Line> {
        let profile = memory.profile.as_str();
        if self.profile != profile {
            return Err(Error::new(
                Kind::Refused,
                format!(
                    "run {} was planned in the {} profile, and this is the {profile} profile",
                    self.id, self.profile
                ),
            )
            .next(format!("roj --profile {} <the same command>", self.profile)));
        }
        self.ensure_not_shared_elsewhere(ctx, memory)?;
        Ok(Line {
            id: self.id.clone(),
            seq: 1,
            t: clock::now(),
            project: journal::project_id(ctx),
            host: infinitary::resolve_host(host),
            profile: profile.to_string(),
            kind: self.kind.clone(),
            need: self.words.clone(),
            playbook: None,
            mode: self.mode.clone(),
            skills: Vec::new(),
            tools: Vec::new(),
            outcome: "started".into(),
            lookup: None,
            wiki: None,
            note: None,
        })
    }

    /// Refuses this run where the journal is kept in the repository of a project that did not
    /// plan it: everyone who reads that repository would read the person's words (ADR-0015).
    /// Any other journal takes the run from every folder, since a step may be done in a folder
    /// of its own.
    pub(crate) fn ensure_not_shared_elsewhere(&self, ctx: &Ctx, memory: &Memory) -> Result<()> {
        if memory.kind != StoreKind::Project {
            return Ok(());
        }
        let here = journal::project_id(ctx);
        if self.planned_in(&here, &display(&ctx.project_root())) {
            return Ok(());
        }
        let next = match &self.root {
            Some(root) if Path::new(root).is_dir() => {
                format!("roj --root {} <the same command>", again::word(root))
            }
            _ => {
                "give the same command in that project's folder, or where the journal is not shared"
                    .into()
            }
        };
        Err(Error::new(
            Kind::Refused,
            format!(
                "run {} was planned in another project ({}), and this project ({here}) keeps its journal in its repository",
                self.id, self.project
            ),
        )
        .next(next))
    }

    /// Whether the project `id` at `root` is the one that made this plan. Its folder is, also
    /// after a step of the plan gave it a repository address and so another id. So is every
    /// clone with its address. A folder with no address is known only by its name, which
    /// another folder can have too, so a name counts only once the plan's own folder is gone.
    fn planned_in(&self, id: &str, root: &str) -> bool {
        let Some(own) = &self.root else {
            return self.project == id;
        };
        own == root || (self.project == id && (id.contains('/') || !Path::new(own).is_dir()))
    }

    /// Whether what a tool printed for step `n` is kept. A search for a known fix keeps it only
    /// while the step runs: once it ended, its titles, links and verdict have taken its place.
    pub(crate) fn keeps_output(&self, n: usize) -> bool {
        self.steps
            .get(n.wrapping_sub(1))
            .is_some_and(|s| s.job != lookup::KNOWN_FIX || s.state == StepState::Running)
    }

    /// The word the run's search ended with; none while it is open or when the plan has none.
    pub(crate) fn search_word(&self) -> Option<Verdict> {
        let ended = |s: &Step| s.job == lookup::KNOWN_FIX && s.state.finished();
        let n = self.steps.iter().position(ended)?;
        lookup::verdict_in(self.proofs.get(n)?)
    }

    /// Moves the run to `to`. The one place a run's state is closed, so none of its ends can
    /// leave behind what a search printed.
    pub(crate) fn enter(&mut self, to: RunState, reason: Option<&str>) {
        if to.closed() {
            self.drop_unfinished_search();
        }
        self.state = to;
        self.push_event(to.name(), reason);
    }

    /// Drops what a search printed when the run ends before the search did.
    fn drop_unfinished_search(&mut self) {
        for (step, proof) in self.steps.iter().zip(&mut self.proofs) {
            if step.job == lookup::KNOWN_FIX && !step.state.finished() {
                proof.clear();
            }
        }
    }

    /// Saves proof for a step, keeping the end of what is too long and saying so.
    pub(crate) fn set_proof(&mut self, step: usize, text: &str) {
        if self.proofs.len() < self.steps.len() {
            self.proofs.resize(self.steps.len(), String::new());
        }
        self.proofs[step - 1] = cap(text);
    }

    /// Writes a ledger that does not exist yet. Every later change goes through `update`.
    pub(crate) fn create(&self) -> Result<()> {
        atomic_file::write_atomic(&self.path, &self.render())
    }

    /// Reads the ledger, lets `change` edit it and saves it, all under the ledger's own file
    /// lock. Two commands that change one ledger at once (a `roj check` that ends while the
    /// user stops the run) each build on what the other saved, so neither writes back the
    /// copy it read before the other one finished. Nothing is saved when `change` fails or
    /// leaves the ledger as it was. Returns the ledger, whether it changed, and what `change`
    /// returned.
    pub(crate) fn update<T>(
        path: &Path,
        change: impl FnOnce(&mut Ledger) -> Result<T>,
    ) -> Result<(Ledger, bool, T)> {
        let handle = Ledger::lock(path)?;
        let mut led = Ledger::load(path)?;
        let before = led.render();
        let out = change(&mut led)?;
        let changed = led.render() != before;
        if changed {
            // First, so a kill at any point of this save leaves no page text beside a run
            // whose search has ended: the copy a killed save left may hold some.
            atomic_file::remove_left_copies(&led.path)?;
            atomic_file::write_atomic(&led.path, &led.render())?;
        }
        drop(handle);
        Ok((led, changed, out))
    }

    /// Takes the lock every write beside the ledger at `path` is made under, held until the
    /// file returned is dropped.
    pub(crate) fn lock(path: &Path) -> Result<File> {
        // A lock file of its own: the ledger is replaced by rename, which a lock on the
        // ledger file itself would not survive.
        let mut lock_name = path.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock_path = PathBuf::from(lock_name);
        let handle = atomic_file::open_lock_file(&lock_path)?;
        handle
            .lock()
            .map_err(|e| Error::io(format!("lock {}", display(&lock_path)), &e))?;
        Ok(handle)
    }

    pub(crate) fn load(path: &Path) -> Result<Ledger> {
        let text = atomic_file::read_to_string(path)?;
        Ledger::parse(&text, path)
            .map_err(|m| Error::new(Kind::Parse, format!("{}: {m}", display(path))))
    }

    fn render(&self) -> String {
        let mut out = String::from("---\n");
        let _ = writeln!(out, "id: {}", self.id);
        let _ = writeln!(out, "project: {}", self.project);
        if let Some(root) = &self.root {
            let _ = writeln!(out, "root: {}", json(root));
        }
        let _ = writeln!(out, "profile: {}", self.profile);
        let _ = writeln!(out, "kind: {}", self.kind);
        let _ = writeln!(out, "mode: {}", self.mode);
        let _ = writeln!(out, "state: {}", self.state.name());
        let _ = writeln!(out, "revision: {}", self.revision);
        let _ = writeln!(out, "created: {}", self.created);
        let _ = writeln!(out, "steps: {}", json(&self.steps));
        let _ = writeln!(out, "touches: {}", json(&self.touches));
        let _ = writeln!(out, "approvals: {}", json(&self.approvals));
        let _ = writeln!(out, "history: {}", json(&self.history));
        out.push_str("---\n");
        let _ = writeln!(out, "# Run {}\n", self.id);
        out.push_str("## Your words\n");
        out.push_str(&marked("words", &self.words));
        out.push_str("\n## Design\n");
        out.push_str(&marked("design", &self.design));
        out.push_str("\n## Plan\n");
        for (i, s) in self.steps.iter().enumerate() {
            let _ = write!(
                out,
                "{}. {}   {}   state: {}",
                i + 1,
                s.job,
                s.target(),
                s.state.name()
            );
            if s.crew {
                out.push_str("   subagent");
            }
            if s.outside {
                let yes = if self.step_approved(i + 1) {
                    "yes given"
                } else {
                    "asks first"
                };
                let _ = write!(out, "   outside the machine: {yes}");
            }
            out.push('\n');
        }
        let _ = writeln!(out, "touches: {}", self.touches.join(", "));
        let _ = writeln!(out, "outside: {}", yes_no(self.outside()));
        if self.proofs.iter().any(|p| !p.is_empty()) {
            out.push_str("\n## Proof\n");
            for (i, p) in self
                .proofs
                .iter()
                .enumerate()
                .filter(|(_, p)| !p.is_empty())
            {
                let _ = writeln!(out, "### Step {} {}", i + 1, self.steps[i].job);
                out.push_str(&marked(&format!("proof {}", i + 1), p));
            }
        }
        out.push_str("\n## State history\n");
        for e in &self.history {
            let _ = write!(out, "- {} {}", e.what, e.t);
            if let Some(r) = &e.reason {
                let _ = write!(out, " ({r})");
            }
            out.push('\n');
        }
        out
    }

    fn parse(text: &str, path: &Path) -> std::result::Result<Ledger, String> {
        let rest = text.strip_prefix("---\n").ok_or("it has no front matter")?;
        let (front, body) = rest
            .split_once("\n---\n")
            .ok_or("its front matter is open")?;
        let get = |key: &str| -> std::result::Result<&str, String> {
            front
                .lines()
                .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(": ")))
                .ok_or_else(|| format!("front matter has no {key}"))
        };
        let state = RunState::parse(get("state")?).ok_or("its state is not a run state")?;
        let steps: Vec<Step> =
            serde_json::from_str(get("steps")?).map_err(|e| format!("steps: {e}"))?;
        let mut proofs = vec![String::new(); steps.len()];
        for (i, p) in proofs.iter_mut().enumerate() {
            *p = unmarked(body, &format!("proof {}", i + 1)).unwrap_or_default();
        }
        Ok(Ledger {
            id: get("id")?.to_string(),
            project: get("project")?.to_string(),
            root: get("root")
                .ok()
                .map(serde_json::from_str)
                .transpose()
                .map_err(|e| format!("root: {e}"))?,
            profile: get("profile")?.to_string(),
            kind: get("kind")?.to_string(),
            mode: get("mode")?.to_string(),
            state,
            revision: get("revision")?.parse().map_err(|_| "revision")?,
            created: get("created")?.to_string(),
            touches: serde_json::from_str(get("touches")?).map_err(|e| format!("touches: {e}"))?,
            approvals: serde_json::from_str(get("approvals")?)
                .map_err(|e| format!("approvals: {e}"))?,
            history: serde_json::from_str(get("history")?).map_err(|e| format!("history: {e}"))?,
            words: unmarked(body, "words").unwrap_or_default(),
            design: unmarked(body, "design").unwrap_or_default(),
            steps,
            proofs,
            path: path.to_path_buf(),
        })
    }
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

pub(crate) fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn marked(name: &str, text: &str) -> String {
    // A marker inside the text would end a section early or start another one.
    let safe = text
        .replace("<!-- /roj:", "<!-- /roj :")
        .replace("<!-- roj:", "<!-- roj :");
    format!("<!-- roj:{name} -->\n{safe}\n<!-- /roj:{name} -->\n")
}

fn unmarked(body: &str, name: &str) -> Option<String> {
    let open = format!("<!-- roj:{name} -->\n");
    let close = format!("\n<!-- /roj:{name} -->");
    let start = body.find(&open)? + open.len();
    let end = start + body[start..].find(&close)?;
    Some(
        body[start..end]
            .replace("<!-- /roj :", "<!-- /roj:")
            .replace("<!-- roj :", "<!-- roj:"),
    )
}

/// The end of `text` that fits in the cap, cut at a line start, with a note when cut.
fn cap(text: &str) -> String {
    if text.len() <= PROOF_CAP {
        return text.to_string();
    }
    let mut from = text.len() - PROOF_CAP;
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let from = text[from..].find('\n').map_or(from, |n| from + n + 1);
    format!(
        "[cut: the first {from} bytes are left out; the end is kept]\n{}",
        &text[from..]
    )
}

/// `data/ledgers/<project>`, with `/` of `owner/repo` turned into `-`.
pub(crate) fn project_dir(ctx: &Ctx) -> PathBuf {
    let id: String = journal::project_id(ctx)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    ctx.dirs
        .data
        .join("ledgers")
        .join(id.trim_start_matches('.'))
}

/// The ledger an id names: in this project's folder first, then in any project's.
pub(crate) fn find(ctx: &Ctx, id: &str) -> Result<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(Error::new(Kind::Usage, format!("{id} is not a ledger id")));
    }
    let file = format!("{id}.md");
    let own = project_dir(ctx).join(&file);
    if own.is_file() {
        return Ok(own);
    }
    if let Ok(projects) = atomic_file::read_dir(ctx.dirs.data.join("ledgers")) {
        for p in projects.filter_map(std::result::Result::ok) {
            let path = p.path().join(&file);
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    Err(Error::new(Kind::NotFound, format!("no ledger {id}")).next("roj ledger list"))
}

/// The ledger whose id is the run's id, when the run has one.
pub(crate) fn find_ledger(ctx: &Ctx, id: &str) -> Result<Option<Ledger>> {
    match find(ctx, id) {
        Ok(path) => Ledger::load(&path).map(Some),
        // Only a missing ledger means the run has none; one that will not parse is an error.
        Err(e) if matches!(e.kind, Kind::NotFound | Kind::Usage) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Every ledger of this project, newest first.
pub(crate) fn project_ledgers(ctx: &Ctx) -> Result<Vec<Ledger>> {
    let dir = project_dir(ctx);
    let Ok(files) = atomic_file::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut paths: Vec<PathBuf> = files
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    paths.sort();
    paths.reverse();
    paths.iter().map(|p| Ledger::load(p)).collect()
}

#[cfg(test)]
mod tests {
    //! Intent: the spec's run-state table (flows, "Run states") is the only set of moves, and
    //! a design with headings of its own survives a save and a load.
    //! Layer: unit, because both facts belong to this module's pure functions.
    use super::*;

    /// Source: flows.md, the run-state table.
    #[test]
    fn the_table_allows_exactly_the_documented_moves() {
        let moves = |s: RunState| s.next().iter().map(|n| n.name()).collect::<Vec<_>>();
        assert_eq!(moves(RunState::Planned), ["approved", "stopped"]);
        assert_eq!(moves(RunState::Approved), ["running", "stopped"]);
        assert_eq!(moves(RunState::Running), ["checking", "stopped"]);
        assert_eq!(moves(RunState::Checking), ["done", "running", "stopped"]);
        assert_eq!(moves(RunState::Done).len(), 0);
        assert_eq!(moves(RunState::Stopped).len(), 0);
    }

    fn sample(design: &str) -> Ledger {
        Ledger {
            id: "01JF4Z".into(),
            project: "acme/web".into(),
            root: Some("/home/you/web".into()),
            profile: "work".into(),
            kind: "bug".into(),
            mode: "playbook".into(),
            state: RunState::Planned,
            revision: 1,
            created: "2026-12-10T09:14:02Z".into(),
            steps: vec![Step {
                job: "debug".into(),
                skill: Some("superpowers/systematic-debugging".into()),
                tool: None,
                checks: vec![],
                crew: false,
                outside: false,
                state: StepState::Planned,
                rev: 1,
            }],
            touches: vec!["src/auth".into()],
            approvals: vec![],
            history: vec![Event {
                what: "planned".into(),
                t: "2026-12-10T09:14:02Z".into(),
                reason: None,
            }],
            words: "the login test fails only on CI".into(),
            design: design.into(),
            proofs: vec![String::new()],
            path: PathBuf::from("x.md"),
        }
    }

    /// Source: the brief, "a design saved in the ledger for the plan step": a design is
    /// Markdown, so its own `## Plan` heading must not become the ledger's.
    #[test]
    fn a_design_with_its_own_headings_survives_a_round_trip() {
        let design = "## Plan\nuse the CI job\n\n<!-- /roj:design -->\nafter";
        let back = Ledger::parse(&sample(design).render(), Path::new("x.md")).unwrap();
        assert_eq!(back.design, design);
        assert_eq!(back.steps.len(), 1);
        assert_eq!(back.words, "the login test fails only on CI");
    }

    /// Source: tech spec, "Output kept in a ledger is capped at 64 KiB per entry, with a
    /// note when cut."
    #[test]
    fn long_proof_keeps_its_end_and_says_it_was_cut() {
        let mut long = String::new();
        for i in 0..20_000 {
            writeln!(long, "line {i}").unwrap();
        }
        let kept = cap(&long);
        assert!(kept.len() <= PROOF_CAP + 100);
        assert!(kept.starts_with("[cut:"));
        assert!(kept.ends_with("line 19999\n"));
    }
}
