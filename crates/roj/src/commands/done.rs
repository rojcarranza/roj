//! `roj done` flags and their conversion into the core's arguments.

use roj_core::DoneArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// The run id that `roj load` printed
    #[arg(long)]
    pub(crate) run: String,
    /// How it ended: done, partial or dropped
    #[arg(long)]
    outcome: String,
    /// A few words on why
    #[arg(long)]
    note: Option<String>,
    /// Whether a page of your own wiki fitted: hit or miss; the journal keeps only this word
    #[arg(long, value_name = "hit|miss")]
    wiki: Option<String>,
}

impl Args {
    pub(crate) fn to_core(&self) -> DoneArgs {
        DoneArgs {
            run: self.run.clone(),
            outcome: self.outcome.clone(),
            note: self.note.clone(),
            wiki: self.wiki.clone(),
        }
    }
}
