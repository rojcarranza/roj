//! One long-lived `claude -p` process in stream-json mode: the user's own Claude Code and sign-in.
//! Never `--bare` (it ignores the plan sign-in) and never any credential file or key.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;

pub const SYSTEM_PROMPT: &str = "The user is speaking to you aloud and your reply is read aloud by a speech voice. \
The user's words may begin with the wake phrase, such as First Mate; it is the user calling you, so ignore it. Answer in short plain sentences, at most three unless asked for more. No markdown, lists, code blocks or file paths read out in full. \
Say what you did and what you found. For a request to plan, route or pick skills, run /roj, and pass --host voice to every roj command, because roj's --host flag beats the environment and the journal must say the request came by voice.";

#[derive(Debug, PartialEq)]
pub enum Event {
    /// A piece of the answer text as it streams in.
    Text(String),
    /// Claude Code asks whether it may use a tool.
    Permission {
        id: String,
        tool: String,
        summary: String,
        /// The whole tool input, for the terminal: a typed yes must see what it approves.
        input: String,
    },
    /// The turn is over; `is_error` when it ended in failure (usage limit, failed turn).
    Done { is_error: bool },
}

pub fn parse_line(line: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v.get("type")?.as_str()? {
        "stream_event" => {
            let delta = v.pointer("/event/delta")?;
            if delta.get("type")?.as_str()? == "text_delta" {
                return Some(Event::Text(delta.get("text")?.as_str()?.to_string()));
            }
            None
        }
        "control_request" => {
            let req = v.get("request")?;
            if req.get("subtype")?.as_str()? != "can_use_tool" {
                return None;
            }
            let tool = req.get("tool_name")?.as_str()?.to_string();
            let input = req.get("input").cloned().unwrap_or(Value::Null);
            Some(Event::Permission {
                id: v.get("request_id")?.as_str()?.to_string(),
                summary: describe(&tool, &input),
                input: serde_json::to_string_pretty(&input).unwrap_or_default(),
                tool,
            })
        }
        "result" => Some(Event::Done {
            is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false),
        }),
        _ => None,
    }
}

/// A short phrase to read out when asking permission.
pub fn describe(tool: &str, input: &Value) -> String {
    let detail = ["command", "file_path", "url", "pattern"]
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str));
    match detail {
        Some(d) => format!("{tool}: {}", d.chars().take(120).collect::<String>()),
        None => tool.to_string(),
    }
}

/// Tools whose effect stays in the user's own files (an edit of a sensitive file is judged apart). Anything else (a shell, the network, an
/// outside service, a tool this list does not know) acts beyond the machine or cannot be told,
/// so its yes must be typed: any voice in the room could otherwise approve it.
const LOCAL_TOOLS: [&str; 6] = ["Read", "Glob", "Grep", "LS", "Edit", "Write"];

/// The roj commands /roj's single-skill flow runs (route, load, done). Claude Code still asks about
/// anything chained to them. Never `roj run` or `roj ledger`. `roj route --refresh` fetches the
/// followed sources and writes their new and changed scripts, so a voice can cause that unasked,
/// though not run them. `roj done` ends by syncing the journal:
/// for a profile whose journal store is sync it runs `git pull --rebase` and `git push` to the
/// user's own journal repository, so a voice that wakes the listener can cause that push unasked.
pub const ALLOWED_ROJ_COMMANDS: &str = "Bash(roj route:*),Bash(roj load:*),Bash(roj done:*)";

/// Places whose edit later lets something act beyond the user's files: Claude Code's own settings
/// (which can pre-allow shell commands), SSH keys, Git hooks and Git's user settings (a pager or
/// alias runs a command), login items, and shell start and logout files. Compared folded as the
/// default macOS volume does: it ignores case, and opens `.ssh` for `.ſsh` or `.ßh`.
const SENSITIVE_DIRS: [&str; 6] = [
    ".claude",
    ".ssh",
    ".git",
    "launchagents",
    "launchdaemons",
    "fish",
];
const SENSITIVE_FILES: [&str; 12] = [
    ".claude.json",
    ".gitconfig",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".zlogout",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".bash_logout",
    ".profile",
];

fn is_sensitive_path(path: &str) -> bool {
    let parts: Vec<String> = Path::new(path)
        .components()
        // Lowercasing keeps these three, which Unicode case folding (and so macOS) reads as ASCII.
        .map(|c| {
            let lower = c.as_os_str().to_string_lossy().to_lowercase();
            lower
                .replace('ſ', "s")
                .replace('ß', "ss")
                .replace('ﬁ', "fi")
        })
        .collect();
    parts.iter().any(|c| {
        c == ".." || SENSITIVE_DIRS.contains(&c.as_str()) || SENSITIVE_FILES.contains(&c.as_str())
    }) || parts.windows(2).any(|w| w[0] == ".config" && w[1] == "git")
}

/// `input` is the tool input as the terminal shows it (JSON). An edit or write whose path cannot
/// be read, or is a sensitive place, needs a typed yes like any outside step. A list of places can
/// miss one; it covers the routes that turn a spoken yes into an outside step later.
pub fn spoken_yes_allowed(tool: &str, input: &str) -> bool {
    if !LOCAL_TOOLS.contains(&tool) {
        return false;
    }
    if !matches!(tool, "Edit" | "Write") {
        return true;
    }
    serde_json::from_str::<Value>(input)
        .ok()
        .and_then(|v| {
            v.get("file_path")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .is_some_and(|p| !is_sensitive_path(&p))
}

pub fn user_message(text: &str) -> String {
    json!({"type":"user","message":{"role":"user","content":text}}).to_string()
}

/// What the user decided, which decides the words Claude Code reads when it is refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Allow,
    /// No yes was heard or typed.
    Silence,
    /// The tool needs a typed yes and nobody can type, so asking again would only be refused again.
    NeedsTyping,
}

impl Answer {
    pub fn from_yes(yes: bool) -> Answer {
        if yes { Answer::Allow } else { Answer::Silence }
    }
}

pub fn permission_reply(id: &str, answer: Answer) -> String {
    let behavior = match answer {
        // No updatedInput: Claude Code keeps the input it asked about, and rejects a non-object.
        Answer::Allow => json!({"behavior":"allow"}),
        Answer::Silence => {
            json!({"behavior":"deny","message":"The user did not say a clear yes."})
        }
        Answer::NeedsTyping => json!({"behavior":"deny","message":
            "This tool needs a yes typed at a terminal and cannot be approved by voice here. Do not retry it; tell the user plainly that it was not run."}),
    };
    json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":behavior}}).to_string()
}

pub struct Session {
    child: Child,
    stdin: ChildStdin,
}

impl Session {
    /// Manual permission mode: a tool use the user's own Claude Code settings do not already allow
    /// is asked, and the answer comes by voice or typing. Read-only commands such as `echo` run
    /// without any request, so nothing is ever left unanswered for them.
    pub fn start(
        program: &str,
        work_dir: &Path,
        events: Sender<Event>,
    ) -> std::io::Result<Session> {
        let mut child = Command::new(program)
            .args([
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--permission-mode",
                "manual",
                "--permission-prompt-tool",
                "stdio",
                "--allowedTools",
                ALLOWED_ROJ_COMMANDS,
                "--append-system-prompt",
                SYSTEM_PROMPT,
            ])
            .current_dir(work_dir)
            .env("ROJ_HOST", "voice")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
        let stdout = child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(event) = parse_line(&line)
                    && events.send(event).is_err()
                {
                    break;
                }
            }
        });
        Ok(Session { child, stdin })
    }

    fn send(&mut self, line: &str) -> std::io::Result<()> {
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()
    }

    pub fn ask(&mut self, text: &str) -> std::io::Result<()> {
        self.send(&user_message(text))
    }

    pub fn answer_permission(&mut self, id: &str, answer: Answer) -> std::io::Result<()> {
        self.send(&permission_reply(id, answer))
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: a tool that can act outside the machine is never approved by a spoken yes, because any voice in the room could say it (docs/voice.md, Use step 4).
    #[test]
    fn only_file_tools_may_be_approved_by_voice() {
        let file = r#"{"file_path":"/Users/x/notes/todo.md"}"#;
        for tool in ["Read", "Glob", "Grep", "Edit", "Write"] {
            assert!(spoken_yes_allowed(tool, file), "{tool}");
        }
        for tool in [
            "Bash",
            "WebFetch",
            "WebSearch",
            "mcp__github__create_issue",
            "Task",
            "",
        ] {
            assert!(!spoken_yes_allowed(tool, file), "{tool}");
        }
    }

    // Intent: an edit that would let an outside step run later needs a typed yes too (docs/voice.md, Use step 4; the captain's choice protect-settings-paths).
    #[test]
    fn edits_of_claude_ssh_git_login_and_shell_settings_need_a_typed_yes() {
        for path in [
            "/Users/x/.claude/settings.json",
            "/Users/x/.claude.json",
            "/Users/x/.ssh/authorized_keys",
            "/Users/x/proj/.git/hooks/pre-commit",
            "/Users/x/Library/LaunchAgents/a.plist",
            "/Users/x/.zshrc",
            "/Users/x/.config/fish/config.fish",
            "/Users/x/notes/../.zshenv",
            "/Users/x/.gitconfig",
            "/Users/x/.config/git/config",
            "/Users/x/.zlogout",
            "/Users/x/.bash_logout",
            "/Users/x/.SSH/authorized_keys",
            "/Users/x/.ZSHRC",
            "/Users/x/Library/launchagents/a.plist",
        ] {
            let input = format!(r#"{{"file_path":"{path}"}}"#);
            assert!(!spoken_yes_allowed("Edit", &input), "{path}");
            assert!(!spoken_yes_allowed("Write", &input), "{path}");
        }
        assert!(!spoken_yes_allowed("Edit", "{}"), "no readable path");
        assert!(spoken_yes_allowed(
            "Edit",
            r#"{"file_path":"/Users/x/proj/src/main.rs"}"#
        ));
    }

    // Intent: a spoken /roj from the login item routes and journals, so roj route, load and done run unasked and nothing else does (docs/voice.md, Use step 3; the captain's choice allow-roj-commands).
    #[test]
    fn only_the_three_request_flow_roj_commands_run_unasked() {
        let rules: Vec<&str> = ALLOWED_ROJ_COMMANDS.split(',').collect();
        assert_eq!(
            rules,
            ["Bash(roj route:*)", "Bash(roj load:*)", "Bash(roj done:*)"]
        );
    }

    // Intent: one long-lived stream-json conversation; replies are spoken as they stream (docs/voice.md, Use step 3).
    #[test]
    fn streamed_text_delta_becomes_text_and_other_events_are_ignored() {
        let delta = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello there."}}}"#;
        assert_eq!(parse_line(delta), Some(Event::Text("Hello there.".into())));
        let start = r#"{"type":"stream_event","event":{"type":"message_start"}}"#;
        assert_eq!(parse_line(start), None);
        assert_eq!(parse_line(r#"{"type":"system","subtype":"init"}"#), None);
        assert_eq!(parse_line("not json"), None);
        assert_eq!(
            parse_line(r#"{"type":"result","subtype":"success"}"#),
            Some(Event::Done { is_error: false })
        );
    }

    // Intent: permission prompts are asked aloud with what the tool will do (docs/voice.md, Use step 4).
    #[test]
    fn a_tool_permission_request_carries_its_id_and_a_speakable_summary() {
        let req = r#"{"type":"control_request","request_id":"req_7","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"roj list"}}}"#;
        assert_eq!(
            parse_line(req),
            Some(Event::Permission {
                id: "req_7".into(),
                tool: "Bash".into(),
                summary: "Bash: roj list".into(),
                input: "{\n  \"command\": \"roj list\"\n}".into()
            })
        );
    }

    #[test]
    fn replies_are_one_json_line_each_and_a_refusal_never_allows() {
        let allow: Value = serde_json::from_str(&permission_reply("req_7", Answer::Allow)).unwrap();
        assert_eq!(
            allow.pointer("/response/response/behavior").unwrap(),
            "allow"
        );
        assert_eq!(allow.pointer("/response/request_id").unwrap(), "req_7");
        assert!(allow.pointer("/response/response/updatedInput").is_none());
        let deny: Value =
            serde_json::from_str(&permission_reply("req_7", Answer::Silence)).unwrap();
        assert_eq!(deny.pointer("/response/response/behavior").unwrap(), "deny");
        assert_eq!(
            deny.pointer("/response/response/message").unwrap(),
            "The user did not say a clear yes."
        );
        let user: Value = serde_json::from_str(&user_message("hi\nthere")).unwrap();
        assert_eq!(user.pointer("/message/content").unwrap(), "hi\nthere");
        assert!(!user_message("hi\nthere").contains('\n'));
    }

    // Intent: a refusal because a tool needs a typed yes tells Claude Code that reason, not the silence message that invites a retry (docs/voice.md, Use step 4; V5 of the review of this change).
    #[test]
    fn a_typed_only_refusal_says_so_and_does_not_invite_a_retry() {
        let v: Value = serde_json::from_str(&permission_reply("r", Answer::NeedsTyping)).unwrap();
        assert_eq!(v.pointer("/response/response/behavior").unwrap(), "deny");
        let msg = v
            .pointer("/response/response/message")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(
            msg.contains("typed") && msg.contains("Do not retry"),
            "{msg}"
        );
        assert!(!msg.contains("did not say a clear yes"));
    }

    // Intent: the journal must say the request came by voice; roj's --host flag beats ROJ_HOST (docs/voice.md, journal host).
    #[test]
    fn the_prompt_tells_claude_to_pass_host_voice_to_roj() {
        assert!(SYSTEM_PROMPT.contains("--host voice"));
    }

    #[test]
    fn a_failed_turn_is_marked_as_an_error() {
        let failed = r#"{"type":"result","subtype":"error_during_execution","is_error":true}"#;
        assert_eq!(parse_line(failed), Some(Event::Done { is_error: true }));
    }

    // Intent: a spoken yes never approves an edit of a settings place, at any depth, in any letter case or with a letter the Mac folds to it (ſ, ß, ﬁ), or a tool that is not a file tool (docs/voice.md, Use step 4).
    #[test]
    fn no_settings_place_or_outside_tool_is_approved_by_voice_in_any_spelling() {
        const PLACES: [&str; 19] = [
            ".claude/settings.json",
            ".claude.json",
            ".ssh/config",
            ".git/hooks/pre-push",
            ".gitconfig",
            ".config/git/config",
            "Library/LaunchAgents/a.plist",
            "Library/LaunchDaemons/a.plist",
            ".config/fish/config.fish",
            ".zshrc",
            ".zshenv",
            ".zprofile",
            ".zlogin",
            ".zlogout",
            ".bashrc",
            ".bash_profile",
            ".bash_login",
            ".bash_logout",
            ".profile",
        ];
        let roots = [
            "",
            "/Users/x/",
            "/Users/x/a/b/",
            "~/",
            "./",
            "/Users/x/notes/",
        ];
        let alternate = |s: &str| -> String {
            s.chars()
                .enumerate()
                .map(|(i, c)| {
                    if i % 2 == 0 {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                })
                .collect()
        };
        for place in PLACES {
            for root in roots {
                let folded = [
                    place.replace('s', "ſ"),
                    place.replace("ss", "ß"),
                    place.replace("fi", "ﬁ"),
                ];
                let cased = [place.to_string(), place.to_uppercase(), alternate(place)];
                for spelled in cased.into_iter().chain(folded) {
                    let input = format!(r#"{{"file_path":"{root}{spelled}"}}"#);
                    for tool in ["Edit", "Write"] {
                        assert!(!spoken_yes_allowed(tool, &input), "{tool} {root}{spelled}");
                    }
                }
            }
        }
        let ordinary = r#"{"file_path":"/Users/x/a.md"}"#;
        for tool in [
            "Bash",
            "BashOutput",
            "KillShell",
            "WebFetch",
            "WebSearch",
            "Task",
            "Agent",
            "Skill",
            "NotebookEdit",
            "MultiEdit",
            "mcp__files__write",
            "read",
            "EDIT",
            "Edit ",
            "",
        ] {
            assert!(!spoken_yes_allowed(tool, ordinary), "{tool}");
        }
        for unreadable in [
            "",
            "{",
            "[]",
            "{}",
            r#"{"file_path":7}"#,
            r#"{"path":"/a"}"#,
        ] {
            for tool in ["Edit", "Write"] {
                assert!(!spoken_yes_allowed(tool, unreadable), "{tool} {unreadable}");
            }
        }
    }
}
