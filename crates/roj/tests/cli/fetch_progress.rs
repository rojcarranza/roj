//! Intent: the brief's progress while roj fetches: one line on standard error,
//! "Fetching <source>  n of m …", updated in place and cleared before the result prints,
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

/// The same command with colour off, so the line reads as plain text.
#[cfg(unix)]
fn plain(mut cmd: std::process::Command) -> std::process::Command {
    cmd.env("NO_COLOR", "1");
    cmd
}

/// Runs `roj` with standard error on a pseudo-terminal and standard output on a pipe.
#[cfg(unix)]
fn run_on_terminal(mut cmd: std::process::Command, format: &str, args: &[&str]) -> Ran {
    use std::io::{Read, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::process::Stdio;

    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    // Written to the terminal once roj has exited, so every byte before it is roj's.
    const END: &[u8] = b"<end of roj's standard error>";
    let master_fd = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("no pseudo-terminal");
    grantpt(&master_fd).unwrap();
    unlockpt(&master_fd).unwrap();
    let name = ptsname(&master_fd, Vec::new()).unwrap();
    let slave = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.to_bytes()))
        .unwrap();
    // macOS drops what is still unread on a terminal when the last descriptor of its far end
    // closes, where Linux keeps it, so this copy stays open until the reader has everything.
    let mut far_end = slave.try_clone().unwrap();
    let mut master = std::fs::File::from(master_fd);
    // Reading while roj runs means a long run cannot fill the terminal and block roj.
    let reader = std::thread::spawn(move || {
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !got.ends_with(END) {
            let n = master.read(&mut buf).expect("reading the terminal");
            assert!(n > 0, "the terminal closed before the end mark");
            got.extend_from_slice(&buf[..n]);
        }
        got.truncate(got.len() - END.len());
        got
    });
    cmd.env("ROJ_FORMAT", format)
        .env("ROJ_WIDTH", "80")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::from(slave));
    let o = cmd.output().unwrap();
    far_end.write_all(END).unwrap();
    let err = reader.join().unwrap();
    drop(far_end);
    Ran {
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

#[cfg(unix)]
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
#[cfg(unix)]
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
    let r = run_on_terminal(plain(h.command()), "text", &args);
    assert!(
        r.err.contains("Fetching pack  1 of 1 \u{2026}"),
        "stderr was {:?}",
        r.err
    );
    assert_eq!(
        last_row(&r.err),
        "",
        "the line is cleared when the fetch ends"
    );
    assert!(!r.out.contains("Fetching"), "stdout was {:?}", r.out);
    assert!(
        r.out.contains("Registered 6 skills"),
        "stdout was {:?}",
        r.out
    );
}

#[cfg(unix)]
#[test]
fn outdated_counts_its_sources_up_to_the_total() {
    let h = Home::new();
    two_sources(&h);
    let r = run_on_terminal(plain(h.command()), "text", &["outdated"]);
    assert!(
        r.err.contains("Fetching alpha  1 of 2 \u{2026}"),
        "{:?}",
        r.err
    );
    assert!(
        r.err.contains("Fetching beta  2 of 2 \u{2026}"),
        "{:?}",
        r.err
    );
    assert_eq!(last_row(&r.err), "");
}

#[cfg(unix)]
#[test]
fn try_and_update_show_it_too() {
    let h = Home::new();
    two_sources(&h);
    let tried = run_on_terminal(plain(h.command()), "text", &["try", "alpha/one"]);
    assert!(
        tried.err.contains("Fetching alpha  1 of 1 \u{2026}"),
        "{:?}",
        tried.err
    );
    let updated = run_on_terminal(plain(h.command()), "text", &["update", "--yes"]);
    assert!(
        updated.err.contains("Fetching alpha  1 of 2 \u{2026}"),
        "{:?}",
        updated.err
    );
    assert!(
        updated.err.contains("Fetching beta  2 of 2 \u{2026}"),
        "{:?}",
        updated.err
    );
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
            h.command(),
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
        h.command(),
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

/// Source: the approved plan's headline case, "roj starter ... shows progress instead of
/// silence", counted as "Fetching superpowers  2 of 6 …": the pack comes from six sources. The
/// pinned commits are not in the scratch repositories, so every fetch fails, which is still a
/// fetch and still clears its line.
#[cfg(unix)]
#[test]
fn starter_counts_its_six_sources_and_clears_the_row() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    collection(&gh, "obra/superpowers.git", &[("brainstorming", "Skill.")]);
    let r = run_on_terminal(plain(h.github_command(&gh)), "text", &["starter", "--yes"]);
    assert!(
        r.err.contains("Fetching superpowers  1 of 6 \u{2026}"),
        "{:?}",
        r.err
    );
    assert!(r.err.contains("2 of 6 \u{2026}"), "{:?}", r.err);
    assert!(r.err.contains("6 of 6 \u{2026}"), "{:?}", r.err);
    assert!(!r.err.contains("7 of"), "{:?}", r.err);
    assert_eq!(last_row(&r.err), "");
    assert!(!r.out.contains("Fetching"), "{:?}", r.out);
}

/// Source: the change's own rule that a sync's line never shows the remote's address, which can
/// carry a sign-in.
#[cfg(unix)]
#[test]
fn sync_names_its_fetch_without_the_remote_address() {
    let h = Home::new();
    let remote = h.dir.path().join("memory.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    h.roj()
        .args([
            "setup",
            "--profile",
            "personal",
            "--memory",
            "sync",
            "--remote",
            &path_arg(&remote),
        ])
        .assert()
        .success();
    let mut cmd = h.command();
    cmd.env("ROJ_PROFILE", "personal");
    let r = run_on_terminal(plain(cmd), "text", &["sync"]);
    assert!(
        r.err
            .contains("Fetching the sync repository  1 of 1 \u{2026}"),
        "{:?}",
        r.err
    );
    assert!(!r.err.contains("memory.git"), "{:?}", r.err);
    assert_eq!(last_row(&r.err), "");
}

/// Source: the approved plan's preview, which draws the source bold and the rest dim.
#[cfg(unix)]
#[test]
fn on_a_coloured_terminal_the_source_is_bold_and_the_rest_dim() {
    let h = Home::new();
    let pack = real_pack(&h);
    let mut cmd = h.command();
    cmd.env_remove("NO_COLOR").env("TERM", "xterm-256color");
    let args = add_args(&pack);
    let r = run_on_terminal(
        cmd,
        "text",
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert!(
        r.err.contains(
            "\u{1b}[2mFetching \u{1b}[0m\u{1b}[1mpack\u{1b}[0m\u{1b}[2m  1 of 1 \u{2026}\u{1b}[0m"
        ),
        "{:?}",
        r.err
    );
}
