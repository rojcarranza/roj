//! The lookup: the person's own wiki, searched for a known fix before anything new is tried
//! (ADR-0046). `[lookup]` names the registered tool that searches; `roj route` puts the search
//! first in the plan, its step waits for a yes of its own, and the journal keeps one word of it.

use crate::allow::Allowed;
use crate::error::{Error, Kind, Result};
use crate::ledger::StepState;
use crate::manifest::Manifest;
use crate::registry::Ctx;
use crate::tool::{self, ToolInfo};
use crate::view::{Cell, Row};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// The job of the step that searches. A plan has at most one, because the journal keeps one
/// verdict for a run.
pub(crate) const KNOWN_FIX: &str = "known-fix";

/// What the step's proof may hold: titles, links and searches fit, a pasted page does not.
pub(crate) const PROOF_CAP: usize = 4 * 1024;

/// A `[lookup]` table, or the one of a profile, which replaces it whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lookup {
    pub tool: String,
    /// The kinds of request that search first.
    pub kinds: Vec<String>,
    /// The wiki spaces to search before the whole site.
    pub spaces: Vec<String>,
}

/// How a search ended. The journal takes this type and no text, so nothing a wiki says can
/// reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Verdict {
    Hit,
    Miss,
    Skipped,
}

impl Verdict {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Verdict::Hit => "hit",
            Verdict::Miss => "miss",
            Verdict::Skipped => "skipped",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Verdict> {
        [Verdict::Hit, Verdict::Miss, Verdict::Skipped]
            .into_iter()
            .find(|v| v.name() == text)
    }
}

/// The lookup this profile uses, from the computer's own `roj.toml` only: a project's file
/// comes with a clone, and must not choose which tool a person's error text is given to.
pub(crate) fn of_profile(ctx: &Ctx, profile: &str) -> Result<Option<Lookup>> {
    Ok(Manifest::load(&ctx.machine().manifest)?.lookup(profile))
}

/// The tools any profile of this computer searches with. They act outside the machine however
/// they are registered, because the words searched for leave it.
pub(crate) fn tools(ctx: &Ctx) -> Result<Vec<String>> {
    Ok(Manifest::load(&ctx.machine().manifest)?
        .lookups()
        .into_iter()
        .map(|(_, l)| l.tool)
        .collect())
}

/// Whether the words ask for the wiki: "check", then "wiki" with only words that say whose wiki
/// it is between them, and no "don't" just before.
pub(crate) fn asked_for(need: &str) -> bool {
    const BETWEEN: [&str; 14] = [
        "the",
        "our",
        "my",
        "this",
        "work",
        "works",
        "company",
        "companys",
        "team",
        "teams",
        "internal",
        "confluence",
        "in",
        "on",
    ];
    const NOT: [&str; 5] = ["not", "dont", "never", "without", "no"];
    let words: Vec<String> = need
        .replace(['\'', '\u{2019}'], "")
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    words.iter().enumerate().any(|(i, w)| {
        w == "check"
            && !(i > 0 && NOT.contains(&words[i - 1].as_str()))
            && words[i + 1..]
                .iter()
                .find(|w| !BETWEEN.contains(&w.as_str()))
                .is_some_and(|w| w == "wiki")
    })
}

/// The step that searches the wiki before anything new is tried, when this request asks for it: the
/// first of the plan, or the second when a ticket is read first.
#[derive(Debug, Clone, Serialize)]
pub struct KnownFix {
    pub n: usize,
    pub job: String,
    pub tool: String,
    pub spaces: Vec<String>,
    /// Always true: the search waits for a yes of its own.
    pub asks_first: bool,
    pub ready: bool,
    /// Why the search cannot run, with the way out.
    pub not_ready: Option<String>,
    /// The app can neither record a yes nor read the search's instructions.
    #[serde(skip)]
    pub(crate) no_terminal: bool,
}

impl KnownFix {
    pub(crate) fn new(lookup: &Lookup, tools: &[ToolInfo], no_terminal: bool) -> KnownFix {
        let not_ready = if no_terminal {
            Some("an app with no terminal cannot record the yes a search needs".into())
        } else {
            problem(&lookup.tool, SEARCHES, tools).map(|p| p.said())
        };
        KnownFix {
            n: 1,
            job: KNOWN_FIX.into(),
            tool: lookup.tool.clone(),
            spaces: lookup.spaces.clone(),
            asks_first: true,
            ready: not_ready.is_none(),
            not_ready,
            no_terminal,
        }
    }

    fn where_it_searches(&self) -> String {
        if self.spaces.is_empty() {
            "the whole wiki".into()
        } else {
            format!("spaces {}", self.spaces.join(", "))
        }
    }

    pub(crate) fn line(&self) -> String {
        let mut line = format!(
            "known_fix: step {}  tool {}  {}  asks first",
            self.n,
            self.tool,
            self.where_it_searches()
        );
        if let Some(why) = &self.not_ready {
            let _ = write!(line, "  cannot search: {why}");
        }
        line
    }

    pub(crate) fn row(&self) -> Row {
        let row = Row::new(vec![
            Cell::dim(self.n.to_string()),
            Cell::name(self.job.clone()),
            Cell::name(self.tool.clone()),
            Cell::dim(format!("asks first · {}", self.where_it_searches())),
        ]);
        match &self.not_ready {
            Some(why) => row.detail(vec![format!("cannot search: {why}")]),
            None => row,
        }
    }
}

/// Why a tool that a setting names cannot do its work.
pub(crate) struct Problem {
    pub what: String,
    /// The command, or the install hint, that ends it.
    pub way_out: Option<String>,
}

impl Problem {
    pub(crate) fn said(&self) -> String {
        match &self.way_out {
            Some(w) => format!("{}; way out: {w}", self.what),
            None => self.what.clone(),
        }
    }
}

/// What the tool of a lookup does, in the words its registration asks for.
pub(crate) const SEARCHES: &str = "<what it searches>";

/// `use_line` is what to say of the tool `name` when it has yet to be registered.
pub(crate) fn problem(name: &str, use_line: &str, tools: &[ToolInfo]) -> Option<Problem> {
    let Ok(t) = tool::find_tool(tools, name) else {
        return Some(Problem {
            what: format!("tool {name} is not registered"),
            way_out: Some(format!(
                "roj tool add {name} --use \"{use_line}\" --outside"
            )),
        });
    };
    if !t.ready() {
        return Some(Problem {
            what: format!("tool {name} is not installed"),
            way_out: t.install.clone(),
        });
    }
    if t.allowed.is_some_and(|a| a != Allowed::Allowed) {
        return Some(Problem {
            what: format!("script {name} is not allowed at this version"),
            way_out: Some(format!("roj show {}", t.name)),
        });
    }
    None
}

/// What a move of the search step needs and leaves: its verdict once it ends, and the text
/// that takes the place of the tool's output.
pub(crate) struct Ending {
    pub verdict: Option<Verdict>,
    /// None while the search runs, when the tool's output is kept as it arrives.
    pub proof: Option<String>,
}

/// Opens the proof of a search that ended, before its verdict.
const WORD: &str = "lookup: ";

/// The verdict that the proof of an ended search opens with.
pub(crate) fn verdict_in(proof: &str) -> Option<Verdict> {
    Verdict::parse(proof.lines().next()?.strip_prefix(WORD)?)
}

/// Judges `--lookup` and `--proof` for a search step moved to `to`.
pub(crate) fn ending(to: StepState, said: Option<Verdict>, proof: Option<&str>) -> Result<Ending> {
    let usage = |m: &str| {
        Error::new(Kind::Usage, m.to_string()).next(
            "roj ledger step <id> <n> --state done --lookup <hit|miss> --proof '<titles and links, or the searches tried>'",
        )
    };
    let verdict = match (to, said) {
        (StepState::Done, Some(v @ (Verdict::Hit | Verdict::Miss))) => Some(v),
        (StepState::Done, _) => {
            return Err(usage("a search that ended says --lookup hit or miss"));
        }
        (StepState::Skipped, None | Some(Verdict::Skipped)) => Some(Verdict::Skipped),
        (_, None) => None,
        (_, Some(v)) => {
            return Err(usage(&format!(
                "--lookup {} does not go with this step state",
                v.name()
            )));
        }
    };
    let proof = proof.map(str::trim).filter(|p| !p.is_empty());
    if proof.is_some_and(|p| p.len() > PROOF_CAP) {
        return Err(usage(&format!(
            "the proof of a search is titles, links and searches, at most {} KiB",
            PROOF_CAP / 1024
        )));
    }
    if verdict == Some(Verdict::Hit) && proof.is_none() {
        return Err(usage("a hit names the page: its title and link"));
    }
    let text = match (verdict, proof) {
        (Some(v), Some(p)) => Some(format!("{WORD}{}\n{p}", v.name())),
        (Some(v), None) => Some(format!("{WORD}{}", v.name())),
        (None, Some(p)) => Some(p.to_string()),
        (None, None) if to == StepState::Running => None,
        (None, None) => Some(String::new()),
    };
    Ok(Ending {
        verdict,
        proof: text,
    })
}

#[cfg(test)]
mod tests {
    //! Intent: the person's answer on the plan, "problems only, and any request where you say
    //! \"check the wiki\"": those words turn the search on, and words about a wiki do not.
    //! Layer: unit, because it is a pure function of the words.
    use super::*;

    #[test]
    fn only_words_that_ask_to_check_the_wiki_ask_for_it() {
        for yes in [
            "check the wiki",
            "Check the wiki: how do we rotate the signing key",
            "please check our company's Confluence wiki first",
            "check the company\u{2019}s wiki, then plan the export",
        ] {
            assert!(asked_for(yes), "{yes}");
        }
        for no in [
            "don't check the wiki",
            "fix this and do not check the wiki",
            "add a wiki page about the release",
            "check the login test, then update the wiki",
            "check the links in the wiki parser",
            "the wiki check fails",
            "",
        ] {
            assert!(!asked_for(no), "{no}");
        }
    }
}
