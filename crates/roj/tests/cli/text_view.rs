//! Intent: a person at a terminal reads a designed view, not machine lines (brief: "design the
//! display output in the terminal to make it readable, concise, organised and understandable";
//! the approved plan's piece 1). Each test asserts one fact a person needs from it: the
//! answer line, a mark, a cut at the width, the Next line, the colour switches, the error and
//! the grouped help. Expected text is typed from the plan's after-mockups, not read back from
//! the program.
//! Layer: end to end, because width, colour and the stream a message goes to belong to the
//! real program.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use assert_cmd::Command;

pub(super) struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

/// `roj` printing the text view, 80 columns wide and with no colour unless a test asks.
pub(super) fn text(h: &Home, args: &[&str]) -> Ran {
    let mut cmd = h.roj();
    ran(cmd
        .env("ROJ_FORMAT", "text")
        .env("ROJ_WIDTH", "80")
        .env("NO_COLOR", "1")
        .args(args))
}

pub(super) fn ran(cmd: &mut Command) -> Ran {
    let o = cmd.output().unwrap();
    Ran {
        code: o.status.code().unwrap(),
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(o.stderr).unwrap(),
    }
}

fn display_width(line: &str) -> usize {
    line.chars().count()
}

/// Source: the plan's after-mockup for `roj list`: a count, groups by source with the commit
/// beside it, one cut line per skill, and the note that says where the rest is.
#[test]
fn list_groups_skills_by_source_and_cuts_each_description_to_one_line() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let commit = head(&pack);
    let r = text(&h, &["list"]);
    assert_eq!(r.code, 0);
    let expected = format!(
        "\
6 skills from 1 source

pack  {}
  brainstorming            Explores user intent, requirements and design befor…
  refactoring              Use when restructuring existing code without changi…
  requesting-code-review   Use when completing tasks or implementing major fea…
  systematic-debugging     Use when encountering any bug, test failure, or une…
  test-driven-development  Use when implementing any feature or bugfix, before…
  writing-plans            Use when you have a spec or requirements for a mult…

Descriptions are cut to fit; roj show <skill> prints the whole text.
",
        &commit[..7]
    );
    assert_eq!(r.out, expected);
    // Name column 25 + two indent + two gap, prose 50 with its ellipsis: 79, one short of 80.
    assert!(
        r.out
            .lines()
            .filter(|l| l.ends_with('…'))
            .all(|l| display_width(l) == 79)
    );
}

/// Source: the plan: "prose cut with an ellipsis one column short", so no line reaches the
/// last column of the terminal and none wraps.
#[test]
fn no_list_line_reaches_the_last_column() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    for width in ["40", "60", "100"] {
        let mut cmd = h.roj();
        let r = ran(cmd
            .env("ROJ_FORMAT", "text")
            .env("ROJ_WIDTH", width)
            .env("NO_COLOR", "1")
            .arg("list"));
        let limit: usize = width.parse::<usize>().unwrap() - 1;
        for line in r.out.lines().filter(|l| l.starts_with("  ")) {
            assert!(display_width(line) <= limit, "{width}: {line:?}");
        }
    }
}

/// Source: question 2 on the plan's card, "leave out the usual": a skill that is current and
/// on the machine has no note, and one the person edited says so.
#[test]
fn list_notes_only_what_is_not_usual_and_counts_it_in_the_answer() {
    let h = Home::new();
    let pack = collection(
        h.dir.path(),
        "pack",
        &[("alpha", "Does alpha."), ("beta", "Does beta.")],
    );
    register(&h, &pack);
    replace(
        &h.work_copy("pack", "beta").join("SKILL.md"),
        "Read the failing test first.",
        "Read it twice.",
    );
    let r = text(&h, &["list"]);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines[0], "2 skills from 1 source · 1 edited by you");
    assert!(lines.contains(&"  alpha          Does alpha."), "{lines:?}");
    assert!(lines.contains(&"  beta (edited)  Does beta."), "{lines:?}");
}

/// Source: the plan's mockup for an empty list: a quiet answer and the one command to run.
#[test]
fn an_empty_list_says_so_and_names_the_next_command() {
    let h = Home::new();
    let r = text(&h, &["list"]);
    assert_eq!(
        r.out,
        "· No skills are registered\nNext: roj add <source>\n"
    );
}

/// Source: the plan's mockup for `roj search`: the count with the words searched, one row per
/// match and a Next line for the best one.
#[test]
fn search_leads_with_the_count_and_ends_with_the_best_match_to_show() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let r = text(&h, &["search", "test first"]);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines[0], "2 matches for \"test first\"");
    assert_eq!(
        *lines.last().unwrap(),
        "Next: roj show pack/test-driven-development"
    );
    assert!(
        lines[2].starts_with("  pack/test-driven-development  Use when implementing"),
        "{lines:?}"
    );
}

/// Source: the plan's mockup for `roj show`: the name and the whole description, then labelled
/// facts; a value that says nothing (no scripts, no tools) folds into one line.
#[test]
fn show_prints_the_whole_description_and_folds_the_empty_facts() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let r = text(&h, &["show", "pack/test-driven-development"]);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines[0], "pack/test-driven-development");
    assert_eq!(
        lines[1],
        "Use when implementing any feature or bugfix, before writing implementation code"
    );
    assert!(
        lines.contains(&"  Contents  licence MIT · no scripts · no tools"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("requires:") && !l.contains("named-by")),
        "{lines:?}"
    );
    assert_eq!(
        *lines.last().unwrap(),
        "Next: roj load pack/test-driven-development"
    );
}

/// Source: the plan's mockup for a failed check: the answer says what failed before the
/// detail does, the failing check's last lines sit under it, and Next says what to do.
#[test]
fn a_failed_check_leads_with_a_cross_and_ends_with_what_to_fix() {
    let h = Home::new();
    let dir = project_with_checks(
        &h,
        "app",
        &[
            ("format", "git --version"),
            ("lint", "git rev-parse --verify no-such-ref"),
            ("test", "git --version"),
        ],
    );
    let r = text_in(&h, &dir, &["check"]);
    assert_eq!(r.code, 3);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines[0], "✗ 1 of 3 checks failed: lint");
    assert_eq!(lines[2], "  ✓  format");
    assert_eq!(lines[3], "  ✗  lint    exit 128");
    assert!(
        r.out.contains("      fatal: Needed a single revision"),
        "{}",
        r.out
    );
    assert_eq!(lines[lines.len() - 3], "  ·  test    skipped");
    assert_eq!(
        *lines.last().unwrap(),
        "Next: fix lint, then roj check lint"
    );
}

fn text_in(h: &Home, dir: &std::path::Path, args: &[&str]) -> Ran {
    let mut cmd = h.roj();
    cmd.current_dir(dir);
    ran(cmd
        .env("ROJ_FORMAT", "text")
        .env("ROJ_WIDTH", "80")
        .env("NO_COLOR", "1")
        .env("ROJ_PROFILE", "work")
        .args(args))
}

#[test]
fn passing_checks_say_how_many_passed_and_print_no_next_line() {
    let h = Home::new();
    let dir = project_with_checks(
        &h,
        "app",
        &[("format", "git --version"), ("lint", "git --version")],
    );
    let r = text_in(&h, &dir, &["check"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.out, "✓ 2 checks passed\n\n  ✓  format\n  ✓  lint\n");
}

/// Source: the plan's colour rule, "colour only on a terminal; `NO_COLOR`, `--no-color` and
/// `TERM=dumb` turn it off, `CLICOLOR_FORCE=1` on". A failure is red.
#[test]
fn colour_is_forced_on_by_clicolor_force_and_a_failure_is_red() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("lint", "git rev-parse --verify no-such-ref")]);
    let mut cmd = h.roj();
    cmd.current_dir(&dir);
    let r = ran(cmd
        .env("ROJ_FORMAT", "text")
        .env("ROJ_WIDTH", "80")
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR")
        .env_remove("TERM")
        .env("ROJ_PROFILE", "work")
        .arg("check"));
    assert!(r.out.contains("\u{1b}[31m✗\u{1b}[0m"), "{:?}", r.out);
    assert!(
        r.out.contains("\u{1b}[1m"),
        "the answer is bold: {:?}",
        r.out
    );
}

#[test]
fn every_colour_switch_turns_colour_off_even_when_forced() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let cases: [(&str, &str, &[&str]); 3] = [
        ("NO_COLOR", "1", &["list"]),
        ("TERM", "dumb", &["list"]),
        ("ROJ_NOTHING", "1", &["--no-color", "list"]),
    ];
    for (name, value, args) in cases {
        let mut cmd = h.roj();
        let r = ran(cmd
            .env("ROJ_FORMAT", "text")
            .env("CLICOLOR_FORCE", "1")
            .env_remove("NO_COLOR")
            .env(name, value)
            .args(args));
        assert!(!r.out.contains('\u{1b}'), "{name}: {:?}", r.out);
    }
}

/// Source: the plan's error rule: text errors go to standard error as `error: <message>` and
/// `hint: <next>`; the kind name leaves the person's view.
#[test]
fn a_text_error_is_on_standard_error_with_a_hint_and_without_the_kind() {
    let h = Home::new();
    let r = text(&h, &["show", "nothing/here"]);
    assert_eq!(r.code, 5);
    assert_eq!(r.out, "");
    assert_eq!(
        r.err,
        "error: no skill or tool named nothing/here\nhint: roj search here --known\n"
    );
}

/// Source: the plan's rule that JSON errors stay as they are; the agent error is owned by
/// `agent_lines`.
#[test]
fn a_json_error_keeps_its_kind_message_and_next() {
    let h = Home::new();
    let json = ran(h.roj().args(["show", "nothing/here"]));
    assert_eq!(
        json.out,
        "{\"error\":{\"kind\":\"not-found\",\"message\":\"no skill or tool named nothing/here\",\"next\":\"roj search here --known\"}}\n"
    );
}

/// Source: the plan: "usage errors keep clap's message" in the text view.
#[test]
fn a_usage_error_in_text_keeps_clap_s_own_message() {
    let h = Home::new();
    let r = text(&h, &["list", "--frobnicate"]);
    assert_eq!(r.code, 2);
    assert!(
        r.err
            .starts_with("error: unexpected argument '--frobnicate' found"),
        "{}",
        r.err
    );
    // clap names the program after the file it was started from, so Windows reads roj.exe.
    let usage = format!("Usage: roj{} list", std::env::consts::EXE_SUFFIX);
    assert!(r.err.contains(&usage), "{}", r.err);
}

/// Source: the plan's help rule: five headings, every command under one of them.
#[test]
fn help_groups_the_commands_under_five_headings_in_order() {
    let h = Home::new();
    let r = text(&h, &["--help"]);
    let headings: Vec<&str> = r
        .out
        .lines()
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with(' ')
                && !l.starts_with("roj ")
                && !l.starts_with("Usage")
                && !l.starts_with("Run ")
        })
        .collect();
    assert_eq!(
        headings,
        [
            "Skills",
            "Runs",
            "Tools",
            "History and notes",
            "Setting up",
            "Options for every command"
        ]
    );
    assert!(
        r.out
            .contains("  route     The skills and tools that fit a need")
    );
}

/// Source: the plan's mockup for `roj version`: the version leads, the build facts sit under it.
#[test]
fn version_leads_with_the_number() {
    let h = Home::new();
    let r = text(&h, &["version"]);
    assert!(r.out.starts_with("roj "), "{}", r.out);
    assert_eq!(r.out.lines().count(), 2);
    assert!(
        r.out.lines().nth(1).unwrap().starts_with("commit "),
        "{}",
        r.out
    );
}

/// Source: the plan's mockup for `roj route`: a numbered playbook, a context line that names
/// the project and profile, and the load command as Next; none of the internal flags show.
#[test]
fn route_prints_numbered_steps_and_leaves_out_the_internal_flags() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let r = text(&h, &["route", "fix a failing test"]);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines[0], "Bug · the bug playbook, 3 steps");
    assert!(lines[2].starts_with("  1  debug  "), "{lines:?}");
    assert!(
        !r.out.contains("none_fits") && !r.out.contains("tools[0]"),
        "{}",
        r.out
    );
    assert_eq!(
        *lines.last().unwrap(),
        "Next: roj load pack/systematic-debugging"
    );
}

/// Source: the review of the list view: the Tools table has its own columns, so a mark sits
/// beside its tool's name and not padded out to the widest skill name above it.
#[test]
fn list_tools_keeps_the_mark_beside_the_tool_name() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let added = text(&h, &["tool", "add", "git", "--use", "keep history"]);
    assert_eq!(added.code, 0, "{}", added.err);
    let r = text(&h, &["list", "--tools"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let tools = r.out.split("Tools\n").nth(1).expect("a Tools section");
    assert_eq!(
        tools.lines().next(),
        Some("  ✓  git  keep history"),
        "{}",
        r.out
    );
}
