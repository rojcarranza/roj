//! `roj try` flags and their conversion into the core's arguments.

use roj_core::TryArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// One skill as <source>/<skill>, the source a known name, owner/repo or an address
    target: String,
    /// Branch, tag or commit to fetch
    #[arg(long = "ref")]
    git_ref: Option<String>,
}

impl Args {
    pub(crate) fn to_core(&self) -> TryArgs {
        TryArgs {
            target: self.target.clone(),
            git_ref: self.git_ref.clone(),
        }
    }
}
