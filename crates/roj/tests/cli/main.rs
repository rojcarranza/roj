//! One test binary for the end-to-end tests: each file below checks one area against the
//! real program, and `support` holds their shared fixtures.

mod adopt;
mod agent_lines;
mod check;
mod conflicts;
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
mod update;
mod usage_errors;
