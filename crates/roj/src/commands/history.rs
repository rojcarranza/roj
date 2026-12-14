//! `roj history` flags and their conversion into the core's arguments.

use roj_core::HistoryArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Only this project as the journal names it, or . for this one
    #[arg(long)]
    project: Option<String>,
    /// Every profile, each under its own heading
    #[arg(long)]
    all: bool,
    /// Only runs that began on or after this date, such as 2026-12-01
    #[arg(long)]
    since: Option<String>,
}

impl Args {
    pub(crate) fn to_core(&self) -> HistoryArgs {
        HistoryArgs {
            project: self.project.clone(),
            all: self.all,
            since: self.since.clone(),
        }
    }
}
