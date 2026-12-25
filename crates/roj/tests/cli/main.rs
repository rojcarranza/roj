//! One test binary for the end-to-end tests: each file below checks one area against the
//! real program, and `support` holds their shared fixtures.
//!
//! `baseline tests` runs an edited file's tests by its module name, so a new helper file with
//! no tests of its own belongs in `picker.shared` in `.baseline/profile.json`: otherwise a
//! change to it runs only the library tests.

mod adopt;
mod agent_lines;
mod check;
mod closed_pipe;
mod conflicts;
mod durable;
mod fetch_progress;
mod harmless_text;
mod history;
mod hosts;
mod infinitary;
mod init;
mod journal;
mod ledger;
mod ledger_races;
mod licence;
mod mac_check;
mod mcp;
mod merge_oracle;
mod migrate;
mod names;
mod notes;
mod profiles;
mod registry;
mod registry_race;
mod results;
mod route;
mod run;
mod scopes;
mod session;
mod stores;
mod support;
mod sync_forget;
mod text_view;
mod text_view_rest;
mod tools;
mod unshown_question;
mod update;
mod usage_errors;
