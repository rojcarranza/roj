//! `roj handoff` subcommands and their conversion into the core's arguments.

use roj_core::{HandoffBeginArgs, HandoffRecordArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: HandoffCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum HandoffCmd {
    /// Say whether a handoff to Infinitary may be offered here; it sends nothing
    Check,
    /// Write the journal line for a handoff the user said yes to, before its words are sent
    Begin(BeginArgs),
    /// End that line after the send; it needs no open door
    Record(RecordArgs),
}

#[derive(clap::Args)]
pub(crate) struct BeginArgs {
    /// The user's words, as they will be sent
    #[arg(long, value_parser = super::words())]
    need: String,
    /// The kind of need: idea, feature, bug, refactor, review, feedback, research, docs, other or act
    #[arg(long)]
    kind: Option<String>,
    /// The host agent, such as claude-code or copilot-vscode
    #[arg(long, env = "ROJ_HOST")]
    host: Option<String>,
}

impl BeginArgs {
    pub(crate) fn to_core(&self) -> HandoffBeginArgs {
        HandoffBeginArgs {
            need: self.need.clone(),
            kind: self.kind.clone(),
            host: self.host.clone(),
        }
    }
}

#[derive(clap::Args)]
pub(crate) struct RecordArgs {
    /// The handoff `begin` printed; with it the words and kind are already on its line
    #[arg(long)]
    pub(crate) run: Option<String>,
    /// The user's words, as sent; needed without --run
    #[arg(long, value_parser = super::words())]
    need: Option<String>,
    /// The kind of need: idea, feature, bug, refactor, review, feedback, research, docs, other or act
    #[arg(long)]
    kind: Option<String>,
    /// The host agent, such as claude-code or copilot-vscode
    #[arg(long, env = "ROJ_HOST")]
    host: Option<String>,
    /// done when the words were sent, with or without a reply yet; dropped when nothing was sent
    #[arg(long, default_value = "done")]
    outcome: String,
    /// The reply line, or why nothing was sent
    #[arg(long)]
    note: Option<String>,
}

impl RecordArgs {
    pub(crate) fn to_core(&self) -> HandoffRecordArgs {
        HandoffRecordArgs {
            need: self.need.clone(),
            kind: self.kind.clone(),
            host: self.host.clone(),
            run: self.run.clone(),
            outcome: self.outcome.clone(),
            note: self.note.clone(),
        }
    }
}
