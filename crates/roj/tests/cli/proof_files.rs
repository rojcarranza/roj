//! Intent: a person whose Git writes Windows line ends can run the proof check, which refuses a
//! proof file whose text is not the committed one. The bug: such a clone had all 41 proof files
//! refused, and nothing here had Git write them that way. Layer: Git writing the files, since
//! this repository's part is what Git does with them; the refusal itself is tested in
//! rojcarranza/skills, where `scripts/proofs.sh` comes from.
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
