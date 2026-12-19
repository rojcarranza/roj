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

/// `n` finished runs of `skill` for a job of `kind`; returns their run ids.
fn habit(h: &Home, dir: &Path, profile: &str, skill: &str, kind: &str, n: usize) -> Vec<String> {
    (0..n)
        .map(|_| {
            let run = ok_json(
                roj_in(h, dir, profile).args(["load", skill, "--kind", kind, "--need", "work"]),
            )["run"]
                .as_str()
                .unwrap()
                .to_string();
            ok_json(roj_in(h, dir, profile).args(["done", "--run", &run, "--outcome", "done"]));
            run
        })
        .collect()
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
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let runs = habit(&h, &dir, "work", "pack/refactoring", "refactor", 3);

    let proposed = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(
        proposal_texts(&proposed),
        ["For refactor, I use pack/refactoring."]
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
        [
            "AGENTS.md",
            "ENTRY.md",
            "OPINIONS.md",
            "TOOLS.md",
            "VOICE.md"
        ]
    );
    let opinions = read(&root.join("OPINIONS.md"));
    let line = opinions
        .lines()
        .find(|l| l.starts_with("- For refactor"))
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
        line.ends_with(&format!("evidence: runs {})", runs.join(", "))),
        "{line}"
    );
    let pointer = read(&root.join("AGENTS.md"));
    assert_eq!(pointer.lines().count(), 1);
    assert!(pointer.contains("ENTRY.md"));
    // Written, so no longer proposed.
    let again = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    assert_eq!(again["proposals"].as_array().unwrap().len(), 0);
}

#[test]
fn a_dropped_skill_and_an_override_of_a_preference_are_proposed_as_opinions() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    ok_json(
        h.roj()
            .args(["add", "--prefer", "refactor=pack/writing-plans"]),
    );
    habit(&h, &dir, "work", "pack/refactoring", "refactor", 3);
    for _ in 0..3 {
        let run = ok_json(roj_in(&h, &dir, "work").args([
            "load",
            "pack/brainstorming",
            "--kind",
            "idea",
        ]))["run"]
            .as_str()
            .unwrap()
            .to_string();
        ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &run, "--outcome", "dropped"]));
    }
    let out = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    let texts = proposal_texts(&out);
    assert!(
        texts.contains(
            &"For refactor, I choose pack/refactoring over pack/writing-plans, which my settings name."
                .to_string()
        ),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"For idea, I drop pack/brainstorming.".to_string()),
        "{texts:?}"
    );
}

#[test]
fn a_profile_learns_only_from_its_own_journal() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let work = habit(&h, &dir, "work", "pack/refactoring", "refactor", 3);
    let personal = habit(&h, &dir, "personal", "pack/brainstorming", "idea", 3);

    let w = ok_json(roj_in(&h, &dir, "work").arg("learn"));
    let p = ok_json(roj_in(&h, &dir, "personal").arg("learn"));
    assert_eq!(
        proposal_texts(&w),
        ["For refactor, I use pack/refactoring."]
    );
    assert_eq!(proposal_texts(&p), ["For idea, I use pack/brainstorming."]);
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
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    write(&dir, "roj.toml", "[memory]\nstore = \"project\"\n");
    habit(&h, &dir, "work", "pack/refactoring", "refactor", 3);
    habit(&h, &dir, "personal", "pack/brainstorming", "idea", 3);
    let p = ok_json(roj_in(&h, &dir, "personal").arg("learn"));
    assert_eq!(proposal_texts(&p), ["For idea, I use pack/brainstorming."]);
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
    register(&h, &real_pack(&h));
    habit(&h, &dir, "work", "pack/refactoring", "refactor", 3);
    let id = ok_json(roj_in(&h, &dir, "work").arg("learn"))["proposals"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, e) = fails(roj_in(&h, &dir, "work").args(["learn", "--accept", &id, "--yes"]));
    assert_eq!(e["error"]["kind"], "refused");
    assert_eq!(read(&root.join("OPINIONS.md")), mine);
}

#[test]
fn a_project_store_keeps_the_four_files_in_the_project_root_with_one_pointer_line() {
    let h = Home::new();
    let dir = project(&h, "app");
    write(&dir, "roj.toml", "[memory]\nstore = \"project\"\n");
    write(&dir, "AGENTS.md", "# Agents\nBe brief.\n");
    ok_json(roj_in(&h, &dir, "work").args(["note", "I review before I commit", "--yes"]));
    for f in FOUR {
        assert!(dir.join(f).is_file(), "{f} sits in the project root");
    }
    assert!(!dir.join("notes").exists());
    let agents = read(&dir.join("AGENTS.md"));
    assert_eq!(agents.lines().count(), 3, "{agents}");
    assert!(agents.starts_with("# Agents\nBe brief.\n") && agents.contains("ENTRY.md"));
    ok_json(roj_in(&h, &dir, "work").args(["note", "Another", "--yes"]));
    assert_eq!(
        read(&dir.join("AGENTS.md")),
        agents,
        "the pointer is added once"
    );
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
