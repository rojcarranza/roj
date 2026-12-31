//! One test binary for `roj ticket` below the command line: `roj-core` with the program that
//! stands in for `jira`, Git and the files of a scratch home. What the shipped program does with
//! the same commands is in `cli/ticket.rs`.

// `clippy.toml` lets tests unwrap; by this mark clippy knows the helpers in a file as tests too.
#[cfg(test)]
mod failures;
#[cfg(test)]
mod plan;
#[cfg(test)]
mod read;
#[cfg(test)]
mod support;
