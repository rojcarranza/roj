//! Intent: the approved packaging plan, "build.rs reads the commit from `.cargo_vcs_info.json` when
//! built from a package, and never takes the commit of an unrelated Git repository around it".
//! Layer: the real build script, compiled and run on its own as cargo runs it.

use crate::support::{git, path_arg, write};
use std::path::Path;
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
