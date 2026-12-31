//! Collections of skills in real Git repositories.

use std::io::Write as _;
use std::path::Path;
use std::process::Command;

/// Git reads no system or personal settings, so a developer's hooks cannot change a fixture.
pub(crate) const NO_GIT_SETTINGS: [(&str, &str); 3] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_TERMINAL_PROMPT", "0"),
];

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .envs(NO_GIT_SETTINGS)
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    let failed = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {failed}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

pub(crate) fn put(path: &Path, text: &str) {
    let folder = path.parent().unwrap();
    std::fs::create_dir_all(folder).unwrap();
    let mut file = tempfile::NamedTempFile::new_in(folder).unwrap();
    file.write_all(text.as_bytes()).unwrap();
    file.persist(path).unwrap();
}

/// Commits `pages` to the collection in `dir`, each a path below `skills/` with its text, and
/// returns the commit. A `SKILL.md` gets the header it needs.
pub(crate) fn commit(dir: &Path, pages: &[(&str, &str)]) -> String {
    for (page, text) in pages {
        let header = match page.strip_suffix("/SKILL.md") {
            Some(name) => format!("---\nname: {name}\ndescription: Use on /{name}\n---\n"),
            None => String::new(),
        };
        put(&dir.join("skills").join(page), &(header + text));
    }
    if !dir.join(".git").exists() {
        put(&dir.join("LICENSE"), "MIT License\n");
        git(dir, &["init", "-q"]);
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "skills"]);
    git(dir, &["rev-parse", "HEAD"])
}
