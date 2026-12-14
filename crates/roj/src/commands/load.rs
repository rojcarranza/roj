//! `roj load` flags and their conversion into the core's arguments.

use roj_core::{LoadArgs, ScopeKind};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// One or more skills as source/skill
    #[arg(required = true)]
    names: Vec<String>,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> LoadArgs {
        LoadArgs {
            names: self.names.clone(),
            scope,
        }
    }
}
