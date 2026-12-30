//! Intent: a person whose Git writes Windows line ends can run the proof check, which refuses a
//! proof file whose text is not the committed one. The bug: such a clone had all 41 proof files
//! refused, and nothing here had Git write them that way. Layer: Git writing the files, since
//! this repository's part is what Git does with them; the refusal itself is tested in
//! rojcarranza/skills, where `scripts/proofs.sh` comes from.
//! Also that every test a replay in `proofs/cases/` runs exists on each system (issue #265).
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::Path;
use tempfile::TempDir;

/// Bounded: every file Git tracks under `proofs/`, written with `core.autocrlf` on, as Git for
/// Windows sets it. Git converts line ends the same way on every system.
#[test]
fn git_writes_each_proof_file_as_committed_where_it_writes_windows_line_ends() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = git(&root, &["ls-files", "--stage", "proofs"]);
    let committed: Vec<(&str, &str)> = listed
        .lines()
        .map(|line| {
            let (entry, file) = line.split_once('\t').unwrap();
            (entry.split(' ').nth(1).unwrap(), file)
        })
        .collect();
    assert!(!committed.is_empty(), "proofs/ moved: name its new place");
    let files = committed.iter().map(|(_, file)| *file);

    let clone = TempDir::new().unwrap();
    let prefix = format!("--prefix={}/", clone.path().display());
    let write = ["-c", "core.autocrlf=true", "checkout-index", &prefix, "--"];
    git(
        &root,
        &write.into_iter().chain(files.clone()).collect::<Vec<_>>(),
    );

    let hash = ["hash-object", "--no-filters", "--"];
    let written = git(
        clone.path(),
        &hash.into_iter().chain(files).collect::<Vec<_>>(),
    );
    let changed: Vec<&str> = written
        .lines()
        .zip(&committed)
        .filter(|(written, (committed, _))| written != committed)
        .map(|(_, (_, file))| *file)
        .collect();
    assert!(changed.is_empty(), "written with other text: {changed:?}");
}

/// Source: issue #265: a replay counts the tests that passed, and some of the tests it names
/// existed on macOS and Linux only, so the proof check refused their rules on Windows.
#[test]
fn every_test_of_the_program_that_a_replay_names_exists_on_this_system() {
    let listed = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .output()
        .unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    let here: Vec<&str> = listed
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .collect();

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../proofs/cases");
    let mut wanted = Vec::new();
    for file in std::fs::read_dir(folder).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|e| e != "sh") {
            continue;
        }
        let script = std::fs::read_to_string(&file).unwrap().replace("\\\n", " ");
        let runs = script
            .lines()
            .filter_map(|line| line.split_once("-p roj --test cli -- --exact "));
        for (_, tests) in runs {
            let names = tests
                .split_whitespace()
                .take_while(|word| !word.starts_with('>'));
            wanted.extend(names.map(str::to_string));
        }
    }
    assert!(
        !wanted.is_empty(),
        "no replay names a test: say how they do"
    );
    wanted.retain(|name| !here.contains(&name.as_str()));
    assert!(wanted.is_empty(), "not on this system: {wanted:?}");
}
