//! Roj engine core: every rule, one typed result per command, no printing.

pub mod add;
pub mod doctor;
pub mod error;
pub mod fetch;
pub mod fsx;
pub mod list;
pub mod load;
pub mod lock;
pub mod manifest;
pub mod merge;
pub mod outdated;
pub mod output;
pub mod paths;
pub mod registry;
pub mod remove;
pub mod skill;
pub mod state;
pub mod store;
pub mod update;

pub use error::{Error, Kind, Result};
pub use output::{Format, Output, render_error};
pub use registry::Ctx;
