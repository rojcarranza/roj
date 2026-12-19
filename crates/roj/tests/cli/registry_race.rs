//! Intent: ROJ-95 findings R1 and R2 on the registry. Two roj commands at once that change
//! the registry (add, update, update --undo, remove) all take effect (R1), and a command
//! killed part-way leaves nothing half done once the next command has run (R2).
//! Source: the TLA+ reproductions in ROJ-95 (`repro-add-add`, `repro-update-add`,
//! `repro-crash-update`) and the captain's "lock file with a re-read under it, plus an
//! intent record the next command rolls back".
//! Layer: end to end, because each fact is about files two real programs write.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::{Path, PathBuf};

fn listed(h: &Home) -> serde_json::Value {
    json(&h.roj().arg("list").assert().success().get_output().stdout)
}

fn skill(listed: &serde_json::Value, name: &str) -> Option<serde_json::Value> {
    listed["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .cloned()
}

fn add(h: &Home, c: &Path) {
    h.roj()
        .args(["add", &path_arg(c), "--yes"])
        .assert()
        .success();
}

fn moved(c: &Path, skill: &str, line: &str) -> String {
    write(
        c,
        &format!("skills/{skill}/SKILL.md"),
        &skill_md(skill, line),
    );
    git(c, &["commit", "-qam", line]);
    head(c)
}

/// Everything the registry is made of: files and their bytes, without scratch folders a killed
/// command may leave and without empty folders, which hold nothing to be half done.
fn registry(h: &Home) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    let mut all = snapshot(&h.config());
    all.extend(
        snapshot(&h.data())
            .into_iter()
            .filter(|(k, _)| !k.starts_with("tmp")),
    );
    let files: Vec<String> = all
        .iter()
        .filter(|(_, v)| v.is_some())
        .map(|(k, _)| k.clone())
        .collect();
    all.retain(|k, v| v.is_some() || files.iter().any(|f| f.starts_with(&format!("{k}/"))));
    all
}

#[cfg(unix)]
mod concurrent {
    use super::*;
    use std::process::Output;

    /// A `git` that stops the first call of the command that carries `ROJ_TEST_GATE` until the
    /// test releases it, so one command is known to be in the middle of its fetch.
    fn shim(h: &Home) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let real = String::from_utf8(
            std::process::Command::new("sh")
                .args(["-c", "command -v git"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        let bin = h.dir.path().join("shim");
        std::fs::create_dir_all(&bin).unwrap();
        let script = format!(
            "#!/bin/sh\nif [ -n \"$ROJ_TEST_GATE\" ] && [ ! -e \"$ROJ_TEST_GATE/started\" ]; then\n  : > \"$ROJ_TEST_GATE/started\"\n  while [ ! -e \"$ROJ_TEST_GATE/release\" ]; do sleep 0.05; done\nfi\nexec {} \"$@\"\n",
            real.trim()
        );
        std::fs::write(bin.join("git"), script).unwrap();
        std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let gate = h.dir.path().join("gate");
        std::fs::create_dir_all(&gate).unwrap();
        (bin, gate)
    }

    fn command(h: &Home, args: &[&str], bin: &Path, gate: Option<&Path>) -> assert_cmd::Command {
        let mut cmd = h.roj();
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        cmd.env("PATH", path).args(args);
        if let Some(g) = gate {
            cmd.env("ROJ_TEST_GATE", g);
        }
        cmd
    }

    /// Runs `held` and, once it is stopped inside its fetch, `other`; then lets `held` go on.
    /// A command that waits for the registry lock is still waiting when `held` is released.
    pub(super) fn race(h: &Home, held: &[&str], other: &[&str]) -> (Output, Output) {
        let (bin, gate) = shim(h);
        let mut first = command(h, held, &bin, Some(&gate));
        let mut second = command(h, other, &bin, None);
        let t1 = std::thread::spawn(move || first.output().unwrap());
        for _ in 0..400 {
            if gate.join("started").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            gate.join("started").exists(),
            "the held command never fetched"
        );
        let t2 = std::thread::spawn(move || second.output().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(1500));
        std::fs::write(gate.join("release"), "").unwrap();
        (t1.join().unwrap(), t2.join().unwrap())
    }

    pub(super) fn both_ok(a: &Output, b: &Output) {
        for o in [a, b] {
            assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
        }
    }
}

/// Source: ROJ-95 R1, `repro-add-add`: the slower add saved the lock it read before the
/// faster one finished, so the faster collection's skill was left unmanaged.
#[cfg(unix)]
#[test]
fn two_adds_at_once_register_both_collections() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    let (first, second) = concurrent::race(
        &h,
        &["add", &path_arg(&alpha_repo), "--yes"],
        &["add", &path_arg(&beta_repo), "--yes"],
    );
    concurrent::both_ok(&first, &second);
    let l = listed(&h);
    assert_eq!(skill(&l, "alpha/alpha-skill").unwrap()["state"], "current");
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
    let lock = std::fs::read_to_string(h.config().join("roj.lock")).unwrap();
    assert!(lock.contains("alpha/alpha-skill") && lock.contains("beta/beta-skill"));
}

/// Source: ROJ-95 R1, `repro-update-add`: an update that finished during a slow add was
/// overwritten, leaving the skill behind and its undo refused.
#[cfg(unix)]
#[test]
fn an_update_during_an_add_is_kept_and_can_be_undone() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    let new = moved(&alpha_repo, "alpha-skill", "First, reworded.");
    let (first, second) = concurrent::race(
        &h,
        &["add", &path_arg(&beta_repo), "--yes"],
        &["update", "alpha", "--yes"],
    );
    concurrent::both_ok(&first, &second);
    let l = listed(&h);
    let alpha = skill(&l, "alpha/alpha-skill").unwrap();
    assert_eq!(alpha["state"], "current");
    assert_eq!(alpha["commit"], new);
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
    h.roj().args(["update", "--undo"]).assert().success();
}

/// Source: ROJ-95 R1 (RemoveAdd): a removal during a slow add came back with the add's save.
#[cfg(unix)]
#[test]
fn a_removal_during_an_add_stays_removed() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    let (first, second) = concurrent::race(
        &h,
        &["add", &path_arg(&beta_repo), "--yes"],
        &["remove", "alpha/alpha-skill"],
    );
    concurrent::both_ok(&first, &second);
    let l = listed(&h);
    assert!(skill(&l, "alpha/alpha-skill").is_none(), "{l}");
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
    h.roj().args(["remove", "--undo"]).assert().success();
    assert!(skill(&listed(&h), "alpha/alpha-skill").is_some());
}

/// Source: ROJ-95 R1 (UndoAdd): an update undone during a slow add was written back.
#[cfg(unix)]
#[test]
fn an_update_undo_during_an_add_stays_undone() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    let beta_repo = collection(h.dir.path(), "beta", &[("beta-skill", "Second.")]);
    add(&h, &alpha_repo);
    let old = head(&alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    h.roj()
        .args(["update", "alpha", "--yes"])
        .assert()
        .success();
    let (first, second) = concurrent::race(
        &h,
        &["add", &path_arg(&beta_repo), "--yes"],
        &["update", "--undo"],
    );
    concurrent::both_ok(&first, &second);
    let l = listed(&h);
    assert_eq!(skill(&l, "alpha/alpha-skill").unwrap()["commit"], old);
    assert_eq!(skill(&l, "beta/beta-skill").unwrap()["state"], "current");
}

/// Runs `args` killed after its 1st, 2nd, 3rd ... write of the intent record, until one run
/// ends on its own. After each kill the next command must find the registry as it was
/// before the command started (R2). Returns how many kills were tried.
#[cfg(debug_assertions)]
fn killed_everywhere(h: &Home, args: &[&str]) -> usize {
    let before = registry(h);
    let before_list = listed(h);
    for n in 1..60 {
        let out = h
            .roj()
            .env("ROJ_TEST_ABORT_AFTER_INTENT_WRITES", n.to_string())
            .args(args)
            .output()
            .unwrap();
        if out.status.success() {
            assert!(n > 3, "the command never reached its intent record");
            return n - 1;
        }
        assert!(
            out.status.code().is_none(),
            "failed instead of killed: {out:?}"
        );
        let after_list = listed(h);
        assert_eq!(after_list, before_list, "after a kill at write {n}");
        assert_unchanged(&before, &registry(h));
    }
    panic!("never finished");
}

/// Source: ROJ-95 R2, `repro-crash-update`: a kill between install and lock save left the
/// skill behind with no undo record.
#[cfg(debug_assertions)]
#[test]
fn a_killed_update_is_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    killed_everywhere(&h, &["update", "alpha", "--yes"]);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
    h.roj().args(["update", "--undo"]).assert().success();
}

/// Source: ROJ-95 R2 (CrashAdd): a kill after the copies were made left an unmanaged skill.
#[cfg(debug_assertions)]
#[test]
fn a_killed_add_is_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    killed_everywhere(&h, &["add", &path_arg(&alpha_repo), "--yes"]);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
}

/// Source: ROJ-95 R2 (CrashRemove): a kill part-way left a skill missing from the store
/// but still in the lock.
#[cfg(debug_assertions)]
#[test]
fn a_killed_removal_and_its_undo_are_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    killed_everywhere(&h, &["remove", "alpha/alpha-skill"]);
    assert!(skill(&listed(&h), "alpha/alpha-skill").is_none());
    killed_everywhere(&h, &["remove", "--undo"]);
    assert_eq!(
        skill(&listed(&h), "alpha/alpha-skill").unwrap()["state"],
        "current"
    );
}

/// Source: ROJ-95 R2 (the crash model of update, undo): an undo killed part-way must not half undo.
#[cfg(debug_assertions)]
#[test]
fn a_killed_update_undo_is_rolled_back_by_the_next_command() {
    let h = Home::new();
    let alpha_repo = collection(h.dir.path(), "alpha", &[("alpha-skill", "First.")]);
    add(&h, &alpha_repo);
    let old = head(&alpha_repo);
    moved(&alpha_repo, "alpha-skill", "First, reworded.");
    h.roj()
        .args(["update", "alpha", "--yes"])
        .assert()
        .success();
    killed_everywhere(&h, &["update", "--undo"]);
    let alpha = skill(&listed(&h), "alpha/alpha-skill").unwrap();
    assert_eq!(
        (alpha["state"].as_str(), alpha["commit"].as_str()),
        (Some("current"), Some(old.as_str()))
    );
}
