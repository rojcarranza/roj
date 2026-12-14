//! `roj forget` flags and their conversion into the core's arguments.

use roj_core::ForgetArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Forget the runs of this project as the journal names it, or . for this one
    #[arg(long)]
    project: Option<String>,
    /// Forget runs that began before this date, such as 2026-01-01
    #[arg(long)]
    before: Option<String>,
    /// Prune closed ledgers older than 30 days
    #[arg(long)]
    closed: bool,
    /// Do not ask
    #[arg(long)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> ForgetArgs {
        ForgetArgs {
            project: self.project.clone(),
            before: self.before.clone(),
            closed: self.closed,
            yes: self.yes,
        }
    }
}
