//! Intent: an argument error tells an agent or a script what was wrong. Issue #77: a command
//! run without a required argument says which argument is missing in agent and JSON output,
//! not a message that ends in a colon.
//! Layer: end to end, because the message was cut where the real program prints a parse failure.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;

/// Source: issue #77's reproduction, `ROJ_FORMAT=agent roj load`.
#[test]
fn load_without_a_name_names_the_missing_argument_in_agent_lines() {
    let h = Home::new();
    let out = h
        .roj()
        .env("ROJ_FORMAT", "agent")
        .arg("load")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "error: usage\nmessage: the following required arguments were not provided: <NAMES>...\nnext: roj --help\n"
    );
}

/// Source: issue #77: "says which argument is missing in agent and JSON output".
#[test]
fn load_without_a_name_names_the_missing_argument_in_json() {
    let h = Home::new();
    let out = h.roj().args(["--format", "json", "load"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"error\":{\"kind\":\"usage\",\"message\":\"the following required arguments were not provided: <NAMES>...\",\"next\":\"roj --help\"}}\n"
    );
}

/// Source: issue #77, for a command whose missing argument is its subcommand. Run as the
/// `/roj` skill runs it, `roj --agent tool`, clap shows the help in place of an error; the agent
/// line still says a subcommand is missing and names them, on one line.
#[test]
fn tool_without_a_subcommand_names_the_subcommands_in_agent_lines() {
    let h = Home::new();
    let out = h
        .roj()
        .env_remove("ROJ_FORMAT")
        .args(["--agent", "tool"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 3, "{err}");
    assert_eq!(lines[0], "error: usage");
    // clap names the program after the file it was started from, so Windows reads roj.exe.
    let lead = format!(
        "message: 'roj{} tool' requires a subcommand but one was not provided [subcommands: add, ",
        std::env::consts::EXE_SUFFIX
    );
    assert!(lines[1].starts_with(&lead), "{err}");
    assert_eq!(lines[2], "next: roj --help");
}
