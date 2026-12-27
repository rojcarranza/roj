//! Looks for secrets with gitleaks, when it is installed. It runs on this computer and sends
//! nothing.

use crate::atomic_file::{self, Scratch};
use crate::error::{Error, Kind, Result};
use crate::registry::Ctx;
use crate::tool::find_program;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROGRAM: &str = "gitleaks";
/// Its own rules, and two for a password written out in words, which they miss.
pub(crate) const RULES: &str = include_str!("gitleaks.toml");
/// Its exit code for a finding. Its own default is 1, which it also gives when it cannot run.
const FOUND: i32 = 77;

/// gitleaks, ready to look.
pub(crate) struct Scanner {
    program: PathBuf,
    /// An empty folder but for the rules: gitleaks reads settings and exceptions from the folder
    /// it runs in, and the current one may be a project somebody else wrote.
    folder: Scratch,
}

impl Scanner {
    /// None when gitleaks is not installed.
    pub(crate) fn installed(ctx: &Ctx) -> Result<Option<Scanner>> {
        let Some(program) = find_program(PROGRAM) else {
            return Ok(None);
        };
        // It is started from another folder, where a path entry such as `bin` leads elsewhere.
        let program = std::path::absolute(&program).unwrap_or(program);
        let folder = Scratch::new(&ctx.dirs.data, "secrets")?;
        atomic_file::write(folder.path().join("rules.toml"), RULES)?;
        Ok(Some(Scanner { program, folder }))
    }

    /// Which of the texts, each of one line, hold a secret, by their place in the list.
    pub(crate) fn find(&self, texts: &[String]) -> Result<Vec<usize>> {
        if texts.is_empty() || !self.holds_one(&texts.join("\n"))? {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for (n, text) in texts.iter().enumerate() {
            if self.holds_one(text)? {
                found.push(n);
            }
        }
        // It saw a secret in them together and in none alone, so no single one is clean.
        if found.is_empty() {
            found.extend(0..texts.len());
        }
        Ok(found)
    }

    fn holds_one(&self, text: &str) -> Result<bool> {
        let failed = |why: String| {
            Error::new(
                Kind::Io,
                format!("gitleaks could not look for secrets: {why}"),
            )
            .next("update gitleaks to 8.19 or newer, then run this again")
        };
        let run = |folder: &Path| -> std::io::Result<std::process::Output> {
            let mut child = Command::new(&self.program)
                .current_dir(folder)
                .args(["stdin", "--config", "rules.toml", "--no-banner"])
                // A text cannot call itself clean with a comment.
                .arg("--ignore-gitleaks-allow")
                .args(["--redact", "--exit-code", &FOUND.to_string()])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                // One that stops before it read all says why in its exit code.
                let _ = stdin.write_all(text.as_bytes());
            }
            child.wait_with_output()
        };
        let out = run(self.folder.path()).map_err(|e| failed(e.to_string()))?;
        match out.status.code() {
            Some(0) => Ok(false),
            Some(FOUND) => Ok(true),
            _ => {
                let said = String::from_utf8_lossy(&out.stderr);
                Err(failed(
                    said.lines().last().unwrap_or_default().trim().into(),
                ))
            }
        }
    }
}
