//! What `roj ledger` answers: a ledger's plan and steps, or the project's ledgers, as agent
//! lines, JSON and the text view.

use crate::ledger::{Ledger, yes_no};
use crate::output::Report;
use crate::paths::display;
use crate::view::{Cell, Mark, Row, View, friendly_path, plural};
use serde::Serialize;
use std::fmt::Write as _;

#[derive(Debug, Serialize)]
pub struct StepRow {
    pub n: usize,
    pub job: String,
    pub target: String,
    pub state: &'static str,
    pub crew: bool,
    pub outside: bool,
    pub approved: bool,
    /// What shows the step is done; only `roj ledger show` carries it.
    pub proof: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LedgerResult {
    pub id: String,
    pub path: String,
    pub state: &'static str,
    pub project: String,
    pub profile: String,
    pub kind: String,
    pub mode: String,
    pub revision: u32,
    pub outside: bool,
    pub steps: Vec<StepRow>,
    pub next_step: Option<usize>,
    /// Whether this call changed the file.
    pub changed: bool,
    /// Only `roj ledger show` carries the user's words and the design.
    pub words: Option<String>,
    pub design: Option<String>,
    /// What the person asked for, for the text view's answer line; `words` is only for `show`.
    #[serde(skip)]
    need: String,
}

impl LedgerResult {
    pub(super) fn of(led: &Ledger, changed: bool, full: bool) -> LedgerResult {
        LedgerResult {
            id: led.id.clone(),
            path: display(&led.path),
            state: led.state.name(),
            project: led.project.clone(),
            profile: led.profile.clone(),
            kind: led.kind.clone(),
            mode: led.mode.clone(),
            revision: led.revision,
            outside: led.outside(),
            steps: led
                .steps
                .iter()
                .enumerate()
                .map(|(i, s)| StepRow {
                    n: i + 1,
                    job: s.job.clone(),
                    target: s.target(),
                    state: s.state.name(),
                    crew: s.crew,
                    outside: s.outside,
                    approved: led.step_approved(i + 1),
                    proof: full
                        .then(|| led.proofs.get(i).cloned())
                        .flatten()
                        .filter(|p| !p.is_empty()),
                })
                .collect(),
            next_step: led.next_step(),
            changed,
            words: full.then(|| led.words.clone()),
            design: full.then(|| led.design.clone()).filter(|d| !d.is_empty()),
            need: led.words.lines().next().unwrap_or_default().to_string(),
        }
    }
}

impl LedgerResult {
    fn answer(&self) -> (Mark, String) {
        let lead = if self.changed { "Plan saved" } else { "Plan" };
        let about = if self.need.is_empty() {
            self.kind.clone()
        } else {
            format!("{} \"{}\"", self.kind, self.need)
        };
        match self.state {
            "planned" => (
                Mark::Ok,
                format!(
                    "{lead}: {about} · revision {} · waits for a yes",
                    self.revision
                ),
            ),
            "approved" => (
                Mark::Ok,
                format!(
                    "Plan approved: {about} · revision {} · ready to run",
                    self.revision
                ),
            ),
            "running" => (
                Mark::Plain,
                format!("Running: {about} · revision {}", self.revision),
            ),
            "checking" => (Mark::Plain, format!("Checking: {about}")),
            "done" => (Mark::Ok, format!("Done: {about}")),
            _ => (Mark::Nothing, format!("Stopped: {about}")),
        }
    }
}

impl Report for LedgerResult {
    fn view(&self, v: &mut View) {
        let (mark, text) = self.answer();
        v.answer(mark, text);
        // The answer line already quotes a one-line need.
        if let Some(w) = self.words.as_ref().filter(|w| w.trim() != self.need) {
            v.paragraph(w.clone());
        }
        v.table(
            self.steps
                .iter()
                .map(|s| {
                    let mut notes: Vec<String> = Vec::new();
                    if s.state != "planned" && s.state != "done" {
                        notes.push(s.state.to_string());
                    }
                    if s.crew {
                        notes.push("subagent".into());
                    }
                    if s.outside {
                        notes.push(
                            if s.approved {
                                "acts outside, yes given"
                            } else {
                                "acts outside, asks first"
                            }
                            .into(),
                        );
                    }
                    let mark = match s.state {
                        "done" => Mark::Ok,
                        "failed" => Mark::Fail,
                        _ => Mark::Plain,
                    };
                    let mut row = Row::new(vec![
                        Cell::Mark(mark),
                        Cell::name(s.n.to_string()),
                        Cell::name(s.job.clone()),
                        Cell::dim(s.target.clone()),
                        Cell::dim(notes.join(", ")),
                    ]);
                    if let Some(p) = &s.proof {
                        row = row.detail(vec![format!("proof: {p}")]);
                    }
                    row
                })
                .collect(),
        );
        let mut pairs = vec![
            ("Ledger", self.id.clone()),
            ("Profile", self.profile.clone()),
            ("File", friendly_path(&self.path)),
        ];
        if self.outside {
            pairs.push(("Outside", "a step acts outside this machine".to_string()));
        }
        if let Some(d) = &self.design {
            pairs.push((
                "Design",
                format!(
                    "{} {} saved",
                    d.lines().count(),
                    plural(d.lines().count(), "line", "lines")
                ),
            ));
        }
        v.pairs(pairs);
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "ledger: {}  profile: {}  state: {}  revision: {}  path: {}",
            self.id, self.profile, self.state, self.revision, self.path
        )];
        if let Some(w) = &self.words {
            lines.extend(format!("words: {w}").split('\n').map(str::to_string));
        }
        if let Some(d) = &self.design {
            lines.push(format!("design: {} lines saved", d.lines().count()));
        }
        for s in &self.steps {
            let mut line = format!("  {} {}  {}  {}", s.n, s.job, s.target, s.state);
            if s.crew {
                line.push_str("  subagent");
            }
            if s.outside {
                let _ = write!(
                    line,
                    "  outside: {}",
                    if s.approved {
                        "yes given"
                    } else {
                        "asks first"
                    }
                );
            }
            lines.push(line);
        }
        lines.push(format!("outside: {}", yes_no(self.outside)));
        if let Some(n) = self.next_step {
            let s = &self.steps[n - 1];
            lines.push(format!(
                "next-step: {n} {}  {}  {}",
                s.job, s.target, s.state
            ));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        match self.state {
            "planned" => Some(format!(
                "roj ledger approve {} --rev {}",
                self.id, self.revision
            )),
            "approved" => Some(format!("roj ledger state {} --to running", self.id)),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LedgerRow {
    pub id: String,
    pub state: &'static str,
    pub kind: String,
    pub words: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct LedgerListResult {
    pub ledgers: Vec<LedgerRow>,
}

impl Report for LedgerListResult {
    fn view(&self, v: &mut View) {
        if self.ledgers.is_empty() {
            v.answer(Mark::Nothing, "No ledgers in this project");
            return;
        }
        v.answer(
            Mark::Plain,
            format!(
                "{} {} in this project",
                self.ledgers.len(),
                plural(self.ledgers.len(), "ledger", "ledgers")
            ),
        );
        v.table(
            self.ledgers
                .iter()
                .map(|l| {
                    Row::new(vec![
                        Cell::name(l.id.clone()),
                        Cell::dim(l.state),
                        Cell::dim(l.kind.clone()),
                        Cell::prose(l.words.clone()),
                    ])
                })
                .collect(),
        );
    }

    fn lines(&self) -> Vec<String> {
        if self.ledgers.is_empty() {
            return vec!["no ledgers in this project".into()];
        }
        self.ledgers
            .iter()
            .map(|l| format!("{}  {}  {}  {}", l.id, l.state, l.kind, l.words))
            .collect()
    }
}
