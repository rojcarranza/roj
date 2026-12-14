//! `roj list` flags and their conversion into the core's arguments.

use roj_core::{ListArgs, ScopeKind, State};

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(long, value_enum)]
    state: Option<StateArg>,
    /// Also list the registered tools
    #[arg(long)]
    tools: bool,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> ListArgs {
        ListArgs {
            scope,
            state: self.state.map(State::from),
            tools: self.tools,
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum StateArg {
    Current,
    Edited,
    Behind,
    EditedBehind,
    Drifted,
    Conflicted,
    Missing,
    Unmanaged,
}

impl From<StateArg> for State {
    fn from(a: StateArg) -> State {
        match a {
            StateArg::Current => State::Current,
            StateArg::Edited => State::Edited,
            StateArg::Behind => State::Behind,
            StateArg::EditedBehind => State::EditedBehind,
            StateArg::Drifted => State::Drifted,
            StateArg::Conflicted => State::Conflicted,
            StateArg::Missing => State::Missing,
            StateArg::Unmanaged => State::Unmanaged,
        }
    }
}
