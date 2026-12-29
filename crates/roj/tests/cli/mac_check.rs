//! Intent: before every merge the macOS job's check runs on an own Mac and its result is
//! recorded, so the record must say what happened.
#![cfg(target_os = "macos")]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

use crate::support::NO_GIT_SETTINGS;

/// The job's steps, in the order it runs them.
const STEPS: [&str; 5] = ["fmt", "clippy", "nextest", "intent", "install"];
/// The programs the job takes from the Mac.
const TOOLS: [&str; 5] = [
    "cargo",
    "cargo-nextest",
    "cargo-clippy",
    "cargo-fmt",
    "rustc",
];
/// Where a Mac keeps them by default, under the scratch folder.
const CARGO_BIN: &str = "cargo-home/bin";
/// A folder on the caller's `PATH`, as a Nix profile or Homebrew folder is.
const PATH_BIN: &str = "profile/bin";

/// A repository holding the two real scripts, with stand-ins for every tool and step they
/// start: each notes that it ran and the limits it was given, and fails when its name is in
/// the `fail` file.
struct Mac {
    dir: TempDir,
}

/// Shell that notes, for `step`, how many processors cargo and nextest are told to use.
fn note_limits(step: &str) -> String {
    format!(
        "echo \"{step} ${{CARGO_BUILD_JOBS:-all}} ${{NEXTEST_TEST_THREADS:-all}}\" \
         >>\"$CARGO_HOME/limits\"\n"
    )
}

impl Mac {
    fn new() -> Mac {
        let mac = Mac {
            dir: TempDir::new().unwrap(),
        };
        // `not-needed` is a caller's program the job must not see; if it does, its path
        // turns up among the steps run.
        let step = |name: &str| {
            format!(
                "command -v not-needed >>\"$CARGO_HOME/ran\"\n\
                 echo {name} >>\"$CARGO_HOME/ran\"\n{}\
                 ! grep -qx {name} \"$CARGO_HOME/fail\"\n",
                note_limits(name)
            )
        };
        mac.rustup(CARGO_BIN);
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

    /// Puts the tools in `folder` as rustup installs them: links to one program that goes by
    /// the name it was started as.
    fn rustup(&self, folder: &str) {
        self.program(
            &format!("{folder}/rustup"),
            &[
                "case ${0##*/} in rustup) exit 97 ;; cargo) ;; *) exit 0 ;; esac\n\
                 case $1 in --version) exit 0 ;; esac\necho $1 >>\"$CARGO_HOME/ran\"\n",
                &note_limits("$1"),
                "! grep -qx $1 \"$CARGO_HOME/fail\"\n",
            ]
            .concat(),
        );
        for tool in TOOLS {
            symlink("rustup", self.dir.path().join(folder).join(tool)).unwrap();
        }
    }

    fn remove(&self, folder: &str, tool: &str) {
        fs::remove_file(self.dir.path().join(folder).join(tool)).unwrap();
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
        self.check_on(failing, None)
    }

    /// The same, with `MAC_CHECK_PROCESSORS` set to `processors`.
    fn check_on(&self, failing: &[&str], processors: Option<&str>) -> (Output, Vec<String>) {
        let cargo_home = self.dir.path().join("cargo-home");
        fs::write(cargo_home.join("fail"), failing.join("\n")).unwrap();
        fs::write(cargo_home.join("ran"), "").unwrap();
        fs::write(cargo_home.join("limits"), "").unwrap();
        let mut command = Command::new("bash");
        match processors {
            Some(number) => command.env("MAC_CHECK_PROCESSORS", number),
            None => command.env_remove("MAC_CHECK_PROCESSORS"),
        };
        let output = command
            .arg("scripts/mac-check.sh")
            .envs(NO_GIT_SETTINGS)
            .env("CARGO_HOME", &cargo_home)
            // The caller's own limits, which the job must not take.
            .env("CARGO_BUILD_JOBS", "9")
            .env("NEXTEST_TEST_THREADS", "9")
            // Without the test runner's own folders, so no tool of this computer is found.
            .env(
                "PATH",
                format!(
                    "{}:/usr/bin:/bin:/usr/sbin:/sbin",
                    self.dir.path().join(PATH_BIN).display()
                ),
            )
            .current_dir(self.repo())
            .output()
            .unwrap();
        let ran = fs::read_to_string(cargo_home.join("ran")).unwrap();
        (output, ran.lines().map(str::to_owned).collect())
    }

    /// The limits each step of the last check was given: its name, cargo's and nextest's.
    fn limits(&self) -> Vec<String> {
        let limits = fs::read_to_string(self.dir.path().join("cargo-home/limits")).unwrap();
        limits.lines().map(str::to_owned).collect()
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

// Intent: the check runs on a Mac whose rustup comes from Nix or Homebrew, where
// `$CARGO_HOME/bin` holds no tools, and takes nothing else from the caller's folders.
#[test]
fn tools_only_on_the_callers_path_run_the_job_without_the_rest_of_that_folder() {
    let mac = Mac::new();
    for tool in TOOLS {
        mac.remove(CARGO_BIN, tool);
    }
    mac.rustup(PATH_BIN);
    mac.program("profile/bin/not-needed", "exit 0\n");
    let (output, ran) = mac.check(&[]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert_eq!(ran, STEPS);
}

// Intent: a tool in `$CARGO_HOME/bin` is used before one on the caller's `PATH`.
#[test]
fn a_tool_in_cargo_home_wins_over_one_on_the_path() {
    let mac = Mac::new();
    for tool in TOOLS {
        mac.program(&format!("{PATH_BIN}/{tool}"), "exit 1\n");
    }
    let (output, ran) = mac.check(&[]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert_eq!(ran, STEPS);
}

// Intent: a Mac without a tool gives nothing to record, rather than a failed job.
#[test]
fn a_tool_found_nowhere_stops_the_check_before_the_job() {
    for tool in TOOLS {
        let mac = Mac::new();
        mac.remove(CARGO_BIN, tool);
        let (output, ran) = mac.check(&[]);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{tool}: {errors}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{tool}");
        assert!(
            errors.contains(&format!("{tool} is not in ")),
            "{tool}: {errors}"
        );
        assert_eq!(ran, Vec::<String>::new(), "{tool}");
    }
}

// Intent: the Mac keeps room for other work: every step builds and tests on 4 processors, or
// on the number the caller gives, whatever limits the caller's own shell has.
#[test]
fn every_step_keeps_to_the_processors_the_check_may_use() {
    let mac = Mac::new();
    for (given, used) in [(None, "4"), (Some("6"), "6")] {
        let (output, _) = mac.check_on(&[], given);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{given:?}: {errors}");
        assert_eq!(
            mac.limits(),
            STEPS.map(|step| format!("{step} {used} {used}")),
            "{given:?}"
        );
    }
}

// Intent: a limit cargo or nextest would refuse gives nothing to record, rather than a failed job.
#[test]
fn a_limit_that_is_no_number_of_processors_stops_the_check_before_the_job() {
    let mac = Mac::new();
    for given in ["0", "-2", "four"] {
        let (output, ran) = mac.check_on(&[], Some(given));
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{given}: {errors}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{given}");
        assert!(errors.contains("MAC_CHECK_PROCESSORS"), "{given}: {errors}");
        assert_eq!(ran, Vec::<String>::new(), "{given}");
    }
}
