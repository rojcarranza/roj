//! Intent: the author's choice that the push hook runs the quick checks, so a commit whose
//! lint fails is not pushed; and issue #154, a release tag passes the hook.
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

use crate::support::{NO_GIT_SETTINGS, git, path_arg, write};

/// A clone with the real hook turned on and a stand-in for the lint steps, which notes that
/// it ran and fails while the file `fail` exists. `main` is already on origin.
struct Clone {
    dir: TempDir,
}

impl Clone {
    fn new() -> Clone {
        let clone = Clone {
            dir: TempDir::new().unwrap(),
        };
        let repo = clone.repo();
        let hook = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.githooks/pre-push");
        std::fs::create_dir_all(repo.join(".githooks")).unwrap();
        std::fs::copy(hook, repo.join(".githooks/pre-push")).unwrap();
        write(
            &repo,
            "scripts/lint.sh",
            "#!/bin/sh\necho ran >>ran\n[ ! -e fail ]\n",
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                repo.join("scripts/lint.sh"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        let origin = clone.dir.path().join("origin.git");
        git(
            clone.dir.path(),
            &["init", "-q", "--bare", &path_arg(&origin)],
        );
        git(&repo, &["init", "-q", "--initial-branch=main"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "main"]);
        git(&repo, &["remote", "add", "origin", &path_arg(&origin)]);
        git(&repo, &["push", "-q", "origin", "main"]);
        git(&repo, &["config", "core.hooksPath", ".githooks"]);
        clone
    }

    fn repo(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn commit(&self) {
        git(&self.repo(), &["commit", "-qm", "work", "--allow-empty"]);
    }

    /// Pushes `refspec`, and returns whether the push went through and how often lint ran.
    fn push(&self, refspec: &str) -> (bool, usize) {
        let ran = self.repo().join("ran");
        let _ = std::fs::remove_file(&ran);
        let status = Command::new("git")
            .args(["push", "-q", "origin", refspec])
            .envs(NO_GIT_SETTINGS)
            .current_dir(self.repo())
            .status()
            .unwrap();
        let ran = std::fs::read_to_string(ran).unwrap_or_default();
        (status.success(), ran.lines().count())
    }
}

#[test]
fn a_new_commit_is_pushed_only_when_lint_passes() {
    let clone = Clone::new();
    clone.commit();
    write(&clone.repo(), "fail", "");
    assert_eq!(clone.push("HEAD:refs/heads/fix/work"), (false, 1));
    std::fs::remove_file(clone.repo().join("fail")).unwrap();
    assert_eq!(clone.push("HEAD:refs/heads/fix/work"), (true, 1));
}

#[test]
fn a_deletion_and_a_commit_already_on_main_skip_lint() {
    let clone = Clone::new();
    write(&clone.repo(), "fail", "");
    assert_eq!(clone.push("main:refs/heads/fix/old"), (true, 0));
    assert_eq!(clone.push(":refs/heads/fix/old"), (true, 0));
}

/// Every pair of a tag name and a place for its commit: only a version tag on main passes.
#[test]
fn a_tag_is_pushed_only_when_it_is_a_version_on_main() {
    let clone = Clone::new();
    let repo = clone.repo();
    git(&repo, &["switch", "-qc", "fix/work"]);
    clone.commit();
    let names = [
        ("v1.2.0", true),
        ("v10.20.30", true),
        ("v1.2", false),
        ("1.2.0", false),
        ("v1.2.0.1", false),
        ("v1.2.0-rc.1", false),
        ("release/v1.2.0", false),
        ("fix/work", false),
    ];
    for (place, on_main) in [("main", true), ("fix/work", false)] {
        for (name, version) in names {
            for annotated in [false, true] {
                let tag = format!("refs/tags/{name}");
                let commit = format!("refs/heads/{place}");
                if annotated {
                    git(&repo, &["tag", "-am", "release", name, &commit]);
                } else {
                    git(&repo, &["tag", name, &commit]);
                }
                let case = format!("{name} on {place}, annotated: {annotated}");
                let pushed = version && on_main;
                assert_eq!(clone.push(&tag), (pushed, 0), "{case}");
                if pushed {
                    assert_eq!(clone.push(&format!(":{tag}")), (true, 0), "delete {case}");
                }
                git(&repo, &["tag", "-d", name]);
            }
        }
    }
}
