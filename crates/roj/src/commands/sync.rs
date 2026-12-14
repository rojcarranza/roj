//! `roj sync` flags and their conversion into the core's arguments.

use roj_core::SyncArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Say what would be pushed and touch nothing
    #[arg(long)]
    dry_run: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> SyncArgs {
        SyncArgs {
            dry_run: self.dry_run,
        }
    }
}
