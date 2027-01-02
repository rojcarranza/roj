//! One test binary for the scripts that check a change before its push and before its merge:
//! each runs as it is in this checkout, with stand-ins for the programs it starts. Bash runs them
//! by their own path, since dod counts a script's lines only then.
#![cfg(unix)]

// `clippy.toml` lets tests unwrap; by this mark clippy knows the helpers in a file as tests too.
#[cfg(test)]
mod mac_check;
#[cfg(test)]
mod package_check;
#[cfg(test)]
mod quick_check;
#[cfg(test)]
mod support;
