//! Intent: issue #159: with `owner/repo` registered, `roj update` and `roj outdated` failed in any
//! folder that holds a folder `owner/repo`. An address in Roj's files means the same from every
//! folder; only what a person types can name a folder below the current one.
//! Layer: end to end, because the current folder belongs to the running program.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::{Path, PathBuf};

const OLD: &str = "Tests first.";
const NEW: &str = "Tests first, then the smallest change.";
const NOT_ASKED_FOR: &str = "My own clone, with work in it.";

/// What a person has at `acme/pack` and `acme/memory` below the folder they run `roj` in.
#[derive(Clone, Copy, Debug)]
enum Below {
    Nothing,
    EmptyFolders,
    Clones,
}

/// The commands that fetch an address Roj has saved.
const COMMANDS: [&str; 7] = [
    "outdated",
    "update",
    "route --refresh",
    "doctor --fix",
    "add",
    "try",
    "sync",
];

struct Setup {
    h: Home,
    github: PathBuf,
    pack: PathBuf,
    /// Where the person keeps their clones, and runs `roj`.
    clones: PathBuf,
}

impl Setup {
    /// `acme/pack` registered and followed at its first commit, with a second one on GitHub.
    fn new(below: Below) -> Setup {
        let h = Home::new();
        let github = h.dir.path().join("github");
        let clones = h.dir.path().join("clones");
        std::fs::create_dir_all(&clones).unwrap();
        let skills = [("tdd", OLD), ("review", "Review a change.")];
        let pack = collection(&github, "acme/pack.git", &skills);
        ok_json(
            h.roj_github(&github)
                .args(["add", "acme/pack", "--follow", "--yes"]),
        );
        write(&pack, "skills/tdd/SKILL.md", &skill_md("tdd", NEW));
        git(&pack, &["commit", "-qam", "change"]);
        for name in ["acme/pack", "acme/memory"] {
            match below {
                Below::Nothing => {}
                Below::EmptyFolders => std::fs::create_dir_all(clones.join(name)).unwrap(),
                Below::Clones => {
                    collection(&clones, name, &[("tdd", NOT_ASKED_FOR)]);
                }
            }
        }
        Setup {
            h,
            github,
            pack,
            clones,
        }
    }

    fn roj(&self, args: &[&str]) -> assert_cmd::Command {
        let mut cmd = self.h.roj_github(&self.github);
        cmd.current_dir(&self.clones).args(args);
        cmd
    }

    /// Runs `command` and says what went wrong, if anything did.
    fn run(&self, command: &str) -> Result<(), String> {
        let ran = |args: &[&str]| {
            let out = self.roj(args).output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            if out.status.success() {
                Ok(text)
            } else {
                Err(text)
            }
        };
        let holds = |text: String, wanted: &str| {
            let found = text.contains(wanted);
            found
                .then_some(())
                .ok_or(format!("no {wanted:?} in {text}"))
        };
        let copy = self.h.work_copy("pack", "tdd");
        let copied = || std::fs::read_to_string(copy.join("SKILL.md")).unwrap_or_default();
        match command {
            "outdated" => holds(ran(&["outdated"])?, &head(&self.pack)),
            "update" => {
                ran(&["update", "--yes"])?;
                holds(copied(), NEW)
            }
            "route --refresh" => {
                ran(&["route", "--refresh", "tdd"])?;
                holds(copied(), NEW)
            }
            "doctor --fix" => {
                std::fs::remove_dir_all(&copy).unwrap();
                std::fs::remove_dir_all(self.h.data().join("store/pristine/pack")).unwrap();
                ran(&["doctor", "--fix"])?;
                holds(copied(), OLD)
            }
            "add" => {
                ran(&["remove", "pack/tdd"])?;
                ran(&["add", "pack", "--yes"])?;
                holds(copied(), OLD)
            }
            "try" => holds(ran(&["try", "pack/tdd"])?, NEW),
            "sync" => {
                let memory = self.github.join("acme/memory.git");
                std::fs::create_dir_all(&memory).unwrap();
                git(&memory, &["init", "-q", "--bare", "-b", "main"]);
                let setup = "setup --profile personal --memory sync --remote acme/memory";
                ran(&setup.split(' ').collect::<Vec<_>>())?;
                let mut load = self.roj(&["load", "pack/tdd", "--need", "a parser"]);
                ok_json(load.env("ROJ_PROFILE", "personal"));
                ran(&["sync", "--profile", "personal"])?;
                holds(git(&memory, &["branch", "--list"]), "main")
            }
            _ => unreachable!("{command}"),
        }
    }
}

fn every_command_fetches_from_github(below: Below) {
    let wrong: Vec<String> = COMMANDS
        .iter()
        .filter_map(|c| {
            Setup::new(below)
                .run(c)
                .err()
                .map(|e| format!("roj {c}: {e}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_saved_owner_repo_is_fetched_from_github_with_no_folder_of_that_name() {
    every_command_fetches_from_github(Below::Nothing);
}

#[test]
fn a_saved_owner_repo_is_fetched_from_github_beside_an_empty_folder_of_that_name() {
    every_command_fetches_from_github(Below::EmptyFolders);
}

#[test]
fn a_saved_owner_repo_is_fetched_from_github_beside_a_clone_of_that_name() {
    every_command_fetches_from_github(Below::Clones);
}

/// Source: issue #159, its other half: `roj add` still takes a local folder a person names, and
/// saves an address that means that folder from anywhere.
#[test]
fn a_folder_named_to_add_is_registered_as_that_folder() {
    for typed in ["acme/pack", "./acme/pack", "../clones/acme/pack"] {
        let s = Setup::new(Below::Clones);
        ok_json(&mut s.roj(&["remove", "pack"]));
        ok_json(&mut s.roj(&["add", typed, "--yes"]));
        let copy = s.h.work_copy("pack", "tdd").join("SKILL.md");
        let text = |file: &Path| std::fs::read_to_string(file).unwrap();
        assert!(text(&copy).contains(NOT_ASKED_FOR), "{typed}");

        let mine = s.clones.join("acme/pack");
        write(&mine, "skills/tdd/SKILL.md", &skill_md("tdd", "My next."));
        git(&mine, &["commit", "-qam", "mine"]);
        ok_json(s.roj(&["update", "--yes"]).current_dir(s.h.dir.path()));
        assert!(text(&copy).contains("My next."), "{typed}");
    }
}
