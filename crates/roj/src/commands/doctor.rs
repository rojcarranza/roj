//! `roj doctor` flags and their conversion into the core's arguments.

use roj_core::DoctorArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Repair what has one safe fix, after a backup
    #[arg(long)]
    fix: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> DoctorArgs {
        DoctorArgs { fix: self.fix }
    }
}
