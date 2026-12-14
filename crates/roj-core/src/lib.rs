//! Roj engine core: every rule, one typed result per command, no printing.

mod atomic_file;
mod commands;
mod error;
mod fetch;
mod lock;
mod manifest;
mod merge;
mod output;
mod paths;
mod registry;
mod skill;
mod state;
mod store;

pub use commands::{
    AddArgs, DoctorArgs, ListArgs, LoadArgs, OutdatedArgs, RemoveArgs, UpdateArgs, add, doctor,
    list, load, outdated, remove, update,
};
pub use error::{Error, Kind, Result};
pub use merge::Resolve;
pub use output::{Format, Output, render_error};
pub use paths::ScopeKind;
pub use registry::Ctx;
pub use state::State;
