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
use crate::view::{Mark, View, friendly_path};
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
    fn view(&self, v: &mut View) {
        if let Some(r) = &self.reason {
            v.answer(Mark::Nothing, "A handoff is not offered here")
                .paragraph(r.clone());
        } else {
            v.answer(Mark::Ok, "A handoff can be offered after the user's yes");
            let mut pairs = vec![(
                "Program",
                friendly_path(self.program.as_deref().unwrap_or("")),
            )];
            if let Some(s) = &self.skill {
                pairs.push(("Skill", friendly_path(s)));
            }
            v.pairs(pairs);
            if self.skill.is_none() {
                v.context("Its skill is not written yet.");
            }
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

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
            format!(
                "after the user's yes: roj handoff begin --need \"<their words>\", then {program} say \"<their words>\" --wait"
            )
        } else {
            format!("tell the user that {program} setup writes its skill, then ask for the yes")
        })
    }
}

pub struct HandoffBeginArgs {
    pub need: String,
    pub kind: Option<String>,
    pub host: Option<String>,
}

fn checked_kind(kind: Option<&str>) -> Result<String> {
    let kind = kind.unwrap_or("other").to_string();
    if !crate::commands::load::KINDS.contains(&kind.as_str()) {
        return Err(Error::new(Kind::Usage, format!("no kind named {kind}")));
    }
    Ok(kind)
}

/// Writes the journal line for a handoff before its words are sent, so that words which reach
/// the first mate always have a line, whatever happens to the agent's session or to the app
/// after the send. `record` ends this line.
pub fn handoff_begin(ctx: &Ctx, args: &HandoffBeginArgs) -> Result<HandoffBeginResult> {
    if let Some(reason) = handoff_check().reason {
        return Err(Error::new(
            Kind::Refused,
            format!("no handoff here: {reason}"),
        ));
    }
    let kind = checked_kind(args.kind.as_deref())?;
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let journal = Journal::open(ctx, &memory)?;
    let line = journal.append(None, |_| Ok(handoff_line(ctx, &memory, kind, args)))?;
    // No sync here: it would run a Git round trip before the words go out, and `record` syncs
    // the line at the end.
    Ok(HandoffBeginResult {
        run: line.id,
        profile: memory.profile.clone(),
    })
}

fn handoff_line(
    ctx: &Ctx,
    memory: &profile::Memory,
    kind: String,
    args: &HandoffBeginArgs,
) -> Line {
    Line {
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
        outcome: "started".into(),
        lookup: None,
        wiki: None,
        note: None,
    }
}

pub struct HandoffRecordArgs {
    /// The words sent; needed when no `run` names a begun handoff.
    pub need: Option<String>,
    pub kind: Option<String>,
    pub host: Option<String>,
    /// The line `handoff begin` wrote, which this call ends.
    pub run: Option<String>,
    /// `done` when the words were sent, with or without a reply yet; `dropped` when nothing was sent.
    pub outcome: String,
    /// The reply line, or why nothing was sent.
    pub note: Option<String>,
}

/// Ends a handoff's journal line. It never asks for the app's local door: the words were sent
/// while the door was open and the app may have quit since, and a sent handoff must still end
/// in a line. A crew task is refused, since it never sends one, and so is a record with no
/// begun line on a computer that holds no `infinitary-axi`.
pub fn handoff_record(ctx: &Ctx, args: &HandoffRecordArgs) -> Result<HandoffRecordResult> {
    if infinitary::in_crew_task() {
        return Err(Error::new(
            Kind::Refused,
            "no handoff here: this is an Infinitary crew task, and infinitary-axi never serves a crew",
        ));
    }
    if !["done", "dropped"].contains(&args.outcome.as_str()) {
        return Err(Error::new(
            Kind::Usage,
            format!("a handoff ends done or dropped, not {}", args.outcome),
        ));
    }
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let journal = Journal::open(ctx, &memory)?;
    let line = if let Some(run) = &args.run {
        journal.append(Some(run), |previous| {
            let prev = previous.filter(|p| p.mode == "handoff").ok_or_else(|| {
                Error::new(
                    Kind::NotFound,
                    format!("no handoff {run} in this machine's journal"),
                )
                .next("roj handoff begin writes the line before the words are sent")
            })?;
            if prev.outcome != "started" {
                return Err(Error::new(
                    Kind::Refused,
                    format!("handoff {run} already ended {}", prev.outcome),
                ));
            }
            let mut next = prev.clone();
            next.seq += 1;
            next.t = clock::now();
            next.outcome.clone_from(&args.outcome);
            if args.note.is_some() {
                next.note.clone_from(&args.note);
            }
            Ok(next)
        })?
    } else {
        let need = args.need.clone().ok_or_else(|| {
            Error::new(
                Kind::Usage,
                "record needs --need, or --run for a begun handoff",
            )
        })?;
        // Without a begun line the words may have been sent only from a computer that
        // holds the command.
        let home = host::home().ok();
        if home.as_deref().and_then(infinitary::program).is_none() {
            return Err(Error::new(
                Kind::Refused,
                "no handoff here: infinitary-axi was not found on the path or in Infinitary's app folders",
            ));
        }
        let kind = checked_kind(args.kind.as_deref())?;
        let begin = HandoffBeginArgs {
            need,
            kind: None,
            host: args.host.clone(),
        };
        let mut line = handoff_line(ctx, &memory, kind, &begin);
        line.outcome.clone_from(&args.outcome);
        line.note.clone_from(&args.note);
        journal.append(None, |_| Ok(line))?
    };
    Ok(HandoffRecordResult {
        run: line.id,
        outcome: line.outcome,
        profile: memory.profile.clone(),
        sync: sync::after_run(ctx, &memory),
    })
}

#[derive(Debug, Serialize)]
pub struct HandoffBeginResult {
    pub run: String,
    pub profile: String,
}

impl Report for HandoffBeginResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Ok, "Handoff started; the words are not sent yet")
            .context(format!("run {} · profile {}", self.run, self.profile));
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        vec![format!(
            "handoff: {}  outcome: started  profile: {}",
            self.run, self.profile
        )]
    }

    fn next(&self) -> Option<String> {
        Some(format!(
            "send the words, then: roj handoff record --run {} --note \"<the reply line, or sent with no reply yet>\"",
            self.run
        ))
    }
}

#[derive(Debug, Serialize)]
pub struct HandoffRecordResult {
    pub run: String,
    pub outcome: String,
    pub profile: String,
    pub sync: Option<String>,
}

impl Report for HandoffRecordResult {
    fn view(&self, v: &mut View) {
        v.answer(
            Mark::Ok,
            format!("Recorded the handoff as {}", self.outcome),
        )
        .context(format!("run {} · profile {}", self.run, self.profile));
        if let Some(s) = &self.sync {
            v.paragraph(s.clone());
        }
    }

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
