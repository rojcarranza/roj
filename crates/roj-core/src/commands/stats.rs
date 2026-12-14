//! `roj stats`: how often each registered skill and tool was used, and with `--unused`
//! which ones were not used lately and what they cost the agent's context.

use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::journal::Journal;
use crate::output::Report;
use crate::profile;
use crate::registry::{Ctx, skills_in};
use crate::tool;
use crate::usage::{self, Use};
use serde::Serialize;

/// The window the spec names: a skill unused for this many days is unused.
pub const DEFAULT_UNUSED_DAYS: u32 = 60;

pub struct StatsArgs {
    pub unused: bool,
    pub days: u32,
}

#[derive(Debug, Serialize)]
pub struct UseRow {
    pub name: String,
    /// `skill` or `tool`.
    pub kind: String,
    pub runs: u32,
    /// When it was last used, or `None` when never.
    pub last_used: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UnusedRow {
    pub name: String,
    pub kind: String,
    /// What it costs the agent's context while registered, at about four characters a token.
    pub tokens: usize,
}

#[derive(Debug, Serialize)]
pub struct StatsResult {
    pub profile: String,
    pub used: Vec<UseRow>,
    /// Only for `--unused`: what was not used in the window.
    pub unused: Option<Vec<UnusedRow>>,
    pub days: Option<u32>,
}

pub fn stats(ctx: &Ctx, args: &StatsArgs) -> Result<StatsResult> {
    let profile = profile::current(ctx)?;
    if ctx.profile_override.is_some() && !profile::known(ctx)?.contains(&profile) {
        return Err(Error::new(
            Kind::NotFound,
            format!("no profile named {profile} on this machine"),
        )
        .next("roj history --all"));
    }
    let memory = profile::memory(ctx, &profile)?;
    let usage = usage::of(&Journal::open(ctx, &memory)?.read()?);
    let cutoff = clock::now_secs() - i64::from(args.days) * 86_400;

    let mut used = Vec::new();
    let mut unused = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for scope in ctx.scopes() {
        for info in skills_in(ctx, &scope)? {
            if !seen.insert(info.name.clone()) {
                continue;
            }
            let u = usage.skills.get(&info.name);
            used.push(row(&info.name, "skill", u));
            if usage::unused_since(u, cutoff) {
                unused.push(UnusedRow {
                    tokens: usage::context_tokens(&info.name, &info.description),
                    name: info.name,
                    kind: "skill".into(),
                });
            }
        }
    }
    for t in tool::all_tools(ctx)? {
        let u = usage.tools.get(&t.name);
        used.push(row(&t.name, "tool", u));
        if usage::unused_since(u, cutoff) {
            unused.push(UnusedRow {
                tokens: usage::context_tokens(&t.name, &t.use_line),
                name: t.name,
                kind: "tool".into(),
            });
        }
    }
    used.sort_by(|a, b| b.runs.cmp(&a.runs).then_with(|| a.name.cmp(&b.name)));
    unused.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(StatsResult {
        profile,
        used,
        unused: args.unused.then_some(unused),
        days: args.unused.then_some(args.days),
    })
}

fn row(name: &str, kind: &str, u: Option<&Use>) -> UseRow {
    UseRow {
        name: name.into(),
        kind: kind.into(),
        runs: u.map_or(0, |u| u.runs),
        last_used: u.map(|u| clock::rfc3339(u.last)),
    }
}

impl Report for StatsResult {
    fn lines(&self) -> Vec<String> {
        if let (Some(unused), Some(days)) = (&self.unused, self.days) {
            let mut lines = vec![format!(
                "profile: {}  unused in {days} days[{}]:",
                self.profile,
                unused.len()
            )];
            lines.extend(
                unused
                    .iter()
                    .map(|u| format!("  {}  {} tokens", u.name, u.tokens)),
            );
            return lines;
        }
        let mut lines = vec![format!(
            "profile: {}  registered[{}]:",
            self.profile,
            self.used.len()
        )];
        lines.extend(self.used.iter().map(|u| {
            format!(
                "  {}  runs: {}  last: {}",
                u.name,
                u.runs,
                u.last_used.as_deref().unwrap_or("never")
            )
        }));
        lines
    }

    fn next(&self) -> Option<String> {
        self.unused
            .as_ref()
            .is_some_and(|u| u.iter().any(|r| r.kind == "skill"))
            .then(|| "roj remove --unused".into())
    }
}
