//! `roj outdated` flags and their conversion into the core's arguments.

use roj_core::{OutdatedArgs, ScopeKind};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Only this source
    source: Option<String>,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> OutdatedArgs {
        OutdatedArgs {
            source: self.source.clone(),
            scope,
        }
    }
}
