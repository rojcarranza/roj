//! Roj engine core: every rule, one typed result per command, no printing.

mod allow;
mod ask;
mod atomic_file;
mod commands;
mod error;
mod fetch;
mod index;
mod jobs;
mod lock;
mod manifest;
mod merge;
mod output;
mod paths;
mod registry;
mod skill;
mod state;
mod store;
mod textdiff;
mod tool;

pub use allow::Allowed;
pub use ask::Ask;
pub use commands::add::{
    AddArgs, AddResult, AddedTool, Overlap, PreferArgs, PreferResult, Preferred, add, prefer,
};
pub use commands::doctor::{DoctorArgs, DoctorResult, doctor};
pub use commands::list::{ListArgs, ListResult, SkillRow, list};
pub use commands::load::{LoadArgs, LoadResult, LoadedSkill, load};
pub use commands::outdated::{FailedSource, OutdatedArgs, OutdatedResult, OutdatedRow, outdated};
pub use commands::remove::{RemoveArgs, RemoveResult, RemoveUndoResult, remove, remove_undo};
pub use commands::search::{Match, SearchArgs, SearchResult, search};
pub use commands::show::{ShowArgs, ShowResult, SkillDetail, ToolDetail, show};
pub use commands::tool::{
    ToolAddArgs, ToolAddResult, ToolAllowArgs, ToolAllowResult, ToolListArgs, ToolListResult,
    ToolRemoveArgs, ToolRemoveResult, ToolRow, tool_add, tool_allow, tool_list, tool_remove,
};
pub use commands::r#try::{TryArgs, TryResult, try_skill};
pub use commands::update::result::{
    ChangedScript, ConflictedFile, ConflictedSkill, SkillFiles, SkippedSkill, UpdateResult,
};
pub use commands::update::tools::ToolChange;
pub use commands::update::undo::{KeptCopy, UpdateUndoResult, update_undo};
pub use commands::update::{UpdateArgs, update};
pub use commands::version::{VersionResult, version};
pub use error::{Error, Kind, Result};
pub use merge::Resolve;
pub use output::{Format, Output, Report, render_error};
pub use paths::ScopeKind;
pub use registry::Ctx;
pub use state::State;
pub use tool::ToolKind;
