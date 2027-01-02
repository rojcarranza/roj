//! Roj engine core: every rule, one typed result per command, no printing.

// The README promises no API. Hidden, a change here is no broken contract to cargo-semver-checks.
#![doc(hidden)]
// Tests set up their fixtures with the standard library; `clippy.toml` holds product code only.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod again;
mod allow;
mod ask;
mod atomic_file;
mod clock;
mod commands;
mod error;
mod feedback;
mod fetch;
mod follow;
mod forgotten;
mod harmless;
mod host;
mod index;
mod infinitary;
mod job_skills;
mod jobs;
mod journal;
mod ledger;
mod lock;
mod lookup;
mod manifest;
mod markdown;
mod mcp_config;
mod merge;
mod naming;
mod notes;
mod opencode;
mod output;
mod paths;
mod playbook;
mod process;
mod profile;
mod progress;
mod propose;
#[cfg(test)]
mod props;
mod rank;
mod registry;
mod registry_lock;
mod search_lines;
mod secrets;
mod skill;
mod starter;
mod state;
mod store;
mod sync;
mod textdiff;
mod tickets;
mod tool;
mod typed;
mod usage;
mod view;
mod wiki;
mod wiki_ask;
mod wiki_copy;

pub use again::word as shell_word;
pub use allow::Allowed;
pub use ask::Ask;
pub use commands::add::{
    AddArgs, AddResult, AddedTool, Adopted, Overlap, PreferArgs, PreferResult, Preferred, add,
    prefer,
};
pub use commands::advise::{AdviseArgs, AdviseResult, Hit, KunNotes, advise};
pub use commands::check::{CheckArgs, CheckResult, CheckRow, check};
pub use commands::check_run::check_run;
pub use commands::doctor::{DoctorArgs, DoctorResult, MemoryRow, doctor};
pub use commands::done::{DoneArgs, DoneResult, done};
pub use commands::forget::{ForgetArgs, ForgetResult, forget};
pub use commands::handoff::{
    HandoffBeginArgs, HandoffBeginResult, HandoffCheckResult, HandoffRecordArgs,
    HandoffRecordResult, handoff_begin, handoff_check, handoff_record,
};
pub use commands::history::{
    Count, HistoryArgs, HistoryResult, ProfileHistory, ProjectHistory, history,
};
pub use commands::import::{ImportArgs, ImportResult, ImportRow, import};
pub use commands::init::{InitArgs, InitResult, init};
pub use commands::learn::{DEFAULT_MIN_RUNS, LearnArgs, LearnResult, Proposal, learn};
pub use commands::ledger::result::{LedgerListResult, LedgerResult, LedgerRow, StepRow};
pub use commands::ledger::{
    LedgerApproveArgs, LedgerDesignArgs, LedgerIdArgs, LedgerListArgs, LedgerNewArgs,
    LedgerPageResult, LedgerReviseArgs, LedgerStateArgs, LedgerStepArgs, ledger_approve,
    ledger_design, ledger_list, ledger_new, ledger_page, ledger_revise, ledger_show, ledger_state,
    ledger_step,
};
pub use commands::list::{ListArgs, ListResult, SkillRow, list};
pub use commands::load::{AbsentSkill, LoadArgs, LoadResult, LoadedSkill, load};
pub use commands::mcp::mcp;
pub use commands::note::{NoteArgs, NoteResult, note};
pub use commands::outdated::{FailedSource, OutdatedArgs, OutdatedResult, OutdatedRow, outdated};
pub use commands::own_collection::{OwnCollection, WithOwn};
pub use commands::remove::{
    Kept, RemoveArgs, RemoveResult, RemoveUndoResult, RemoveUnusedArgs, RemoveUnusedResult, remove,
    remove_undo, remove_unused,
};
pub use commands::route::{
    Candidate, PlaybookPick, RouteArgs, RouteResult, StepPick, ToolCandidate, Uses, route,
};
pub use commands::run::{Input, RunArgs, RunResult, Sink, run};
pub use commands::search::{Match, SearchArgs, SearchResult, search};
pub use commands::setup::{HostRow, SetupArgs, SetupResult, setup};
pub use commands::show::{ShowArgs, ShowResult, SkillDetail, ToolDetail, show};
pub use commands::starter::{StarterArgs, StarterResult, StarterRow, starter};
pub use commands::stats::{DEFAULT_UNUSED_DAYS, StatsArgs, StatsResult, UnusedRow, UseRow, stats};
pub use commands::sync::{SyncArgs, SyncResult, SyncRow, sync};
pub use commands::ticket::{
    ReadAt, TicketArgs, TicketReadArgs, TicketReadResult, TicketSprintResult, ticket_read,
    ticket_sprint,
};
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
pub use commands::upgrade::{UpgradeArgs, UpgradeResult, upgrade};
pub use commands::version::{VersionResult, version};
pub use commands::wiki::{
    WikiAddArgs, WikiAddResult, WikiCopied, WikiFrom, WikiListResult, WikiReadArgs, WikiReadResult,
    WikiRemoveResult, WikiRow, WikiSearchArgs, WikiSearchResult, WikiUpdateResult, wiki_add,
    wiki_list, wiki_read, wiki_remove, wiki_search, wiki_update,
};
pub use commands::wiki_lines::{
    DuePage, RefusedLine, WikiLinesNextArgs, WikiLinesNextResult, WikiLinesSaveResult,
    wiki_lines_next, wiki_lines_save,
};
pub use error::{Error, Kind, Result};
pub use harmless::{harmless, harmless_lines};
pub use job_skills::{MissingCollection, MissingJob};
pub use lookup::KnownFix;
pub use merge::Resolve;
pub use output::{DEFAULT_WIDTH, Format, Output, Report, render_error};
pub use paths::ScopeKind;
pub use profile::{Chosen, Named, RunCommand, StoreKind};
pub use progress::Progress;
pub use registry::Ctx;
pub use state::State;
pub use tickets::TicketStep;
pub use tickets::answer::{Comment, Comments, Linked, SprintTicket, Ticket};
pub use tool::ToolKind;
pub use typed::as_typed;
pub use usage::{Lookups, Outcomes, WikiUses};
pub use view::{Cell, Color, Line, Mark, Row, Span, Style, View, error_lines, plain};
pub use wiki::{CopiedPage, WikiHit, WikiOffer, WikiPages};
