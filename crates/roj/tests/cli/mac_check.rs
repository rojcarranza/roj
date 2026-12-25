//! Intent: when GitHub gives the macOS job no runner, the same check runs on an own Mac and
//! its result is recorded, so the record must say what happened.
#![cfg(target_os = "macos")]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

use crate::support::NO_GIT_SETTINGS;

/// The job's steps, in the order it runs them.
const STEPS: [&str; 5] = ["fmt", "clippy", "nextest", "intent", "install"];

/// A repository holding the two real scripts, with stand-ins for every tool and step they
/// start: each notes that it ran and fails when its name is in the `fail` file.
struct Mac {
    dir: TempDir,
}

impl Mac {
    fn new() -> Mac {
        let mac = Mac {
            dir: TempDir::new().unwrap(),
        };
        let step = |name: &str| {
            format!("echo {name} >>\"$CARGO_HOME/ran\"\n! grep -qx {name} \"$CARGO_HOME/fail\"\n")
        };
        mac.program(
            "cargo-home/bin/cargo",
            "case $1 in --version) exit 0 ;; esac\necho $1 >>\"$CARGO_HOME/ran\"\n\
             ! grep -qx $1 \"$CARGO_HOME/fail\"\n",
        );
        mac.program("cargo-home/bin/cargo-nextest", "exit 0\n");
        mac.program("cargo-home/bin/dist", "echo 'cargo-dist 0.34.0'\n");

        let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts");
        fs::create_dir_all(mac.repo().join("scripts")).unwrap();
        for name in ["mac-check.sh", "macos-job.sh"] {
            fs::copy(scripts.join(name), mac.repo().join("scripts").join(name)).unwrap();
        }
        mac.program("repo/scripts/check-intent.sh", &step("intent"));
        mac.program("repo/scripts/install-smoke.sh", &step("install"));

        mac.git(&["init", "--quiet", "--initial-branch=main"]);
        mac.commit("the job");
        let origin = mac.dir.path().join("origin.git");
        let origin = origin.to_str().unwrap();
        mac.git(&["init", "--quiet", "--bare", origin]);
        mac.git(&["remote", "add", "origin", origin]);
        mac.git(&["push", "--quiet", "origin", "main"]);
        mac
    }

    fn repo(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn program(&self, path: &str, body: &str) {
        let path = self.dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/usr/bin/env bash\n{body}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn git(&self, args: &[&str]) {
        fs::create_dir_all(self.repo()).unwrap();
        let status = Command::new("git")
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(args)
            .envs(NO_GIT_SETTINGS)
            .current_dir(self.repo())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message]);
    }

    /// Runs the check on `HEAD` with `failing` steps, and returns its output and the steps run.
    fn check(&self, failing: &[&str]) -> (Output, Vec<String>) {
        let cargo_home = self.dir.path().join("cargo-home");
        fs::write(cargo_home.join("fail"), failing.join("\n")).unwrap();
        fs::write(cargo_home.join("ran"), "").unwrap();
        let output = Command::new("bash")
            .arg("scripts/mac-check.sh")
            .envs(NO_GIT_SETTINGS)
            .env("CARGO_HOME", &cargo_home)
            .current_dir(self.repo())
            .output()
            .unwrap();
        let ran = fs::read_to_string(cargo_home.join("ran")).unwrap();
        (output, ran.lines().map(str::to_owned).collect())
    }
}

// The rule, over every set of failing steps: the record says success exactly when no step
// failed, and the install command is tried whatever failed before it.
#[test]
fn the_record_says_success_only_when_every_step_passed() {
    let mac = Mac::new();
    for set in 0..1u32 << STEPS.len() {
        let failing: Vec<&str> = (0..STEPS.len())
            .filter(|i| set & (1 << i) != 0)
            .map(|i| STEPS[i])
            .collect();
        let (output, ran) = mac.check(&failing);
        let text = String::from_utf8_lossy(&output.stdout);
        let (state, code) = if failing.is_empty() {
            ("success", 0)
        } else {
            ("failure", 1)
        };
        assert_eq!(output.status.code(), Some(code), "{failing:?}: {text}");
        assert!(
            text.contains(&format!("\"state\":\"{state}\"")),
            "{failing:?}: {text}"
        );
        // The first failure of the four chained steps ends them; the install still runs.
        let chained = STEPS[..4]
            .iter()
            .position(|step| failing.contains(step))
            .map_or(4, |first| first + 1);
        let mut expected = STEPS[..chained].to_vec();
        expected.push("install");
        assert_eq!(ran, expected, "{failing:?}");
    }
}

#[test]
fn a_commit_on_no_branch_of_origin_is_not_run() {
    let mac = Mac::new();
    mac.commit("not pushed");
    let (output, ran) = mac.check(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(ran, Vec::<String>::new());
}
