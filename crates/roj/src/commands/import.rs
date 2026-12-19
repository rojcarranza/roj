//! `roj import` flags and their conversion into the core's arguments.

use roj_core::ImportArgs;
use std::path::PathBuf;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Read the old tool's manifest and lock
    #[arg(long, required = true)]
    from_old: bool,
    /// The old `cali.yaml`, or the folder holding it; default the machine's and the project's
    path: Option<PathBuf>,
    /// Say what would be registered and fetch nothing
    #[arg(long)]
    dry_run: bool,
    /// Accept the trust summary of every collection without asking
    #[arg(long, short)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> ImportArgs {
        ImportArgs {
            path: self.path.clone(),
            dry_run: self.dry_run,
            yes: self.yes,
        }
    }
}
