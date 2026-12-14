//! Intent: the owner's check "the merge is compared with git merge-file on real skill edits".
//! Each case in `fixtures/merge/real` is one skill file that two people edited apart in a
//! public skills repository (its README names them). The test registers the base, puts one side in
//! the working copy and commits the other upstream, runs `roj update`, and compares the
//! working copy with what `git merge-file` itself gives for the same three files.
//! Layer: end to end, because the claim is about the file the real program writes.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;
use common::*;
use std::path::{Path, PathBuf};
use std::process::Command;

fn cases() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/merge/real");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    cases.sort();
    cases
}

/// `git merge-file -p mine base theirs`: the merged text, or `None` for a conflict.
fn git_merge(mine: &Path, base: &Path, theirs: &Path) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .args(["merge-file", "-p"])
        .args([mine, base, theirs])
        .output()
        .unwrap();
    match out.status.code() {
        Some(0) => Some(out.stdout),
        Some(n) if n > 0 => None,
        _ => panic!(
            "git merge-file failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

/// Writes `from`'s bytes to `to` with a new modification time. `std::fs::copy` keeps the
/// fixture's time on macOS, and a same-size file with an unchanged time looks unchanged to
/// `git commit -a`.
fn put(from: &Path, to: &Path) {
    std::fs::write(to, std::fs::read(from).unwrap()).unwrap();
}

#[test]
fn update_merges_real_skill_edits_exactly_as_git_merge_file_does() {
    let all = cases();
    assert_eq!(all.len(), 7, "seven committed cases");
    let mut conflicts = 0;
    for case in &all {
        // `path` names the file inside its skill folder, such as `my-skill/SKILL.md`.
        let path = std::fs::read_to_string(case.join("path")).unwrap();
        let (skill, rel) = path.trim().split_once('/').unwrap();
        let (base, mine, theirs) = (case.join("base"), case.join("mine"), case.join("theirs"));
        let expected = git_merge(&mine, &base, &theirs);

        let h = Home::new();
        let c = collection(h.dir.path(), "real", &[(skill, "A real skill.")]);
        let target = format!("skills/{skill}/{rel}");
        std::fs::create_dir_all(c.join(&target).parent().unwrap()).unwrap();
        put(&base, &c.join(&target));
        git(&c, &["add", "-A"]);
        git(&c, &["commit", "-qm", "base"]);
        h.roj()
            .args(["add", &path_arg(&c), "--yes"])
            .assert()
            .success();
        let work = h.work_copy("real", skill).join(rel);
        put(&mine, &work);
        put(&theirs, &c.join(&target));
        git(&c, &["commit", "-qam", "theirs"]);

        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(merged) = expected {
            h.roj().arg("update").assert().success();
            assert!(
                std::fs::read(&work).unwrap() == merged,
                "case {name}: roj's merge differs from git merge-file"
            );
        } else {
            conflicts += 1;
            h.roj().arg("update").assert().code(4);
            assert!(
                std::fs::read(&work).unwrap() == std::fs::read(&mine).unwrap(),
                "case {name}: a conflict must leave the working copy as it was"
            );
        }
    }
    assert_eq!(conflicts, 1, "case 01 is the one real conflict");
}
