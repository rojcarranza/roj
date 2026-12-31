//! Jira tickets, read through the registered program that holds the sign-in (ADR-0056).
//! `[tickets]` names that program. The one way to start it here is a `Read`, which is one of two
//! requests that only read; the ticket's key is the one part of them that comes from outside.

mod adf;
pub(crate) mod answer;
mod markup;

use crate::error::{Error, Kind, Result};
use crate::lookup::{self, Problem};
use crate::manifest::Manifest;
use crate::registry::Ctx;
use crate::tool::{self, ToolInfo, ToolKind};
use crate::view::{Cell, Row};
use serde::Serialize;
use std::fmt::Write as _;

/// The job of a step that reads tickets.
pub(crate) const TICKET: &str = "ticket";

/// What a step keeps of a sprint with nothing in it.
pub(crate) const NO_TICKETS: &str = "sprint: no tickets";

/// The section on installing jira-cli and signing in to it.
pub(crate) const CONNECT: &str =
    "https://github.com/rojcarranza/roj/blob/main/docs/usage.md#your-jira-tickets";

/// What the tool does, in the words its registration asks for.
pub(crate) const READS: &str = "reads Jira tickets";

const MY_SPRINT: &str =
    "project is not EMPTY AND assignee = currentUser() AND sprint in openSprints()";

/// A `[tickets]` table, or the one of a profile, which replaces it whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tickets {
    pub tool: String,
    /// The id of the field a team keeps acceptance criteria in, such as `customfield_10035`.
    pub criteria: Option<String>,
}

/// The setting of this profile, from the computer's own `roj.toml` only: a project's file comes
/// with a clone, and must not choose what a person's sign-in is used for.
pub(crate) fn of_profile(ctx: &Ctx, profile: &str) -> Result<Option<Tickets>> {
    Ok(Manifest::load(&ctx.machine().manifest)?.tickets(profile))
}

/// The programs any profile of this computer reads tickets with. They act outside the machine
/// however they are registered: they sign in.
pub(crate) fn tools(ctx: &Ctx) -> Result<Vec<String>> {
    Ok(Manifest::load(&ctx.machine().manifest)?
        .all_tickets()
        .into_iter()
        .map(|(_, t)| t.tool)
        .collect())
}

/// Says how to set tickets up where nothing does.
pub(crate) fn not_set(profile: &str) -> Error {
    Error::new(
        Kind::NotRegistered,
        format!("no [tickets] in this computer's roj.toml for the {profile} profile"),
    )
    .next(format!("set it up as in {CONNECT}"))
}

/// Why the setting's tool cannot read tickets.
pub(crate) fn problem(tickets: &Tickets, tools: &[ToolInfo]) -> Option<Problem> {
    let name = &tickets.tool;
    if tool::find_tool(tools, name).is_ok_and(|t| t.kind == ToolKind::Script) {
        return Some(Problem {
            what: format!("tool {name} is a script, and tickets are read with jira-cli"),
            way_out: Some(CONNECT.into()),
        });
    }
    lookup::problem(name, READS, tools)
}

/// A ticket's key, such as `PROJ-1234`. There is no other way to make one than `parse`, so
/// nothing else can take its place in a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Key(String);

impl Key {
    /// A letter, then letters, digits and underscores, a hyphen and a number. A bare number is
    /// refused: jira-cli would put a project of its own choice before it.
    pub(crate) fn parse(text: &str) -> Option<Key> {
        let (project, number) = text.rsplit_once('-')?;
        let ok = project.starts_with(|c: char| c.is_ascii_alphabetic())
            && project
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit());
        // Jira's keys are in capitals, and people type them without.
        ok.then(|| Key(text.to_ascii_uppercase()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A line that says what a step read: `read: PROJ-1234`, `sprint: PROJ-1, PROJ-2` or
/// `sprint: no tickets`.
pub(crate) fn names_keys(line: &str) -> bool {
    line == NO_TICKETS
        || line
            .strip_prefix("read: ")
            .or_else(|| line.strip_prefix("sprint: "))
            .is_some_and(|keys| keys.split(", ").all(|k| Key::parse(k).is_some()))
}

/// What Roj may ask Jira.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Read {
    Ticket(Key),
    Sprint,
}

impl Read {
    /// Everything the program is started with (rule R16).
    pub(crate) fn arguments(&self) -> Vec<&str> {
        match self {
            Read::Ticket(key) => vec!["issue", "view", key.as_str(), "--raw"],
            Read::Sprint => vec!["issue", "list", "--raw", "-q", MY_SPRINT],
        }
    }
}

/// The words of the need that are shaped like a key, each once, in their order.
fn keys_in(need: &str) -> Vec<Key> {
    let mut keys = Vec::new();
    for word in need.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')) {
        if let Some(key) = Key::parse(word)
            && !keys.contains(&key)
        {
            keys.push(key);
        }
    }
    keys
}

const NEXT: &str =
    "read ticket.md beside the skill, show the plan with its step 1 and wait for a yes";

/// The step that reads tickets, first in the plan, when the need has a word shaped like a key or
/// the word "sprint". The agent leaves it out where the words mean something else.
#[derive(Debug, Clone, Serialize)]
pub struct TicketStep {
    pub n: usize,
    pub job: String,
    pub tool: String,
    pub keys: Vec<String>,
    pub sprint: bool,
    /// Always true: a read signs in, so it waits for a yes of its own.
    pub asks_first: bool,
    pub ready: bool,
    /// Why it cannot read, with the way out.
    pub not_ready: Option<String>,
    /// What the agent does with the step; nothing in an app that can neither record a yes nor read
    /// the step's instructions.
    #[serde(skip)]
    pub(crate) next: Option<&'static str>,
}

impl TicketStep {
    pub(crate) fn of(
        ctx: &Ctx,
        profile: &str,
        need: &str,
        no_terminal: bool,
    ) -> Result<Option<TicketStep>> {
        let Some(tickets) = of_profile(ctx, profile)? else {
            return Ok(None);
        };
        let keys: Vec<String> = keys_in(need).into_iter().map(|k| k.0).collect();
        let sprint = need
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| ["sprint", "sprints"].contains(&w.to_lowercase().as_str()));
        if keys.is_empty() && !sprint {
            return Ok(None);
        }
        let not_ready = if no_terminal {
            Some("an app with no terminal cannot record the yes a read needs".into())
        } else {
            problem(&tickets, &tool::all_tools(ctx)?).map(|p| p.said())
        };
        Ok(Some(TicketStep {
            n: 1,
            job: TICKET.into(),
            tool: tickets.tool,
            keys,
            sprint,
            asks_first: true,
            ready: not_ready.is_none(),
            not_ready,
            next: (!no_terminal).then_some(NEXT),
        }))
    }

    fn what_it_reads(&self) -> String {
        let mut what = self.keys.clone();
        if self.sprint {
            what.push("your tickets in the open sprints".into());
        }
        what.join(", ")
    }

    pub(crate) fn line(&self) -> String {
        let mut line = format!(
            "ticket: step {}  tool {}  reads {}  asks first",
            self.n,
            self.tool,
            self.what_it_reads()
        );
        if let Some(why) = &self.not_ready {
            let _ = write!(line, "  cannot read: {why}");
        }
        line
    }

    pub(crate) fn row(&self) -> Row {
        let row = Row::new(vec![
            Cell::dim(self.n.to_string()),
            Cell::name(self.job.clone()),
            Cell::name(self.tool.clone()),
            Cell::dim(format!("asks first · {}", self.what_it_reads())),
        ]);
        match &self.not_ready {
            Some(why) => row.detail(vec![format!("cannot read: {why}")]),
            None => row,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, keys_in};

    /// Source: ADR-0056, a key is letters, digits and underscores that start with a letter, a
    /// hyphen and a number. A bare number would let jira-cli choose the project, and a word that
    /// begins with a hyphen would be one of its flags.
    #[test]
    fn only_a_whole_key_is_a_key() {
        for (typed, key) in [
            ("PROJ-1234", Some("PROJ-1234")),
            ("proj-7", Some("PROJ-7")),
            ("A_B2-10", Some("A_B2-10")),
            ("1234", None),
            ("PROJ-", None),
            ("-1", None),
            ("--web-1", None),
            ("2AB-1", None),
            ("PROJ-1 --web", None),
            ("PROJ-1/../2", None),
            ("PROJ-1\n", None),
            ("ПРОЕКТ-1", None),
            ("PROJ-١", None),
        ] {
            let parsed = Key::parse(typed);
            assert_eq!(parsed.as_ref().map(Key::as_str), key, "{typed:?}");
        }
    }

    /// Source: ADR-0056, the plan reads the tickets the request names, each once.
    #[test]
    fn a_request_gives_its_keys_in_their_order() {
        let keys = keys_in("Build PROJ-12 (see proj-3, PROJ-12) on 2026-12-30 for ana@x-1.org.");
        let keys: Vec<&str> = keys.iter().map(Key::as_str).collect();
        assert_eq!(keys, ["PROJ-12", "PROJ-3", "X-1"]);
    }
}
