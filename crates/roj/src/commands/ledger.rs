//! `roj ledger` subcommands and their conversion into the core's arguments.

use roj_core::{
    Error, Kind, LedgerApproveArgs, LedgerDesignArgs, LedgerIdArgs, LedgerListArgs, LedgerNewArgs,
    LedgerReviseArgs, LedgerStateArgs, LedgerStepArgs,
};
use std::io::{IsTerminal, Read};
use std::path::PathBuf;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: LedgerCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum LedgerCmd {
    /// Write a plan as a ledger, with the plan as JSON on standard input
    New(New),
    /// Show a ledger: its words, steps and the next step
    Show(Id),
    /// Replace the steps that have not started, with the new plan on standard input
    Revise(Revise),
    /// Save the design a brainstorm wrote
    Design(Design),
    /// Move one step: planned, running, done, failed or skipped
    Step(Step),
    /// Move the run: running, checking, done or stopped
    State(State),
    /// Record the user's yes for the plan, or for one step that acts outside the machine
    Approve(Approve),
    /// Write the plan as one HTML file beside the ledger
    Page(Id),
    /// List this project's ledgers
    List(List),
}

#[derive(clap::Args)]
pub(crate) struct New {
    /// The user's words, as they said them
    #[arg(long, value_parser = super::words())]
    need: String,
    /// idea, feature, bug, refactor, review, research, docs, other or act
    #[arg(long)]
    kind: String,
    /// A file holding the design a brainstorm wrote
    #[arg(long)]
    design: Option<PathBuf>,
}

#[derive(clap::Args)]
pub(crate) struct Id {
    id: String,
}

#[derive(clap::Args)]
pub(crate) struct Revise {
    id: String,
}

#[derive(clap::Args)]
pub(crate) struct Design {
    id: String,
    /// The design file
    #[arg(long)]
    file: PathBuf,
}

#[derive(clap::Args)]
pub(crate) struct Step {
    id: String,
    /// The step's number in the plan, from 1
    n: usize,
    /// planned, running, done, failed or skipped
    #[arg(long)]
    state: String,
    /// What shows the step is done
    #[arg(long)]
    proof: Option<String>,
    /// How a known-fix step's search ended: hit, miss or skipped
    #[arg(long, value_name = "VERDICT")]
    lookup: Option<String>,
}

#[derive(clap::Args)]
pub(crate) struct State {
    id: String,
    /// running, checking, done or stopped
    #[arg(long)]
    to: String,
    /// Why, for the history
    #[arg(long)]
    reason: Option<String>,
}

#[derive(clap::Args)]
pub(crate) struct Approve {
    id: String,
    /// A step that acts outside this machine
    #[arg(long)]
    step: Option<usize>,
    /// Record that the settings need no yes: a one-step plan with no crew step that stays on the machine, or a chain only when ask = never
    #[arg(long)]
    by_setting: bool,
    /// The plan revision your yes is for; refused when the plan has been revised since
    #[arg(long, value_name = "N")]
    rev: Option<u32>,
}

#[derive(clap::Args)]
pub(crate) struct List {
    /// Only runs that have not ended
    #[arg(long)]
    open: bool,
}

/// The plan, read from standard input. A terminal has none to give, so a person who runs the
/// command by hand is told, and the program never waits for typing.
fn plan() -> Result<String, Error> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err(Error::new(
            Kind::Usage,
            "the plan is JSON on standard input, and standard input is a terminal",
        )
        .next(r#"echo '{"steps":[{"job":"debug","skill":"source/skill"}]}' | roj ledger new --need ... --kind bug"#));
    }
    let mut text = String::new();
    stdin
        .lock()
        .take(1 << 20)
        .read_to_string(&mut text)
        .map_err(|e| Error::io("standard input", &e))?;
    Ok(text)
}

impl New {
    pub(crate) fn to_core(&self) -> Result<LedgerNewArgs, Error> {
        Ok(LedgerNewArgs {
            need: self.need.clone(),
            kind: self.kind.clone(),
            design: self.design.clone(),
            plan: plan()?,
        })
    }
}

impl Id {
    pub(crate) fn to_core(&self) -> LedgerIdArgs {
        LedgerIdArgs {
            id: self.id.clone(),
        }
    }
}

impl Revise {
    pub(crate) fn to_core(&self) -> Result<LedgerReviseArgs, Error> {
        Ok(LedgerReviseArgs {
            id: self.id.clone(),
            plan: plan()?,
        })
    }
}

impl Design {
    pub(crate) fn to_core(&self) -> LedgerDesignArgs {
        LedgerDesignArgs {
            id: self.id.clone(),
            file: self.file.clone(),
        }
    }
}

impl Step {
    pub(crate) fn to_core(&self) -> LedgerStepArgs {
        LedgerStepArgs {
            id: self.id.clone(),
            step: self.n,
            state: self.state.clone(),
            proof: self.proof.clone(),
            lookup: self.lookup.clone(),
        }
    }
}

impl State {
    pub(crate) fn to_core(&self) -> LedgerStateArgs {
        LedgerStateArgs {
            id: self.id.clone(),
            to: self.to.clone(),
            reason: self.reason.clone(),
        }
    }
}

impl Approve {
    pub(crate) fn to_core(&self) -> LedgerApproveArgs {
        LedgerApproveArgs {
            id: self.id.clone(),
            step: self.step,
            by_setting: self.by_setting,
            rev: self.rev,
        }
    }
}

impl List {
    pub(crate) fn to_core(&self) -> LedgerListArgs {
        LedgerListArgs { open: self.open }
    }
}
