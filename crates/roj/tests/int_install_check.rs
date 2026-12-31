//! Intent: `scripts/install-smoke.sh` runs the documented install line where no collection can be
//! fetched, and lets `roj doctor` name the skills that are then missing and no other problem (issue
//! #301). Layer: integration, because the script, the documents and the program have to agree.
//! The gate runs the script with real release files on Linux, Windows and a Mac; this one runs it
//! with a stand-in for the tool that builds them, on Linux alone.
#![cfg(target_os = "linux")]

use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

#[test]
fn the_install_check_lets_doctor_name_the_missing_skills_and_nothing_else() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = std::env::var_os("PATH").unwrap();
    let tools = [project.join("fixtures/install")].into_iter();
    let path = std::env::join_paths(tools.chain(std::env::split_paths(&path))).unwrap();
    // Whether the script passed on a computer that had `settings` as its roj.toml, and its lines.
    let install_check = |settings: &str| {
        let copy = tempfile::tempdir().unwrap();
        // Its own `target`, so that the release files of this checkout stay as they are.
        for shared in ["Cargo.toml", "rust-toolchain.toml", "docs", "crates"] {
            symlink(project.join(shared), copy.path().join(shared)).unwrap();
        }
        // Bash and not the script's own first line, since dod counts its lines only then.
        let ran = Command::new("bash")
            .arg(project.join("scripts/install-smoke.sh"))
            .current_dir(copy.path())
            .env("PATH", &path)
            .env("TMPDIR", copy.path())
            .env("ROJ_BUILT", env!("CARGO_BIN_EXE_roj"))
            .env("ROJ_SETTINGS", settings)
            .output()
            .unwrap();
        let printed = String::from_utf8([ran.stdout, ran.stderr].concat()).unwrap();
        (ran.status.success(), printed)
    };

    let (passed, printed) = install_check("");
    assert!(passed, "{printed}");
    for part in [
        "job receive-review: superpowers/receiving-code-review is not registered",
        "uninstall leaves a clean shell",
    ] {
        assert!(printed.contains(part), "{part}: {printed}");
    }

    let (passed, printed) = install_check("[[tool]]\nname = \"no-such-program\"\nuse = \"none\"");
    assert!(!passed, "{printed}");
    for part in [
        "tool no-such-program missing",
        "no problem but the skills they hold",
    ] {
        assert!(printed.contains(part), "{part}: {printed}");
    }
}
