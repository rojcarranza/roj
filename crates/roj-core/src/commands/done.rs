//! `roj done`: records how a run ended, as the next snapshot of its journal line.
//! The run's ledger, when it has one, shares the run's id and ends with it.

use crate::clock;
use crate::commands::ledger;
use crate::error::{Error, Kind, Result};
use crate::journal::Journal;
use crate::ledger::find_ledger;
use crate::lookup::Verdict;
use crate::output::Report;
use crate::profile;
use crate::registry::Ctx;
use crate::sync;
use crate::view::{Mark, View};
use serde::Serialize;

pub struct DoneArgs {
    pub run: String,
    pub outcome: String,
    pub note: Option<String>,
    /// `hit` when a page of the person's own wiki fitted the need, `miss` when none did.
    pub wiki: Option<String>,
}

pub fn done(ctx: &Ctx, args: &DoneArgs) -> Result<DoneResult> {
    if !["done", "partial", "dropped"].contains(&args.outcome.as_str()) {
        return Err(Error::new(
            Kind::Usage,
            format!(
                "an outcome is done, partial or dropped, not {}",
                args.outcome
            ),
        ));
    }
    let wiki = args.wiki.as_deref().map(wiki_word).transpose()?;
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let journal = Journal::open(ctx, &memory)?;
    // The journal line is the run's last word, so a run the journal does not know is refused
    // before the ledger ends: nothing is left half done.
    // A plan that only used a page of the wiki loaded no skill, so its ledger is all there is
    // of it so far, and the word about the wiki is worth a line. Another profile's plan gives
    // none, so its run counts as one this journal does not know.
    let planned = find_ledger(ctx, &args.run)?;
    // Also where the journal already has a line of the run, which an older Roj let in: the next
    // one would repeat its words and add the note's.
    if let Some(led) = &planned {
        led.ensure_not_shared_elsewhere(ctx, &memory)?;
    }
    let first = match (wiki, &planned) {
        (Some(_), Some(led)) => led.first_line(ctx, &memory, None).ok(),
        _ => None,
    };
    if first.is_none() && !journal.has_own_run(&args.run)? {
        return Err(Error::new(
            Kind::NotFound,
            format!(
                "no run {} in the {} journal of this machine",
                args.run, memory.profile
            ),
        )
        .next("roj history shows the runs of this profile"));
    }
    // A run that has a ledger shares its id with it, and the ledger ends first: a run cut
    // short between the two saves reads as still open in the journal, never as ended while
    // its ledger is still running, and `roj done` run again finishes it.
    let led = ledger::end_run_ledger(ctx, &args.run, &args.outcome, args.note.as_deref())?;
    let line = journal.append(Some(&args.run), |previous| {
        let Some(prev) = previous.or(first.as_ref()) else {
            return Err(Error::new(
                Kind::NotFound,
                format!(
                    "no run {} in the {} journal of this machine",
                    args.run, memory.profile
                ),
            )
            .next("roj history shows the runs of this profile"));
        };
        let mut next = prev.clone();
        next.seq += 1;
        next.t = clock::now();
        next.outcome.clone_from(&args.outcome);
        // The step command saves the ledger first, so one killed before the journal lost its
        // word here; the ledger still holds it.
        if let Some(led) = &led {
            next.lookup = led.search_word();
        }
        if args.note.is_some() {
            next.note.clone_from(&args.note);
        }
        next.wiki = wiki.or(next.wiki);
        Ok(next)
    })?;
    Ok(DoneResult {
        run: line.id,
        outcome: line.outcome,
        profile: memory.profile.clone(),
        sync: sync::after_run(ctx, &memory),
    })
}

fn wiki_word(word: &str) -> Result<Verdict> {
    Verdict::parse(word)
        .filter(|v| *v != Verdict::Skipped)
        .ok_or_else(|| Error::new(Kind::Usage, format!("--wiki is hit or miss, not {word}")))
}

#[derive(Debug, Serialize)]
pub struct DoneResult {
    pub run: String,
    pub outcome: String,
    pub profile: String,
    /// What the sync after the run did, for a profile that syncs.
    pub sync: Option<String>,
}

impl Report for DoneResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Ok, format!("Recorded the run as {}", self.outcome))
            .context(format!("run {} · profile {}", self.run, self.profile));
        if let Some(s) = &self.sync {
            v.paragraph(s.clone());
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "done: {}  outcome: {}  profile: {}",
            self.run, self.outcome, self.profile
        )];
        if let Some(s) = &self.sync {
            lines.push(s.clone());
        }
        lines
    }
}
