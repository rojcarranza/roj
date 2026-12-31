//! One module per command, named like the command; each holds that command's rule.

pub(crate) mod add;
pub(crate) mod advise;
pub(crate) mod check;
pub(crate) mod check_run;
pub(crate) mod doctor;
pub(crate) mod done;
pub(crate) mod forget;
pub(crate) mod handoff;
pub(crate) mod history;
pub(crate) mod import;
pub(crate) mod init;
pub(crate) mod learn;
pub(crate) mod ledger;
pub(crate) mod list;
pub(crate) mod load;
pub(crate) mod mcp;
pub(crate) mod note;
pub(crate) mod outdated;
pub(crate) mod own_collection;
pub(crate) mod remove;
pub(crate) mod route;
pub(crate) mod run;
pub(crate) mod search;
pub(crate) mod setup;
pub(crate) mod show;
pub(crate) mod starter;
pub(crate) mod stats;
pub(crate) mod sync;
pub(crate) mod ticket;
pub(crate) mod tool;
pub(crate) mod r#try;
pub(crate) mod update;
pub(crate) mod upgrade;
pub(crate) mod version;
pub(crate) mod wiki;
pub(crate) mod wiki_lines;

#[cfg(test)]
mod cheap_child;
#[cfg(test)]
mod known_fix_waits;
#[cfg(test)]
mod lines_follow_pages;
#[cfg(test)]
mod named_is_the_plan;
#[cfg(test)]
mod questions_hold_no_lock;
#[cfg(test)]
mod run_words_stay_apart;
#[cfg(test)]
mod run_words_stay_home;
#[cfg(test)]
mod wikis_stay_apart;
