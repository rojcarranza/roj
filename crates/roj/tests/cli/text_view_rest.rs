//! Intent: every command a person can run at a terminal reads a designed view, not machine
//! lines (brief: "give every remaining command its text view"; the approved plan's piece 2).
//! The expected text is typed from the plan's after-mockups for `starter`, `add` of a source
//! already registered, `update` with nothing new and `ledger new`, and for the others from the
//! same four-part shape (answer, body, context, Next). An undo line shows only when something
//! changed.
//! Layer: end to end, because the answer line, the quiet rule and the stream belong to the real
//! program.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use super::text_view::{Ran, text};

fn ok(r: &Ran) {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert_eq!(r.err, "");
}

fn pack(h: &Home) -> std::path::PathBuf {
    collection(
        h.dir.path(),
        "pack",
        &[("alpha", "Does alpha."), ("beta", "Does beta.")],
    )
}

/// `rel` under the scratch home as the text view prints it: the home folder is `~` on macOS
/// and Linux, and Windows keeps the full path with forward slashes (tech spec, chapter 6).
fn shown(h: &Home, rel: &str) -> String {
    if cfg!(windows) {
        format!("{}/{rel}", path_arg(h.dir.path()))
    } else {
        format!("~/{rel}")
    }
}

/// Source: the after-mockup "roj add matt (already registered)": one line that says nothing
/// changed, not "registered: 0 skills ... size: 0 KiB".
#[test]
fn add_of_a_source_already_registered_says_nothing_changed() {
    let h = Home::new();
    let pack = pack(&h);
    register(&h, &pack);
    let c = &head(&pack)[..7];
    let r = text(
        &h,
        &["add", &path_arg(&pack), "--yes", "--scope", "machine"],
    );
    ok(&r);
    assert_eq!(
        r.out,
        format!("· pack is already registered at {c}; nothing changed\nNext: roj list\n")
    );
}

/// Source: the plan's four parts for a command that registers skills: answer with the count and
/// the commit, the skills, a dim trust line with the usual values left out, one Next line.
#[test]
fn add_of_a_new_source_names_the_skills_and_what_to_trust() {
    let h = Home::new();
    let pack = pack(&h);
    let c = head(&pack)[..7].to_string();
    let r = text(
        &h,
        &["add", &path_arg(&pack), "--yes", "--scope", "machine"],
    );
    ok(&r);
    assert_eq!(
        r.out,
        format!(
            "\
✓ Registered 2 skills from pack at {c}

  Skills  pack/alpha, pack/beta

MIT · 1 KiB
Next: roj list
"
        )
    );
}

/// Source: the after-mockup "roj update addy (nothing new upstream)": no change is one line and
/// no undo line, since there is nothing to undo.
#[test]
fn update_with_nothing_new_is_one_line_with_no_undo() {
    let h = Home::new();
    let pack = pack(&h);
    register(&h, &pack);
    let r = text(&h, &["update"]);
    ok(&r);
    assert_eq!(
        r.out,
        "· pack: no upstream change to its 2 skills; nothing to update\n"
    );
}

/// Source: the brief, "an undo line shows only when something changed": the same update, with
/// a new upstream commit, names the skill and the file and offers the undo.
#[test]
fn update_that_changed_a_skill_shows_the_undo_line() {
    let h = Home::new();
    let pack = pack(&h);
    register(&h, &pack);
    write(
        &pack,
        "skills/alpha/SKILL.md",
        &skill_md("alpha", "Does alpha, later."),
    );
    git(&pack, &["commit", "-q", "-am", "newer"]);
    let r = text(&h, &["update"]);
    ok(&r);
    assert_eq!(
        r.out,
        "\
✓ Updated 1 skill

Changed
  pack/alpha  updated  SKILL.md

MIT · 1 KiB · Undo: roj update --undo
Next: roj list
"
    );
    let undone = text(&h, &["update", "--undo"]);
    ok(&undone);
    assert_eq!(
        undone.out,
        "✓ Put back 2 skills as they were before the update\nNext: roj list\n"
    );
}

/// Source: the after-mockup "roj starter": one answer with the count of skills and sources,
/// a row per source with its commit and new skills, and the Next line with why. A dry run
/// fetches nothing, so the pack's own commits are what it shows.
#[test]
fn starter_lists_the_pack_by_source() {
    let h = Home::new();
    let r = text(&h, &["starter", "--dry-run"]);
    ok(&r);
    assert_eq!(
        r.out,
        "\
✓ Would register 24 starter skills and every skill of roj from 7 sources

  superpowers  522986d  11 new
  matt         61703f8  6 new
  addy         57d90c8  3 new
  ponytail     c018488  2 new
  anthropic    c82f95b  1 new
  kun          8c21ab6  1 new
  roj          newest   every skill

Next: roj starter   registers them
"
    );
}

/// Source: the plan's rule that a failure reads as one: a source that cannot be fetched is
/// left out with git's reason, the answer says so, and the exit code is 1 as for the agent
/// format.
#[test]
fn starter_says_which_sources_were_left_out() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let r = ran_in(&h, &gh);
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    let first = r.out.lines().next().unwrap();
    assert_eq!(
        first,
        "! No starter skill was registered; 7 sources were left out"
    );
    let lines: Vec<&str> = r.out.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.trim_start().starts_with("superpowers  left out"))
        .unwrap_or_else(|| panic!("{}", r.out));
    assert!(
        lines[at + 1].starts_with("      "),
        "the reason sits indented under its row: {}",
        r.out
    );
    assert!(
        lines[at + 1]
            .trim_start()
            .starts_with("superpowers has no skill")
            || lines[at + 1].trim_start().starts_with("fatal:"),
        "{}",
        r.out
    );
    assert!(
        r.out
            .ends_with("Next: roj starter --yes   tries the sources again\n"),
        "{}",
        r.out
    );
}

fn ran_in(h: &Home, gh: &std::path::Path) -> Ran {
    std::fs::create_dir_all(gh).unwrap();
    let mut cmd = h.roj_github(gh);
    super::text_view::ran(
        cmd.env("ROJ_FORMAT", "text")
            .env("ROJ_WIDTH", "80")
            .env("NO_COLOR", "1")
            .args(["starter", "--yes"]),
    )
}

/// Source: the after-mockup "roj ledger new": a numbered plan, the ledger and its file, and the
/// yes it waits for as the Next line.
#[test]
fn ledger_new_reads_as_a_numbered_plan_that_waits_for_a_yes() {
    let h = Home::new();
    register(&h, &pack(&h));
    let dir = project_with_checks(&h, "app", &[("hold", "git --version")]);
    let mut cmd = h.roj();
    let plan =
        r#"{"steps":[{"job":"verify","checks":["hold"]},{"job":"debug","skill":"pack/alpha"}]}"#;
    let r = super::text_view::ran(
        cmd.current_dir(&dir)
            .env("ROJ_FORMAT", "text")
            .env("ROJ_WIDTH", "80")
            .env("NO_COLOR", "1")
            .args([
                "ledger",
                "new",
                "--need",
                "add a login page",
                "--kind",
                "feature",
            ])
            .write_stdin(plan),
    );
    ok(&r);
    let id = std::fs::read_dir(h.data().join("ledgers/app"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name()
        .to_string_lossy()
        .trim_end_matches(".md")
        .to_string();
    let file = shown(&h, &format!("roj-home/data/ledgers/app/{id}.md"));
    assert_eq!(
        r.out,
        format!(
            "\
✓ Plan saved: feature \"add a login page\" · revision 1 · waits for a yes

  1  verify  checks: hold
  2  debug   pack/alpha

  Ledger   {id}
  Profile  default
  File     {file}

Next: roj ledger approve {id} --rev 1
"
        )
    );
}

/// Source: the brief's quiet rule applied to removal: the answer names what went and the undo
/// is one dim line; the undo puts it back and says so.
#[test]
fn remove_names_the_skill_and_the_undo_then_the_undo_puts_it_back() {
    let h = Home::new();
    let pack = pack(&h);
    register(&h, &pack);
    let r = text(&h, &["remove", "pack/beta"]);
    ok(&r);
    assert_eq!(
        r.out,
        "✓ Removed 1 skill: pack/beta\nUndo: roj remove --undo\n"
    );
    let back = text(&h, &["remove", "--undo"]);
    ok(&back);
    assert_eq!(back.out, "✓ Put back 1 skill: pack/beta\nNext: roj list\n");
}

/// Source: the plan's "already registered" wording applied to tools: the same entry twice
/// changes nothing and says so; removal says the program itself stays.
#[test]
fn tool_add_twice_changes_nothing_and_remove_leaves_the_program() {
    let h = Home::new();
    let add = ["tool", "add", "git", "--use", "version control"];
    let first = text(&h, &add);
    ok(&first);
    assert!(
        first.out.starts_with("✓ Registered tool git\nfound at "),
        "{}",
        first.out
    );
    assert!(first.out.ends_with("\nNext: git --help\n"), "{}", first.out);
    let again = text(&h, &add);
    ok(&again);
    assert!(
        again
            .out
            .starts_with("· git is already registered; nothing changed\n"),
        "{}",
        again.out
    );
    let gone = text(&h, &["tool", "remove", "git"]);
    ok(&gone);
    assert_eq!(
        gone.out,
        "✓ Removed tool git\nthe program itself is untouched\n"
    );
}

/// Source: the quiet rule: a note says what was saved and where; the same note again says it
/// is already there and changes nothing.
#[test]
fn note_says_what_was_saved_and_a_repeat_changes_nothing() {
    let h = Home::new();
    let first = text(&h, &["note", "prefer small commits", "--yes"]);
    ok(&first);
    assert!(
        first
            .out
            .starts_with("✓ Saved one note\n\n  Note  prefer small commits ("),
        "{}",
        first.out
    );
    assert!(
        first.out.contains(&format!(
            "\n  File  {}\n",
            shown(&h, "roj-home/data/profiles/default/OPINIONS.md")
        )),
        "{}",
        first.out
    );
    let again = text(&h, &["note", "prefer small commits", "--yes"]);
    ok(&again);
    assert!(
        again
            .out
            .starts_with("· That note is already there; nothing changed\n"),
        "{}",
        again.out
    );
}

/// Source: the quiet rule: a profile with no remote has nothing to sync, which one line says,
/// with the profile and why beside it.
#[test]
fn sync_of_a_local_profile_says_there_is_nothing_to_sync() {
    let h = Home::new();
    let r = text(&h, &["sync"]);
    ok(&r);
    assert_eq!(
        r.out,
        "\
· Nothing to sync; these profiles keep their memory here

  ·  default  local, not synced
"
    );
}

/// Source: the plan's four parts for `setup`: an answer that counts the agents, a row per
/// agent with what was done and where, and the steps only the person can do, numbered.
#[test]
fn setup_lists_each_agent_and_the_steps_left_for_the_person() {
    let h = Home::new();
    let r = text(&h, &["setup", "--host", "claude-code"]);
    ok(&r);
    assert_eq!(
        r.out,
        format!(
            "\
✓ Roj is set up for 1 agent

  ✓  claude-code  written  {}
      crew file: {}
      wiki helper: {}
      wiki helper: {}

profile default · memory local · {}
",
            shown(&h, ".claude/skills/roj/SKILL.md"),
            shown(&h, ".claude/agents/roj-crew.md"),
            shown(&h, ".claude/agents/roj-wiki.md"),
            shown(&h, ".claude/skills/roj-wiki/SKILL.md"),
            shown(&h, "roj-home/config/roj.toml"),
        )
    );
}

/// Source: the plan's rule that a person at a terminal is told why a handoff is not offered,
/// in words, not as `handoff: not offered  because: ...`.
#[test]
fn handoff_check_says_in_words_why_none_is_offered() {
    let h = Home::new();
    let r = text(&h, &["handoff", "check"]);
    ok(&r);
    assert_eq!(
        r.out,
        "\
· A handoff is not offered here

Infinitary's local door is not open here: its app is closed, or its first mate
lives on another computer
"
    );
}

/// Source: the quiet rule for what a person's notes say: with no notes the answer says so, then
/// where Kun's notes stand and the command that brings them in.
#[test]
fn advise_with_no_notes_says_so_and_names_the_way_to_get_kuns() {
    let h = Home::new();
    let r = text(&h, &["advise", "small commits"]);
    ok(&r);
    assert_eq!(
        r.out,
        "\
· Your notes say nothing about this

  Kun's notes  not registered

profile default · need: small commits
Next: roj add kun   brings them in
"
    );
}

/// Source: the review's finding that "nothing changed" must be true: the same source added
/// again with a `--prefer` line did write something, so the answer names it and the line shows.
#[test]
fn add_of_a_registered_source_with_a_preference_does_not_claim_nothing_changed() {
    let h = Home::new();
    let pack = pack(&h);
    register(&h, &pack);
    let c = &head(&pack)[..7];
    let r = text(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--prefer",
            "tdd=pack/alpha",
            "--scope",
            "machine",
        ],
    );
    ok(&r);
    assert_eq!(
        r.out,
        format!(
            "\
✓ pack is already registered at {c}; saved 1 preference

Preferred
  tdd  pack/alpha

Next: roj list
"
        )
    );
}

/// Source: the tech spec's "`·` dim for nothing to do" and "names, paths and commands are never
/// cut": a forget that found nothing is a `·` answer, and a kept skill's reason names its file
/// whole, with the home folder written as the view writes it.
#[test]
fn forget_with_nothing_to_remove_is_a_dot_and_a_kept_reason_is_uncut() {
    let h = Home::new();
    let r = text(
        &h,
        &["setup", "--profile", "default", "--host", "claude-code"],
    );
    ok(&r);
    let r = text(&h, &["forget", "--before", "2000-01-01", "--yes"]);
    ok(&r);
    assert_eq!(
        r.out,
        "· Nothing to forget in profile default; nothing changed\n"
    );
    let pack = pack(&h);
    register(&h, &pack);
    ok(&text(
        &h,
        &[
            "add",
            &path_arg(&pack),
            "--prefer",
            "tdd=pack/alpha",
            "--scope",
            "machine",
        ],
    ));
    let r = text(&h, &["remove", "--unused", "--days", "0", "--yes"]);
    ok(&r);
    assert!(r.out.contains("\n  pack/alpha\n"), "{}", r.out);
    assert!(
        r.out
            .lines()
            .any(|l| l.contains(&shown(&h, "roj-home/config/roj.toml")) && !l.contains('…')),
        "{}",
        r.out
    );
}

/// Source: the review's finding that `ledger show` printed the need twice: the answer line
/// quotes it, so the paragraph under it is left out when it says the same.
#[test]
fn ledger_show_says_the_need_once() {
    let h = Home::new();
    let dir = project_with_checks(&h, "app", &[("hold", "git --version")]);
    let id = ledger_new(
        &h,
        &dir,
        "feature",
        "add a login page",
        r#"{"steps":[{"job":"verify","checks":["hold"]}]}"#,
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut cmd = h.roj();
    let r = super::text_view::ran(
        cmd.current_dir(&dir)
            .env("ROJ_FORMAT", "text")
            .env("ROJ_WIDTH", "80")
            .env("NO_COLOR", "1")
            .args(["ledger", "show", &id]),
    );
    ok(&r);
    assert_eq!(r.out.matches("add a login page").count(), 1, "{}", r.out);
}
