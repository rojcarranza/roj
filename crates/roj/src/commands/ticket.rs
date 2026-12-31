//! `roj ticket` subcommands and their conversion into the core's arguments. Neither takes an
//! argument for the tool: Roj writes those itself (rule R16).

use roj_core::{TicketArgs, TicketReadArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: TicketCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum TicketCmd {
    /// Print one ticket: its description as Markdown, acceptance criteria, parent and links
    Read(ReadArgs),
    /// List the tickets assigned to you in the open sprints of all your projects
    Sprint(At),
}

#[derive(clap::Args)]
pub(crate) struct ReadArgs {
    /// The ticket's key, such as PROJ-1234
    key: String,
    /// Add the newest comments, at most this many
    #[arg(long, value_name = "N", default_value_t = 0)]
    comments: usize,
    #[command(flatten)]
    at: At,
}

#[derive(clap::Args)]
pub(crate) struct At {
    /// The run whose plan has a ticket step with your yes
    #[arg(long, value_name = "ID")]
    run: Option<String>,
    /// The app you are in, for the run's first line in the journal
    #[arg(long)]
    host: Option<String>,
}

impl TicketCmd {
    pub(crate) fn run(&self) -> Option<&str> {
        let at = match self {
            TicketCmd::Read(r) => &r.at,
            TicketCmd::Sprint(at) => at,
        };
        at.run.as_deref()
    }
}

impl ReadArgs {
    pub(crate) fn to_core(&self) -> TicketReadArgs {
        TicketReadArgs {
            key: self.key.clone(),
            comments: self.comments,
            at: self.at.to_core(),
        }
    }
}

impl At {
    pub(crate) fn to_core(&self) -> TicketArgs {
        TicketArgs {
            run: self.run.clone(),
            host: self.host.clone(),
        }
    }
}
