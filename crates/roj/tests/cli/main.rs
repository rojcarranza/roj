//! One test binary for the end-to-end tests: each file below checks one area against the
//! real program, and `support` holds their shared fixtures.

// Tests set up their fixtures with the standard library; `clippy.toml` holds product code only.
#![allow(clippy::disallowed_methods)]

mod add_whole;
mod addresses;
mod adopt;
mod again;
mod agent_lines;
mod build_commit;
mod check;
mod closed_pipe;
mod conflicts;
mod durable;
mod fetch_progress;
mod follow;
mod git_server;
mod harmless_text;
mod held;
mod history;
mod hosts;
mod infinitary;
mod init;
mod journal;
mod ledger;
mod ledger_races;
mod licence;
mod linux_only_change;
mod load_text;
mod lookup;
mod lookup_orders;
mod mac_check;
mod mcp;
mod merge_oracle;
mod migrate;
mod named_wiki;
mod names;
mod notes;
mod outside_waits;
mod own_collection;
mod profile_by_name;
mod profiles;
mod proof_files;
mod props;
mod publish_crates;
mod push_hook;
mod registry;
mod registry_race;
mod results;
mod route;
mod run;
mod scopes;
mod script_versions;
mod session;
mod size_check;
mod smoke;
mod stores;
mod support;
mod sync_forget;
mod text_view;
mod text_view_rest;
// `clippy.toml` lets tests unwrap; by this mark clippy knows the helpers in a file as tests too.
#[cfg(test)]
mod ticket;
#[cfg(test)]
mod ticket_plan;
mod tools;
mod unshown_question;
mod update;
mod upgrade;
mod usage_errors;
mod wiki;
mod wiki_copy;
mod wiki_lines;
