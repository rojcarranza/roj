//! Intent: ROJ-95's sync findings S1 to S5. A `roj forget` on a sync profile must hold for every
//! computer, in any order of syncs: each computer drops the matching runs from its own shard
//! when it next syncs (a synced forget rule), a note line deleted by hand stays deleted on the
//! computer that deleted it, and forget never discards a hand edit in the clone.
//! Layer: end to end, two scratch homes and a real bare Git repository, as in the reproductions
//! of ROJ-95 (`repro-sync.sh`, traces 1 to 3).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::{Path, PathBuf};

fn bare_remote(h: &Home) -> PathBuf {
    let dir = h.dir.path().join("memory.git");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "--bare", "-b", "main"]);
    dir
}

fn machine(h: &Home, remote: &Path) -> PathBuf {
    register(h, &real_pack(h));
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

fn load(h: &Home, dir: &Path, need: &str) -> String {
    ok_json(roj_in(h, dir, "personal").args(["load", "pack/refactoring", "--need", need]))["run"]
        .as_str()
        .unwrap()
        .to_string()
}

fn done(h: &Home, dir: &Path, run: &str) {
    ok_json(roj_in(h, dir, "personal").args(["done", "--run", run, "--outcome", "done"]));
}

fn sync(h: &Home, dir: &Path) {
    ok_json(roj_in(h, dir, "personal").arg("sync"));
}

fn clone_of(h: &Home) -> PathBuf {
    h.data().join("sync").join("personal")
}

/// Run ids in the repository as a fresh clone shows them.
fn remote_ids(h: &Home, remote: &Path, name: &str) -> Vec<String> {
    let dir = h.dir.path().join(name);
    git(
        h.dir.path(),
        &["clone", "-q", &path_arg(remote), &path_arg(&dir)],
    );
    let mut ids = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir.join("journal")) {
        for e in entries {
            for l in journal_lines(&e.unwrap().path()) {
                ids.push(l["id"].as_str().unwrap().to_string());
            }
        }
    }
    ids.sort();
    ids
}

fn runs(h: &Home, dir: &Path) -> u64 {
    ok_json(roj_in(h, dir, "personal").arg("history"))["profiles"][0]["runs"]
        .as_u64()
        .unwrap()
}

fn forget_app(h: &Home, dir: &Path) {
    ok_json(roj_in(h, dir, "personal").args(["forget", "--project", "app", "--yes"]));
}

/// Source: ROJ-95 S1, trace 1. Another computer was still writing the run when it was forgotten.
#[test]
fn a_run_another_computer_is_still_writing_stays_forgotten() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    let dir_b = machine(&b, &remote);
    let x = load(&b, &dir_b, "client work");
    sync(&b, &dir_b);
    sync(&a, &dir_a);

    forget_app(&a, &dir_a);
    done(&b, &dir_b, &x);
    sync(&b, &dir_b);
    sync(&a, &dir_a);

    assert_eq!(remote_ids(&a, &remote, "peek1"), Vec::<String>::new());
    assert_eq!(runs(&a, &dir_a), 0);
    assert_eq!(runs(&b, &dir_b), 0);
}

/// Source: ROJ-95 S2, trace 3. The run was not pushed yet when the other computer forgot.
#[test]
fn a_run_not_yet_pushed_when_another_computer_forgets_is_forgotten_too() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    let dir_b = machine(&b, &remote);
    let x = load(&b, &dir_b, "client work");

    forget_app(&a, &dir_a);
    done(&b, &dir_b, &x);
    sync(&b, &dir_b);
    sync(&a, &dir_a);

    assert_eq!(remote_ids(&a, &remote, "peek2"), Vec::<String>::new());
}

/// Source: ROJ-95 S1: a run that began after the forget is not covered by it.
#[test]
fn a_run_that_begins_after_the_forget_is_kept() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    let dir_b = machine(&b, &remote);
    load(&b, &dir_b, "before");
    sync(&b, &dir_b);
    forget_app(&a, &dir_a);
    // Run ids carry the time to the second.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let later = load(&b, &dir_b, "after");
    sync(&b, &dir_b);
    sync(&a, &dir_a);
    assert_eq!(remote_ids(&a, &remote, "peek3"), vec![later]);
}

fn append_note(h: &Home, dir: &Path, text: &str) {
    ok_json(roj_in(h, dir, "personal").args(["note", text, "--yes"]));
}

fn opinions(h: &Home) -> String {
    std::fs::read_to_string(clone_of(h).join("OPINIONS.md")).unwrap()
}

/// Source: ROJ-95 S3, trace 2. The computer that deleted the line syncs second.
#[test]
fn a_note_line_deleted_by_hand_stays_deleted_when_that_computer_syncs_second() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    let dir_b = machine(&b, &remote);
    append_note(&a, &dir_a, "an old opinion");
    sync(&a, &dir_a);
    sync(&b, &dir_b);

    let file = clone_of(&a).join("OPINIONS.md");
    let kept: Vec<String> = opinions(&a)
        .lines()
        .filter(|l| !l.contains("an old opinion"))
        .map(str::to_string)
        .collect();
    std::fs::write(&file, kept.join("\n") + "\n").unwrap();
    append_note(&b, &dir_b, "b opinion");
    sync(&b, &dir_b);
    sync(&a, &dir_a);
    sync(&b, &dir_b);

    for h in [&a, &b] {
        let text = opinions(h);
        assert!(!text.contains("an old opinion"), "{text}");
        assert!(text.contains("b opinion"), "{text}");
    }
}

/// Source: ROJ-95 S5. A hand edit in the clone, made while forget's push is refused, must
/// survive: forget no longer resets the clone to the remote.
#[cfg(unix)]
#[test]
fn forget_keeps_a_hand_edit_in_the_clone_when_its_push_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let a = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    append_note(&a, &dir_a, "an opinion");
    load(&a, &dir_a, "to forget");
    sync(&a, &dir_a);

    let flag = a.dir.path().join("declined-once");
    let notes = clone_of(&a).join("OPINIONS.md");
    let hook = remote.join("hooks/pre-receive");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nif [ ! -f '{0}' ]; then touch '{0}'; echo '- by hand' >> '{1}'; echo 'remote moved on' >&2; exit 1; fi\n",
            flag.display(),
            notes.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    forget_app(&a, &dir_a);
    assert!(flag.exists(), "the hook never declined a push");
    assert!(opinions(&a).contains("- by hand"), "{}", opinions(&a));
}

/// Source: ROJ-95 S4. A project store merges by union, so a branch that kept appending to a run
/// another branch forgot would bring its lines back. The forget rule travels with the journal.
#[test]
fn a_project_store_merge_does_not_bring_a_forgotten_run_back() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    std::fs::write(dir.join("roj.toml"), "[memory]\nstore = \"project\"\n").unwrap();
    let run = ok_json(roj_in(&h, &dir, "personal").args([
        "load",
        "pack/refactoring",
        "--need",
        "x",
    ]))["run"]
        .as_str()
        .unwrap()
        .to_string();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "run started"]);
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    done(&h, &dir, &run);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "run done"]);
    git(&dir, &["checkout", "-q", "-"]);

    forget_app(&h, &dir);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "forget"]);
    git(&dir, &["merge", "-q", "--no-edit", "feature"]);

    assert_eq!(runs(&h, &dir), 0);
}
