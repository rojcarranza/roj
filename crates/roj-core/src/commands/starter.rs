//! `roj starter`: register the starter pack, nineteen skills each at one pinned commit
//! (tech spec, `roj starter`).

use super::add::{AddArgs, add};
use crate::ask::Ask;
use crate::error::Result;
use crate::manifest::Manifest;
use crate::output::Report;
use crate::registry::Ctx;
use crate::starter::PACK;
use serde::Serialize;

pub struct StarterArgs {
    /// Say what would be registered and fetch nothing.
    pub dry_run: bool,
    /// Accept the trust summary of every collection without asking.
    pub yes: bool,
}

#[derive(Debug, Serialize)]
pub struct StarterRow {
    pub source: String,
    pub commit: String,
    /// The skills this run registered, or with `--dry-run` the ones it would.
    pub skills: Vec<String>,
    /// Skills of the pack that were registered before this run.
    pub already: usize,
    /// Why the collection was left out, with the way on.
    pub failed: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StarterResult {
    pub dry_run: bool,
    pub registered: usize,
    pub rows: Vec<StarterRow>,
}

pub fn starter(ctx: &Ctx, args: &StarterArgs, ask: &mut dyn Ask) -> Result<StarterResult> {
    let manifest = Manifest::load(&ctx.machine().manifest)?;
    let mut rows = Vec::new();
    for group in PACK {
        let existing = manifest.source(group.source);
        let have = |skill: &&str| existing.as_ref().is_some_and(|s| s.covers(skill));
        let wanted: Vec<String> = group
            .skills
            .iter()
            .filter(|s| !have(s))
            .map(ToString::to_string)
            .collect();
        let already = group.skills.len() - wanted.len();
        let mut row = StarterRow {
            source: group.source.into(),
            commit: group.commit.into(),
            skills: wanted.clone(),
            already,
            failed: None,
        };
        if !wanted.is_empty() && !args.dry_run {
            // A source the person already registered keeps the ref it follows.
            let git_ref = existing.is_none().then(|| group.commit.to_string());
            let added = add(
                ctx,
                &AddArgs {
                    target: group.source.into(),
                    project: false,
                    git_ref,
                    skills: wanted,
                    prefer: Vec::new(),
                    yes: args.yes,
                },
                ask,
            );
            match added {
                Ok(r) => {
                    row.skills = r
                        .skills
                        .iter()
                        .map(|n| n.rsplit('/').next().unwrap_or(n).to_string())
                        .collect();
                }
                Err(e) => {
                    row.skills.clear();
                    row.failed = Some(match e.next {
                        Some(next) => format!("{}; {next}", e.message),
                        None => e.message,
                    });
                }
            }
        }
        rows.push(row);
    }
    Ok(StarterResult {
        dry_run: args.dry_run,
        registered: rows.iter().map(|r| r.skills.len()).sum(),
        rows,
    })
}

impl Report for StarterResult {
    fn lines(&self) -> Vec<String> {
        let verb = if self.dry_run {
            "would register"
        } else {
            "registered"
        };
        let mut lines = vec![format!("starter pack: {verb} {} skills", self.registered)];
        for r in &self.rows {
            let short = &r.commit[..r.commit.len().min(7)];
            let line = match &r.failed {
                Some(why) => format!("  {}  left out: {why}", r.source),
                None => format!(
                    "  {}  {short}  {} new, {} already  {}",
                    r.source,
                    r.skills.len(),
                    r.already,
                    r.skills.join(" ")
                ),
            };
            lines.push(line);
        }
        lines
    }

    fn next(&self) -> Option<String> {
        if self.rows.iter().any(|r| r.failed.is_some()) {
            Some("roj starter --yes".into())
        } else if self.dry_run {
            Some("roj starter".into())
        } else {
            Some("roj setup".into())
        }
    }

    fn exit(&self) -> u8 {
        u8::from(self.rows.iter().any(|r| r.failed.is_some()))
    }
}
