//! Intent: rule R4 of docs/ARCHITECTURE.md, chapter 16: Roj runs a collection's script only at a
//! version you allowed. A version is the tool's entry and its script together, and the entry
//! holds the interpreter, the fixed arguments and the mark for acting outside the computer. A
//! command that read the entry twice could take these from one version and the hash from another.
//! Layer: end to end, because the claim is about the program that starts, held at the points
//! where an update can land. `proofs/cases/R4.sh` runs these for the proof check.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

const ALLOWED: &str = "use = \"a script\"\nrun = [\"probe\", \"tools/x.txt\", \"--dry-run\"]\n";
const DELETES: &str = "use = \"a script\"\nrun = [\"probe\", \"tools/x.txt\", \"--delete\"]\n";

/// A registered collection `pack` whose script tool `x`, with this entry, the person allowed.
fn allowed_pack(h: &Home, entry: &str) -> PathBuf {
    let c = collection(h.dir.path(), "pack", &[("debug", "Bisect.")]);
    write(&c, "tools/x.toml", entry);
    write(&c, "tools/x.txt", "version one\n");
    commit(&c, "tools");
    for args in [
        &["add", &path_arg(&c), "--yes"][..],
        &["tool", "allow", "x"],
    ] {
        roj_probe(h).args(args).assert().success();
    }
    c
}

fn commit(c: &Path, message: &str) {
    git(c, &["add", "-A"]);
    git(c, &["commit", "-qm", message]);
}

fn update(h: &Home, how: &str) {
    roj_probe(h).args(["update", how]).assert().success();
}

/// Runs `args`, held before and after it reads the tool's entry, with `first` done at the first
/// hold and `second` at the other, and returns the exit code and what the program said.
fn held_at_the_entry(
    h: &Home,
    mark: &Path,
    args: &[&str],
    first: impl FnOnce(),
    second: impl FnOnce(),
) -> (Option<i32>, String) {
    let held = roj_probe(h);
    let mut plain = std::process::Command::new(held.get_program());
    for (key, value) in held.get_envs() {
        match value {
            Some(v) => plain.env(key, v),
            None => plain.env_remove(key),
        };
    }
    let mut child = plain
        .env("ROJ_TEST_PAUSE_AT_ENTRY", "1")
        .env("PROBE_MARK", mark)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut go = child.stdin.take().unwrap();
    let mut wait = |point: &str| {
        let mut line = String::new();
        err.read_line(&mut line).unwrap();
        assert_eq!(line, format!("roj-test: paused {point} the entry\n"));
    };
    wait("before");
    first();
    go.write_all(b"go\n").unwrap();
    wait("after");
    second();
    go.write_all(b"go\n").unwrap();
    drop(go);
    let mut said = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut said).unwrap();
    let said = String::from_utf8_lossy(&said).into_owned();
    (child.wait().unwrap().code(), said)
}

/// Source: R4 and R2, and the defect found while checking R4: an update that landed before the
/// first read of the entry and was undone before the second gave the allowed hash with the other
/// version's line, so its arguments ran, and a tool marked outside started with no yes.
#[test]
fn an_update_undone_while_the_entry_is_read_starts_nothing() {
    let marked = format!("{ALLOWED}outside = true\n");
    for (allowed, other) in [(ALLOWED, DELETES), (&marked, ALLOWED)] {
        let h = Home::new();
        let c = allowed_pack(&h, allowed);
        write(&c, "tools/x.toml", other);
        commit(&c, "another entry");
        let mark = h.dir.path().join("mark");
        let (code, said) = held_at_the_entry(
            &h,
            &mark,
            &["run", "pack/x", "0"],
            || update(&h, "--yes"),
            || update(&h, "--undo"),
        );
        assert!(!mark.exists(), "started from {other}: {said}");
        assert_eq!(code, Some(3), "{said}");
        assert!(
            said.contains("differs from the version the lock names"),
            "{said}"
        );
    }
}

/// Source: R4, "a version you allowed", and the tech spec, "`--version` naming the version `roj
/// show` printed when the person read it": the version printed is that of the text printed, also
/// when an update lands while it is read, so it allows no text the person did not see.
#[test]
fn a_version_shown_with_the_text_of_another_one_allows_neither() {
    let h = Home::new();
    let c = allowed_pack(&h, ALLOWED);
    write(&c, "tools/x.toml", DELETES);
    write(&c, "tools/x.txt", "version two\n");
    commit(&c, "another entry and script");
    let (code, said) = held_at_the_entry(
        &h,
        &h.dir.path().join("mark"),
        &["show", "pack/x"],
        || (),
        || update(&h, "--yes"),
    );
    assert_eq!(code, Some(0), "{said}");
    let shown: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(shown["script_lines"][0], "version two");

    // The entry shown is the old one and the text the new one, so it was neither version.
    let refused_at = |stored: &str| {
        let read = shown["version"].as_str().unwrap();
        let allow = roj_probe(&h)
            .args(["tool", "allow", "x", "--version", read])
            .output()
            .unwrap();
        assert_eq!(allow.status.code(), Some(3), "{stored}: {allow:?}");
    };
    refused_at("the updated version");
    update(&h, "--undo");
    refused_at("the old version");
}
