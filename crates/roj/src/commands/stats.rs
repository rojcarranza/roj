//! `roj stats` flags and their conversion into the core's arguments.

use roj_core::{DEFAULT_UNUSED_DAYS, StatsArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// List what was not used lately, with its cost in the agent's context
    #[arg(long)]
    unused: bool,
    /// With --unused: how many days count as lately
    #[arg(long, default_value_t = DEFAULT_UNUSED_DAYS)]
    days: u32,
}

impl Args {
    pub(crate) fn to_core(&self) -> StatsArgs {
        StatsArgs {
            unused: self.unused,
            days: self.days,
        }
    }
}
