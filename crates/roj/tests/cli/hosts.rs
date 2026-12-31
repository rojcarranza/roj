//! Intent: `roj setup` writes the `roj` skill and the crew agent file for Claude Code and VS
//! Code Copilot, never replaces a file it did not write, and touches an instruction file only
//! when the person asks for the optional start line (brief: "the crew agent file and setup for
//! Claude Code and VS Code Copilot" and "the optional start line, off by default"; ADR-0031, ADR-0059).
//! It also writes the `call-roj` skill into a folder the person names, for Claude Duet (the
//! user's ask: "when I ask claude duet to call roj, it would call you").
//! Layer: end to end, because the files in a scratch HOME are what a host reads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::Path;

const START_LINE: &str = "For any task a skill or tool could help with, run /roj first.";

fn setup(h: &Home, args: &[&str]) -> serde_json::Value {
    ok_json(h.roj().arg("setup").args(args))
}

fn read(h: &Home, rel: &str) -> String {
    std::fs::read_to_string(h.dir.path().join(rel)).unwrap()
}

/// Source: the brief, "the crew agent file and setup for Claude Code and VS Code Copilot".
#[test]
fn setup_writes_the_skill_to_both_hosts_and_the_crew_file_where_a_host_has_one() {
    let h = Home::new();
    let out = setup(&h, &["--hosts", "claude-code,copilot-vscode"]);
    assert_eq!(out["hosts"].as_array().unwrap().len(), 2);
    let claude = read(&h, ".claude/skills/roj/SKILL.md");
    let copilot = read(&h, ".agents/skills/roj/SKILL.md");
    assert_eq!(claude, copilot, "both hosts get the same skill");
    assert!(claude.starts_with("---\nname: roj\n"));
    assert!(claude.contains("<!-- written by roj setup -->"));
    assert!(
        !claude.contains("<!-- roj-path -->"),
        "the path line is filled in"
    );
    let line = claude
        .lines()
        .find(|l| l.starts_with("Roj's program on this machine: `"))
        .unwrap();
    let program = line.split('`').nth(1).unwrap();
    let name = Path::new(program).file_stem().unwrap();
    assert_eq!(name, "roj", "Roj's full path is in the skill: {line}");
    assert!(Path::new(program).is_absolute());
    assert!(
        !program.contains('\\'),
        "paths print with forward slashes: {program}"
    );
    let crew = read(&h, ".claude/agents/roj-crew.md");
    assert!(crew.starts_with("---\nname: roj-crew\n"));
    assert!(!h.dir.path().join(".agents/agents").exists());
    assert_eq!(
        out["hosts"][0]["crew_file"]
            .as_str()
            .map(|p| p.ends_with("roj-crew.md")),
        Some(true)
    );
    assert_eq!(out["hosts"][1]["crew_file"], serde_json::Value::Null);
    assert_eq!(out["start_line"], "off");
}

/// Source: ADR-0051, "roj setup writes the wiki helper where a host has a file for one": Claude Code
/// and Copilot in VS Code each get it in their own words with the same instructions, also when
/// another host already writes the shared skill folder.
#[test]
fn setup_writes_the_wiki_helper_for_claude_code_and_copilot() {
    let h = Home::new();
    let out = setup(
        &h,
        &["--hosts", "claude-code,copilot-jetbrains,copilot-vscode"],
    );
    let claude = read(&h, ".claude/agents/roj-wiki.md");
    let copilot = read(&h, ".copilot/agents/roj-wiki.agent.md");
    let command = read(&h, ".claude/skills/roj-wiki/SKILL.md");
    let split = |text: &str| {
        let (head, body) = text
            .strip_prefix("---\n")
            .and_then(|t| t.split_once("\n---\n"))
            .unwrap();
        let head: Vec<String> = head.lines().map(str::to_string).collect();
        (head, body.to_string())
    };
    let (claude_head, claude_body) = split(&claude);
    let (copilot_head, copilot_body) = split(&copilot);
    let (command_head, command_body) = split(&command);
    assert_eq!(claude_body, copilot_body, "both get the same instructions");
    assert!(claude_body.contains("Roj's program on this machine: `"));
    assert!(!claude_body.contains("<!-- roj-path -->"));
    for (head, line) in [
        (&claude_head, "model: haiku"),
        (&claude_head, "effort: low"),
        (&claude_head, "tools: Bash"),
        (
            &copilot_head,
            "model: ['claude-haiku-5.5', 'Claude Haiku 5.5', 'gpt-6-luna', 'GPT-6 Luna']",
        ),
        (&copilot_head, "reasoning-effort: low"),
        (&copilot_head, "tools: ['execute']"),
        (&command_head, "context: fork"),
        (&command_head, "agent: roj-wiki"),
        (&command_head, "disable-model-invocation: true"),
    ] {
        assert!(head.iter().any(|l| l == line), "{line} is not in {head:?}");
    }
    assert!(command_body.contains("$ARGUMENTS"));
    // The skill hands a wiki question to an agent of this very name.
    for head in [&claude_head, &copilot_head] {
        assert!(head.iter().any(|l| l == "name: roj-wiki"));
    }
    assert!(read(&h, ".claude/skills/roj/SKILL.md").contains("`roj-wiki` agent"));

    let names = |n: usize| -> Vec<String> {
        out["hosts"][n]["wiki_files"]
            .as_array()
            .map(|files| {
                files
                    .iter()
                    .map(|f| f.as_str().unwrap().rsplit('/').next().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(names(0), ["roj-wiki.md", "SKILL.md"]);
    assert_eq!(names(1), Vec::<String>::new());
    assert_eq!(names(2), ["roj-wiki.agent.md"]);
    assert_eq!(out["hosts"][2]["shared_with"], "copilot-jetbrains");
}

/// Source: ADV-2, "never replaces a file it did not write", for the wiki helper's files: setup
/// stops before it writes anything.
#[test]
fn a_wiki_helper_roj_did_not_write_stops_setup_with_nothing_changed() {
    for theirs in [
        ".claude/agents/roj-wiki.md",
        ".claude/skills/roj-wiki/SKILL.md",
        ".copilot/agents/roj-wiki.agent.md",
    ] {
        let h = Home::new();
        write(h.dir.path(), theirs, "my own helper\n");
        let before = snapshot(h.dir.path());
        let (code, err) = fails(
            h.roj()
                .args(["setup", "--hosts", "claude-code,copilot-vscode"]),
        );
        assert_eq!((code, &err["error"]["kind"]), (3, &"refused".into()));
        assert!(
            err["error"]["message"].as_str().unwrap().contains(theirs),
            "{err}"
        );
        assert_unchanged(&before, &snapshot(h.dir.path()));
    }
}

/// Source: tech spec, `roj setup`: "Re-running changes nothing."
#[test]
fn running_setup_again_changes_nothing() {
    let h = Home::new();
    setup(&h, &["--hosts", "claude-code,copilot-vscode"]);
    let before = snapshot(h.dir.path());
    let out = setup(&h, &["--hosts", "claude-code,copilot-vscode"]);
    assert_eq!(out["hosts"][0]["written"], "unchanged");
    assert_eq!(out["hosts"][1]["written"], "unchanged");
    let after = snapshot(h.dir.path());
    assert_unchanged(&before, &after);
}

/// Source: tech spec, `roj setup`: "Re-running changes nothing", and docs/usage.md: setup writes no
/// wiki helper for `JetBrains`. The first run makes `~/.agents`, which is also a mark of VS Code, so
/// the runs here find their hosts by folder; the test above names them and cannot see this.
#[test]
fn the_shared_folder_setup_makes_brings_no_copilot_helper_on_the_next_run() {
    for folder in [".config/JetBrains", ".codex"] {
        let h = Home::new();
        std::fs::create_dir_all(h.dir.path().join(folder)).unwrap();
        setup(&h, &[]);
        let before = snapshot(h.dir.path());
        setup(&h, &[]);
        assert_unchanged(&before, &snapshot(h.dir.path()));
        assert!(!h.dir.path().join(".copilot").exists(), "{folder}");
    }
    for folder in [".vscode", ".copilot"] {
        let h = Home::new();
        std::fs::create_dir_all(h.dir.path().join(folder)).unwrap();
        setup(&h, &[]);
        assert!(
            read(&h, ".copilot/agents/roj-wiki.agent.md").contains("name: roj-wiki"),
            "{folder}"
        );
    }
}

/// Source: tech spec, `roj setup` failures: "a file of the same name exists that Roj did not
/// write: stops and asks"; nothing is written for the other host either.
#[test]
fn a_skill_file_roj_did_not_write_stops_setup_with_nothing_changed() {
    let h = Home::new();
    write(
        h.dir.path(),
        ".agents/skills/roj/SKILL.md",
        "my own roj skill\n",
    );
    let before = snapshot(h.dir.path());
    let (code, err) = fails(
        h.roj()
            .args(["setup", "--hosts", "claude-code,copilot-vscode"]),
    );
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "refused");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .ends_with("exists and Roj did not write it")
    );
    assert_unchanged(&before, &snapshot(h.dir.path()));
}

const CALL_ROJ: &str = "upload/call-roj/SKILL.md";
const MARKER: &str = "<!-- written by roj setup -->";

/// Source: the brief of the Claude Duet build, "writes call-roj/SKILL.md into a folder the user
/// names, with Roj's written-by marker, replacing only a file Roj wrote, and prints the next
/// steps".
#[test]
fn setup_writes_the_call_roj_skill_into_the_named_folder_and_says_what_is_left() {
    let h = Home::new();
    let args = ["setup", "--host", "claude-duet", "--dir", "upload"];
    let out = h
        .roj()
        .env("ROJ_FORMAT", "text")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let steps: Vec<&str> = text
        .lines()
        .map(str::trim_start)
        .filter(|l| l.starts_with("1. ") || l.starts_with("2. "))
        .collect();
    assert_eq!(steps.len(), 2, "{text}");
    assert!(
        steps[0].contains("zip") && steps[0].ends_with("call-roj"),
        "{text}"
    );
    assert!(steps[1].contains("Customize, Skills"), "{text}");

    let written = read(&h, CALL_ROJ);
    assert!(written.starts_with("---\nname: call-roj\ndescription: "));
    assert!(written.ends_with(&format!("{MARKER}\n")));
    assert!(skill_files(&h).is_empty(), "no /roj skill for this host");

    let plugin_copy = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../plugins/call-roj/skills/call-roj/SKILL.md"
    ))
    .unwrap();
    assert_eq!(
        written,
        format!("{plugin_copy}{MARKER}\n"),
        "copy plugins/call-roj/skills/call-roj/SKILL.md over crates/roj-core/embedded/call-roj.md"
    );

    let before = snapshot(h.dir.path().join("upload").as_path());
    let again = setup(&h, &args[1..]);
    assert_eq!(again["hosts"][0]["written"], "unchanged");
    assert_unchanged(&before, &snapshot(h.dir.path().join("upload").as_path()));

    write(h.dir.path(), CALL_ROJ, &format!("older text\n{MARKER}\n"));
    let newer = setup(&h, &args[1..]);
    assert_eq!(newer["hosts"][0]["written"], "replaced");
    assert_eq!(read(&h, CALL_ROJ), written);
}

/// Source: the same brief, "replacing only a file Roj wrote"; the other hosts named in the same
/// run are not written either.
#[test]
fn a_call_roj_skill_roj_did_not_write_stops_setup_with_nothing_changed() {
    let h = Home::new();
    write(h.dir.path(), CALL_ROJ, "my own call-roj skill\n");
    let before = snapshot(h.dir.path());
    let (code, err) = fails(h.roj().args([
        "setup",
        "--hosts",
        "claude-code,claude-duet",
        "--dir",
        "upload",
    ]));
    assert_eq!(code, 3);
    assert_eq!(err["error"]["kind"], "refused");
    assert_unchanged(&before, &snapshot(h.dir.path()));
}

/// Source: the same brief, "into a folder the user names": Roj picks none of its own.
#[test]
fn claude_duet_needs_a_named_folder_and_the_folder_needs_claude_duet() {
    let h = Home::new();
    let before = snapshot(h.dir.path());
    for args in [
        vec!["setup", "--hosts", "claude-duet"],
        vec!["setup", "--hosts", "claude-code", "--dir", "upload"],
    ] {
        let (code, err) = fails(h.roj().args(&args));
        assert_eq!(code, 2, "{args:?}: {err}");
        assert_unchanged(&before, &snapshot(h.dir.path()));
    }
}

/// Source: architecture chapter 10: setup "detects the hosts on a machine"; with none, it says so.
#[test]
fn without_a_host_list_setup_writes_only_where_a_host_is() {
    let h = Home::new();
    let none = setup(&h, &[]);
    assert_eq!(none["hosts"], serde_json::json!([]));
    assert!(!h.dir.path().join(".claude").exists());
    std::fs::create_dir_all(h.dir.path().join(".claude")).unwrap();
    let out = setup(&h, &[]);
    assert_eq!(out["hosts"].as_array().unwrap().len(), 1);
    assert_eq!(out["hosts"][0]["host"], "claude-code");
    assert!(!h.dir.path().join(".agents").exists());
}

/// Where Claude Code reads a person's own rules, for every project.
const CLAUDE_PLACE: &str = ".claude/rules/roj.md";
/// Where Copilot reads a person's own instructions, for every project.
const COPILOT_PLACE: &str = ".copilot/copilot-instructions.md";
/// Where Roj up to 0.2.1 wrote the line for Copilot, below the project.
const OLD_COPILOT_PLACE: &str = ".github/copilot-instructions.md";

fn marked_line() -> String {
    format!("<!-- roj:start-line -->\n{START_LINE}\n<!-- /roj:start-line -->\n")
}

/// Source: the brief, "the optional start line, off by default", and the owner's choice of
/// "my personal settings, never a project's files" (ADR-0059): the flag writes one sentence to
/// each app's personal place, from inside a project too, and the project stays as it was.
#[test]
fn the_start_line_goes_to_personal_files_and_never_into_the_project() {
    let h = Home::new();
    let dir = project(&h, "app");
    write(&dir, OLD_COPILOT_PLACE, "# The team's rules\n");
    let hosts = ["--hosts", "claude-code,copilot-vscode"];
    let before = snapshot(&dir);
    let run = |more: &[&str]| ok_json(roj_in(&h, &dir, "work").arg("setup").args(hosts).args(more));

    assert_eq!(run(&[])["start_line"], "off");
    for place in [CLAUDE_PLACE, COPILOT_PLACE] {
        assert!(!h.dir.path().join(place).exists(), "off until asked");
    }

    let on = run(&["--start-line"]);
    assert_eq!(on["start_line"], "on");
    assert_eq!(on["start_line_files"].as_array().unwrap().len(), 2);
    for place in [CLAUDE_PLACE, COPILOT_PLACE] {
        assert_eq!(read(&h, place), marked_line(), "{place}");
    }
    assert_eq!(
        run(&["--start-line"])["start_line_files"],
        serde_json::json!([]),
        "asking twice changes nothing"
    );
    assert_eq!(run(&[])["start_line"], "on", "plain setup reports it");

    assert_eq!(run(&["--remove-start-line"])["start_line"], "off");
    for place in [CLAUDE_PLACE, COPILOT_PLACE] {
        assert!(!h.dir.path().join(place).exists(), "{place} leaves with it");
    }
    assert_unchanged(&before, &snapshot(&dir));
}

/// Source: the owner's choice, "never a project's files" (ADR-0059): for each host that `--hosts`
/// can name beside others, turning the line on leaves a project as it was, both one with no
/// instruction files and one that holds the lines an earlier Roj wrote.
#[test]
fn no_host_gets_the_start_line_in_a_project() {
    let hosts = [
        "claude-code",
        "copilot-vscode",
        "copilot-jetbrains",
        "shared-agents",
        "claude-desktop-chat",
    ];
    let check = |host: &str, with_old_lines: bool| {
        let h = Home::new();
        let dir = project(&h, "app");
        if with_old_lines {
            for place in [OLD_COPILOT_PLACE, "AGENTS.md", "CLAUDE.md"] {
                write(&dir, place, &marked_line());
            }
        }
        let before = snapshot(&dir);
        ok_json(roj_in(&h, &dir, "work").args(["setup", "--start-line", "--hosts", host]));
        assert_unchanged(&before, &snapshot(&dir));
    };
    // Side by side: each run waits for the disk, and ten in a row take many seconds.
    std::thread::scope(|s| {
        for host in hosts {
            for with_old_lines in [false, true] {
                s.spawn(move || check(host, with_old_lines));
            }
        }
    });
}

/// Source: PRD ADV-4 and rule R8, "setting up loses nothing you wrote in your own files": a
/// person's own Copilot instructions stay around the line and are whole again without it.
#[test]
fn the_start_line_is_off_until_asked_and_comes_out_leaving_the_persons_text() {
    let h = Home::new();
    let mine = "# My rules\n\nUse tabs.\n";
    write(h.dir.path(), COPILOT_PLACE, mine);
    setup(&h, &["--hosts", "copilot-vscode"]);
    assert_eq!(
        read(&h, COPILOT_PLACE),
        mine,
        "setup alone never touches it"
    );
    setup(&h, &["--hosts", "copilot-vscode", "--start-line"]);
    assert_eq!(
        read(&h, COPILOT_PLACE),
        format!("{mine}\n{}", marked_line())
    );
    setup(&h, &["--hosts", "copilot-vscode", "--remove-start-line"]);
    assert_eq!(read(&h, COPILOT_PLACE), mine);
}

/// Source: the fault this change found: where a dotfiles tool links `~/.claude/CLAUDE.md` to a
/// read-only copy, the start line stopped setup halfway with "Permission denied".
#[cfg(unix)]
#[test]
fn a_read_only_claude_md_does_not_stop_the_start_line() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let h = Home::new();
    write(h.dir.path(), "managed/CLAUDE.md", "# Managed\n");
    let managed = h.dir.path().join("managed");
    std::fs::create_dir_all(h.dir.path().join(".claude")).unwrap();
    symlink(
        managed.join("CLAUDE.md"),
        h.dir.path().join(".claude/CLAUDE.md"),
    )
    .unwrap();
    std::fs::set_permissions(&managed, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = h
        .roj()
        .args(["setup", "--hosts", "claude-code", "--start-line"])
        .output()
        .unwrap();
    std::fs::set_permissions(&managed, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(&h, CLAUDE_PLACE), marked_line());
    assert_eq!(read(&h, ".claude/CLAUDE.md"), "# Managed\n");
}

/// Source: ADR-0059: Roj up to 0.2.1 wrote the line into `~/.claude/CLAUDE.md` and into project
/// files. The first counts as on, so Claude Code never reads the line twice, and
/// `--remove-start-line` still takes it out of both.
#[test]
fn a_start_line_an_earlier_roj_wrote_counts_and_can_still_be_removed() {
    let h = Home::new();
    let dir = project(&h, "app");
    let old = format!("# Mine\n\n{}", marked_line());
    write(h.dir.path(), ".claude/CLAUDE.md", &old);
    write(&dir, OLD_COPILOT_PLACE, &marked_line());
    write(&dir, "AGENTS.md", &old);
    let hosts = ["--hosts", "claude-code,copilot-vscode,shared-agents"];
    let run = |flag: &str| ok_json(roj_in(&h, &dir, "work").arg("setup").args(hosts).arg(flag));

    run("--start-line");
    assert!(!h.dir.path().join(CLAUDE_PLACE).exists());
    assert_eq!(read(&h, ".claude/CLAUDE.md"), old);
    assert_eq!(read(&h, COPILOT_PLACE), marked_line());

    assert_eq!(run("--remove-start-line")["start_line"], "off");
    assert_eq!(read(&h, ".claude/CLAUDE.md"), "# Mine\n");
    assert_eq!(
        std::fs::read_to_string(dir.join("AGENTS.md")).unwrap(),
        "# Mine\n"
    );
    assert!(!dir.join(OLD_COPILOT_PLACE).exists());
    assert!(!h.dir.path().join(COPILOT_PLACE).exists());
}

/// Source: ADR-0059: Roj has tried no personal place for the hosts of the shared folder, so it
/// writes none, says so, and does not fall back to the project's `AGENTS.md`.
#[test]
fn a_host_without_a_personal_place_is_left_out_and_says_so() {
    let h = Home::new();
    let dir = project(&h, "app");
    let before = snapshot(&dir);
    let out = ok_json(roj_in(&h, &dir, "work").args([
        "setup",
        "--hosts",
        "shared-agents",
        "--start-line",
    ]));
    assert_eq!(out["start_line"], "off");
    assert_eq!(out["start_line_files"], serde_json::json!([]));
    let skipped = out["start_line_skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1);
    assert!(skipped[0].as_str().unwrap().starts_with("shared-agents: "));
    assert_unchanged(&before, &snapshot(&dir));
}

/// Source: the same choice: the personal place is read in every project, so the line needs no
/// project folder to run in.
#[test]
fn outside_a_project_the_copilot_start_line_is_written_all_the_same() {
    let h = Home::new();
    let out = ok_json(h.roj().current_dir(h.dir.path()).args([
        "setup",
        "--hosts",
        "copilot-vscode",
        "--start-line",
    ]));
    assert_eq!(out["start_line"], "on");
    assert_eq!(out["start_line_skipped"], serde_json::json!([]));
    assert_eq!(read(&h, COPILOT_PLACE), marked_line());
    assert!(!h.dir.path().join(".github").exists());
}

/// Source: tech spec, `roj setup`: `~/.agents` alone, which setup makes for other hosts too,
/// does not say Copilot is here, so its folder is not made for the start line.
#[test]
fn the_shared_folder_alone_gets_no_copilot_start_line() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join(".agents")).unwrap();
    let out = setup(&h, &["--start-line"]);
    assert_eq!(out["start_line_files"], serde_json::json!([]));
    assert!(!h.dir.path().join(".copilot").exists());
}

/// Source: GitHub's page on custom instructions for `JetBrains` IDEs names this file for macOS
/// and Windows; the plugin keeps its files in the same folder on Linux.
#[test]
fn for_copilot_in_jetbrains_the_start_line_goes_in_its_global_file() {
    let h = Home::new();
    setup(&h, &["--hosts", "copilot-jetbrains", "--start-line"]);
    let folder = if cfg!(windows) {
        "AppData/Local"
    } else {
        ".config"
    };
    assert_eq!(
        read(
            &h,
            &format!("{folder}/github-copilot/intellij/global-copilot-instructions.md")
        ),
        marked_line()
    );
}

/// Source: the brief, "Add roj check, which runs the project's format, lint and test commands
/// from [checks]": setup proposes them from the project's files and writes them only on a yes.
#[test]
fn setup_proposes_checks_from_the_project_and_writes_them_only_when_confirmed() {
    let h = Home::new();
    let dir = project(&h, "app");
    write(
        &dir,
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    let out = ok_json(roj_in(&h, &dir, "work").args(["setup", "--checks"]));
    assert_eq!(
        out["checks_proposed"],
        serde_json::json!([
            ["format", "cargo fmt --check"],
            ["lint", "cargo clippy -- -D warnings"],
            ["test", "cargo test"]
        ])
    );
    assert_eq!(out["checks_written"], false);
    assert!(!dir.join("roj.toml").exists());

    let out = ok_json(roj_in(&h, &dir, "work").args(["setup", "--checks", "--yes"]));
    assert_eq!(out["checks_written"], true);
    let toml = std::fs::read_to_string(dir.join("roj.toml")).unwrap();
    assert!(toml.contains("[checks]") && toml.contains("lint = \"cargo clippy -- -D warnings\""));

    // A person's own [checks] are never replaced.
    write(
        &dir,
        "roj.toml",
        "version = 1\n[checks]\ntest = \"make mine\"\n",
    );
    let out = ok_json(roj_in(&h, &dir, "work").args(["setup", "--checks", "--yes"]));
    assert_eq!(
        out["checks_proposed"],
        serde_json::json!([["test", "make mine"]])
    );
    assert_eq!(out["checks_written"], false);
}

/// Source: tech spec, `roj setup` ("every target is checked before the first write"): a run
/// that is refused changes nothing, not the profile, not a host file and not `[checks]`.
#[test]
fn a_refused_setup_changes_nothing_at_all() {
    let h = Home::new();
    let dir = project(&h, "app");
    write(
        &dir,
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write(
        h.dir.path(),
        ".agents/skills/roj/SKILL.md",
        "my own roj skill\n",
    );
    let before = snapshot(h.dir.path());
    for args in [
        vec![
            "setup",
            "--profile",
            "other",
            "--hosts",
            "claude-code",
            "--start-line",
            "--remove-start-line",
        ],
        vec!["setup", "--profile", "other", "--hosts", "no-such-host"],
        vec![
            "setup",
            "--profile",
            "other",
            "--hosts",
            "claude-code,copilot-vscode",
            "--checks",
            "--yes",
        ],
    ] {
        let (code, _) = fails(roj_in(&h, &dir, "work").args(&args));
        assert!(code == 2 || code == 3, "{args:?} exited {code}");
        assert_unchanged(&before, &snapshot(h.dir.path()));
    }
}

fn skill_files(h: &Home) -> Vec<String> {
    let mut found: Vec<String> = snapshot(h.dir.path())
        .keys()
        .filter(|k| k.ends_with("skills/roj/SKILL.md"))
        .cloned()
        .collect();
    found.sort();
    found
}

const DESKTOP: &str = ".config/Claude/claude_desktop_config.json";

/// Source: the brief, "write the roj skill to the fewest folders for the hosts it finds":
/// four folder hosts are found, two folders are written.
#[test]
fn setup_writes_the_fewest_folders_for_the_hosts_it_finds() {
    let h = Home::new();
    for dir in [".claude", ".vscode", ".config/JetBrains", ".codex"] {
        std::fs::create_dir_all(h.dir.path().join(dir)).unwrap();
    }
    let out = setup(&h, &[]);
    assert_eq!(out["hosts"].as_array().unwrap().len(), 4);
    assert_eq!(
        skill_files(&h),
        [".agents/skills/roj/SKILL.md", ".claude/skills/roj/SKILL.md"]
    );
    let written: Vec<(&str, &str)> = out["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["host"].as_str().unwrap(), r["written"].as_str().unwrap()))
        .collect();
    assert_eq!(
        written,
        [
            ("claude-code", "new"),
            ("copilot-vscode", "new"),
            ("copilot-jetbrains", "shared"),
            ("shared-agents", "shared")
        ]
    );
}

/// Source: ADR-0046, "the search's instructions sit in a file read only for that step", the same
/// for the person's own wiki in ADR-0047 and its search lines in ADR-0048, and ADR-0053, "rarely
/// used parts sit in files of their own": the skill names each file beside it, so
/// a folder that has the one has the others, and a second setup brings back one that was lost.
#[test]
fn setup_puts_every_file_the_skill_names_beside_each_skill() {
    let h = Home::new();
    for dir in [".claude", ".codex"] {
        std::fs::create_dir_all(h.dir.path().join(dir)).unwrap();
    }
    setup(&h, &[]);
    let folders = [".agents/skills/roj", ".claude/skills/roj"];
    for (name, source) in [
        (
            "advice.md",
            include_str!("../../../roj-core/embedded/skills/roj/advice.md"),
        ),
        (
            "handoff.md",
            include_str!("../../../roj-core/embedded/skills/roj/handoff.md"),
        ),
        (
            "idea.md",
            include_str!("../../../roj-core/embedded/skills/roj/idea.md"),
        ),
        (
            "page.md",
            include_str!("../../../roj-core/embedded/skills/roj/page.md"),
        ),
        (
            "tools.md",
            include_str!("../../../roj-core/embedded/skills/roj/tools.md"),
        ),
        (
            "known-fix.md",
            include_str!("../../../roj-core/embedded/skills/roj/known-fix.md"),
        ),
        (
            "wiki.md",
            include_str!("../../../roj-core/embedded/skills/roj/wiki.md"),
        ),
        (
            "wiki-lines.md",
            include_str!("../../../roj-core/embedded/skills/roj/wiki-lines.md"),
        ),
    ] {
        for folder in folders {
            let text = read(&h, &format!("{folder}/{name}"));
            assert!(text.starts_with(source), "{folder}/{name}");
            assert!(read(&h, &format!("{folder}/SKILL.md")).contains(name));
        }
        std::fs::remove_file(h.dir.path().join(folders[1]).join(name)).unwrap();
        let again = setup(&h, &[]);
        assert_eq!(again["hosts"][0]["written"], "new", "{again}");
        assert!(read(&h, &format!("{}/{name}", folders[1])).starts_with(source));
    }
}

/// Source: the brief, "the mcp mode serving ... hosts with no terminal"; a host is one entry in
/// setup. The config's other entries and key order stay as the person had them.
#[test]
fn an_mcp_host_gets_a_roj_entry_and_keeps_the_rest_of_its_config() {
    let h = Home::new();
    write(
        h.dir.path(),
        DESKTOP,
        "{\"theme\":\"dark\",\"mcpServers\":{\"other\":{\"command\":\"x\"}}}",
    );
    let out = setup(&h, &[]);
    assert_eq!(out["hosts"][0]["host"], "claude-desktop-chat");
    assert_eq!(out["hosts"][0]["via"], "mcp");
    assert!(
        skill_files(&h).is_empty(),
        "a host with no terminal gets no skill folder"
    );
    let config: serde_json::Value = serde_json::from_str(&read(&h, DESKTOP)).unwrap();
    assert_eq!(config["theme"], "dark");
    assert_eq!(config["mcpServers"]["other"]["command"], "x");
    let entry = &config["mcpServers"]["roj"];
    assert_eq!(entry["args"], serde_json::json!(["mcp"]));
    assert_eq!(
        Path::new(entry["command"].as_str().unwrap())
            .file_stem()
            .unwrap(),
        "roj"
    );
    let keys: Vec<&String> = config.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["theme", "mcpServers"]);

    let before = snapshot(h.dir.path());
    let again = setup(&h, &[]);
    assert_eq!(again["hosts"][0]["written"], "unchanged");
    assert_unchanged(&before, &snapshot(h.dir.path()));
}

/// Source: the brief, "a file Roj did not write is never replaced": a config that is not JSON
/// stops setup, and the other hosts are not written either.
#[test]
fn an_mcp_config_that_is_not_json_stops_setup_with_nothing_changed() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join(".claude")).unwrap();
    write(h.dir.path(), DESKTOP, "{bad");
    let before = snapshot(h.dir.path());
    let (code, err) = fails(h.roj().arg("setup"));
    assert_eq!(code, 1);
    assert_eq!(err["error"]["kind"], "parse");
    assert!(err["error"]["next"].as_str().unwrap().contains("roj setup"));
    assert_unchanged(&before, &snapshot(h.dir.path()));
}

/// Source: the brief, "a file Roj did not write is never replaced", applied to a config the
/// person links from a dotfiles folder and keeps private: setup writes through the link and
/// keeps the file's mode, so other servers' tokens do not become readable by others.
#[cfg(unix)]
#[test]
fn a_linked_private_mcp_config_stays_linked_and_private() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let h = Home::new();
    let real = h.dir.path().join("dotfiles/claude_desktop_config.json");
    write(
        h.dir.path(),
        "dotfiles/claude_desktop_config.json",
        "{\"mcpServers\":{\"other\":{\"command\":\"x\"}}}",
    );
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = h.dir.path().join(DESKTOP);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    setup(&h, &[]);
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::metadata(&real).unwrap().mode() & 0o777, 0o600);
    let config: serde_json::Value =
        serde_json::from_str(&read(&h, "dotfiles/claude_desktop_config.json")).unwrap();
    assert_eq!(config["mcpServers"]["other"]["command"], "x");
    assert_eq!(
        config["mcpServers"]["roj"]["args"],
        serde_json::json!(["mcp"])
    );
}

/// Source: the follow-up for the VS Code WSL window: a WSL home whose only trace of VS Code is
/// the `.vscode-server` folder its WSL extension creates must still get the skill, because that
/// window lists `~/.agents/skills` of the WSL home.
#[test]
fn setup_finds_vs_code_by_the_folder_its_wsl_extension_creates() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join(".vscode-server")).unwrap();
    let out = setup(&h, &[]);
    assert_eq!(out["hosts"][0]["host"], "copilot-vscode");
    assert_eq!(skill_files(&h), [".agents/skills/roj/SKILL.md"]);
}

/// Source: the bug where `--start-line` replaced a linked instruction file with a plain copy: a linked
/// `~/.copilot/copilot-instructions.md` stays a link when `--start-line` adds and `--remove-start-line` takes out the line; the real file in the
/// dotfiles folder is the one that changes, and keeps its permissions.
#[cfg(unix)]
#[test]
fn the_start_line_is_written_through_a_linked_instruction_file() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let h = Home::new();
    let mine = "# My rules\n\nUse tabs.\n";
    write(h.dir.path(), "dotfiles/copilot.md", mine);
    let real = h.dir.path().join("dotfiles/copilot.md");
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = h.dir.path().join(COPILOT_PLACE);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let is_link = || {
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    };

    setup(&h, &["--hosts", "copilot-vscode", "--start-line"]);
    assert!(is_link(), "the start line replaced the link with a copy");
    let text = read(&h, "dotfiles/copilot.md");
    assert!(text.starts_with(mine) && text.contains(START_LINE));
    assert_eq!(std::fs::metadata(&real).unwrap().mode() & 0o777, 0o600);

    setup(&h, &["--hosts", "copilot-vscode", "--remove-start-line"]);
    assert!(is_link());
    assert_eq!(read(&h, "dotfiles/copilot.md"), mine);
}

/// Source: the same bug: taking the start line out of a linked file that holds nothing else
/// empties the real file and keeps the link, instead of deleting the link.
#[cfg(unix)]
#[test]
fn removing_the_start_line_from_a_linked_file_with_nothing_else_keeps_the_link() {
    let h = Home::new();
    write(h.dir.path(), "dotfiles/copilot.md", "");
    let real = h.dir.path().join("dotfiles/copilot.md");
    let link = h.dir.path().join(COPILOT_PLACE);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    setup(&h, &["--hosts", "copilot-vscode", "--start-line"]);
    assert!(read(&h, "dotfiles/copilot.md").contains(START_LINE));
    setup(&h, &["--hosts", "copilot-vscode", "--remove-start-line"]);
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(read(&h, "dotfiles/copilot.md"), "");
}

/// Source: the tech spec, "every target is checked before the first write": an instruction
/// file setup cannot read stops it before the skill files are written.
#[test]
fn an_unreadable_instruction_file_stops_setup_before_any_write() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join(".claude/CLAUDE.md")).unwrap();
    let out = h
        .roj()
        .args(["setup", "--hosts", "claude-code", "--start-line"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!h.dir.path().join(".claude/skills/roj/SKILL.md").exists());
}

/// Source: the brief, "marketplace name roj and one plugin call-roj whose source is
/// ./plugins/call-roj"; the names are fixed because the person's Claude step uses them.
#[test]
fn the_marketplace_names_roj_and_one_plugin_call_roj_that_the_plugin_folder_provides() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read_json = |rel: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(root.join(rel)).unwrap()).unwrap()
    };
    let market = read_json(".claude-plugin/marketplace.json");
    assert_eq!(market["name"], "roj");
    let plugins = market["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["name"], "call-roj");
    assert_eq!(plugins[0]["source"], "./plugins/call-roj");
    assert_eq!(
        read_json("plugins/call-roj/.claude-plugin/plugin.json")["name"],
        "call-roj"
    );
    assert!(
        !root.join("plugins/call-roj/skills/roj").exists(),
        "the roj skill stays out"
    );
    assert!(
        !root
            .join("crates/roj-core/embedded/skills/call-roj")
            .exists(),
        "the copy setup embeds is no skill folder, so a collection scan finds one call-roj"
    );
}

/// Source: `.gitattributes`, "Roj embeds these files in the program and writes them to a host
/// as they are, so they stay LF on a Windows checkout too". Git reads those rules the same way on
/// every system, so a file left outside them fails here on Linux and macOS too, not only once a
/// Windows checkout turns it into CRLF.
#[test]
fn every_file_setup_writes_as_it_is_stays_lf_on_every_checkout() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap();
    let roj = own_repository();
    for rel in [
        "crates/roj-core/embedded/skills/roj/SKILL.md",
        "crates/roj-core/embedded/skills/roj/advice.md",
        "crates/roj-core/embedded/skills/roj/handoff.md",
        "crates/roj-core/embedded/skills/roj/idea.md",
        "crates/roj-core/embedded/skills/roj/known-fix.md",
        "crates/roj-core/embedded/skills/roj/page.md",
        "crates/roj-core/embedded/skills/roj/tools.md",
        "crates/roj-core/embedded/skills/roj/wiki.md",
        "crates/roj-core/embedded/skills/roj/wiki-lines.md",
        "crates/roj-core/embedded/skills/roj-wiki/SKILL.md",
        "crates/roj-core/embedded/agents/roj-crew.md",
        "crates/roj-core/embedded/agents/roj-wiki.md",
        "crates/roj-core/embedded/call-roj.md",
        "plugins/call-roj/skills/call-roj/SKILL.md",
    ] {
        assert!(root.join(rel).is_file(), "{rel} moved: name its new place");
        assert_eq!(
            git(roj.path(), &["check-attr", "eol", "--", rel]),
            format!("{rel}: eol: lf")
        );
    }
}
