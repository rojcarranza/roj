//! Intent: the captain's own notes (ADR-0018). The brief: four files ENTRY.md, OPINIONS.md,
//! TOOLS.md and VOICE.md in the root of the place the profile's memory is kept, beside its
//! AGENTS.md or CLAUDE.md, with no notes folder; `roj note` adds a line in their words,
//! `roj learn` proposes lines from the journal, `roj advise` answers from the notes first and
//! names Kun's after. Checks: a proposed line is written only after a yes; each opinion names
//! its date and its evidence; advice cites the captain's line before Kun's; a profile's notes
//! draw only on that profile's journal; a file Roj did not write is left untouched.
//! Layer: end to end, because the facts are what the real program writes into real folders.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

const FOUR: [&str; 4] = ["ENTRY.md", "OPINIONS.md", "TOOLS.md", "VOICE.md"];

/// The local store's notes root for `profile`.
fn local_root(h: &Home, profile: &str) -> PathBuf {
    h.data().join("profiles").join(profile)
}

/// Two collections that both have a test-driven-development skill, so the profile has a real
/// choice between `pack/` and `other/`.
fn two_packs(h: &Home) {
    register(h, &real_pack(h));
    register(
        h,
        &collection(
            h.dir.path(),
            "other",
            &[(
                "test-driven-development",
                "Use when implementing any feature, write the failing test first",
            )],
        ),
    );
}

/// One run that loaded each of `skills` (a playbook run holds a skill per step) and ended `outcome`.
fn run_with(
    h: &Home,
    dir: &Path,
    profile: &str,
    skills: &[&str],
    kind: &str,
    outcome: &str,
) -> String {
    let mut args = vec!["load"];
    args.extend(skills);
    args.extend(["--kind", kind, "--need", "work"]);
    let run = ok_json(roj_in(h, dir, profile).args(args))["run"]
        .as_str()
        .unwrap()
        .to_string();
    ok_json(roj_in(h, dir, profile).args(["done", "--run", &run, "--outcome", outcome]));
    run
}

/// Three bug runs that chose `winner` for the test-driven-development job beside a debugging
/// skill, and one that chose `loser`; returns the three runs.
fn tdd_habit(h: &Home, dir: &Path, profile: &str, winner: &str, loser: &str) -> Vec<String> {
    let runs = (0..3)
        .map(|_| {
            run_with(
                h,
                dir,
                profile,
                &["pack/systematic-debugging", winner],
                "bug",
                "done",
            )
        })
        .collect();
    run_with(h, dir, profile, &[loser], "bug", "done");
    runs
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn proposal_texts(out: &Value) -> Vec<String> {
    out["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_proposed_line_is_written_only_after_a_yes_and_names_its_date_and_runs() {
    let h = Home::new();
    two_packs(&h);
    let dir = project(&h, "app");
    let runs = tdd_habit(
        &h,
        &dir,
        "work",
        "other/test-driven-development",
        "pack/test-driven-development",
    );

    let proposed = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(
        proposal_texts(&proposed),
        ["For test-driven-development, I use other/test-driven-development."]
    );
    let id = proposed["proposals"][0]["id"].as_str().unwrap().to_string();
    assert!(!local_root(&h, "work").exists(), "proposing writes nothing");

    // No terminal and no --yes: nothing is written, not even the pointer line.
    let (_, err) = fails(roj_in(&h, &dir, "work").args(["learn", "--accept", &id]));
    assert_eq!(err["error"]["kind"], "refused");
    assert!(!local_root(&h, "work").exists());

    let done = ok_json(roj_in(&h, &dir, "work").args(["learn", "--accept", &id, "--yes"]));
    assert_eq!(done["written"][0], id.as_str());
    let root = local_root(&h, "work");
    assert_eq!(
        names_in(&root),
        ["ENTRY.md", "OPINIONS.md", "TOOLS.md", "VOICE.md"],
        "a local store gets the four files and no pointer line"
    );
    let opinions = read(&root.join("OPINIONS.md"));
    let line = opinions
        .lines()
        .find(|l| l.starts_with("- For test-driven-development"))
        .unwrap();
    let today = line
        .split_once('(')
        .unwrap()
        .1
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert_eq!(today.len(), 10, "a date such as 2026-12-19 in {line}");
    assert!(
        line.ends_with(&format!(
            "evidence: 3 of 4 runs, latest {}, {}, {})",
            runs[2], runs[1], runs[0]
        )),
        "{line}"
    );
    // Written, so no longer proposed.
    let again = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(again["proposals"].as_array().unwrap().len(), 0);
}

#[test]
fn a_choice_over_a_job_keyed_preference_is_proposed_from_playbook_runs() {
    let h = Home::new();
    two_packs(&h);
    let dir = project(&h, "app");
    // The preference is keyed by a job name, which no run's kind shares.
    ok_json(
        h.roj()
            .args(["add", "--prefer", "tdd=pack/test-driven-development"]),
    );
    let runs = tdd_habit(
        &h,
        &dir,
        "work",
        "other/test-driven-development",
        "pack/test-driven-development",
    );
    let out = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(
        proposal_texts(&out),
        [
            "For tdd, I choose other/test-driven-development over pack/test-driven-development, which my settings name."
        ]
    );
    let seen: Vec<&str> = out["proposals"][0]["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap())
        .collect();
    assert_eq!(seen, runs);
}

#[test]
fn a_skill_is_dropped_only_when_it_was_dropped_more_often_than_it_finished() {
    let h = Home::new();
    two_packs(&h);
    let dir = project(&h, "app");
    // Six playbook runs hold the same three skills; brainstorming was in every dropped run and
    // in one finished run, the others finished in four.
    let all = [
        "pack/brainstorming",
        "pack/writing-plans",
        "pack/refactoring",
    ];
    for _ in 0..4 {
        run_with(&h, &dir, "work", &all, "idea", "done");
    }
    for _ in 0..3 {
        run_with(&h, &dir, "work", &all, "idea", "dropped");
    }
    let out = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(proposal_texts(&out), Vec::<String>::new());

    for _ in 0..3 {
        run_with(&h, &dir, "work", &["pack/brainstorming"], "idea", "dropped");
    }
    let out = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(
        proposal_texts(&out),
        ["For brainstorming, I drop pack/brainstorming."]
    );
}

#[test]
fn a_profile_learns_only_from_its_own_journal() {
    let h = Home::new();
    two_packs(&h);
    let dir = project(&h, "app");
    let (other, pack) = (
        "other/test-driven-development",
        "pack/test-driven-development",
    );
    let work = tdd_habit(&h, &dir, "work", other, pack);
    let personal = tdd_habit(&h, &dir, "personal", pack, other);

    let w = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    let p = ok_json(roj_in(&h, &dir, "personal").arg("learn"));
    assert_eq!(
        proposal_texts(&w),
        ["For test-driven-development, I use other/test-driven-development."]
    );
    assert_eq!(
        proposal_texts(&p),
        ["For test-driven-development, I use pack/test-driven-development."]
    );
    let runs_of = |o: &Value| -> Vec<String> {
        o["proposals"][0]["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(runs_of(&w), work);
    assert_eq!(runs_of(&p), personal);
    assert_ne!(w["root"], p["root"]);
}

#[test]
fn a_project_store_that_holds_both_profiles_still_teaches_each_only_its_own() {
    let h = Home::new();
    two_packs(&h);
    let dir = project(&h, "app");
    write(&dir, "roj.toml", "[memory]\nstore = \"project\"\n");
    let (other, pack) = (
        "other/test-driven-development",
        "pack/test-driven-development",
    );
    tdd_habit(&h, &dir, "work", other, pack);
    let personal = tdd_habit(&h, &dir, "personal", pack, other);
    let p = ok_json(roj_in(&h, &dir, "personal").arg("learn"));
    assert_eq!(
        proposal_texts(&p),
        ["For test-driven-development, I use pack/test-driven-development."]
    );
    assert_eq!(
        p["proposals"][0]["runs"].as_array().unwrap().len(),
        personal.len()
    );
}

#[test]
fn a_note_is_written_in_the_captains_words_only_after_a_yes() {
    let h = Home::new();
    let dir = project(&h, "app");
    let (_, err) = fails(roj_in(&h, &dir, "work").args(["note", "I prefer small pull requests"]));
    assert_eq!(err["error"]["kind"], "refused");
    assert!(!local_root(&h, "work").exists());

    let out =
        ok_json(roj_in(&h, &dir, "work").args(["note", "I prefer small pull requests", "--yes"]));
    assert_eq!(out["duplicate"], false);
    let opinions = read(&local_root(&h, "work").join("OPINIONS.md"));
    let line = opinions
        .lines()
        .find(|l| l.starts_with("- I prefer"))
        .unwrap();
    assert!(
        line.starts_with("- I prefer small pull requests (")
            && line.ends_with("; evidence: your words)"),
        "{line}"
    );

    ok_json(roj_in(&h, &dir, "work").args(["note", "Short sentences", "--to", "voice", "--yes"]));
    assert!(read(&local_root(&h, "work").join("VOICE.md")).contains("\n- Short sentences\n"));

    for bad in ["", "two\nlines"] {
        let (_, e) = fails(roj_in(&h, &dir, "work").args(["note", bad, "--yes"]));
        assert_eq!(e["error"]["kind"], "usage");
    }
}

#[test]
fn a_file_roj_did_not_write_is_left_untouched_and_nothing_else_is_written() {
    let h = Home::new();
    let dir = project(&h, "app");
    let root = local_root(&h, "work");
    std::fs::create_dir_all(&root).unwrap();
    let mine = "# My opinions\n\n- tabs\n";
    std::fs::write(root.join("OPINIONS.md"), mine).unwrap();

    let (_, err) = fails(roj_in(&h, &dir, "work").args(["note", "x", "--to", "tools", "--yes"]));
    assert_eq!(err["error"]["kind"], "refused");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("OPINIONS.md")
    );
    assert_eq!(read(&root.join("OPINIONS.md")), mine);
    assert_eq!(names_in(&root), ["OPINIONS.md"]);

    // Learning stops the same way, and a proposal's yes does not override it.
    two_packs(&h);
    tdd_habit(
        &h,
        &dir,
        "work",
        "other/test-driven-development",
        "pack/test-driven-development",
    );
    let id = ok_json(roj_in(&h, &dir, "work").arg("learn"))["proposals"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, e) = fails(roj_in(&h, &dir, "work").args(["learn", "--accept", &id, "--yes"]));
    assert_eq!(e["error"]["kind"], "refused");
    assert_eq!(read(&root.join("OPINIONS.md")), mine);
}

#[test]
fn a_project_store_keeps_the_four_files_in_the_project_root_and_edits_no_instruction_file() {
    let h = Home::new();
    let dir = project(&h, "app");
    write(&dir, "roj.toml", "[memory]\nstore = \"project\"\n");
    write(&dir, "AGENTS.md", "# Agents\nBe brief.\n");
    ok_json(roj_in(&h, &dir, "work").args(["note", "I review before I commit", "--yes"]));
    for f in FOUR {
        assert!(dir.join(f).is_file(), "{f} sits in the project root");
    }
    assert!(!dir.join("notes").exists());
    assert_eq!(read(&dir.join("AGENTS.md")), "# Agents\nBe brief.\n");
    assert!(!dir.join("CLAUDE.md").exists());
}

#[test]
fn the_first_profile_to_write_in_a_project_store_owns_the_notes_and_the_other_is_refused() {
    let h = Home::new();
    let dir = project(&h, "app");
    write(&dir, "roj.toml", "[memory]\nstore = \"project\"\n");
    ok_json(roj_in(&h, &dir, "work").args(["note", "I review before I commit", "--yes"]));
    let before = read(&dir.join("OPINIONS.md"));

    let (_, err) = fails(roj_in(&h, &dir, "personal").args(["note", "I ship on Fridays", "--yes"]));
    assert_eq!(err["error"]["kind"], "refused");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("belongs to profile work")
    );
    // Source: review F16 - profile::memory returns the project store for every profile, so a
    // setup command could not give the refused profile a place and must not be suggested.
    let next = err["error"]["next"].as_str().unwrap_or_default();
    assert!(next.contains("keeps only profile work's notes"), "{next}");
    assert!(!next.contains("roj setup"), "{next}");
    assert_eq!(read(&dir.join("OPINIONS.md")), before);

    // The other profile's advice does not cite the owner's lines, and the owner's still does.
    let other = ok_json(roj_in(&h, &dir, "personal").args(["advise", "when should I commit"]));
    assert_eq!(other["silent"], true);
    let own = ok_json(roj_in(&h, &dir, "work").args(["advise", "when should I commit"]));
    assert_eq!(own["silent"], false);
}

#[test]
fn advice_lists_the_captains_lines_before_kuns_notes_and_never_reads_the_voice_file() {
    let h = Home::new();
    let gh = h.dir.path().join("github");
    let repo = collection(
        &gh,
        "kunchenguid/kun.git",
        &[("kun", "Kun Chen's opinions.")],
    );
    write(&repo, "skills/kun/OPINIONS.md", "# Opinions\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "notes"]);
    ok_json(h.roj_github(&gh).args(["add", "kun", "--yes"]));
    let dir = project(&h, "app");

    let silent = ok_json(roj_in(&h, &dir, "work").args(["advise", "which database?"]));
    assert_eq!(silent["silent"], true);
    assert!(silent["kun"]["path"].is_string());

    ok_json(roj_in(&h, &dir, "work").args(["note", "I keep pull requests small", "--yes"]));
    ok_json(roj_in(&h, &dir, "work").args([
        "note",
        "Never mention pull requests casually",
        "--to",
        "voice",
        "--yes",
    ]));
    let out =
        ok_json(roj_in(&h, &dir, "work").args(["advise", "how big should a pull request be"]));
    assert_eq!(out["silent"], false);
    let mine = out["mine"].as_array().unwrap();
    assert_eq!(mine.len(), 1, "VOICE.md is not advice: {mine:?}");
    assert_eq!(mine[0]["file"], "OPINIONS.md");
    assert!(
        mine[0]["text"]
            .as_str()
            .unwrap()
            .starts_with("I keep pull requests small")
    );
    assert!(out["kun"]["copied"].is_string());

    // The printed answer lists the captain's line first and Kun's notes after it.
    let text = roj_in(&h, &dir, "work")
        .args([
            "--format",
            "text",
            "advise",
            "how big should a pull request be",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(
        text.find("OPINIONS.md line").unwrap() < text.find("Kun's notes").unwrap(),
        "{text}"
    );

    // Another profile's notes are not this profile's advice.
    let other =
        ok_json(roj_in(&h, &dir, "personal").args(["advise", "how big should a pull request be"]));
    assert_eq!(other["silent"], true);
}

fn bare_remote(h: &Home) -> PathBuf {
    let dir = h.dir.path().join("memory.git");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "--bare", "-b", "main"]);
    dir
}

fn sync_machine(h: &Home, remote: &Path) -> PathBuf {
    ok_json(h.roj().args([
        "setup",
        "--profile",
        "personal",
        "--memory",
        "sync",
        "--remote",
        &path_arg(remote),
    ]));
    project(h, "app")
}

#[test]
fn a_sync_profile_keeps_its_notes_in_the_repository_root_and_two_machines_keep_both_lines() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = sync_machine(&a, &remote);
    let dir_b = sync_machine(&b, &remote);

    ok_json(roj_in(&a, &dir_a, "personal").args(["note", "I choose boring tools", "--yes"]));
    let clone_a = a.data().join("sync").join("personal");
    for f in FOUR {
        assert!(clone_a.join(f).is_file(), "{f} in the clone root");
    }
    assert!(clone_a.join("AGENTS.md").is_file());
    ok_json(roj_in(&a, &dir_a, "personal").arg("sync"));
    let files = git(&remote, &["ls-tree", "--name-only", "main"]);
    for f in FOUR.iter().chain(&["AGENTS.md"]) {
        assert!(files.lines().any(|l| l == *f), "{f} on the remote: {files}");
    }

    // Both machines write before either syncs: a line is never lost.
    ok_json(roj_in(&b, &dir_b, "personal").args(["note", "I read the diff myself", "--yes"]));
    ok_json(roj_in(&a, &dir_a, "personal").args(["note", "I name tests by intent", "--yes"]));
    ok_json(roj_in(&b, &dir_b, "personal").arg("sync"));
    ok_json(roj_in(&a, &dir_a, "personal").arg("sync"));
    ok_json(roj_in(&b, &dir_b, "personal").arg("sync"));
    for (h, root) in [(&a, "a"), (&b, "b")] {
        let opinions = read(&h.data().join("sync").join("personal").join("OPINIONS.md"));
        for want in [
            "I choose boring tools",
            "I read the diff myself",
            "I name tests by intent",
        ] {
            assert_eq!(
                opinions.lines().filter(|l| l.contains(want)).count(),
                1,
                "machine {root} has {want} once: {opinions}"
            );
        }
    }
}

#[test]
fn advice_matches_what_a_line_says_and_not_its_date_or_evidence() {
    let h = Home::new();
    let dir = project(&h, "app");
    ok_json(roj_in(&h, &dir, "work").args(["note", "I keep pull requests small", "--yes"]));
    // "your", "words" and "evidence" appear only in the closing "(date; evidence: your words)".
    let out = ok_json(roj_in(&h, &dir, "work").args(["advise", "what is your evidence in words"]));
    assert_eq!(out["silent"], true);
}

#[test]
fn advice_keeps_a_parenthesis_the_person_wrote_in_a_tool_or_entry_line() {
    // Source: review F14 - only the "(date; evidence: ...)" Roj appends is dropped before scoring.
    let h = Home::new();
    let dir = project(&h, "app");
    ok_json(roj_in(&h, &dir, "work").args([
        "note",
        "I use rg (ripgrep) for code search",
        "--to",
        "tools",
        "--yes",
    ]));
    let out = ok_json(roj_in(&h, &dir, "work").args(["advise", "how do I search code"]));
    assert_eq!(out["silent"], false, "{out}");
    assert!(out["mine"][0]["text"].as_str().unwrap().contains("ripgrep"));
}

#[cfg(unix)]
#[test]
fn the_pointer_goes_through_a_symlinked_instruction_file_and_keeps_the_link() {
    let h = Home::new();
    let remote = bare_remote(&h);
    let dir = sync_machine(&h, &remote);
    let clone = h.data().join("sync").join("personal");
    std::fs::create_dir_all(&clone).unwrap();
    let real = h.dir.path().join("dotfiles-agents.md");
    std::fs::write(&real, "# Agents\n").unwrap();
    std::os::unix::fs::symlink(&real, clone.join("AGENTS.md")).unwrap();
    ok_json(roj_in(&h, &dir, "personal").args(["note", "I review before I commit", "--yes"]));
    assert!(
        std::fs::symlink_metadata(clone.join("AGENTS.md"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link stays a link"
    );
    assert!(
        read(&real).contains("ENTRY.md"),
        "the target gained the line"
    );
}

#[test]
fn a_learned_line_names_a_count_and_only_the_newest_five_runs() {
    let h = Home::new();
    two_packs(&h);
    let dir = project(&h, "app");
    let (other, pack) = (
        "other/test-driven-development",
        "pack/test-driven-development",
    );
    let mut runs = Vec::new();
    for _ in 0..7 {
        runs.push(run_with(&h, &dir, "work", &[other], "bug", "done"));
    }
    run_with(&h, &dir, "work", &[pack], "bug", "done");
    let id = ok_json(roj_in(&h, &dir, "work").arg("learn"))["proposals"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok_json(roj_in(&h, &dir, "work").args(["learn", "--accept", &id, "--yes"]));
    let opinions = read(&local_root(&h, "work").join("OPINIONS.md"));
    let newest: Vec<&str> = runs.iter().rev().take(5).map(String::as_str).collect();
    assert!(
        opinions.contains(&format!(
            "evidence: 7 of 8 runs, latest {})",
            newest.join(", ")
        )),
        "{opinions}"
    );
}

#[test]
fn after_a_sync_conflict_a_line_the_other_machine_deleted_stays_deleted() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = sync_machine(&a, &remote);
    let dir_b = sync_machine(&b, &remote);
    ok_json(roj_in(&a, &dir_a, "personal").args(["note", "an old opinion", "--yes"]));
    ok_json(roj_in(&a, &dir_a, "personal").arg("sync"));
    ok_json(roj_in(&b, &dir_b, "personal").arg("sync"));

    // Machine B drops the old opinion and adds its own; machine A adds one beside it.
    let file_b = b.data().join("sync").join("personal").join("OPINIONS.md");
    let kept: Vec<String> = read(&file_b)
        .lines()
        .filter(|l| !l.contains("an old opinion"))
        .map(str::to_string)
        .collect();
    std::fs::write(&file_b, kept.join("\n") + "\n").unwrap();
    ok_json(roj_in(&b, &dir_b, "personal").args(["note", "b opinion", "--yes"]));
    ok_json(roj_in(&b, &dir_b, "personal").arg("sync"));
    ok_json(roj_in(&a, &dir_a, "personal").args(["note", "a opinion", "--yes"]));
    ok_json(roj_in(&a, &dir_a, "personal").arg("sync"));

    let opinions = read(&a.data().join("sync").join("personal").join("OPINIONS.md"));
    assert!(
        opinions.contains("a opinion") && opinions.contains("b opinion"),
        "{opinions}"
    );
    assert!(!opinions.contains("an old opinion"), "{opinions}");
}
