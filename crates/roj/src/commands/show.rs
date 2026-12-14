//! `roj show` flags and their conversion into the core's arguments.

use roj_core::{ScopeKind, ShowArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// A skill (source/skill) or a tool
    name: String,
    /// List every file of the skill
    #[arg(long)]
    files: bool,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> ShowArgs {
        ShowArgs {
            name: self.name.clone(),
            files: self.files,
            scope,
        }
    }
}
