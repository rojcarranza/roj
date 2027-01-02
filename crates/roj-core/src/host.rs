//! The agent hosts `roj setup` writes to: where each reads skills and agent files from, and
//! where the optional start line goes (architecture, chapter 10). A host is one entry here;
//! adding one changes nothing else.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::display;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

// Setup writes these files to a host as they are, so `.gitattributes` keeps each one LF on a
// Windows checkout, and the line-ending test in `crates/roj/tests/cli/hosts.rs` names each one.
/// The skill, with a line saying where Roj's own program is.
const SKILL: &str = include_str!("../embedded/skills/roj/SKILL.md");
// An agent reads each of these only when a line of the skill sends it there, because it sends the
// skill's own text again with every request.
const ADVICE: &str = include_str!("../embedded/skills/roj/advice.md");
const HANDOFF: &str = include_str!("../embedded/skills/roj/handoff.md");
const IDEA: &str = include_str!("../embedded/skills/roj/idea.md");
const KNOWN_FIX: &str = include_str!("../embedded/skills/roj/known-fix.md");
const TICKET: &str = include_str!("../embedded/skills/roj/ticket.md");
const PAGE: &str = include_str!("../embedded/skills/roj/page.md");
const TOOLS: &str = include_str!("../embedded/skills/roj/tools.md");
const WIKI: &str = include_str!("../embedded/skills/roj/wiki.md");
const WIKI_LINES: &str = include_str!("../embedded/skills/roj/wiki-lines.md");
const WIKI_COMMAND: &str = include_str!("../embedded/skills/roj-wiki/SKILL.md");
const WIKI_AGENT: &str = include_str!("../embedded/agents/roj-wiki.md");
const CREW: &str = include_str!("../embedded/agents/roj-crew.md");
const CALL_ROJ: &str = include_str!("../embedded/call-roj.md");
/// Copilot runs the first of these models that the person's plan has, and the model of the chat
/// when it has neither, with no warning. Each is there twice: Copilot's command line knows the id,
/// and the chat of VS Code only the name it shows. `execute` is its name for the terminal.
const COPILOT_WIKI_HEAD: &str = "\
---
name: roj-wiki
description: Answers one question from the user's own wiki with `roj wiki`. Use only when the roj skill hands over a wiki question.
model: ['claude-haiku-5.5', 'Claude Haiku 5.5', 'gpt-6-luna', 'GPT-6 Luna']
reasoning-effort: low
tools: ['execute']
---
";
const PATH_LINE: &str = "<!-- roj-path -->";
/// Present in every file `roj setup` writes, so a later run knows the file is its own to
/// replace and never replaces one it did not write.
pub(crate) const WRITTEN: &str = "<!-- written by roj setup -->";

pub(crate) const START_LINE: &str = "For any task a skill or tool could help with, run /roj first.";
const START_OPEN: &str = "<!-- roj:start-line -->";
const START_CLOSE: &str = "<!-- /roj:start-line -->";

/// How a host reaches Roj: a folder it reads skills from, the MCP mode for a host that has
/// no terminal and so cannot run `roj` itself, or a skill the user uploads to an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Via {
    Folder {
        /// Below the home folder.
        skill_dir: &'static str,
        /// The crew agent file, for a host that has a file for one.
        crew_file: Option<&'static str>,
        /// The small-model wiki helper, and the command that asks it directly, for a host that
        /// has files for them.
        wiki_files: &'static [(WikiFile, &'static str)],
    },
    /// A JSON config file, below the home folder, with an `mcpServers` object.
    Mcp { config: &'static [&'static str] },
    /// Claude Duet reads skills from the user's Claude account and no folder on this computer,
    /// so the skill goes where the user says and they upload it.
    Upload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Host {
    pub id: &'static str,
    /// Folders whose presence says the host is on this machine, below the home folder.
    detect: &'static [&'static str],
    pub via: Via,
    start_line: Option<StartLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StartLine {
    /// Where the host reads a person's own instructions for every project: one place, or one for
    /// each app of a host that stands for several.
    personal: &'static [Personal],
    /// Where Roj up to 0.2.1 wrote the line. It is still found and removed there, never written.
    earlier: Earlier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Personal {
    /// In a host of several apps, the app's name. Its folder says it is here, so Roj makes none.
    app: Option<&'static str>,
    /// Below the home folder, unless a variable moved it.
    folder: &'static str,
    /// In that folder.
    file: &'static str,
    reads: Reads,
}

/// When an app reads its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reads {
    Always,
    /// Not while this other file of the folder holds text: the app reads that one in its place.
    UnlessText(&'static str),
    /// Only when the list in `OpenCode`'s config, in the same folder, names it. The app also reads
    /// `also`, another app's file below the home folder, as long as `hidden_by`, in its own folder,
    /// does not exist and `crate::opencode::leaves_claude_out` says no.
    WhenListed {
        also: &'static str,
        hidden_by: &'static str,
    },
}

/// One file the start line goes to on this machine.
pub(crate) struct PersonalPlace {
    pub folder: PathBuf,
    pub file: PathBuf,
    pub reads: Reads,
    /// Whether a variable of the person's names the folder.
    pub moved: bool,
    /// Whether its app is on this machine, or the person named it.
    pub here: bool,
}

const fn only(folder: &'static str, file: &'static str) -> Personal {
    Personal {
        app: None,
        folder,
        file,
        reads: Reads::Always,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Earlier {
    /// Below the home folder.
    Home(&'static str),
    /// Below the project.
    Project(&'static str),
}

const CLAUDE_MD: &str = ".claude/CLAUDE.md";

/// The plugin keeps its files in another folder on Windows.
const JETBRAINS_COPILOT: &str = if cfg!(windows) {
    "AppData/Local/github-copilot/intellij"
} else {
    ".config/github-copilot/intellij"
};

/// Each folder that a variable moves: its usual place below the home folder, the variable, and
/// where the app then looks in the folder that the variable names. ADR-0061 says how each was
/// seen; the `JetBrains` plugin really leaves out `intellij` there, on every system.
const MOVED: [(&str, &str, &str); 6] = [
    (".codex", "CODEX_HOME", ""),
    (".junie", "JUNIE_HOME", ""),
    (".config/opencode", "XDG_CONFIG_HOME", "opencode"),
    (JETBRAINS_COPILOT, "XDG_CONFIG_HOME", "github-copilot"),
    (
        ".config/github-copilot",
        "XDG_CONFIG_HOME",
        "github-copilot",
    ),
    (".config/JetBrains", "XDG_CONFIG_HOME", "JetBrains"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WikiFile {
    ClaudeAgent,
    ClaudeCommand,
    CopilotAgent,
}

/// The folder the shared `agents` layout reads; every host that is not Claude reads it.
const SHARED_SKILLS: &str = ".agents/skills";
const SHARED_FOLDER: &str = ".agents";

pub(crate) const HOSTS: [Host; 6] = [
    // Also the Claude Desktop Code tab, and the Claude plugins of VS Code and JetBrains.
    Host {
        id: "claude-code",
        detect: &[".claude"],
        via: Via::Folder {
            skill_dir: ".claude/skills",
            crew_file: Some(".claude/agents/roj-crew.md"),
            wiki_files: &[
                (WikiFile::ClaudeAgent, ".claude/agents/roj-wiki.md"),
                (WikiFile::ClaudeCommand, ".claude/skills/roj-wiki/SKILL.md"),
            ],
        },
        // A rules file and not `CLAUDE.md`, which a dotfiles tool often links to a read-only copy.
        start_line: Some(StartLine {
            personal: &[only(".claude/rules", "roj.md")],
            earlier: Earlier::Home(CLAUDE_MD),
        }),
    },
    // Copilot in VS Code (agent mode and Copilot Chat) reads `~/.copilot/skills` and the shared
    // folder alike; the shared folder is written because it reaches the hosts below too.
    Host {
        id: "copilot-vscode",
        detect: &[
            ".copilot",
            SHARED_FOLDER,
            ".vscode",
            // Made in a WSL home by the VS Code WSL extension; that window reads this home's
            // `~/.agents/skills`.
            ".vscode-server",
            ".config/Code",
            "Library/Application Support/Code",
            "AppData/Roaming/Code",
        ],
        via: Via::Folder {
            skill_dir: SHARED_SKILLS,
            crew_file: None,
            wiki_files: &[(WikiFile::CopilotAgent, ".copilot/agents/roj-wiki.agent.md")],
        },
        // Copilot reads this whole file in every chat; one in `~/.copilot/instructions` needs a
        // file pattern, and applies only to files that match it.
        start_line: Some(StartLine {
            personal: &[only(".copilot", "copilot-instructions.md")],
            earlier: Earlier::Project(".github/copilot-instructions.md"),
        }),
    },
    Host {
        id: "copilot-jetbrains",
        detect: &[
            ".config/JetBrains",
            ".config/github-copilot",
            "Library/Application Support/JetBrains",
            "AppData/Roaming/JetBrains",
        ],
        via: Via::Folder {
            skill_dir: SHARED_SKILLS,
            crew_file: None,
            wiki_files: &[],
        },
        start_line: Some(StartLine {
            personal: &[only(JETBRAINS_COPILOT, "global-copilot-instructions.md")],
            earlier: Earlier::Project(".github/copilot-instructions.md"),
        }),
    },
    // Codex, Gemini CLI, OpenCode and Junie.
    Host {
        id: "shared-agents",
        detect: &[".codex", ".gemini", ".config/opencode", ".junie"],
        via: Via::Folder {
            skill_dir: SHARED_SKILLS,
            crew_file: None,
            wiki_files: &[],
        },
        // Each was tried with the version in the architecture, chapter 10. Gemini CLI reads
        // `GEMINI.md` also when its settings name another file.
        start_line: Some(StartLine {
            personal: &[
                Personal {
                    app: Some("Codex"),
                    folder: ".codex",
                    file: "AGENTS.md",
                    reads: Reads::UnlessText("AGENTS.override.md"),
                },
                Personal {
                    app: Some("Gemini CLI"),
                    folder: ".gemini",
                    file: "GEMINI.md",
                    reads: Reads::Always,
                },
                // Not its global `AGENTS.md`: `crate::opencode` says why.
                Personal {
                    app: Some("OpenCode"),
                    folder: ".config/opencode",
                    file: crate::opencode::FILE,
                    reads: Reads::WhenListed {
                        also: CLAUDE_MD,
                        hidden_by: "AGENTS.md",
                    },
                },
                Personal {
                    app: Some("Junie"),
                    folder: ".junie",
                    file: "AGENTS.md",
                    reads: Reads::Always,
                },
            ],
            earlier: Earlier::Project("AGENTS.md"),
        }),
    },
    // Claude Desktop's chat tab runs skills in a sandbox with no terminal, so it reaches Roj
    // only through the MCP mode. It has no instruction file of its own to hold a start line.
    Host {
        id: "claude-desktop-chat",
        detect: &[
            ".config/Claude",
            "Library/Application Support/Claude",
            "AppData/Roaming/Claude",
        ],
        via: Via::Mcp {
            config: &[
                "Library/Application Support/Claude/claude_desktop_config.json",
                "AppData/Roaming/Claude/claude_desktop_config.json",
                ".config/Claude/claude_desktop_config.json",
            ],
        },
        start_line: None,
    },
    // Nothing on this computer says a person uses it, so it is written only when named.
    Host {
        id: "claude-duet",
        detect: &[],
        via: Via::Upload,
        start_line: None,
    },
];

/// The variable each app sets in the shell it gives its agent, with the name the journal uses.
/// Claude Code has no name here: the voice listener runs it and passes `--host voice`, which
/// must stand.
const SHELL_MARKS: [(&str, Option<&str>); 4] = [
    ("CLAUDECODE", None),
    ("CODEX_THREAD_ID", Some("codex")),
    ("GEMINI_CLI", Some("gemini-cli")),
    ("OPENCODE", Some("opencode")),
];

/// The app whose shell this is. None when two apps left their mark: one was started from the
/// other's shell, and the variables do not say which.
pub(crate) fn app_of_shell() -> Option<&'static str> {
    let mut marked = SHELL_MARKS
        .iter()
        .filter(|(variable, _)| std::env::var_os(variable).is_some_and(|v| !v.is_empty()));
    match (marked.next(), marked.next()) {
        (Some((_, name)), None) => *name,
        _ => None,
    }
}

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

/// The home folder, and the folders that the person's variables move out of it.
pub(crate) struct Folders {
    pub home: PathBuf,
    /// Each with its usual place below the home folder.
    moved: Vec<(&'static str, PathBuf)>,
}

impl Folders {
    /// `variable` reads the person's environment. A relative path there is passed over, because it names another folder in each
    /// place an app is started from.
    pub(crate) fn new(home: PathBuf, variable: impl Fn(&str) -> Option<OsString>) -> Folders {
        let moved = MOVED
            .iter()
            .filter_map(|(usual, name, below)| {
                let folder = PathBuf::from(variable(name)?).join(below);
                let moves = folder.is_absolute() && !same_folder(&folder, &home.join(usual));
                moves.then_some((*usual, folder))
            })
            .collect();
        Folders { home, moved }
    }

    /// The places of a folder, and whether a variable names each. The usual place stays one of
    /// them: an app that was not started from this shell may not have the variable.
    fn each(&self, usual: &'static str) -> impl Iterator<Item = (PathBuf, bool)> {
        let moved = self.moved.iter().filter(move |(of, _)| *of == usual);
        std::iter::once((self.home.join(usual), false))
            .chain(moved.map(|(_, folder)| (folder.clone(), true)))
    }

    fn there(&self, usual: &'static str) -> bool {
        self.each(usual).any(|(folder, _)| folder.is_dir())
    }
}

/// Also when one of the two is a link to the other.
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
        || matches!((atomic_file::canonicalize(a), atomic_file::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

impl Host {
    pub(crate) fn detected(&self, folders: &Folders) -> bool {
        self.detect.iter().any(|d| folders.there(d))
    }

    /// Found by a folder of its own. Setup makes the shared folder for every host but Claude, so
    /// that one alone does not say this host is here.
    pub(crate) fn has_own_folder(&self, folders: &Folders) -> bool {
        self.detect
            .iter()
            .any(|d| *d != SHARED_FOLDER && folders.there(d))
    }

    /// The skill file this host reads; none for a host that reaches Roj through MCP.
    pub(crate) fn skill_file(&self, home: &Path) -> Option<PathBuf> {
        match self.via {
            Via::Folder { skill_dir, .. } => Some(home.join(skill_dir).join("roj/SKILL.md")),
            Via::Mcp { .. } | Via::Upload => None,
        }
    }

    pub(crate) fn crew_path(&self, home: &Path) -> Option<PathBuf> {
        match self.via {
            Via::Folder { crew_file, .. } => crew_file.map(|f| home.join(f)),
            Via::Mcp { .. } | Via::Upload => None,
        }
    }

    /// The wiki helper's files of this host, each with its text; none when the person did not name
    /// the host and only the shared folder points to it.
    pub(crate) fn wiki_files(
        &self,
        folders: &Folders,
        roj: &Path,
        named: bool,
    ) -> Vec<(PathBuf, String)> {
        let Via::Folder { wiki_files, .. } = self.via else {
            return Vec::new();
        };
        if !named && !self.has_own_folder(folders) {
            return Vec::new();
        }
        wiki_files
            .iter()
            .map(|(kind, file)| (folders.home.join(file), wiki_text(*kind, roj)))
            .collect()
    }

    /// The config file of an MCP host: the one on this machine, else the one this platform uses.
    pub(crate) fn mcp_config(&self, home: &Path) -> Option<PathBuf> {
        let Via::Mcp { config } = self.via else {
            return None;
        };
        let platform = if cfg!(windows) {
            1
        } else if cfg!(target_os = "macos") {
            0
        } else {
            2
        };
        config
            .iter()
            .map(|c| home.join(c))
            .find(|p| p.parent().is_some_and(Path::is_dir))
            .or_else(|| config.get(platform).map(|c| home.join(c)))
    }

    /// The person's own files the start line goes to; none for a host with no such place.
    pub(crate) fn personal_places(&self, folders: &Folders, named: bool) -> Vec<PersonalPlace> {
        let Some(line) = self.start_line else {
            return Vec::new();
        };
        line.personal
            .iter()
            .flat_map(|p| folders.each(p.folder).map(move |place| (p, place)))
            .map(|(p, (folder, moved))| PersonalPlace {
                file: folder.join(p.file),
                reads: p.reads,
                moved,
                here: match p.app {
                    Some(_) => folder.is_dir(),
                    None => named || self.has_own_folder(folders),
                },
                folder,
            })
            .collect()
    }

    /// The names of the apps this host stands for, when it stands for several.
    pub(crate) fn apps(&self) -> Option<String> {
        let names: Vec<&str> = self
            .start_line?
            .personal
            .iter()
            .filter_map(|p| p.app)
            .collect();
        let (last, rest) = names.split_last()?;
        Some(format!("{} or {last}", rest.join(", ")))
    }

    /// The file an earlier Roj wrote the start line to, when the host reads it in every project.
    pub(crate) fn earlier_start_line(&self, home: &Path) -> Option<PathBuf> {
        match self.start_line?.earlier {
            Earlier::Home(f) => Some(home.join(f)),
            Earlier::Project(_) => None,
        }
    }

    /// The file of this project that an earlier Roj wrote the start line to.
    pub(crate) fn earlier_in_project(&self, project: &Path) -> Option<PathBuf> {
        match self.start_line?.earlier {
            Earlier::Home(_) => None,
            Earlier::Project(f) => Some(project.join(f)),
        }
    }
}

pub(crate) fn skill_text(roj: &Path) -> String {
    with_path(SKILL, roj)
}

/// Roj's full path goes into the text, because an agent's terminal can be a shell that does not
/// find `roj` on its path.
fn with_path(text: &str, roj: &Path) -> String {
    let line = format!(
        "Roj's program on this machine: `{}`. If your terminal does not find `roj`, run that path instead.",
        display(roj)
    );
    format!("{}{WRITTEN}\n", text.replace(PATH_LINE, &line))
}

fn wiki_text(kind: WikiFile, roj: &Path) -> String {
    match kind {
        WikiFile::ClaudeAgent => with_path(WIKI_AGENT, roj),
        WikiFile::ClaudeCommand => with_path(WIKI_COMMAND, roj),
        // One text of instructions for both apps, under each app's own settings.
        WikiFile::CopilotAgent => {
            let body = WIKI_AGENT
                .split_once("\n---\n")
                .map_or(WIKI_AGENT, |(_, body)| body);
            with_path(&format!("{COPILOT_WIKI_HEAD}{body}"), roj)
        }
    }
}

/// The files in the same folder as the skill, each read only when the skill
/// says so.
pub(crate) fn files_beside(skill_file: &Path) -> Vec<(PathBuf, String)> {
    [
        ("advice.md", ADVICE),
        ("handoff.md", HANDOFF),
        ("idea.md", IDEA),
        ("known-fix.md", KNOWN_FIX),
        ("page.md", PAGE),
        ("ticket.md", TICKET),
        ("tools.md", TOOLS),
        ("wiki.md", WIKI),
        ("wiki-lines.md", WIKI_LINES),
    ]
    .map(|(name, text)| {
        (
            skill_file.with_file_name(name),
            format!("{text}{WRITTEN}\n"),
        )
    })
    .into()
}

/// The account skill, in the folder a zip of it needs: the folder's name is the skill's name.
pub(crate) fn call_roj_file(dir: &Path) -> PathBuf {
    dir.join("call-roj/SKILL.md")
}

pub(crate) fn call_roj_text() -> String {
    format!("{CALL_ROJ}{WRITTEN}\n")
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

    /// Source: ADR-0061, "a relative path names another folder in each place".
    #[test]
    fn only_a_full_path_in_a_variable_moves_a_folder() {
        let home = tempfile::tempdir().unwrap();
        let places = |value: &str| {
            let folders = Folders::new(home.path().into(), |_| Some(value.into()));
            folders.each(".codex").count()
        };
        assert_eq!(places(home.path().join("moved").to_str().unwrap()), 2);
        for value in ["", "moved", "~/moved"] {
            assert_eq!(places(value), 1, "{value:?}");
        }
    }

    #[test]
    fn adding_twice_adds_one_sentence() {
        let once = with_start_line("# Mine\n");
        assert_eq!(with_start_line(&once), once);
    }
}
