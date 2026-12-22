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

fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// The cover rule compares a run's start in whole seconds with the forget's whole-second
/// moment (`started <= at`), so a run begun in the same second as the forget counts as
/// covered. Wait for the clock to leave that second.
fn wait_for_next_second() {
    let second = unix_secs();
    while unix_secs() == second {
        std::thread::yield_now();
    }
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
    wait_for_next_second();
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

#[cfg(unix)]
fn reject_pushes(remote: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let hook = remote.join("hooks/pre-receive");
    std::fs::write(&hook, "#!/bin/sh\necho 'remote moved on' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Source: the plan's "a forget that cannot push stays queued and says so", and ROJ-95 S1: the
/// queued rule must survive a notes conflict at the next sync and reach the other computer.
#[cfg(unix)]
#[test]
fn a_queued_forget_says_so_and_survives_a_notes_conflict_at_the_next_sync() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    let dir_b = machine(&b, &remote);
    append_note(&a, &dir_a, "an old opinion");
    sync(&a, &dir_a);
    sync(&b, &dir_b);
    let y = load(&b, &dir_b, "client work");

    reject_pushes(&remote);
    let (_, error) =
        fails(roj_in(&a, &dir_a, "personal").args(["forget", "--project", "app", "--yes"]));
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("recorded") && message.contains("not pushed"),
        "{message}"
    );
    assert_eq!(error["error"]["next"], "roj sync sends it");

    // Both computers now add a line to the same notes file, so A's rebase conflicts.
    std::fs::remove_file(remote.join("hooks/pre-receive")).unwrap();
    append_note(&a, &dir_a, "a opinion");
    append_note(&b, &dir_b, "b opinion");
    sync(&b, &dir_b);
    sync(&a, &dir_a);
    sync(&b, &dir_b);

    assert_eq!(remote_ids(&a, &remote, "peek4"), Vec::<String>::new());
    assert_eq!(runs(&b, &dir_b), 0, "{y}");
    assert!(opinions(&a).contains("b opinion") && opinions(&a).contains("a opinion"));
}

/// Source: the plan: "a late line of a forgotten run never reaches the repository". Git's
/// history of the repository, not only its head, must not hold the run.
#[test]
fn a_late_line_of_a_forgotten_run_never_reaches_the_repositorys_history() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote);
    let dir_b = machine(&b, &remote);
    let x = load(&b, &dir_b, "client work");
    sync(&a, &dir_a);
    forget_app(&a, &dir_a);
    done(&b, &dir_b, &x);

    let history = git(&remote, &["log", "--all", "-p"]);
    assert!(!history.contains(&x), "the run was already pushed");
    sync(&b, &dir_b);
    let history = git(&remote, &["log", "--all", "-p"]);
    assert!(
        !history.contains(&x),
        "a forgotten run reached the repository's history"
    );
}

/// Source: the plan: "`Journal::append` refuses to continue a covered run". A ledger's id is its
/// run's id, so loading with it after a forget would open the forgotten run again.
#[test]
fn a_forgotten_ledger_run_is_not_opened_again_by_load() {
    let a = Home::new();
    let remote = bare_remote(&a);
    let dir = machine(&a, &remote);
    let ledger = ok_json(
        roj_in(&a, &dir, "personal")
            .args(["ledger", "new", "--need", "ship it", "--kind", "feature"])
            .write_stdin(r#"{"mode":"playbook","touches":["src"],"steps":[{"job":"debug","skill":"pack/refactoring"}]}"#),
    );
    let id = ledger["id"].as_str().unwrap().to_string();
    forget_app(&a, &dir);

    let (_, error) =
        fails(roj_in(&a, &dir, "personal").args(["load", "pack/refactoring", "--run", &id]));
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("was forgotten"),
        "{error}"
    );
    assert_eq!(runs(&a, &dir), 0);
}

/// Source: docs/architecture.md, "`roj forget --profile work` removes one profile's history and
/// nothing else": in a project store, shared by two profiles, a merge that brings lines back
/// leaves the forgetting profile's run hidden and the other profile's run in view.
#[test]
fn a_project_store_forget_hides_only_its_own_profiles_runs() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    std::fs::write(dir.join("roj.toml"), "[memory]\nstore = \"project\"\n").unwrap();
    let mine = load(&h, &dir, "mine");
    let theirs =
        ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring", "--need", "t"]))["run"]
            .as_str()
            .unwrap()
            .to_string();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "runs started"]);
    git(&dir, &["checkout", "-q", "-b", "feature"]);
    done(&h, &dir, &mine);
    ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &theirs, "--outcome", "done"]));
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "runs done"]);
    git(&dir, &["checkout", "-q", "-"]);

    forget_app(&h, &dir);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "forget"]);
    git(&dir, &["merge", "-q", "--no-edit", "feature"]);

    assert_eq!(runs(&h, &dir), 0);
    let work = ok_json(roj_in(&h, &dir, "work").arg("history"));
    assert_eq!(work["profiles"][0]["runs"], 1, "{work}");
}

/// Source: the plan: say accurately what a sync forget did. A computer that sees no match still
/// pushed a rule, and the person is told the others apply it at their next sync.
#[test]
fn a_forget_that_finds_nothing_here_still_says_other_machines_apply_it_later() {
    let a = Home::new();
    let remote = bare_remote(&a);
    let dir = machine(&a, &remote);
    let out = ok_json(roj_in(&a, &dir, "personal").args(["forget", "--project", "app", "--yes"]));
    assert_eq!(out["other_machines_at_next_sync"], true, "{out}");
    let text = roj_in(&a, &dir, "personal")
        .args(["--format", "text", "forget", "--project", "app", "--yes"])
        .output()
        .unwrap();
    let text = String::from_utf8(text.stdout).unwrap();
    // The view wraps prose to the terminal's width, so the sentence may break across lines.
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(one_line.contains("at their next roj sync"), "{text}");
}
