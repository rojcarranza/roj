//! Intent: the approved packaging plan, "build.rs reads the commit from `.cargo_vcs_info.json` when
//! built from a package, and never takes the commit of an unrelated Git repository around it".
//! Layer: the real build script, compiled and run on its own as cargo runs it.
//!
//! Intent: the fixed bug that cargo compiled roj again at every build in a Git worktree, and never
//! again after a commit in a plain clone, so `roj version` named the commit before it.
//! Layer: cargo and Git themselves, on a package that is only the real build script and one line.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::support::{git, json, path_arg, write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const PACKAGED: &str = "3adabf5c1e0d4f7a9b2c6e8d0f1a3b5c7d9e2f40";

/// Where the crate's folder is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    /// Roj's own repository: tracked, at its own path.
    Checkout,
    /// An unrelated repository that does not track it, at the path it has in Roj's.
    Untracked,
    /// An unrelated repository that tracks it, as a vendored crate is.
    Vendored,
    NoRepository,
}

/// What `.cargo_vcs_info.json` holds, and the commit it names.
fn infos() -> [(Option<String>, Option<&'static str>); 6] {
    let info = |git: &str| {
        Some(format!(
            "{{\n  \"git\": {git},\n  \"path_in_vcs\": \"crates/roj\"\n}}"
        ))
    };
    [
        (None, None),
        (
            info(&format!("{{\n    \"sha1\": \"{PACKAGED}\"\n  }}")),
            Some("3adabf5"),
        ),
        (
            info(&format!(
                "{{\n    \"sha1\": \"{PACKAGED}\",\n    \"dirty\": true\n  }}"
            )),
            Some("3adabf5"),
        ),
        (info("{}"), None),
        (info("{ \"sha1\": \"3adabf5\" }"), None),
        (Some(String::new()), None),
    ]
}

/// Every mix of place, package files and a `GIT_DIR` that names an unrelated repository, 96 in all.
#[test]
fn the_commit_is_the_packages_or_the_checkouts_and_never_an_unrelated_repositorys() {
    let scratch = TempDir::new().unwrap();
    let root = scratch.path();
    let script = root.join(format!("build-script{}", std::env::consts::EXE_SUFFIX));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("build.rs");
    let compiled = Command::new("rustc")
        .args(["--edition", "2024", "-o"])
        .args([&script, &source])
        .status()
        .unwrap();
    assert!(compiled.success());

    let unrelated = root.join("unrelated");
    write(&unrelated, "notes.md", "another project\n");
    git(&unrelated, &["init", "-q"]);
    git(&unrelated, &["add", "-A"]);
    git(&unrelated, &["commit", "-qm", "unrelated"]);

    let mut cases = 0;
    for (place, repo, below) in [
        (Place::Checkout, "roj", "crates/roj"),
        (Place::Untracked, "untracked", "crates/roj"),
        (Place::Vendored, "vendored", "vendor/roj"),
        (Place::NoRepository, "plain", "crates/roj"),
    ] {
        let repo = root.join(repo);
        let dir = repo.join(below);
        write(&dir, "build.rs", "fn main() {}\n");
        write(&repo, "README.md", "a project\n");
        let tracked = if place == Place::Untracked {
            "README.md"
        } else {
            "-A"
        };
        let mut head = String::new();
        if place != Place::NoRepository {
            git(&repo, &["init", "-q"]);
            git(&repo, &["add", tracked]);
            git(&repo, &["commit", "-qm", "start"]);
            head = git(&repo, &["rev-parse", "HEAD"]);
        }
        for (info, named) in infos() {
            for original in [false, true] {
                for (file, text) in [
                    (".cargo_vcs_info.json", info.as_deref()),
                    ("Cargo.toml.orig", original.then_some("[package]\n")),
                ] {
                    match text {
                        Some(text) => write(&dir, file, text),
                        None => drop(std::fs::remove_file(dir.join(file))),
                    }
                }
                for in_a_hook in [false, true] {
                    let mut run = Command::new(&script);
                    run.current_dir(&dir)
                        .env("CARGO_MANIFEST_DIR", &dir)
                        // The scratch folder may itself be inside a repository.
                        .env("GIT_CEILING_DIRECTORIES", root)
                        .env_remove("GIT_DIR");
                    if in_a_hook {
                        run.env("GIT_DIR", path_arg(&unrelated.join(".git")));
                    }
                    let out = String::from_utf8(run.output().unwrap().stdout).unwrap();
                    let want = match named {
                        Some(commit) => commit,
                        None if place == Place::Checkout && info.is_none() && !original => {
                            &head[..7]
                        }
                        None => "unknown",
                    };
                    assert!(
                        out.contains(&format!("cargo:rustc-env=ROJ_COMMIT={want}\n")),
                        "{place:?}, info {info:?}, original {original}, hook {in_a_hook}: \
                         wanted {want}\n{out}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 96);
}

/// A clone of a repository that holds the real build script where Roj's has it.
fn checkout(root: &Path) -> PathBuf {
    let repo = root.join("roj");
    let dir = repo.join("crates/roj");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("build.rs");
    write(&dir, "build.rs", &std::fs::read_to_string(script).unwrap());
    write(
        &dir,
        "Cargo.toml",
        "[package]\nname = \"roj\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n",
    );
    write(
        &dir,
        "src/main.rs",
        "fn main() { print!(\"{}\", env!(\"ROJ_COMMIT\")); }\n",
    );
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "first"]);
    git(&repo, &["commit", "-qm", "second", "--allow-empty"]);
    repo
}

/// Builds the package in `repo`: whether cargo reused the build before it, and the commit the
/// program names.
fn build(repo: &Path) -> (bool, String) {
    let target = repo.with_extension("target");
    let out = Command::new("cargo")
        .args(["build", "--offline", "--message-format", "json"])
        .arg("--target-dir")
        .arg(&target)
        // Set for the run of the tests, it would hold what both of these tests build, under one
        // name, and cargo would take the one's program for the other's.
        .env("CARGO_BUILD_BUILD_DIR", &target)
        .current_dir(repo.join("crates/roj"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let made = out
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(json)
        .find(|message| message["executable"].is_string())
        .expect("cargo names the program it built");
    let program = Command::new(made["executable"].as_str().unwrap())
        .output()
        .unwrap();
    (
        made["fresh"].as_bool().unwrap(),
        String::from_utf8(program.stdout).unwrap(),
    )
}

/// Moves `HEAD` in each way Git has, building twice after each: the program names the commit
/// checked out, and when `reuses`, the second build, with nothing changed, reuses the first.
fn follows_head(repo: &Path, reuses: bool) {
    let branch = git(repo, &["branch", "--show-current"]);
    for moved in [
        &["status"][..],
        &["commit", "-qm", "third", "--allow-empty"],
        &["commit", "-qm", "third, again", "--allow-empty", "--amend"],
        &["reset", "-q", "--hard", "HEAD~1"],
        &["checkout", "-q", "--detach", "HEAD~1"],
        &["checkout", "-q", &branch],
        // The branch then has no file of its own until the next commit.
        &["pack-refs", "--all"],
        &["commit", "-qm", "fourth", "--allow-empty"],
    ] {
        git(repo, moved);
        let head = git(repo, &["rev-parse", "HEAD"])[..7].to_string();
        assert_eq!(build(repo).1, head, "the commit after git {moved:?}");
        let (fresh, named) = build(repo);
        assert_eq!(
            named, head,
            "the commit of a second build after git {moved:?}"
        );
        assert!(
            fresh || !reuses,
            "a second build after git {moved:?} compiled again with nothing changed"
        );
    }
}

#[test]
fn a_clone_builds_again_only_when_its_commit_changes() {
    let scratch = TempDir::new().unwrap();
    follows_head(&checkout(scratch.path()), true);
}

#[test]
fn a_worktree_builds_again_only_when_its_commit_changes() {
    let scratch = TempDir::new().unwrap();
    let tree = scratch.path().join("tree");
    git(
        &checkout(scratch.path()),
        &["worktree", "add", "-q", "-b", "work", &path_arg(&tree)],
    );
    follows_head(&tree, true);
}

#[test]
fn a_clone_whose_git_keeps_no_log_of_head_still_names_its_commit() {
    let scratch = TempDir::new().unwrap();
    let repo = checkout(scratch.path());
    git(&repo, &["config", "core.logAllRefUpdates", "false"]);
    std::fs::remove_dir_all(repo.join(".git/logs")).unwrap();
    follows_head(&repo, false);
}
