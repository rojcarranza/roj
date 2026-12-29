//! Intent: the approved plan for automatic publishing, "skip a version already on crates.io, so a
//! rerun after a partial failure finishes the rest", and a rehearsal that uploads nothing.
//! The release and the gate run the script on Linux, so the test runs there.
#![cfg(target_os = "linux")]
// A broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

/// Each crate with the place crates.io's index keeps it.
const CRATES: [(&str, &str); 3] = [
    ("roj", "3/r/roj"),
    ("roj-core", "ro/j-/roj-core"),
    ("roj-wiki", "ro/j-/roj-wiki"),
];

/// What crates.io lists for the version of this checkout.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Listed {
    No,
    Yes,
    Yanked,
}

/// Stand-ins for `curl`, which answers from `index/`, and for `cargo publish`, which notes its
/// arguments; every other cargo command is the real one.
struct CratesIo {
    dir: TempDir,
}

impl CratesIo {
    fn new() -> CratesIo {
        let crates_io = CratesIo {
            dir: TempDir::new().unwrap(),
        };
        crates_io.program(
            "curl",
            "for address; do :; done\nexec cat \"$SCRATCH/index/${address#https://index.crates.io/}\"\n",
        );
        crates_io.program(
            "cargo",
            "[ \"$1\" = publish ] || exec \"$REAL_CARGO\" \"$@\"\n\
             printf '%s\\n' \"$@\" >\"$SCRATCH/published\"\n",
        );
        crates_io
    }

    fn program(&self, name: &str, body: &str) {
        let path = self.dir.path().join("bin").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/usr/bin/env bash\n{body}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn list(&self, place: &str, name: &str, listed: Listed) {
        let line = |version: &str, yanked: bool| {
            format!(
                "{{\"name\":\"{name}\",\"vers\":\"{version}\",\"deps\":[],\"cksum\":\"00\",\"features\":{{}},\"yanked\":{yanked}}}\n"
            )
        };
        let mut lines = line("0.0.1", false);
        if listed != Listed::No {
            lines += &line(env!("CARGO_PKG_VERSION"), listed == Listed::Yanked);
        }
        let file = self.dir.path().join("index").join(place);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, lines).unwrap();
    }

    /// Runs the script, and returns its output and the arguments `cargo publish` got, if it ran.
    fn publish(&self, args: &[&str]) -> (Output, Option<Vec<String>>) {
        let published = self.dir.path().join("published");
        let _ = fs::remove_file(&published);
        let path = std::env::var("PATH").unwrap();
        let output = Command::new("bash")
            .arg("scripts/publish-crates.sh")
            .args(args)
            .env("SCRATCH", self.dir.path())
            .env("REAL_CARGO", env!("CARGO"))
            .env(
                "PATH",
                format!("{}:{path}", self.dir.path().join("bin").display()),
            )
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .output()
            .unwrap();
        let ran = fs::read_to_string(published)
            .ok()
            .map(|text| text.lines().map(str::to_owned).collect());
        (output, ran)
    }
}

/// Rule: whatever an earlier run left on crates.io, a run asks cargo for exactly the crates whose
/// version is not there, and only the upload leaves out `--dry-run`. Checked for each of the 27
/// mixes of three crates that are not there, there or yanked.
#[test]
fn a_run_takes_exactly_the_crates_crates_io_lacks() {
    let crates_io = CratesIo::new();
    let all = [Listed::No, Listed::Yes, Listed::Yanked];
    for mix in 0..27 {
        let states = [all[mix % 3], all[mix / 3 % 3], all[mix / 9]];
        for ((name, place), listed) in CRATES.iter().zip(states) {
            crates_io.list(place, name, listed);
        }
        let missing: Vec<&str> = (0..3)
            .filter(|i| states[*i] == Listed::No)
            .map(|i| CRATES[i].0)
            .collect();
        for (args, how) in [(&[][..], "--dry-run"), (&["--upload"], "--no-verify")] {
            let (output, ran) = crates_io.publish(args);
            assert!(output.status.success(), "{states:?}: {output:?}");
            let Some(ran) = ran else {
                assert!(missing.is_empty(), "{states:?}: cargo publish did not run");
                continue;
            };
            assert_eq!(ran[..3], ["publish", "--locked", how], "{states:?}");
            let mut packages: Vec<&str> = ran[3..]
                .iter()
                .map(String::as_str)
                .filter(|arg| *arg != "--package")
                .collect();
            packages.sort_unstable();
            assert_eq!(packages, missing, "{states:?}");
            assert!(
                !packages.is_empty(),
                "{states:?}: cargo would take every crate"
            );
        }
    }
}

/// Same rule, when crates.io gives no version list for one crate: that is not taken for "not
/// there", whether the request fails or its answer is empty, a web page or some other JSON.
#[test]
fn no_version_list_from_crates_io_uploads_nothing() {
    let answers = [
        None,
        Some(""),
        Some("<html><body>503 Service Unavailable</body></html>\n"),
        Some("{\"errors\":[{\"detail\":\"try again later\"}]}\n"),
    ];
    for (silent, silent_place) in CRATES {
        for answer in answers {
            let crates_io = CratesIo::new();
            for (name, place) in CRATES {
                crates_io.list(place, name, Listed::No);
            }
            let file = crates_io.dir.path().join("index").join(silent_place);
            match answer {
                Some(text) => fs::write(file, text).unwrap(),
                None => fs::remove_file(file).unwrap(),
            }
            let (output, ran) = crates_io.publish(&["--upload"]);
            assert_eq!(ran, None, "{silent}, {answer:?}");
            assert_eq!(
                output.status.code(),
                Some(1),
                "{silent}, {answer:?}: {output:?}"
            );
        }
    }
}
