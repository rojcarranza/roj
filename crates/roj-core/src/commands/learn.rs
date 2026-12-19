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
use crate::profile;
use crate::registry::Ctx;
use crate::skill::hex;
use crate::tool;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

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

fn proposal(file: NoteFile, text: String, runs: Vec<String>) -> Proposal {
    let digest = Sha256::digest(format!("{}\n{text}", file.file_name()).as_bytes());
    Proposal {
        id: hex(&digest[..4]),
        file: file.file_name().to_string(),
        text,
        runs,
    }
}

/// The runs of each key, in the order the journal lists them.
fn group<'a, K: Ord>(lines: impl Iterator<Item = (K, &'a Line)>) -> BTreeMap<K, Vec<String>> {
    let mut out: BTreeMap<K, Vec<String>> = BTreeMap::new();
    for (k, l) in lines {
        out.entry(k).or_default().push(l.id.clone());
    }
    out
}

/// The most common skill of each kind among `done` runs, if it leads and reaches `min`.
fn leaders(done: &[&Line], min: u32) -> BTreeMap<String, (String, Vec<String>)> {
    let counts = group(done.iter().flat_map(|l| {
        l.skills
            .iter()
            .map(move |s| ((l.kind.clone(), s.clone()), *l))
    }));
    let mut by_kind: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
    for ((kind, skill), runs) in counts {
        by_kind.entry(kind).or_default().push((skill, runs));
    }
    let mut out = BTreeMap::new();
    for (kind, mut skills) in by_kind {
        skills.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
        let top = &skills[0];
        let ahead = skills
            .get(1)
            .is_none_or(|second| top.1.len() > second.1.len());
        if ahead && top.1.len() >= min as usize {
            out.insert(kind, (top.0.clone(), top.1.clone()));
        }
    }
    out
}

fn gather(ctx: &Ctx, read: &crate::journal::Read, min: u32) -> Result<Vec<Proposal>> {
    let finished = |outcome: &str| -> Vec<&Line> {
        read.runs
            .iter()
            .map(|r| &r.latest)
            .filter(|l| l.outcome == outcome && !l.kind.is_empty() && l.kind != "other")
            .collect()
    };
    let done = finished("done");
    let dropped = finished("dropped");
    let prefs = jobs::preferences(ctx)?;

    let mut found = Vec::new();
    let top = leaders(&done, min);
    for (kind, (skill, runs)) in &top {
        let text = match jobs::preferred(&prefs, kind) {
            Some(p) if &p.line.skill != skill => format!(
                "For {kind}, I choose {skill} over {}, which my settings name.",
                p.line.skill
            ),
            _ => format!("For {kind}, I use {skill}."),
        };
        found.push(proposal(NoteFile::Opinions, text, runs.clone()));
    }
    let drops = group(dropped.iter().flat_map(|l| {
        l.skills
            .iter()
            .map(move |s| ((l.kind.clone(), s.clone()), *l))
    }));
    for ((kind, skill), runs) in drops {
        if runs.len() >= min as usize && top.get(&kind).is_none_or(|(s, _)| s != &skill) {
            found.push(proposal(
                NoteFile::Opinions,
                format!("For {kind}, I drop {skill}."),
                runs,
            ));
        }
    }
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
            ));
        }
    }
    let recipes = group(
        done.iter()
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
        let has = notes::lines(&root, file)?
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
    notes::preflight(&root)?;
    if !args.yes {
        let listing: Vec<String> = chosen
            .iter()
            .map(|p| format!("{}: {}", p.file, p.text))
            .collect();
        if !ask.confirm(
            &format!(
                "Write {} lines to {}: {}",
                chosen.len(),
                result.root,
                listing.join("; ")
            ),
            "Write them?",
        ) {
            return Err(
                Error::new(Kind::Refused, "no yes was given; nothing was written")
                    .next("run it again with --yes once the person has said yes, or on a terminal"),
            );
        }
    }
    for p in chosen {
        let file = NoteFile::parse(p.file.trim_end_matches(".md")).unwrap_or(NoteFile::Opinions);
        let line = super::note::render(file, &p.text, &format!("runs {}", p.runs.join(", ")));
        notes::append(&root, file, &line)?;
        result.written.push(p.id);
    }
    result.proposals.retain(|p| !result.written.contains(&p.id));
    Ok(result)
}

impl Report for LearnResult {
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
