//! `roj init` flags and their conversion into the core's arguments.

use roj_core::InitArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Trust every collection of the starter pack without asking
    #[arg(long, short)]
    yes: bool,
    /// Where the profile keeps its journal: local, sync or project
    #[arg(long)]
    memory: Option<String>,
    /// The private repository a syncing profile uses, such as github.com/you/roj-memory
    #[arg(long)]
    remote: Option<String>,
    /// The hosts to write Roj's skill to (claude-code, copilot-vscode, copilot-jetbrains, shared-agents, claude-desktop-chat); default the ones found
    #[arg(long, visible_alias = "host", value_delimiter = ',')]
    hosts: Vec<String>,
    /// Write one sentence into your own instruction file for each host, never a project's, so the agent asks Roj first
    #[arg(long)]
    start_line: bool,
}

impl Args {
    pub(crate) fn to_core(&self, profile: Option<&str>) -> InitArgs {
        InitArgs {
            yes: self.yes,
            profile: profile.map(str::to_string),
            memory: self.memory.clone(),
            remote: self.remote.clone(),
            hosts: self.hosts.clone(),
            start_line: self.start_line,
        }
    }
}
