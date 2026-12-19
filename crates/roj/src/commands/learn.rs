//! `roj learn` flags and their conversion into the core's arguments.

use roj_core::{DEFAULT_MIN_RUNS, LearnArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// How many runs make a choice a habit
    #[arg(long, default_value_t = DEFAULT_MIN_RUNS)]
    min: u32,
    /// Write these proposals, by the ids this command printed
    #[arg(long, num_args = 1..)]
    accept: Vec<String>,
    /// You said yes to writing them; without it only a terminal asks
    #[arg(long)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> LearnArgs {
        LearnArgs {
            min: self.min,
            accept: self.accept.clone(),
            yes: self.yes,
        }
    }
}
