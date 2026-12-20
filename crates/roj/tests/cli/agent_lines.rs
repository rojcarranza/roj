//! Intent: agent lines stay byte for byte what they were when the text view was added (brief:
//! "agent lines and JSON stay byte for byte as today"), so the /roj skill and every agent
//! parsing them keep working. The expected lines are typed from the format ROJ-33 set
//! (tech spec chapter 6), not read back from the program.
//! Layer: end to end, because the format rule and the printing are the real program's.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;

fn agent(h: &Home, args: &[&str]) -> (String, String) {
    let o = h
        .roj()
        .env_remove("ROJ_FORMAT")
        .env_remove("NO_COLOR")
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(o.stdout).unwrap(),
        String::from_utf8(o.stderr).unwrap(),
    )
}

/// Source: the brief, "agent lines ... byte for byte as today": standard output that is not a
/// terminal and names no format gets the old `key: value` lines, with no colour or marks.
#[test]
fn a_pipe_with_no_format_gets_the_old_lines() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("alpha", "Does alpha."), ("beta", "Does beta.")],
    );
    register(&h, &pack);
    let c = &head(&pack)[..7];
    let (out, err) = agent(&h, &["list"]);
    assert_eq!(
        out,
        format!(
            "skills[2]:\n  pack/alpha  machine  {c}  current  Does alpha.\n  pack/beta  machine  {c}  current  Does beta.\n"
        )
    );
    assert_eq!(err, "");
    let (out, _) = agent(&h, &["version"]);
    assert!(
        out.starts_with("roj ") && out.contains("  commit: ") && out.contains("  target: "),
        "{out}"
    );
    let (out, _) = agent(&h, &["tool", "list"]);
    assert_eq!(
        out,
        "tools[0]:\nnext: roj tool add <name> --use \"<what it does>\"\n"
    );
}

/// Source: the plan's format rule, "a known agent marker gives agent": with a marker set and
/// `--format text` not asked for, the lines are the old ones; `--format text` still wins.
#[test]
fn an_agent_marker_keeps_the_old_lines_and_a_flag_still_wins() {
    let h = Home::new();
    let o = h
        .roj()
        .env_remove("ROJ_FORMAT")
        .env("CLAUDECODE", "1")
        .args(["tool", "list"])
        .output()
        .unwrap();
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(out.starts_with("tools[0]:\n"), "{out}");
    let o = h
        .roj()
        .env("CLAUDECODE", "1")
        .args(["--format", "text", "tool", "list"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8(o.stdout)
            .unwrap()
            .starts_with("· No tools are registered")
    );
}

/// Source: the brief: agent errors stay as they are, `error: <kind>` then `message:`.
#[test]
fn an_agent_error_keeps_the_kind_and_message_lines() {
    let h = Home::new();
    let (out, err) = agent(&h, &["show", "nothing/here"]);
    assert_eq!(out, "");
    assert_eq!(
        err,
        "error: not-found\nmessage: no skill or tool named nothing/here\nnext: roj search here --known\n"
    );
}

/// Source: the old check lines, whose `result:` line carries the next step.
#[test]
fn a_failed_check_keeps_its_result_line_for_agents() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("lint", "git rev-parse --verify no-such-ref")]);
    let o = h
        .roj()
        .current_dir(&dir)
        .env_remove("ROJ_FORMAT")
        .env("ROJ_PROFILE", "work")
        .arg("check")
        .output()
        .unwrap();
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(out.starts_with("checks[1]:\n  lint  fail  128\n"), "{out}");
    assert!(
        out.ends_with("result: failed  next: fix lint, then roj check lint\n"),
        "{out}"
    );
}
