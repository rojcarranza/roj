//! `roj starter` flags and their conversion into the core's arguments.

use roj_core::StarterArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Say what would be registered and fetch nothing
    #[arg(long)]
    dry_run: bool,
    /// Accept the trust summary of every collection without asking
    #[arg(long, short)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> StarterArgs {
        StarterArgs {
            dry_run: self.dry_run,
            yes: self.yes,
        }
    }
}
