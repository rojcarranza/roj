//! `[checks]` proposed from a project's own files: the commands a project already documents for
//! formatting, linting and testing, and the standard commands of a Rust or Go project. Roj
//! proposes and the person confirms. A format check must only read: a script that rewrites
//! files is never proposed, because it would change the project and always pass.

use crate::atomic_file;
use std::path::Path;

pub(crate) type Checks = Vec<(String, String)>;

fn pair(name: &str, command: &str) -> (String, String) {
    (name.to_string(), command.to_string())
}

/// The first kind of project the folder looks like, in this order: Rust, Node, Go, Python,
/// then a Makefile.
pub(crate) fn propose(root: &Path) -> Checks {
    let read = |name: &str| {
        atomic_file::read_to_string_if_exists(root.join(name))
            .ok()
            .flatten()
    };
    if root.join("Cargo.toml").is_file() {
        return vec![
            pair("format", "cargo fmt --check"),
            pair("lint", "cargo clippy -- -D warnings"),
            pair("test", "cargo test"),
        ];
    }
    if let Some(text) = read("package.json") {
        let found = node(&text);
        if !found.is_empty() {
            return found;
        }
    }
    if root.join("go.mod").is_file() {
        return vec![pair("lint", "go vet ./..."), pair("test", "go test ./...")];
    }
    if let Some(text) = read("pyproject.toml") {
        let mut out = Vec::new();
        if text.contains("ruff") {
            out.push(pair("format", "ruff format --check"));
            out.push(pair("lint", "ruff check"));
        }
        if text.contains("pytest") {
            out.push(pair("test", "pytest"));
        }
        if !out.is_empty() {
            return out;
        }
    }
    if let Some(text) = read("Makefile") {
        let target = |names: &[&str]| {
            names
                .iter()
                .find(|n| text.lines().any(|l| l.starts_with(&format!("{n}:"))))
                .map(|n| format!("make {n}"))
        };
        let mut out = Vec::new();
        for (name, targets) in [
            ("format", &["fmt-check", "format-check"][..]),
            ("lint", &["lint"][..]),
            ("test", &["test"][..]),
        ] {
            if let Some(c) = target(targets) {
                out.push(pair(name, &c));
            }
        }
        return out;
    }
    Vec::new()
}

fn node(text: &str) -> Checks {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let has = |s: &str| json["scripts"].get(s).is_some();
    let mut out = Vec::new();
    for (name, scripts) in [
        ("format", &["format:check"][..]),
        ("lint", &["lint"][..]),
        ("test", &["test"][..]),
    ] {
        if let Some(s) = scripts.iter().find(|s| has(s)) {
            let command = if *s == "test" {
                "npm test".to_string()
            } else {
                format!("npm run {s}")
            };
            out.push(pair(name, &command));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Intent: `roj setup --checks` proposes the commands a project already has for format,
    //! lint and test, and none for a folder that has no such file (brief: "run the
    //! project's format, lint and test commands from [checks]"; tech spec, `roj setup`).
    //! Layer: unit, because each case is a folder of real project files.
    use super::*;

    fn dir(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::TempDir::new().unwrap();
        for (n, t) in files {
            std::fs::write(d.path().join(n), t).unwrap();
        }
        d
    }

    #[test]
    fn a_node_format_script_that_rewrites_files_is_not_a_format_check() {
        let d = dir(&[(
            "package.json",
            r#"{"scripts":{"format":"prettier --write .","test":"vitest run"}}"#,
        )]);
        assert_eq!(propose(d.path()), [pair("test", "npm test")]);
    }

    #[test]
    fn a_node_project_gets_the_scripts_it_already_has() {
        let d = dir(&[(
            "package.json",
            r#"{"name":"web","scripts":{"format:check":"prettier --check .","lint":"eslint .","test":"vitest run","build":"vite build"}}"#,
        )]);
        assert_eq!(
            propose(d.path()),
            [
                pair("format", "npm run format:check"),
                pair("lint", "npm run lint"),
                pair("test", "npm test")
            ]
        );
    }

    #[test]
    fn a_makefile_gives_only_the_targets_it_names() {
        let d = dir(&[(
            "Makefile",
            "build:\n\tcc x.c\n\nlint:\n\tcppcheck .\n\ntest:\n\t./t\n",
        )]);
        assert_eq!(
            propose(d.path()),
            [pair("lint", "make lint"), pair("test", "make test")]
        );
    }

    #[test]
    fn a_folder_with_no_project_file_gets_no_guess() {
        assert_eq!(propose(dir(&[("notes.txt", "x")]).path()).len(), 0);
    }
}
