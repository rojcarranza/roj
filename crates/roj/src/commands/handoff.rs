//! `roj handoff` subcommands and their conversion into the core's arguments.

use roj_core::HandoffRecordArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: HandoffCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum HandoffCmd {
    /// Say whether a handoff to Infinitary may be offered here; it sends nothing
    Check,
    /// Write the journal line for a handoff the user said yes to
    Record(RecordArgs),
}

#[derive(clap::Args)]
pub(crate) struct RecordArgs {
    /// The user's words, as sent
    #[arg(long)]
    need: String,
    /// The kind of need: idea, feature, bug, refactor, review, research, docs, other or act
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
            outcome: self.outcome.clone(),
            note: self.note.clone(),
        }
    }
}
