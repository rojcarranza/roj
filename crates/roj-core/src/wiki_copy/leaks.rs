//! Looks for secrets in a copy with the installed `gitleaks`, the rules every search line is
//! checked with, and one more for the pages.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::fetch;
use crate::secrets::RULES;
use crate::tool::find_program;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub(crate) const PROGRAM: &str = "gitleaks";
pub(crate) const INSTALL: &str =
    "install gitleaks (https://github.com/gitleaks/gitleaks), then run it again";

/// Any word after "is" counts as a password in a page: leaving out a harmless page costs less than
/// copying a password.
const PAGE_RULE: &str = include_str!("password-in-a-page.toml");
/// Its own exit code for "something found", because its usual one also means "could not run".
const FOUND: i32 = 42;
const LONGEST: Duration = Duration::from_secs(600);

fn rules() -> String {
    [RULES, PAGE_RULE].join("\n")
}

/// One place with a secret: a file below the folder, and the line it is on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(crate) struct Leak {
    #[serde(rename = "File")]
    pub file: String,
    #[serde(rename = "StartLine")]
    pub line: usize,
}

pub(crate) struct Scanner {
    program: PathBuf,
    /// A folder for the rules and the report, outside every folder that is scanned.
    work: PathBuf,
}

impl Scanner {
    /// The scanner, once it has found a password planted for it: one that finds nothing would
    /// let every page through.
    pub(crate) fn ready(work: &Path) -> Result<Scanner> {
        let program = find_program(PROGRAM).ok_or_else(|| {
            Error::new(
                Kind::NotFound,
                "gitleaks is not on the path, and without it nothing is copied",
            )
            .next(INSTALL)
        })?;
        let scanner = Scanner {
            program,
            work: work.join("scan"),
        };
        atomic_file::create_dir_all(scanner.work.join("none"))?;
        atomic_file::write(scanner.work.join("rules.toml"), rules())?;
        let trial = scanner.work.join("trial");
        atomic_file::create_dir_all(&trial)?;
        let planted = ["The pass", "word is Tulip-4417-river\n"].concat();
        atomic_file::write(trial.join("page.md"), planted)?;
        if scanner.scan(&trial)?.is_empty() {
            return Err(Error::new(
                Kind::State,
                "gitleaks did not find a password planted to try it, so nothing is copied",
            )
            .next("bring gitleaks up to date (8.30 is known to work), then run it again"));
        }
        Ok(scanner)
    }

    /// Every secret in the folder's files.
    pub(crate) fn scan(&self, folder: &Path) -> Result<BTreeSet<Leak>> {
        let report = self.work.join("report.json");
        if report.exists() {
            atomic_file::remove_file(&report)?;
        }
        let mut command = Command::new(&self.program);
        command
            // Started in the folder, it names each file as the copy does.
            .current_dir(folder)
            .env_remove("GITLEAKS_CONFIG")
            .env_remove("GITLEAKS_CONFIG_TOML")
            .args(["dir", ".", "--config"])
            .arg(self.work.join("rules.toml"))
            .args(["--report-format", "json", "--report-path"])
            .arg(&report)
            // A page can hold the comment that tells gitleaks to look away.
            .args(["--redact", "--ignore-gitleaks-allow", "--no-banner"])
            .args(["--log-level", "error", "--exit-code"])
            .arg(FOUND.to_string())
            .arg("--gitleaks-ignore-path")
            .arg(self.work.join("none"));
        let failed = |why: String| {
            Error::new(
                Kind::State,
                format!("gitleaks could not check the copy: {why}"),
            )
            .next("bring gitleaks up to date (8.30 is known to work), then run it again")
        };
        let out = fetch::output_by(command, &self.work, Instant::now() + LONGEST)
            .map_err(|e| failed(e.to_string()))?
            .ok_or_else(|| failed("it did not finish in time".into()))?;
        let code = out.status.code();
        if code != Some(0) && code != Some(FOUND) {
            return Err(failed(format!("it ended with {}", out.status)));
        }
        let text = atomic_file::read_to_string(&report)?;
        let leaks: BTreeSet<Leak> =
            serde_json::from_str(&text).map_err(|e| failed(format!("its report: {e}")))?;
        if leaks.is_empty() != (code == Some(0)) {
            return Err(failed("its report and its answer differ".into()));
        }
        Ok(leaks
            .into_iter()
            .map(|l| Leak {
                file: l.file.replace('\\', "/").trim_start_matches("./").into(),
                ..l
            })
            .collect())
    }
}

/// Intent: "gitleaks with the added password rule checks every page and search line before the
/// commit" (the approved plan's part 3), where the added rule takes any word after "is" for a
/// password, and a search line may hold what people type, "password is incorrect" (ADR-0048).
/// Layer: a unit test, because the tests' own gitleaks knows no rules and the real one is on no
/// runner; both read an expression the same way.
#[cfg(test)]
mod tests {
    use super::*;
    use regex_lite::Regex;

    /// Whether one of the added rules finds something in a line of this file.
    fn found(file: &str, line: &str) -> bool {
        let rules: toml::Table = rules().parse().unwrap();
        rules["rules"].as_array().unwrap().iter().any(|rule| {
            let matches = |r: &toml::Value, text: &str| {
                Regex::new(r.as_str().unwrap()).unwrap().is_match(text)
            };
            let list = |of: &toml::Value, key: &str| {
                let list = of.get(key).and_then(toml::Value::as_array);
                list.cloned().unwrap_or_default()
            };
            let skipped = list(rule, "allowlists")
                .iter()
                .any(|a| list(a, "paths").iter().any(|p| matches(p, file)));
            !skipped && matches(&rule["regex"], line)
        })
    }

    #[test]
    fn letters_after_is_are_a_password_in_a_page_and_not_in_a_search_line() {
        let page = "MAVEN/4588986-OutOfMemoryError.md";
        for said in ["is correcthorse", "is incorrect", "is `correcthorse`"] {
            let line = format!("The password {said}");
            assert!(found(page, &line), "{line}");
            assert!(found(super::super::PAGES, &line), "{line}");
            assert!(!found(super::super::LINES, &line), "{line}");
        }
        for said in ["is hunter22x", ": correcthorse", "=correcthorse"] {
            let line = format!("The password {said}");
            assert!(found(page, &line), "{line}");
            assert!(found(super::super::LINES, &line), "{line}");
        }
        assert!(!found(page, "The password is set by the administrator"));
    }
}
