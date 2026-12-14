//! `roj setup` flags and their conversion into the core's arguments.

use roj_core::SetupArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Where the profile keeps its journal: local, sync or project
    #[arg(long)]
    memory: Option<String>,
    /// The private repository a syncing profile uses, such as github.com/you/roj-memory
    #[arg(long)]
    remote: Option<String>,
}

impl Args {
    pub(crate) fn to_core(&self, profile: Option<&str>) -> SetupArgs {
        SetupArgs {
            profile: profile.map(str::to_string),
            memory: self.memory.clone(),
            remote: self.remote.clone(),
        }
    }
}
