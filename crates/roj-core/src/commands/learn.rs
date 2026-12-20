//! `roj learn`: proposes note lines from this profile's journal, the record of what the
//! person chose, kept and dropped. It writes only the lines the person accepts, one yes for
//! the ones named. Nothing is learned from another profile's runs.

use crate::ask::Ask;
use crate::error::{Error, Kind, Result};
use crate::jobs;
use crate::journal::{Journal, Line};
use crate::notes::{self, NoteFile};
use crate::output::Report;
use crate::paths::display;
use crate::profile::{self, StoreKind};
use crate::registry::Ctx;
use crate::skill::hex;
use crate::tool;
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A choice is a habit after this many runs.
pub const DEFAULT_MIN_RUNS: u32 = 3;

pub struct LearnArgs {
    pub min: u32,
    /// Proposal ids to write, as `roj learn` printed them.
    pub accept: Vec<String>,
    pub yes: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Proposal {
    /// A short id made from the file and the text, so the same line has the same id each time.
    pub id: String,
    pub file: String,
    pub text: String,
    /// The journal runs behind the line.
    pub runs: Vec<String>,
    /// How many finished runs the line is counted among, for its evidence.
    pub of: usize,
}

#[derive(Debug, Serialize)]
pub struct LearnResult {
    pub profile: String,
    pub min: u32,
    pub proposals: Vec<Proposal>,
    /// Ids written in this call.
    pub written: Vec<String>,
    pub root: String,
}

fn proposal(file: NoteFile, text: String, runs: Vec<String>, of: usize) -> Proposal {
    let digest = Sha256::digest(format!("{}\n{text}", file.file_name()).as_bytes());
    Proposal {
        id: hex(&digest[..4]),
        file: file.file_name().to_string(),
        text,
        runs,
        of,
    }
}

/// A line's evidence: how many runs, among how many, and the newest five ids; the journal
/// holds the rest, so the line stays short as the journal grows.
fn evidence(p: &Proposal) -> String {
    let latest: Vec<&str> = p.runs.iter().rev().take(5).map(String::as_str).collect();
    format!(
        "{} of {} runs, latest {}",
        p.runs.len(),
        p.of.max(p.runs.len()),
        latest.join(", ")
    )
}

/// The runs of each key, in the order the journal lists them.
fn group<'a, K: Ord>(lines: impl Iterator<Item = (K, &'a Line)>) -> BTreeMap<K, Vec<String>> {
    let mut out: BTreeMap<K, Vec<String>> = BTreeMap::new();
    for (k, l) in lines {
        out.entry(k).or_default().push(l.id.clone());
    }
    out
}

fn tail(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// The job a skill did in a run: the job a `[prefer]` line gives it, or gives a skill of the
/// same name (a rival of the preferred one), else its own name. A run carries one skill per
/// playbook step, so a run's kind says nothing about which skill did which job.
fn job_key(prefs: &[jobs::Preference], skill: &str) -> String {
    if prefs.iter().any(|p| p.line.skill == skill) {
        return jobs::job_of(prefs, skill);
    }
    prefs
        .iter()
        .find(|p| tail(&p.line.skill) == tail(skill))
        .map_or_else(|| tail(skill).to_string(), |p| p.line.job.clone())
}

/// Per job and skill, the ids of the runs that used it once each.
type ByJob = BTreeMap<String, BTreeMap<String, Vec<String>>>;

fn by_job(lines: &[&Line], prefs: &[jobs::Preference]) -> ByJob {
    let mut out = ByJob::new();
    for l in lines {
        let mut seen = BTreeSet::new();
        for skill in l.skills.iter().filter(|s| seen.insert(*s)) {
            out.entry(job_key(prefs, skill))
                .or_default()
                .entry(skill.clone())
                .or_default()
                .push(l.id.clone());
        }
    }
    out
}

/// Opinions about skills: the skill that leads a job, a choice over a `[prefer]` line, and a
/// skill dropped more often than it finished.
fn skill_opinions(
    done: &ByJob,
    dropped: &ByJob,
    prefs: &[jobs::Preference],
    min: u32,
) -> Vec<Proposal> {
    let min = min as usize;
    let mut found = Vec::new();
    for (job, skills) in done {
        let mut ranked: Vec<(&String, &Vec<String>)> = skills.iter().collect();
        ranked.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
        let (skill, runs) = ranked[0];
        let ahead = ranked
            .get(1)
            .is_none_or(|second| runs.len() > second.1.len());
        if !ahead || runs.len() < min {
            continue;
        }
        let text = match jobs::preferred(prefs, job) {
            Some(p) if &p.line.skill != skill => format!(
                "For {job}, I choose {skill} over {}, which my settings name.",
                p.line.skill
            ),
            // Where one skill did the job every time there was no choice to record.
            _ if ranked.len() > 1 => format!("For {job}, I use {skill}."),
            _ => continue,
        };
        let among: BTreeSet<&String> = skills.values().flatten().collect();
        found.push(proposal(
            NoteFile::Opinions,
            text,
            runs.clone(),
            among.len(),
        ));
    }
    for (job, skills) in dropped {
        for (skill, runs) in skills {
            let finished = done.get(job).and_then(|d| d.get(skill)).map_or(0, Vec::len);
            if runs.len() >= min && runs.len() > finished {
                found.push(proposal(
                    NoteFile::Opinions,
                    format!("For {job}, I drop {skill}."),
                    runs.clone(),
                    runs.len() + finished,
                ));
            }
        }
    }
    found
}

fn gather(ctx: &Ctx, read: &crate::journal::Read, min: u32) -> Result<Vec<Proposal>> {
    let finished = |outcome: &str| -> Vec<&Line> {
        read.runs
            .iter()
            .map(|r| &r.latest)
            .filter(|l| l.outcome == outcome)
            .collect()
    };
    let done = finished("done");
    let dropped = finished("dropped");
    let prefs = jobs::preferences(ctx)?;

    let mut found = skill_opinions(
        &by_job(&done, &prefs),
        &by_job(&dropped, &prefs),
        &prefs,
        min,
    );
    let uses = group(
        done.iter()
            .flat_map(|l| l.tools.iter().map(move |t| (t.name.clone(), *l))),
    );
    for t in tool::all_tools(ctx)? {
        if let Some(runs) = uses.get(&t.name).filter(|r| r.len() >= min as usize) {
            found.push(proposal(
                NoteFile::Tools,
                format!("{}: {}", t.name, t.use_line),
                runs.clone(),
                done.len(),
            ));
        }
    }
    let recipes = group(
        done.iter()
            .filter(|l| !l.kind.is_empty() && l.kind != "other")
            .filter_map(|l| l.playbook.clone().map(|p| ((l.kind.clone(), p), *l))),
    );
    let mut best: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for ((kind, playbook), runs) in recipes {
        if runs.len() >= min as usize && best.get(&kind).is_none_or(|(_, r)| runs.len() > r.len()) {
            best.insert(kind, (playbook, runs));
        }
    }
    for (kind, (playbook, runs)) in best {
        found.push(proposal(
            NoteFile::Entry,
            format!("An ask that is a {kind} goes to the {playbook} recipe."),
            runs,
            done.iter().filter(|l| l.kind == kind).count(),
        ));
    }
    Ok(found)
}

pub fn learn(ctx: &Ctx, args: &LearnArgs, ask: &mut dyn Ask) -> Result<LearnResult> {
    let min = args.min.max(1);
    let memory = profile::memory(ctx, &profile::current(ctx)?)?;
    let root = notes::root(ctx, &memory);
    let read = Journal::open(ctx, &memory)?.read()?;
    let found = gather(ctx, &read, min)?;

    // A line already in its file is not proposed again.
    let mut proposals = Vec::new();
    for p in found {
        let file = NoteFile::parse(p.file.trim_end_matches(".md")).unwrap_or(NoteFile::Opinions);
        let has = notes::lines(&root, file, &memory.profile)?
            .iter()
            .any(|l| l.text.starts_with(&p.text));
        if !has {
            proposals.push(p);
        }
    }

    let mut result = LearnResult {
        profile: memory.profile.clone(),
        min,
        proposals,
        written: Vec::new(),
        root: display(&root),
    };
    if args.accept.is_empty() {
        return Ok(result);
    }
    let chosen: Vec<Proposal> = args
        .accept
        .iter()
        .map(|id| {
            result
                .proposals
                .iter()
                .find(|p| &p.id == id)
                .cloned()
                .ok_or_else(|| {
                    Error::new(
                        Kind::NotFound,
                        format!("no proposal {id} for profile {}", memory.profile),
                    )
                    .next("roj learn lists the proposals")
                })
        })
        .collect::<Result<_>>()?;
    notes::preflight(&root, &memory.profile)?;
    let sync = memory.kind == StoreKind::Sync;
    if !args.yes {
        let listing: Vec<String> = chosen
            .iter()
            .map(|p| format!("{}: {}", p.file, p.text))
            .collect();
        if !ask.confirm(
            &format!(
                "Write {} lines to {}: {}{}",
                chosen.len(),
                result.root,
                listing.join("; "),
                notes::pointer_notice(sync, &root)?
            ),
            "Write them?",
        ) {
            return Err(
                Error::new(Kind::Refused, "no yes was given; nothing was written")
                    .next("run it again with --yes once the person has said yes, or on a terminal"),
            );
        }
    }
    // The sync round rewrites these files under this lock, so a write waits for it.
    let journal = Journal::open(ctx, &memory)?;
    let _guard = journal.lock(journal.own_path(), true)?;
    notes::preflight(&root, &memory.profile)?;
    for p in chosen {
        let file = NoteFile::parse(p.file.trim_end_matches(".md")).unwrap_or(NoteFile::Opinions);
        let line = super::note::render(file, &p.text, &evidence(&p));
        notes::append(&root, file, &line, &memory.profile, sync)?;
        result.written.push(p.id);
    }
    result.proposals.retain(|p| !result.written.contains(&p.id));
    Ok(result)
}

impl Report for LearnResult {
    fn view(&self, v: &mut View) {
        if !self.written.is_empty() {
            v.answer(
                Mark::Ok,
                format!(
                    "Wrote {} {} to your notes",
                    self.written.len(),
                    plural(self.written.len(), "line", "lines")
                ),
            )
            .pairs(vec![("Ids", self.written.join(", "))]);
        } else if self.proposals.is_empty() {
            v.answer(
                Mark::Nothing,
                format!("Nothing to propose yet; a choice needs {} runs", self.min),
            );
        } else {
            v.answer(
                Mark::Attention,
                format!(
                    "{} {} waiting for your yes",
                    self.proposals.len(),
                    plural(self.proposals.len(), "note", "notes")
                ),
            );
        }
        v.section("Proposed").table(
            self.proposals
                .iter()
                .map(|p| {
                    Row::new(vec![
                        Cell::name(p.id.clone()),
                        Cell::dim(p.file.clone()),
                        Cell::dim(format!("{} runs", p.runs.len())),
                        Cell::prose(p.text.clone()),
                    ])
                })
                .collect(),
        );
        let mut facts = format!("profile {}", self.profile);
        if !self.written.is_empty() {
            let _ = write!(
                facts,
                " · written in {}",
                crate::view::friendly_path(&self.root)
            );
        }
        v.context(facts);
        if let Some(n) = self.next() {
            v.next(n, Some("writes the first one"));
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "profile: {}  proposals[{}] (a choice after {} runs):",
            self.profile,
            self.proposals.len(),
            self.min
        )];
        for p in &self.proposals {
            out.push(format!(
                "  {}  {}: {}  ({} runs)",
                p.id,
                p.file,
                p.text,
                p.runs.len()
            ));
        }
        if !self.written.is_empty() {
            out.push(format!(
                "wrote {} to {}",
                self.written.join(", "),
                self.root
            ));
        }
        out
    }

    fn next(&self) -> Option<String> {
        (self.written.is_empty() && !self.proposals.is_empty())
            .then(|| format!("roj learn --accept {} --yes", self.proposals[0].id))
    }
}
