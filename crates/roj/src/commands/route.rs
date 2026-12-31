//! `roj route` flags and their conversion into the core's arguments.

use roj_core::RouteArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// What you need, in your own words
    #[arg(value_parser = super::words())]
    need: String,
    /// The kind of need: idea, feature, bug, refactor, review, feedback, research, docs, other or act
    #[arg(long)]
    kind: Option<String>,
    /// How many candidates, at most five
    #[arg(long, default_value_t = 5)]
    limit: usize,
    /// The host agent asking, such as claude-code or copilot-vscode
    #[arg(long, env = "ROJ_HOST")]
    host: Option<String>,
    /// Update the followed sources first, within five seconds; without it, route reads only
    /// this computer
    #[arg(long)]
    refresh: bool,
    /// A short line of search words for your own wikis, at most three times; ignored when this
    /// profile has no wiki
    #[arg(long, value_name = "LINE", value_parser = super::words())]
    words: Vec<String>,
}

impl Args {
    pub(crate) fn to_core(&self) -> RouteArgs {
        RouteArgs {
            need: self.need.clone(),
            kind: self.kind.clone(),
            limit: self.limit,
            host: self.host.clone(),
            refresh: self.refresh,
            no_terminal: false,
            words: self.words.clone(),
        }
    }
}
