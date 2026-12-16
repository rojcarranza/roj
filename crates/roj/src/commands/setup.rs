//! `roj setup` flags and their conversion into the core's arguments.

use roj_core::SetupArgs;

#[derive(clap::Args)]
#[allow(clippy::struct_excessive_bools)] // one flag per independent setup action
pub(crate) struct Args {
    /// Where the profile keeps its journal: local, sync or project
    #[arg(long)]
    memory: Option<String>,
    /// The private repository a syncing profile uses, such as github.com/you/roj-memory
    #[arg(long)]
    remote: Option<String>,
    /// The hosts to write the roj skill to (claude-code, copilot-vscode, copilot-jetbrains, shared-agents, claude-desktop-chat); default the ones found
    #[arg(long, value_delimiter = ',')]
    hosts: Vec<String>,
    /// Write one sentence into each host's instruction file so the agent asks Roj first
    #[arg(long)]
    start_line: bool,
    /// Take that sentence out again
    #[arg(long)]
    remove_start_line: bool,
    /// Propose [checks] for this project from its own files
    #[arg(long)]
    checks: bool,
    /// Write the proposed [checks] to roj.toml
    #[arg(long)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self, profile: Option<&str>) -> SetupArgs {
        SetupArgs {
            profile: profile.map(str::to_string),
            memory: self.memory.clone(),
            remote: self.remote.clone(),
            hosts: self.hosts.clone(),
            start_line: self.start_line,
            remove_start_line: self.remove_start_line,
            checks: self.checks,
            yes: self.yes,
        }
    }
}
