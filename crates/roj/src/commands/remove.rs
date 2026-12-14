//! `roj remove` flags and their conversion into the core's arguments.

use roj_core::{RemoveArgs, ScopeKind};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// A skill (source/skill) or a source
    targets: Vec<String>,
    /// Remove although a preference names the skill
    #[arg(long)]
    force: bool,
    /// Restore the last removal, edited copies included
    #[arg(long)]
    undo: bool,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> RemoveArgs {
        RemoveArgs {
            targets: self.targets.clone(),
            force: self.force,
            undo: self.undo,
            scope,
        }
    }
}
