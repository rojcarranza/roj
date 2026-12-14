//! `roj remove` flags and their conversion into the core's arguments.

use roj_core::{DEFAULT_UNUSED_DAYS, RemoveArgs, RemoveUnusedArgs, ScopeKind};

// Each bool is its own command-line flag; clap needs them as separate fields.
#[allow(clippy::struct_excessive_bools)]
#[derive(clap::Args)]
pub(crate) struct Args {
    /// A skill (source/skill) or a source
    targets: Vec<String>,
    /// Remove although a preference or a playbook names the skill
    #[arg(long)]
    force: bool,
    /// Restore the last removal, edited copies included
    #[arg(long)]
    pub(crate) undo: bool,
    /// Remove every skill this profile has not used lately; list them first
    #[arg(long)]
    pub(crate) unused: bool,
    /// With --unused: how many days count as lately
    #[arg(long, default_value_t = DEFAULT_UNUSED_DAYS, requires = "unused")]
    days: u32,
    /// With --unused: do not ask
    #[arg(long, requires = "unused")]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> RemoveArgs {
        RemoveArgs {
            targets: self.targets.clone(),
            force: self.force,
            scope,
        }
    }

    pub(crate) fn to_unused(&self, scope: Option<ScopeKind>) -> RemoveUnusedArgs {
        RemoveUnusedArgs {
            days: self.days,
            scope,
            yes: self.yes,
        }
    }
}
