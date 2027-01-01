//! Intent: the owner's two picks from the development review of January 1, 2027, as issue #313
//! words them: the quick check runs dod's first part and stops with the name of a missing tool,
//! and on Linux its tests keep their files in memory and leave none behind.
#![cfg(unix)]

use std::fs;
use std::io::{Error, Result};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

/// A folder holding the real script, with stand-ins for what it starts. Each notes that it ran.
struct Checkout {
    dir: TempDir,
}

impl Checkout {
    fn new() -> Result<Checkout> {
        let checkout = Checkout {
            dir: TempDir::new()?,
        };
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/quick-check.sh");
        let script = fs::read_to_string(real)?;
        checkout.program("scripts/quick-check.sh", &script)?;
        checkout.program("scripts/plan-first.sh", "#!/bin/sh\necho plan >>ran\n")?;
        checkout.program("scripts/lint.sh", "#!/bin/sh\necho lint >>ran\n")?;
        // The tests leave a file in their temporary folder, as a stopped test does, and note
        // the folder; they fail while the file `fail` exists.
        checkout.program(
            "bin/cargo",
            "#!/bin/sh\necho \"cargo $1\" >>ran\n[ \"$1\" = nextest ] || exit 0\n\
             echo left >\"$TMPDIR/left\" && echo \"$TMPDIR\" >folder\n[ ! -e fail ]\n",
        )?;
        Ok(checkout)
    }

    /// Adds mise as it is with one pinned tool missing: it installs the tool unless told not
    /// to, and dod refuses by name a tool that is still missing.
    fn mise_without_a_pinned_tool(&self) -> Result<()> {
        self.program(
            "bin/mise",
            "#!/bin/sh\n[ \"$*\" = 'exec -- dod check --static' ] || exit 64\n\
             [ \"$MISE_EXEC_AUTO_INSTALL\" = false ] || { echo install >>ran; exit 0; }\n\
             echo 'shfmt is not on the search path' >&2\nexit 1\n",
        )
    }

    #[cfg(target_os = "linux")]
    fn mise_with_every_tool(&self) -> Result<()> {
        self.program("bin/mise", "#!/bin/sh\necho dod >>ran\n")
    }

    fn program(&self, path: &str, text: &str) -> Result<()> {
        let path = self.dir.path().join(path);
        fs::create_dir_all(path.parent().ok_or(Error::other("no folder"))?)?;
        fs::write(&path, text)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
    }

    fn check(&self) -> Result<(Output, String)> {
        let _ = fs::remove_file(self.dir.path().join("ran"));
        let bin = self.dir.path().join("bin");
        let output = Command::new("bash")
            .arg("scripts/quick-check.sh")
            // Without the caller's own folders, so no mise of this computer is found.
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env_remove("MISE_EXEC_AUTO_INSTALL")
            .current_dir(self.dir.path())
            .output()?;
        Ok((output, self.read("ran")?))
    }

    fn read(&self, file: &str) -> Result<String> {
        fs::read_to_string(self.dir.path().join(file))
    }
}

#[test]
fn a_missing_tool_stops_the_quick_check_and_is_named() -> Result<()> {
    let checkout = Checkout::new()?;
    for (tool, named) in [
        ("mise", "mise: command not found"),
        ("shfmt", "shfmt is not on the search path"),
    ] {
        if tool == "shfmt" {
            checkout.mise_without_a_pinned_tool()?;
        }
        let (output, ran) = checkout.check()?;
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{tool}: {said}");
        assert!(said.contains(named), "{tool}: {said}");
        assert_eq!(
            ran, "plan\n",
            "{tool}: nothing is installed or run after it"
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn the_quick_check_keeps_test_files_in_memory_and_removes_them() -> Result<()> {
    let checkout = Checkout::new()?;
    checkout.mise_with_every_tool()?;
    let every_step = "plan\ndod\nlint\ncargo nextest\ncargo test\ncargo deny\n";
    for (passes, steps) in [
        (true, every_step),
        (false, "plan\ndod\nlint\ncargo nextest\n"),
    ] {
        if !passes {
            fs::write(checkout.dir.path().join("fail"), "")?;
        }
        let (output, ran) = checkout.check()?;
        assert_eq!((output.status.success(), ran.as_str()), (passes, steps));
        let folder = checkout.read("folder")?;
        assert!(folder.starts_with("/dev/shm/"), "{folder}");
        assert!(!Path::new(folder.trim()).exists(), "{folder} is left");
    }
    Ok(())
}
