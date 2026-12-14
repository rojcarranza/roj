//! `roj update` flags and their conversion into the core's arguments.

use roj_core::{Resolve, ScopeKind, UpdateArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// A source or one skill (source/skill); default every registered skill
    target: Option<String>,
    /// Restore the state saved before the last update
    #[arg(long, conflicts_with_all = ["target", "strict", "resolve"])]
    undo: bool,
    /// Any conflict stops the whole update, so nothing changes
    #[arg(long)]
    strict: bool,
    /// Where both sides changed the same lines of one skill, keep mine or take theirs
    #[arg(long, value_enum)]
    resolve: Option<ResolveArg>,
    /// Accept the trust summary of changed scripts without asking
    #[arg(long, short)]
    yes: bool,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> UpdateArgs {
        UpdateArgs {
            target: self.target.clone(),
            undo: self.undo,
            strict: self.strict,
            resolve: self.resolve.map(Resolve::from),
            yes: self.yes,
            scope,
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ResolveArg {
    Mine,
    Theirs,
}

impl From<ResolveArg> for Resolve {
    fn from(r: ResolveArg) -> Resolve {
        match r {
            ResolveArg::Mine => Resolve::Mine,
            ResolveArg::Theirs => Resolve::Theirs,
        }
    }
}
