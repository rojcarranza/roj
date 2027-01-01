//! Shared fixtures: the folder of the scripts, a file in a scratch folder, and Git there.

use std::fs::Permissions;
use std::io::{Error, Result, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// The scripts of this checkout.
pub(crate) const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts");

/// Git reads no system or personal settings, so a developer's hooks or default branch cannot
/// change a fixture.
pub(crate) const NO_GIT_SETTINGS: [(&str, &str); 2] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
];

/// Writes `text` to `path`, a file that may be run, and makes the folders it is in.
pub(crate) fn put(path: &Path, text: &str) -> Result<()> {
    let folder = path.parent().ok_or(Error::other("no folder"))?;
    std::fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.as_file()
        .set_permissions(Permissions::from_mode(0o755))?;
    file.persist(path)?;
    Ok(())
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .envs(NO_GIT_SETTINGS)
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {errors}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
