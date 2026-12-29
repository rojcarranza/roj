//! `roj stats`: how the runs ended, how often each registered skill and tool was used, and with
//! `--unused` which ones were not used lately and what they cost the agent's context.

use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::journal::Journal;
use crate::lookup;
use crate::output::Report;
use crate::profile;
use crate::registry::{Ctx, skills_in};
use crate::tool;
use crate::usage::{self, Lookups, Outcomes, Use, WikiUses};
use crate::view::{Cell, Mark, Row, View, friendly_date, plural};
use crate::wiki;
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
    pub runs: Outcomes,
    pub used: Vec<UseRow>,
    /// Only for `--unused`: what was not used in the window.
    pub unused: Option<Vec<UnusedRow>>,
    pub days: Option<u32>,
    /// How the searches for a known fix ended, once this profile has a lookup or a count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lookup: Option<Lookups>,
    /// The same for the person's own wikis, searched on this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wiki: Option<WikiUses>,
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
    let counted = usage.lookups != Lookups::default();
    let lookup = (counted || lookup::of_profile(ctx, &profile)?.is_some()).then_some(usage.lookups);
    let has_wiki =
        usage.wiki != WikiUses::default() || !wiki::of_profile(ctx, &profile)?.is_empty();
    Ok(StatsResult {
        wiki: has_wiki.then_some(usage.wiki),
        lookup,
        runs: usage.outcomes,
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

impl StatsResult {
    /// What was never used, under its source.
    fn never_used(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        let mut never: std::collections::BTreeMap<String, Vec<String>> =
            std::collections::BTreeMap::new();
        for u in self.used.iter().filter(|u| u.runs == 0) {
            match (u.kind.as_str(), u.name.split_once('/')) {
                ("skill", Some((source, skill))) => never
                    .entry(source.to_string())
                    .or_default()
                    .push(skill.to_string()),
                ("skill", None) => never
                    .entry("other".into())
                    .or_default()
                    .push(u.name.clone()),
                _ => never
                    .entry("tools".into())
                    .or_default()
                    .push(u.name.clone()),
            }
        }
        never
    }
}

impl Report for StatsResult {
    fn view(&self, v: &mut View) {
        if let (Some(unused), Some(days)) = (&self.unused, self.days) {
            if unused.is_empty() {
                v.answer(
                    Mark::Ok,
                    format!("Everything was used in the last {days} days"),
                );
            } else {
                let tokens: usize = unused.iter().map(|u| u.tokens).sum();
                v.answer(
                    Mark::Attention,
                    format!(
                        "{} not used in {days} days · about {tokens} tokens of context",
                        unused.len()
                    ),
                );
            }
            v.table(
                unused
                    .iter()
                    .map(|u| {
                        Row::new(vec![
                            Cell::name(u.name.clone()),
                            Cell::dim(format!("{} tokens", u.tokens)),
                        ])
                    })
                    .collect(),
            );
            if let Some(n) = self.next() {
                v.next(n, None);
            }
            return;
        }
        let skills = self.used.iter().filter(|u| u.kind == "skill").count();
        let used_skills = self
            .used
            .iter()
            .filter(|u| u.kind == "skill" && u.runs > 0)
            .count();
        v.answer(
            if used_skills == 0 {
                Mark::Nothing
            } else {
                Mark::Plain
            },
            format!(
                "Profile {} · {used_skills} of {skills} {} used",
                self.profile,
                plural(skills, "skill", "skills")
            ),
        );
        v.table(
            self.used
                .iter()
                .filter(|u| u.runs > 0)
                .map(|u| {
                    let last = u
                        .last_used
                        .as_deref()
                        .map(friendly_date)
                        .unwrap_or_default();
                    Row::new(vec![
                        Cell::name(u.name.clone()),
                        Cell::name(format!(
                            "{} {}",
                            u.runs,
                            plural(u.runs as usize, "run", "runs")
                        )),
                        Cell::dim(format!("last used {last}")),
                    ])
                })
                .collect(),
        );
        let r = &self.runs;
        if *r != Outcomes::default() {
            v.section("Runs").pairs(vec![
                ("Done", r.done.to_string()),
                ("Partial", r.partial.to_string()),
                ("Dropped", r.dropped.to_string()),
                ("Still open", r.started.to_string()),
            ]);
        }
        let never = self.never_used();
        let count: usize = never.values().map(Vec::len).sum();
        if count > 0 {
            v.section(format!("Never used ({count})"));
            v.groups(never.into_iter().collect());
        }
        if let Some(l) = &self.lookup {
            v.section("Known fixes looked up").pairs(vec![
                ("Found", l.hit.to_string()),
                ("Not found", l.miss.to_string()),
                ("Skipped", l.skipped.to_string()),
            ]);
        }
        if let Some(w) = &self.wiki {
            v.section("Your own wiki").pairs(vec![
                ("A page fitted", w.hit.to_string()),
                ("None did", w.miss.to_string()),
            ]);
        }
    }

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
        let r = &self.runs;
        lines.push(format!(
            "runs: done {} partial {} dropped {} started {}",
            r.done, r.partial, r.dropped, r.started
        ));
        if let Some(l) = &self.lookup {
            lines.push(format!(
                "lookup: hit {} miss {} skipped {}",
                l.hit, l.miss, l.skipped
            ));
        }
        if let Some(w) = &self.wiki {
            lines.push(format!("wiki: hit {} miss {}", w.hit, w.miss));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        self.unused
            .as_ref()
            .is_some_and(|u| u.iter().any(|r| r.kind == "skill"))
            .then(|| "roj remove --unused".into())
    }
}
