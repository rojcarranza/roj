//! The agent hosts `roj setup` writes to: where each reads skills and agent files from, and
//! where the optional start line goes (architecture, chapter 10). A host is one entry here;
//! adding one changes nothing else.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::display;
use std::path::{Path, PathBuf};

/// The skill, with a line saying where Roj's own program is.
const SKILL: &str = include_str!("../../../skills/roj/SKILL.md");
const CREW: &str = include_str!("../../../agents/roj-crew.md");
const PATH_LINE: &str = "<!-- roj-path -->";
/// Present in every file `roj setup` writes, so a later run knows the file is its own to
/// replace and never replaces one it did not write.
pub(crate) const WRITTEN: &str = "<!-- written by roj setup -->";

pub(crate) const START_LINE: &str = "For any task a skill or tool could help with, run /roj first.";
const START_OPEN: &str = "<!-- roj:start-line -->";
const START_CLOSE: &str = "<!-- /roj:start-line -->";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Host {
    pub id: &'static str,
    /// Folders whose presence says the host is on this machine, below the home folder.
    detect: &'static [&'static str],
    skill_dir: &'static str,
    /// The crew agent file, for a host that has a file for one.
    crew_file: Option<&'static str>,
    start_line: StartLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartLine {
    /// A file in the home folder.
    Home(&'static str),
    /// A file of the project, which the host reads for that project only.
    Project(&'static str),
}

pub(crate) const HOSTS: [Host; 2] = [
    Host {
        id: "claude-code",
        detect: &[".claude"],
        skill_dir: ".claude/skills",
        crew_file: Some(".claude/agents/roj-crew.md"),
        start_line: StartLine::Home(".claude/CLAUDE.md"),
    },
    // Copilot in VS Code (agent mode and Copilot Chat) also reads the shared agents folder,
    // which reaches the other agents that follow that layout.
    Host {
        id: "copilot-vscode",
        detect: &[
            ".copilot",
            ".agents",
            ".vscode",
            ".config/Code",
            "Library/Application Support/Code",
            "AppData/Roaming/Code",
        ],
        skill_dir: ".agents/skills",
        crew_file: None,
        start_line: StartLine::Project(".github/copilot-instructions.md"),
    },
];

pub(crate) fn find(id: &str) -> Result<Host> {
    HOSTS.iter().copied().find(|h| h.id == id).ok_or_else(|| {
        let ids: Vec<&str> = HOSTS.iter().map(|h| h.id).collect();
        Error::new(Kind::Usage, format!("no host named {id}"))
            .next(format!("the hosts are {}", ids.join(", ")))
    })
}

pub(crate) fn home() -> Result<PathBuf> {
    ["HOME", "USERPROFILE"]
        .iter()
        .find_map(|k| std::env::var_os(k).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .ok_or_else(|| {
            Error::new(
                Kind::Io,
                "HOME is not set, so Roj cannot find a host's folder",
            )
        })
}

impl Host {
    pub(crate) fn detected(&self, home: &Path) -> bool {
        self.detect.iter().any(|d| home.join(d).is_dir())
    }

    pub(crate) fn skill_file(&self, home: &Path) -> PathBuf {
        home.join(self.skill_dir).join("roj/SKILL.md")
    }

    pub(crate) fn crew_path(&self, home: &Path) -> Option<PathBuf> {
        self.crew_file.map(|f| home.join(f))
    }

    /// Where the host reads its start line; none when that is a project file and there is
    /// no project, because a file in a stray folder is read by nobody.
    pub(crate) fn start_line_path(&self, home: &Path, project: Option<&Path>) -> Option<PathBuf> {
        match self.start_line {
            StartLine::Home(f) => Some(home.join(f)),
            StartLine::Project(f) => project.map(|p| p.join(f)),
        }
    }
}

/// The skill as written to a host: Roj's full path goes in, because an agent's terminal can
/// be a shell that does not find `roj` on its path.
pub(crate) fn skill_text(roj: &Path) -> String {
    let line = format!(
        "Roj's program on this machine: `{}`. If your terminal does not find `roj`, run that path instead.",
        display(roj)
    );
    let mut text = SKILL.replace(PATH_LINE, &line);
    text.push_str(WRITTEN);
    text.push('\n');
    text
}

pub(crate) fn crew_text() -> String {
    format!("{CREW}{WRITTEN}\n")
}

/// What writing `text` to `file` would do: nothing new, a first write, a replacement of
/// Roj's own older file, or a refusal because the file is somebody's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Write {
    Same,
    New,
    Replace,
}

pub(crate) fn plan_write(file: &Path, text: &str) -> Result<Write> {
    match atomic_file::read_to_string_if_exists(file)? {
        None => Ok(Write::New),
        Some(old) if old == text => Ok(Write::Same),
        Some(old) if old.contains(WRITTEN) => Ok(Write::Replace),
        Some(_) => Err(Error::new(
            Kind::Refused,
            format!("{} exists and Roj did not write it", display(file)),
        )
        .next("move it aside or delete it, then run roj setup again")),
    }
}

/// Adds the start line to an instruction file once, after the person's own text.
pub(crate) fn with_start_line(old: &str) -> String {
    if old.contains(START_OPEN) {
        return old.to_string();
    }
    let mut out = old.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(START_OPEN);
    out.push('\n');
    out.push_str(START_LINE);
    out.push('\n');
    out.push_str(START_CLOSE);
    out.push('\n');
    out
}

/// Takes out only what `with_start_line` added, and the blank line before it.
pub(crate) fn without_start_line(old: &str) -> String {
    let (Some(a), Some(b)) = (old.find(START_OPEN), old.find(START_CLOSE)) else {
        return old.to_string();
    };
    let end = (b + START_CLOSE.len() + 1).min(old.len());
    let head = &old[..a];
    let head = head.strip_suffix('\n').unwrap_or(head);
    format!("{head}{}", &old[end..])
}

pub(crate) fn has_start_line(text: &str) -> bool {
    text.contains(START_OPEN)
}

#[cfg(test)]
mod tests {
    //! Intent: the optional start line is one sentence that goes in after the person's own
    //! text and comes out leaving every other line as it was (brief: "the optional start
    //! line, off by default"; ADR-0031).
    //! Layer: unit, because the edit is a pure function of the file's text.
    use super::*;

    #[test]
    fn adding_then_removing_restores_the_persons_file() {
        for old in ["", "# Mine\n\nUse tabs.\n", "no final newline"] {
            let added = with_start_line(old);
            assert!(added.contains(START_LINE));
            assert!(added.starts_with(old));
            let back = without_start_line(&added);
            let expected = if old.is_empty() || old.ends_with('\n') {
                old.to_string()
            } else {
                format!("{old}\n")
            };
            assert_eq!(back, expected, "from {old:?}");
        }
    }

    #[test]
    fn adding_twice_adds_one_sentence() {
        let once = with_start_line("# Mine\n");
        assert_eq!(with_start_line(&once), once);
    }
}
