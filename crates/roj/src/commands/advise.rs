//! `roj advise` flags and their conversion into the core's arguments.

use roj_core::AdviseArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// The question, in words
    #[arg(value_parser = super::words())]
    need: String,
}

impl Args {
    pub(crate) fn to_core(&self) -> AdviseArgs {
        AdviseArgs {
            need: self.need.clone(),
        }
    }
}
