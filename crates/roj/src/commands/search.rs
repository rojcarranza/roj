//! `roj search` flags and their conversion into the core's arguments.

use roj_core::SearchArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Words to look for in names and descriptions
    #[arg(required = true)]
    text: Vec<String>,
    /// Also search the built-in index of known collections, and registered tools
    #[arg(long)]
    known: bool,
    /// Also search registered tools
    #[arg(long)]
    tools: bool,
    /// Print at most this many matches
    #[arg(long, default_value_t = 10)]
    limit: usize,
}

impl Args {
    pub(crate) fn to_core(&self) -> SearchArgs {
        SearchArgs {
            text: self.text.join(" "),
            known: self.known,
            tools: self.tools,
            limit: self.limit,
        }
    }
}
