//! Intent: the brief's progress while roj fetches: one line on standard error,
//! "Fetching <source>  n of m ...", updated in place and cleared before the result prints,
//! only when standard error is a terminal and the format is text. Nothing changes in agent
//! or JSON output, on a pipe or in a file ("progress never reaches standard output or a
//! standard error that is not a terminal").
//! Layer: end to end, because which stream a byte lands on and whether it is a terminal belong
//! to the real program. The terminal is a real pseudo-terminal, so the program's own
//! terminal check decides, not a test switch.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::Path;

/// What one run printed: standard output (always a pipe) and standard error.
struct Ran {
    out: String,
    err: String,
}

fn run_piped(h: &Home, format: &str, args: &[&str]) -> Ran {
    let o = h
        .roj()
        .env("ROJ_FORMAT", format)
        .args(args)
        .output()
        .unwrap();
    Ran {
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(o.stderr).unwrap(),
    }
}

/// Runs `roj` with standard error on a pseudo-terminal and standard output on a pipe.
#[cfg(unix)]
fn run_on_terminal(h: &Home, format: &str, args: &[&str]) -> Ran {
    use std::io::Read;
    use std::os::unix::ffi::OsStrExt;
    use std::process::{Command, Stdio};

    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    let master_fd = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("no pseudo-terminal");
    grantpt(&master_fd).unwrap();
    unlockpt(&master_fd).unwrap();
    let name = ptsname(&master_fd, Vec::new()).unwrap();
    let slave = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.to_bytes()))
        .unwrap();
    let mut master = std::fs::File::from(master_fd);
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin("roj"));
    cmd.env("ROJ_HOME", h.dir.path().join("roj-home"))
        .env("HOME", h.dir.path())
        .env("USERPROFILE", h.dir.path())
        .env("ROJ_FORMAT", format)
        .env("ROJ_WIDTH", "80")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("INFINITARY_AXI_KEY")
        .envs(NO_GIT_SETTINGS)
        .current_dir(h.dir.path())
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::from(slave));
    let o = cmd.output().unwrap();
    drop(cmd); // closes our copy of the terminal's far end, so the reads below end
    let mut err = Vec::new();
    let mut buf = [0u8; 4096];
    // Reading a terminal whose far end closed returns what is left and then an error.
    while let Ok(n) = master.read(&mut buf) {
        if n == 0 {
            break;
        }
        err.extend_from_slice(&buf[..n]);
    }
    Ran {
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn two_sources(h: &Home) -> (std::path::PathBuf, std::path::PathBuf) {
    let a = collection(h.dir.path(), "alpha", &[("one", "The first skill")]);
    let b = collection(h.dir.path(), "beta", &[("two", "The second skill")]);
    register(h, &a);
    register(h, &b);
    (a, b)
}

fn add_args(pack: &Path) -> [String; 4] {
    [
        "add".into(),
        path_arg(pack),
        "--yes".into(),
        "--scope=machine".into(),
    ]
}

/// The drawing steps of a terminal's standard error: what stays on screen when the carriage
/// returns are replayed, as the last row.
fn last_row(err: &str) -> String {
    let mut row: Vec<char> = Vec::new();
    let mut at = 0;
    for c in err.chars() {
        match c {
            '\r' => at = 0,
            '\n' => {
                row.clear();
                at = 0;
            }
            c => {
                if at < row.len() {
                    row[at] = c;
                } else {
                    row.push(c);
                }
                at += 1;
            }
        }
    }
    row.into_iter().collect::<String>().trim_end().to_string()
}

#[cfg(unix)]
#[test]
fn add_on_a_terminal_draws_one_fetching_line_and_clears_it_before_the_result() {
    let h = Home::new();
    let pack = real_pack(&h);
    let args = add_args(&pack);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = run_on_terminal(&h, "text", &args);
    assert!(
        r.err.contains("Fetching pack  1 of 1 ..."),
        "stderr was {:?}",
        r.err
    );
    assert_eq!(
        last_row(&r.err),
        "",
        "the line is cleared when the fetch ends"
    );
    assert!(!r.out.contains("Fetching"), "stdout was {:?}", r.out);
    assert!(r.out.contains("registered"), "stdout was {:?}", r.out);
}

#[cfg(unix)]
#[test]
fn outdated_counts_its_sources_up_to_the_total() {
    let h = Home::new();
    two_sources(&h);
    let r = run_on_terminal(&h, "text", &["outdated"]);
    assert!(r.err.contains("Fetching alpha  1 of 2 ..."), "{:?}", r.err);
    assert!(r.err.contains("Fetching beta  2 of 2 ..."), "{:?}", r.err);
    assert_eq!(last_row(&r.err), "");
}

#[cfg(unix)]
#[test]
fn try_and_update_show_it_too() {
    let h = Home::new();
    two_sources(&h);
    let tried = run_on_terminal(&h, "text", &["try", "alpha/one"]);
    assert!(
        tried.err.contains("Fetching alpha  1 of 1 ..."),
        "{:?}",
        tried.err
    );
    let updated = run_on_terminal(&h, "text", &["update", "--yes"]);
    assert!(updated.err.contains("1 of 2 ..."), "{:?}", updated.err);
    assert!(updated.err.contains("2 of 2 ..."), "{:?}", updated.err);
    assert!(!updated.out.contains("Fetching"));
}

#[cfg(unix)]
#[test]
fn agent_and_json_output_on_a_terminal_get_no_progress() {
    let h = Home::new();
    let pack = real_pack(&h);
    let args = add_args(&pack);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    for format in ["agent", "json"] {
        let h = Home::new();
        let pack = real_pack(&h);
        let r = run_on_terminal(
            &h,
            format,
            &add_args(&pack)
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        assert_eq!(r.err, "", "{format}: stderr was {:?}", r.err);
        assert!(!r.out.contains("Fetching"), "{format}");
    }
    let quiet = run_on_terminal(
        &h,
        "text",
        &[args[0], args[1], "--yes", "--scope=machine", "--quiet"],
    );
    assert_eq!(quiet.err, "", "--quiet");
}

#[test]
fn progress_never_reaches_stdout_or_a_stderr_that_is_not_a_terminal() {
    for format in ["text", "agent", "json"] {
        let h = Home::new();
        let pack = real_pack(&h);
        let added = run_piped(
            &h,
            format,
            &add_args(&pack)
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        assert!(!added.out.contains("Fetching"), "{format}: {:?}", added.out);
        assert!(!added.err.contains("Fetching"), "{format}: {:?}", added.err);
        let outdated = run_piped(&h, format, &["outdated"]);
        assert!(!outdated.out.contains("Fetching"), "{format}");
        assert!(!outdated.err.contains("Fetching"), "{format}");
        assert!(
            !outdated.out.is_empty(),
            "{format}: the result still prints"
        );
    }
}
