//! One test binary for the skills that a skill's text calls, below the command line: `roj-core`
//! with real collections in Git, and the script that reads which skills the starter pack's texts
//! name. What the shipped program prints for the first of them is in `cli/load_text.rs`.

// `clippy.toml` lets tests unwrap; by this mark clippy knows the helpers in a file as tests too.
#[cfg(test)]
mod load;
#[cfg(all(test, target_os = "linux"))]
mod names;
#[cfg(test)]
mod support;
