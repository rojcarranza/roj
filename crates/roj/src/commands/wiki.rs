//! `roj wiki` subcommands and their conversion into the core's arguments.

use roj_core::{Error, WikiAddArgs, WikiFrom, WikiLinesNextArgs, WikiReadArgs, WikiSearchArgs};
use std::path::PathBuf;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: WikiCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum WikiCmd {
    /// Name a folder of Markdown files, or a Confluence space to copy, as a wiki of this profile
    Add(AddArgs),
    /// Find the five sections that fit a need best, offline
    Search(SearchArgs),
    /// Open one page: a short one whole, a long one by section
    Read(ReadArgs),
    /// Show this profile's wikis and how many pages each has
    List,
    /// Copy a space again, or read a folder's pages again; a search already picks up changed files
    Update(UpdateArgs),
    /// Forget a wiki and delete a space's copy here; your folder and repository stay as they are
    Remove(RemoveArgs),
    /// Give each page the words people type when they need it; your AI writes them
    Lines(LinesArgs),
}

#[derive(clap::Args)]
pub(crate) struct LinesArgs {
    #[command(subcommand)]
    pub(crate) command: LinesCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum LinesCmd {
    /// Show the next pages whose search line is missing or older than the page
    Next(LinesNextArgs),
    /// Check and keep search lines, given as JSON lines on standard input
    Save,
}

#[derive(clap::Args)]
pub(crate) struct LinesNextArgs {
    /// The wiki; the first one that needs lines when left out
    pub(crate) wiki: Option<String>,
    /// You agreed to the tokens a wiki's first lines take
    #[arg(long)]
    yes: bool,
}

#[derive(clap::Args)]
pub(crate) struct AddArgs {
    /// A short name for it, such as notes
    name: String,
    /// The folder that holds the .md files, in folders of its own if you like
    #[arg(long, value_name = "DIR", required_unless_present = "space")]
    folder: Option<PathBuf>,
    /// The key of a Confluence space to copy, as in the address of its pages
    #[arg(long, value_name = "KEY", conflicts_with = "folder", requires = "repo")]
    space: Option<String>,
    /// The address of an empty private Git repository for the copy
    #[arg(long, value_name = "ADDRESS", requires = "space")]
    repo: Option<String>,
    /// The registered tool that reads the wiki; the lookup's when left out
    #[arg(long, value_name = "TOOL", requires = "space")]
    tool: Option<String>,
}

#[derive(clap::Args)]
pub(crate) struct SearchArgs {
    /// The problem or question, in your own words; a pasted error is fine
    #[arg(value_parser = super::words())]
    need: String,
    /// A short line of other words for it, at most three times
    #[arg(long, value_name = "LINE", value_parser = super::words())]
    words: Vec<String>,
    /// Search only this wiki; without it, a wiki the need names comes first
    #[arg(long, value_name = "NAME")]
    pub(crate) wiki: Option<String>,
}

#[derive(clap::Args)]
pub(crate) struct ReadArgs {
    /// The page as a search names it, such as notes:ops/login.md#3
    pub(crate) page: String,
    /// Open the page, not the section its name ends in
    #[arg(long)]
    whole: bool,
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
            from: match (&self.folder, &self.space) {
                (_, Some(key)) => WikiFrom::Space {
                    key: key.clone(),
                    repo: self.repo.clone().unwrap_or_default(),
                    tool: self.tool.clone(),
                },
                (folder, None) => WikiFrom::Folder(folder.clone().unwrap_or_default()),
            },
        }
    }
}

impl SearchArgs {
    pub(crate) fn to_core(&self) -> WikiSearchArgs {
        WikiSearchArgs {
            need: self.need.clone(),
            words: self.words.clone(),
            wiki: self.wiki.clone(),
        }
    }
}

impl LinesNextArgs {
    pub(crate) fn to_core(&self) -> WikiLinesNextArgs {
        WikiLinesNextArgs {
            wiki: self.wiki.clone(),
            yes: self.yes,
        }
    }
}

/// The search lines, read from standard input.
pub(crate) fn given_lines() -> Result<String, Error> {
    super::given(
        "the search lines are JSON on standard input, and standard input is a terminal",
        "roj wiki lines next shows the pages; your AI writes the lines and hands them in",
    )
}

impl ReadArgs {
    pub(crate) fn to_core(&self) -> WikiReadArgs {
        WikiReadArgs {
            page: self.page.clone(),
            whole: self.whole,
        }
    }
}
