//! `roj wiki` subcommands and their conversion into the core's arguments.

use roj_core::{WikiAddArgs, WikiReadArgs, WikiSearchArgs};
use std::path::PathBuf;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: WikiCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum WikiCmd {
    /// Name a folder of Markdown files as a wiki of this profile; its files are only read
    Add(AddArgs),
    /// Find the five sections that fit a need best, offline
    Search(SearchArgs),
    /// Open one page: a short one whole, a long one by section
    Read(ReadArgs),
    /// Show this profile's wikis and how many pages each has
    List,
    /// Read every page again; a search already picks up files that changed
    Update(UpdateArgs),
    /// Forget a wiki; its folder stays as it is
    Remove(RemoveArgs),
}

#[derive(clap::Args)]
pub(crate) struct AddArgs {
    /// A short name for it, such as notes
    name: String,
    /// The folder that holds the .md files, in folders of its own if you like
    #[arg(long, value_name = "DIR")]
    folder: PathBuf,
}

#[derive(clap::Args)]
pub(crate) struct SearchArgs {
    /// The problem or question, in your own words; a pasted error is fine
    #[arg(value_parser = super::words())]
    need: String,
    /// A short line of other words for it, at most three times
    #[arg(long, value_name = "LINE", value_parser = super::words())]
    words: Vec<String>,
}

#[derive(clap::Args)]
pub(crate) struct ReadArgs {
    /// The page as a search names it, such as notes:ops/login.md#3
    page: String,
}

#[derive(clap::Args)]
pub(crate) struct UpdateArgs {
    /// The wiki; every wiki of this profile when left out
    pub(crate) name: Option<String>,
}

#[derive(clap::Args)]
pub(crate) struct RemoveArgs {
    /// The wiki's name
    pub(crate) name: String,
}

impl AddArgs {
    pub(crate) fn to_core(&self) -> WikiAddArgs {
        WikiAddArgs {
            name: self.name.clone(),
            folder: self.folder.clone(),
        }
    }
}

impl SearchArgs {
    pub(crate) fn to_core(&self) -> WikiSearchArgs {
        WikiSearchArgs {
            need: self.need.clone(),
            words: self.words.clone(),
        }
    }
}

impl ReadArgs {
    pub(crate) fn to_core(&self) -> WikiReadArgs {
        WikiReadArgs {
            page: self.page.clone(),
        }
    }
}
