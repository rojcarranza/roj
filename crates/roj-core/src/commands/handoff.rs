//! `roj handoff`: whether sending work to Infinitary's first mate may be offered here, and
//! the journal line for one that was sent (PRD INF-1; ADR-0019). Roj never runs
//! `infinitary-axi` itself and keeps no copy of its tasks or its skill: the agent runs the
//! command after the user's yes, reads the skill `infinitary-axi setup` wrote, and tells
//! Roj how it went.

use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::host;
use crate::infinitary;
use crate::journal::{self, Journal, Line};
use crate::output::Report;
use crate::paths::display;
use crate::profile;
use crate::registry::Ctx;
use crate::sync;
use serde::Serialize;

pub fn handoff_check() -> HandoffCheckResult {
    let home = host::home().ok();
    let program = home.as_deref().and_then(infinitary::program);
    let skill = home
        .as_deref()
        .and_then(infinitary::thin_skill)
        .map(|p| display(&p));
    // The door comes before the program: it is the one fact that holds on every computer, and
    // a computer with no open door is told so whether or not it holds a copy of the command.
    let reason = if infinitary::in_crew_task() {
        Some("this is an Infinitary crew task, and infinitary-axi never serves a crew".to_string())
    } else if !home
        .as_deref()
        .is_some_and(|h| infinitary::door_address(h).is_file())
    {
        Some(
            "Infinitary's local door is not open here: its app is closed, or its first mate lives on another computer"
                .to_string(),
        )
    } else if program.is_none() {
        Some("infinitary-axi was not found on the path or in Infinitary's app folders".to_string())
    } else {
        None
    };
    HandoffCheckResult {
        offered: reason.is_none(),
        reason,
        program: program.map(|p| display(&p)),
        skill,
    }
}

#[derive(Debug, Serialize)]
pub struct HandoffCheckResult {
    /// Whether the handoff may be offered to the user. It is never sent without their yes.
    pub offered: bool,
    pub reason: Option<String>,
    pub program: Option<String>,
    /// Where `infinitary-axi setup` wrote its skill, when it did.
    pub skill: Option<String>,
}

impl Report for HandoffCheckResult {
    fn lines(&self) -> Vec<String> {
        if let Some(r) = &self.reason {
            return vec![format!("handoff: not offered  because: {r}")];
        }
        vec![
            format!(
                "handoff: offered  program: {}",
                self.program.as_deref().unwrap_or("")
            ),
            self.skill.as_ref().map_or_else(
                || "skill: not written yet".to_string(),
                |s| format!("skill: {s}"),
            ),
        ]
    }

    fn next(&self) -> Option<String> {
        if !self.offered {
            return None;
        }
        let program = self.program.as_deref().unwrap_or("infinitary-axi");
        Some(if self.skill.is_some() {
            format!("after the user's yes: {program} say \"<their words>\" --wait")
        } else {
            format!("tell the user that {program} setup writes its skill, then ask for the yes")
        })
    }
}

pub struct HandoffRecordArgs {
    pub need: String,
    pub kind: Option<String>,
    pub host: Option<String>,
    /// `done` when the words were sent, with or without a reply yet; `dropped` when nothing was sent.
    pub outcome: String,
    /// The reply line, or why nothing was sent.
    pub note: Option<String>,
}

pub fn handoff_record(ctx: &Ctx, args: &HandoffRecordArgs) -> Result<HandoffRecordResult> {
    let check = handoff_check();
    if let Some(reason) = check.reason {
        return Err(Error::new(
            Kind::Refused,
            format!("no handoff here: {reason}"),
        ));
    }
    if !["done", "dropped"].contains(&args.outcome.as_str()) {
        return Err(Error::new(
            Kind::Usage,
            format!("a handoff ends done or dropped, not {}", args.outcome),
        ));
    }
    let kind = args.kind.clone().unwrap_or_else(|| "other".into());
    if !crate::commands::load::KINDS.contains(&kind.as_str()) {
        return Err(Error::new(Kind::Usage, format!("no kind named {kind}")));
    }
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let journal = Journal::open(ctx, &memory)?;
    let line = journal.append(None, |_| {
        Ok(Line {
            id: clock::new_id(),
            seq: 1,
            t: clock::now(),
            project: journal::project_id(ctx),
            host: infinitary::resolve_host(args.host.as_deref()),
            profile: memory.profile.clone(),
            kind,
            need: args.need.clone(),
            playbook: None,
            mode: "handoff".into(),
            skills: Vec::new(),
            tools: Vec::new(),
            outcome: args.outcome.clone(),
            note: args.note.clone(),
        })
    })?;
    Ok(HandoffRecordResult {
        run: line.id,
        outcome: line.outcome,
        profile: memory.profile.clone(),
        sync: sync::after_run(ctx, &memory),
    })
}

#[derive(Debug, Serialize)]
pub struct HandoffRecordResult {
    pub run: String,
    pub outcome: String,
    pub profile: String,
    pub sync: Option<String>,
}

impl Report for HandoffRecordResult {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "handoff: {}  outcome: {}  profile: {}",
            self.run, self.outcome, self.profile
        )];
        if let Some(s) = &self.sync {
            lines.push(s.clone());
        }
        lines
    }
}
