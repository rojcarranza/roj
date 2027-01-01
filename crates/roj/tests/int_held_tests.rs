//! Intent: "A file that holds only tests and reaches a package is named by the lint steps that
//! run before a push, and a file named `tests.rs` or `*_tests.rs` in `roj-core` stays out without
//! being listed" (issue #312). Layer: integration, because the lint steps, the script, cargo and
//! the exclude list have to agree.
//! The gate runs the script on Linux alone, so the test runs there.
#![cfg(target_os = "linux")]

use std::error::Error;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

#[test]
fn a_test_only_file_that_a_package_would_hold_is_named() -> Result<(), Box<dyn Error>> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = fs::read_to_string(repository.join("crates/roj-core/Cargo.toml"))?;
    // The real list, so the fixture's package leaves out what `roj-core`'s does.
    let exclude = &manifest[manifest.find("exclude = [").ok_or("no exclude list")?..];
    let exclude = &exclude[..=exclude.find("\n]").ok_or("no end of the list")? + 1];

    let dir = tempfile::tempdir()?;
    let write = |path: &str, text: &str| -> Result<(), Box<dyn Error>> {
        let path = dir.path().join(path);
        let folder = path.parent().ok_or("no folder")?;
        fs::create_dir_all(folder)?;
        let mut file = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o755))
            .tempfile_in(folder)?;
        file.write_all(text.as_bytes())?;
        file.persist(path)?;
        Ok(())
    };
    // The real lint steps and the real test file check, beside stand-ins for the other steps,
    // which judge Roj's own code. The stand-in for cargo hands the listing to the real one.
    write(
        "bin/cargo",
        "#!/bin/sh\ncase $1 in fmt | clippy) exit 0 ;; esac\nexec \"$REAL_CARGO\" \"$@\"\n",
    )?;
    for stand_in in [
        "bin/shellcheck",
        "scripts/check-intent.sh",
        "scripts/check-size.sh",
    ] {
        write(stand_in, "#!/bin/sh\n")?;
    }
    write(".githooks/pre-push", "")?;
    // Not a link: dod counts the lines that ran by the script's path, which has to lead to this
    // checkout still when the test's folder is gone.
    write(
        "scripts/check-held-tests.sh",
        "#!/bin/sh\nexec \"$HELD_CHECK\"\n",
    )?;
    let path = std::env::var_os("PATH").ok_or("no PATH")?;
    let path = std::env::join_paths(
        [dir.path().join("bin")]
            .into_iter()
            .chain(std::env::split_paths(&path)),
    )?;
    write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n",
    )?;
    write(
        "crates/roj-core/Cargo.toml",
        &format!(
            "[package]\nname = \"roj-core\"\nversion = \"0.0.0\"\nedition = \"2024\"\ndescription = \"d\"\nlicense = \"MIT\"\nrepository = \"r\"\n{exclude}\n"
        ),
    )?;
    write("crates/roj-core/src/lib.rs", "mod commands;\n")?;
    write(
        "crates/roj-core/src/commands.rs",
        "mod setup;\n#[cfg(test)]\nmod cheap_child;\n",
    )?;
    write("crates/roj-core/src/commands/cheap_child.rs", "")?;
    write(
        "crates/roj-core/src/commands/setup.rs",
        "#[cfg(test)]\nmod tests;\n#[cfg(test)]\nmod start_line_tests;\n",
    )?;
    write("crates/roj-core/src/commands/setup/tests.rs", "")?;
    write("crates/roj-core/src/commands/setup/start_line_tests.rs", "")?;
    let check = || -> Result<(bool, String), Box<dyn Error>> {
        let cargo = Command::new(env!("CARGO"))
            .args(["generate-lockfile", "--offline", "--quiet"])
            .current_dir(dir.path())
            .status()?;
        assert!(cargo.success());
        let out = Command::new("bash")
            .arg(repository.join("scripts/lint.sh"))
            .current_dir(dir.path())
            .env("PATH", &path)
            .env("REAL_CARGO", env!("CARGO"))
            .env("HELD_CHECK", repository.join("scripts/check-held-tests.sh"))
            .output()?;
        Ok((out.status.success(), String::from_utf8(out.stderr)?))
    };
    assert_eq!(check()?, (true, String::new()));

    // The other ways a file can be for the tests alone: a module of another name, here in a
    // folder's `mod.rs` form, and a file of a `tests` folder that no manifest leaves out.
    write(
        "crates/roj-core/src/commands/setup.rs",
        "#[cfg(test)]\n// Shared by the cases.\npub(crate) mod held_cases;\n",
    )?;
    write("crates/roj-core/src/commands/setup/held_cases/mod.rs", "")?;
    write(
        "crates/roj-wiki/Cargo.toml",
        "[package]\nname = \"roj-wiki\"\nversion = \"0.0.0\"\nedition = \"2024\"\ndescription = \"d\"\nlicense = \"MIT\"\nrepository = \"r\"\n",
    )?;
    write("crates/roj-wiki/src/lib.rs", "")?;
    write("crates/roj-wiki/tests/search.rs", "")?;
    let said = "crates/roj-core holds tests; exclude them in its Cargo.toml: src/commands/setup/held_cases/mod.rs\n\
                crates/roj-wiki holds tests; exclude them in its Cargo.toml: tests/search.rs\n";
    assert_eq!(check()?, (false, said.into()));
    Ok(())
}
