//! `roj note` flags and their conversion into the core's arguments.

use roj_core::NoteArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// The line, in your own words
    text: String,
    /// Which file: opinions (default), tools, voice or entry
    #[arg(long)]
    to: Option<String>,
    /// You said yes to writing this line; without it only a terminal asks
    #[arg(long)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> NoteArgs {
        NoteArgs {
            text: self.text.clone(),
            to: self.to.clone(),
            yes: self.yes,
        }
    }
}
