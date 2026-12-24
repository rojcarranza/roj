//! Intent: an argument error tells an agent or a script what was wrong. Issue #77: a command
//! run without a required argument says which argument is missing in agent and JSON output,
//! not a message that ends in a colon. Issue #91: an argument that is not valid Unicode gets the
//! same usage error, not a panic.
//! Layer: end to end, because the message was cut where the real program prints a parse failure,
//! and only a started program is handed an argument that is not valid Unicode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::ffi::OsString;

/// The issue's `$'\xff'`: a byte that no UTF-8 text holds.
#[cfg(unix)]
fn not_unicode() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(vec![0xff])
}

/// Windows arguments are UTF-16, where half of a surrogate pair is what no text holds.
#[cfg(windows)]
fn not_unicode() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&[0xd800])
}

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

/// Source: issue #91's reproduction, `roj load $'\xff'`, as an agent runs it.
#[test]
fn an_argument_that_is_not_unicode_is_a_usage_error_in_agent_lines() {
    let h = Home::new();
    let out = h
        .roj()
        .env_remove("ROJ_FORMAT")
        .args(["--agent", "load"])
        .arg(not_unicode())
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert_eq!(
        err,
        "error: usage\nmessage: invalid UTF-8 was detected in one or more arguments\nnext: roj --help\n"
    );
}

/// Source: issue #91: "roj's own usage error (exit 2, agent or JSON shape)". The format comes
/// from the flag alone, so the flags are still read when another argument is not Unicode.
#[test]
fn an_argument_that_is_not_unicode_is_a_usage_error_in_json() {
    let h = Home::new();
    let out = h
        .roj()
        .env_remove("ROJ_FORMAT")
        .arg("load")
        .arg(not_unicode())
        .args(["--format", "json"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"error\":{\"kind\":\"usage\",\"message\":\"invalid UTF-8 was detected in one or more arguments\",\"next\":\"roj --help\"}}\n"
    );
}
