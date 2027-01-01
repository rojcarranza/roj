//! Intent: before every merge the macOS job's check runs on an own Mac and its result is
//! recorded, so the record must say what happened. It runs a commit's code without a sandbox, so
//! only a commit on a branch of the project itself may run.
//! Issue #313: the job keeps its temporary files in memory, which a Mac gives only as a disk.
//! Off a Mac, stand-ins say that this is one, so a pull request's Linux tests cover it too.
#![cfg(unix)]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

use crate::support::{NO_GIT_SETTINGS, git};

/// The job's steps, in the order it runs them.
const STEPS: [&str; 5] = ["fmt", "clippy", "nextest", "intent", "install"];
/// Where the check asks for the project's branches.
const PROJECT: &str = "https://github.com/rojcarranza/roj";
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
/// the `fail` file. Git's settings there send the project's address to the folder `project.git`,
/// which is also `origin`.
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
        if !cfg!(target_os = "macos") {
            let uname = "case $1 in -m) echo arm64 ;; *) echo Darwin ;; esac\n";
            mac.program(&format!("{PATH_BIN}/uname"), uname);
            mac.program(&format!("{PATH_BIN}/sw_vers"), "echo 27.3\n");
        }
        // On a Mac too, so no test makes a real disk. The file `disks` lists the disks in use,
        // and a mounted one holds the file `in-memory`.
        mac.program(
            &format!("{PATH_BIN}/hdiutil"),
            "[ ! -e \"$CARGO_HOME/no-disk\" ] || exit 1\n\
             case $1 in\n\
             attach) echo /dev/disk7 | tee \"$CARGO_HOME/disks\" ;;\n\
             detach) [ \"${*: -1}\" = /dev/disk7 ] && rm \"$CARGO_HOME/disks\" ;;\n\
             esac\n",
        );
        mac.program(
            &format!("{PATH_BIN}/newfs_apfs"),
            "[ \"$3\" = /dev/disk7 ]\n",
        );
        mac.program(&format!("{PATH_BIN}/diskutil"), "touch \"$4/in-memory\"\n");

        let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts");
        fs::create_dir_all(mac.repo().join("scripts")).unwrap();
        for name in ["mac-check.sh", "macos-job.sh"] {
            fs::copy(scripts.join(name), mac.repo().join("scripts").join(name)).unwrap();
        }
        mac.program("repo/scripts/check-intent.sh", &step("intent"));
        mac.program("repo/scripts/install-smoke.sh", &step("install"));

        mac.git(&["init", "--quiet", "--initial-branch=main"]);
        mac.commit("the job");
        let project = mac.bare("project.git");
        mac.git(&["config", &format!("url.{project}.insteadOf"), PROJECT]);
        mac.git(&["remote", "add", "origin", &project]);
        mac.git(&["push", "--quiet", "origin", "main"]);
        mac
    }

    /// Makes an empty bare repository called `name`, and returns its path.
    fn bare(&self, name: &str) -> String {
        let path = self.dir.path().join(name).to_str().unwrap().to_owned();
        self.git(&["init", "--quiet", "--bare", "--initial-branch=main", &path]);
        path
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

    fn git(&self, args: &[&str]) -> String {
        fs::create_dir_all(self.repo()).unwrap();
        git(&self.repo(), args)
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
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

#[test]
fn the_mac_check_keeps_temporary_files_in_memory_and_gives_the_memory_back() {
    let mac = Mac::new();
    let cargo_home = mac.dir.path().join("cargo-home");
    mac.program(
        "repo/scripts/check-intent.sh",
        "[ -e \"$TMPDIR/in-memory\" ] && echo intent >>\"$CARGO_HOME/ran\"\n",
    );
    mac.commit("a step that needs its temporary folder in memory");
    mac.git(&["push", "--quiet", "origin", "main"]);
    for (failing, code) in [(&[][..], 0), (&["install"][..], 1)] {
        let (output, ran) = mac.check(failing);
        assert_eq!(
            (output.status.code(), ran),
            (Some(code), STEPS.map(str::to_owned).to_vec())
        );
        assert!(!cargo_home.join("disks").exists(), "the disk is left");
    }

    // The step stops the check itself, two programs above it, as a closed terminal does.
    mac.program(
        "repo/scripts/check-intent.sh",
        "kill -TERM $(ps -o ppid= -p $PPID)\n",
    );
    mac.commit("a step during which the check is stopped");
    mac.git(&["push", "--quiet", "origin", "main"]);
    let (output, ran) = mac.check(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(ran[..3], STEPS[..3]);
    assert!(!cargo_home.join("disks").exists(), "the disk is left");

    fs::write(cargo_home.join("no-disk"), "").unwrap();
    let (output, ran) = mac.check(&[]);
    assert_eq!((output.status.code(), ran), (Some(2), Vec::new()));
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .matches("state")
            .count(),
        0
    );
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

// The rule, over every place a commit of the clone can be in: a branch's tip, below it, or no
// branch, whichever repository the clone calls origin and whatever it fetches under that name.
#[test]
fn only_a_commit_on_a_branch_of_the_project_is_run() {
    let mac = Mac::new();
    let below = mac.commit("below the tip");
    let tip = mac.commit("the tip");
    mac.git(&[
        "push",
        "--quiet",
        "origin",
        "main:main",
        "HEAD:refs/heads/change",
    ]);
    let unpushed = mac.commit("not pushed");
    mac.git(&["checkout", "--quiet", "-b", "elsewhere"]);
    let stranger = mac.commit("a stranger's");
    // As GitHub keeps a pull request from a fork; a tag is no branch either.
    mac.git(&[
        "push",
        "--quiet",
        "origin",
        "HEAD:refs/pull/5/head",
        "HEAD:refs/tags/v1",
    ]);
    let project = mac.dir.path().join("project.git");
    let fork = mac.bare("fork.git");
    mac.git(&["push", "--quiet", &fork, "main", "elsewhere"]);

    for origin in [project.to_str().unwrap(), &fork] {
        for fetched in [
            "+refs/pull/*/head:refs/remotes/origin/pr/*",
            "+refs/heads/*:refs/remotes/origin/*",
        ] {
            mac.git(&["config", "remote.origin.url", origin]);
            mac.git(&[
                "config",
                "--replace-all",
                "remote.origin.fetch",
                "+refs/heads/main:refs/remotes/origin/main",
            ]);
            mac.git(&["config", "--add", "remote.origin.fetch", fetched]);
            mac.git(&["fetch", "--quiet", "--prune", "origin"]);
            for commit in [&tip, &below] {
                mac.git(&["checkout", "--quiet", "--detach", commit]);
                let (output, ran) = mac.check(&[]);
                let errors = String::from_utf8_lossy(&output.stderr);
                let text = String::from_utf8_lossy(&output.stdout);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{origin} {fetched}: {errors}"
                );
                assert!(text.contains(&format!("/statuses/{commit} ")), "{text}");
                assert_eq!(ran, STEPS, "{origin} {fetched}");
            }
            for commit in [&stranger, &unpushed] {
                mac.git(&["checkout", "--quiet", "--detach", commit]);
                let (output, ran) = mac.check(&[]);
                let errors = String::from_utf8_lossy(&output.stderr);
                assert_eq!(
                    ran,
                    Vec::<String>::new(),
                    "{origin} {fetched}: its code ran"
                );
                assert_eq!(
                    output.status.code(),
                    Some(2),
                    "{origin} {fetched}: {errors}"
                );
                assert_eq!(String::from_utf8_lossy(&output.stdout), "");
                assert!(
                    errors.contains(&format!("{commit} is on no branch of {PROJECT}")),
                    "{errors}"
                );
            }
        }
    }
}

// Intent: the check tests what the merge makes, so it takes `main` from the project too, also
// when the clone's own copy of `main` is a fork's or old.
#[test]
fn the_change_is_merged_into_the_projects_main() {
    let mac = Mac::new();
    let fork = mac.bare("fork.git");
    mac.git(&["push", "--quiet", &fork, "main"]);
    mac.git(&["push", "--quiet", "origin", "main:change"]);
    let later = mac.commit("later on main");
    mac.git(&["push", "--quiet", "origin", "main"]);
    mac.git(&["remote", "set-url", "origin", &fork]);
    mac.git(&["fetch", "--quiet", "origin"]);
    mac.git(&["checkout", "--quiet", "--detach", "HEAD~1"]);
    let (output, _) = mac.check(&[]);
    let text = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert!(
        text.contains(&format!("merged into main {}\"", &later[..7])),
        "{text}"
    );
}

// Intent: a project that does not answer gives nothing to record, whatever the clone holds.
#[test]
fn a_project_that_cannot_be_asked_stops_the_check_before_the_job() {
    let mac = Mac::new();
    fs::remove_dir_all(mac.dir.path().join("project.git")).unwrap();
    let (output, ran) = mac.check(&[]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert!(
        errors.contains(&format!("could not list the branches of {PROJECT}")),
        "{errors}"
    );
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
// Only on a Mac: another system may keep its own cargo in /usr/bin.
#[cfg(target_os = "macos")]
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
