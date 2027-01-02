//! Intent: `roj setup --start-line` reaches Codex, Gemini CLI, `OpenCode` and Junie through a file
//! of the person's own, and hides none of the rules the person wrote for them (ADR-0060), also
//! where a variable of the app moved its folder (ADR-0061).
//! Layer: end to end, because the files in a scratch HOME are what each app reads.

use super::support::*;

const LINE: &str = "<!-- roj:start-line -->\nFor any task a skill or tool could help with, run /roj first.\n<!-- /roj:start-line -->\n";
const PLACES: [&str; 4] = [
    ".codex/AGENTS.md",
    ".gemini/GEMINI.md",
    ".config/opencode/roj.md",
    ".junie/AGENTS.md",
];
const ENTRY: &str = "~/.config/opencode/roj.md";

fn home_with(folders: &[&str]) -> Home {
    let h = Home::new();
    for folder in folders {
        std::fs::create_dir_all(h.dir.path().join(folder))
            .unwrap_or_else(|e| panic!("{folder}: {e}"));
    }
    h
}

const ALL: [&str; 4] = [".codex", ".gemini", ".config/opencode", ".junie"];

fn read(h: &Home, rel: &str) -> String {
    std::fs::read_to_string(h.dir.path().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn there(h: &Home, rel: &str) -> bool {
    h.dir.path().join(rel).exists()
}

/// Source: the issue, "the line goes to a personal file for Codex, Gemini CLI, `OpenCode` and
/// Junie", and ADR-0059, "never a project's": each app found on the machine gets it, from inside
/// a project too.
#[test]
fn each_of_the_four_apps_gets_the_line_in_a_personal_file() {
    let h = home_with(&ALL);
    let dir = project(&h, "app");
    write(&dir, "AGENTS.md", "# The team's rules\n");
    let before = snapshot(&dir);
    let run = |flag: &str| ok_json(roj_in(&h, &dir, "work").args(["setup", flag]));

    let on = run("--start-line");
    assert_eq!(on["start_line"], "on");
    assert_eq!(on["start_line_skipped"], serde_json::json!([]));
    for place in PLACES {
        assert_eq!(read(&h, place), LINE, "{place}");
    }
    let config: serde_json::Value =
        serde_json::from_str(&read(&h, ".config/opencode/opencode.jsonc")).unwrap();
    assert_eq!(config["instructions"], serde_json::json!([ENTRY]));
    assert_eq!(
        run("--start-line")["start_line_files"],
        serde_json::json!([]),
        "asking twice changes nothing"
    );

    assert_eq!(run("--remove-start-line")["start_line"], "off");
    for place in PLACES {
        assert!(!there(&h, place), "{place} leaves with the line");
    }
    assert!(!read(&h, ".config/opencode/opencode.jsonc").contains(ENTRY));
    assert_unchanged(&before, &snapshot(&dir));
}

/// Source: the issue, "none hides the person's other rules". `OpenCode` stops reading Claude's file
/// once it has a global `AGENTS.md`, and Codex reads `AGENTS.override.md` in place of `AGENTS.md`.
#[test]
fn the_line_hides_none_of_the_persons_other_rules() {
    let h = home_with(&ALL);
    let mine = "# Mine\n\nUse tabs.\n";
    write(h.dir.path(), ".claude/CLAUDE.md", mine);
    write(h.dir.path(), ".codex/AGENTS.override.md", mine);
    let config = "{\n  // my own list\n  \"instructions\": [\"~/mine.md\"]\n}\n";
    write(h.dir.path(), ".config/opencode/opencode.jsonc", config);
    let run = |flag: &str| ok_json(h.roj().args(["setup", flag, "--hosts", "shared-agents"]));

    run("--start-line");
    assert!(!there(&h, ".config/opencode/AGENTS.md"));
    assert_eq!(read(&h, ".claude/CLAUDE.md"), mine);
    let with = read(&h, ".config/opencode/opencode.jsonc");
    assert!(with.contains("// my own list") && with.contains("~/mine.md") && with.contains(ENTRY));
    assert_eq!(
        read(&h, ".codex/AGENTS.override.md"),
        format!("{mine}\n{LINE}")
    );

    run("--remove-start-line");
    assert_eq!(read(&h, ".config/opencode/opencode.jsonc"), config);
    assert_eq!(read(&h, ".codex/AGENTS.override.md"), mine);
}

/// Source: `detect` in the host table: an app's folder says it is on this machine, so Roj makes
/// none for an app that is not.
#[test]
fn an_app_that_is_not_here_gets_no_folder() {
    let h = home_with(&[".codex"]);
    let out = ok_json(
        h.roj()
            .args(["setup", "--start-line", "--hosts", "shared-agents"]),
    );
    assert_eq!(out["start_line_files"].as_array().unwrap().len(), 1);
    assert_eq!(read(&h, ".codex/AGENTS.md"), LINE);
    for folder in &ALL[1..] {
        assert!(!there(&h, folder), "{folder}");
    }
}

/// Source: the issue, "`OpenCode` reads the line once": it reads `~/.claude/CLAUDE.md` while it has
/// no global `AGENTS.md`, so a line that Roj up to 0.2.1 wrote there is not written for it again.
#[test]
fn opencode_reads_a_line_of_an_earlier_roj_once() {
    let h = home_with(&[".config/opencode"]);
    let old = format!("# Mine\n\n{LINE}");
    write(h.dir.path(), ".claude/CLAUDE.md", &old);
    let on = || ok_json(h.roj().args(["setup", "--start-line"]));

    let out = on();
    assert_eq!(out["start_line"], "on");
    assert_eq!(out["start_line_files"], serde_json::json!([]));
    assert_eq!(read(&h, ".claude/CLAUDE.md"), old);

    write(h.dir.path(), ".config/opencode/AGENTS.md", "# Mine\n");
    on();
    assert_eq!(
        read(&h, ".config/opencode/roj.md"),
        LINE,
        "CLAUDE.md is hidden"
    );

    std::fs::remove_file(h.dir.path().join(".config/opencode/AGENTS.md")).unwrap();
    on();
    assert!(!there(&h, ".config/opencode/roj.md"), "read in CLAUDE.md");
    assert!(!read(&h, ".config/opencode/opencode.jsonc").contains(ENTRY));
}

/// Source: the issue, "with `OPENCODE_DISABLE_CLAUDE_CODE` set, `OpenCode` does not read
/// `~/.claude/CLAUDE.md`, so it gets no line": then it gets the line in Roj's own file.
#[test]
fn opencode_told_to_leave_claudes_files_out_gets_the_line_in_rojs_file() {
    for variable in [
        "OPENCODE_DISABLE_CLAUDE_CODE",
        "OPENCODE_DISABLE_CLAUDE_CODE_PROMPT",
    ] {
        let h = home_with(&[".config/opencode"]);
        let old = format!("# Mine\n\n{LINE}");
        write(h.dir.path(), ".claude/CLAUDE.md", &old);
        let out = ok_json(h.roj().env(variable, "1").args(["setup", "--start-line"]));
        assert_eq!(out["start_line"], "on");
        assert_eq!(read(&h, ".config/opencode/roj.md"), LINE, "{variable}");
        assert!(read(&h, ".config/opencode/opencode.jsonc").contains(ENTRY));
        assert_eq!(read(&h, ".claude/CLAUDE.md"), old);
    }
}

/// Source: the issue, "apps that read that file get the line there and in the personal file", and
/// ADR-0059, "never a project's": setup names each such file and leaves it alone, and the two
/// commands it names take the line out of the project and keep it in the person's own files.
#[test]
fn a_project_that_holds_the_line_too_is_named_with_a_way_out_that_works() {
    // Claude Code alone is here; the two files are from apps that are not.
    let h = home_with(&[".claude"]);
    let dir = project(&h, "app");
    let team = "# The team's rules\n";
    let held = [".github/copilot-instructions.md", "AGENTS.md"];
    for file in held {
        write(&dir, file, &format!("{team}\n{LINE}"));
    }
    let before = snapshot(&dir);
    let setup = |flags: &[&str]| ok_json(roj_in(&h, &dir, "work").arg("setup").args(flags));
    let none = serde_json::json!([]);

    let alone = setup(&[]);
    assert_eq!(alone["start_line_twice"], none, "only the project has it");
    for flags in [&["--start-line"][..], &[]] {
        let out = setup(flags);
        let named = out["start_line_twice"].as_array().unwrap();
        assert_eq!(named.len(), 2, "{named:?}");
        for (name, file) in named.iter().zip(held) {
            assert!(name.as_str().unwrap().ends_with(file), "{name}");
        }
        assert_eq!(
            out["start_line_way_out"],
            "roj setup --remove-start-line, then roj setup --start-line"
        );
    }
    let named = setup(&["--hosts", "copilot-vscode", "--start-line"]);
    assert_eq!(
        named["start_line_way_out"],
        "roj setup --hosts copilot-vscode --remove-start-line, then roj setup --hosts copilot-vscode --start-line"
    );
    assert_unchanged(&before, &snapshot(&dir));

    setup(&["--remove-start-line"]);
    for file in held {
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), team);
    }
    assert_eq!(setup(&["--start-line"])["start_line_twice"], none);
    assert_eq!(read(&h, ".claude/rules/roj.md"), LINE);
}

/// Source: the same goal, "not at all": where the project is an app's own folder, or the dotfiles
/// that the app's file links to, its `AGENTS.md` is the person's file. It gets the line, and it is
/// no second place.
#[test]
fn a_project_whose_file_is_the_persons_own_gets_the_line_and_no_note() {
    let on = |h: &Home, dir: &std::path::Path| {
        write(dir, "roj.toml", "");
        let out = ok_json(roj_in(h, dir, "work").args(["setup", "--start-line"]));
        assert_eq!(read(h, ".codex/AGENTS.md"), LINE);
        assert_eq!(out["start_line_twice"], serde_json::json!([]));
    };
    let h = home_with(&[".codex"]);
    on(&h, &h.dir.path().join(".codex"));

    #[cfg(unix)]
    {
        let h = home_with(&[".codex", "dotfiles"]);
        let dotfiles = h.dir.path().join("dotfiles");
        write(&dotfiles, "AGENTS.md", "");
        let link = h.dir.path().join(".codex/AGENTS.md");
        std::os::unix::fs::symlink(dotfiles.join("AGENTS.md"), &link).unwrap();
        on(&h, &dotfiles);
        assert!(link.is_symlink());
    }
}

/// Source: the issue, "the line goes where the app reads it": each folder is where the app was
/// seen to look with its variable set (ADR-0061), and none is at its usual place.
#[test]
fn the_line_follows_a_folder_that_a_variable_moved() {
    let h = home_with(&[
        "moved/codex",
        "moved/junie",
        "moved/config/opencode",
        "moved/config/github-copilot",
    ]);
    let run = |flag: &str| {
        let moved = |name| h.dir.path().join("moved").join(name);
        ok_json(
            h.roj()
                .env("CODEX_HOME", moved("codex"))
                .env("JUNIE_HOME", moved("junie"))
                .env("XDG_CONFIG_HOME", moved("config"))
                .args(["setup", flag]),
        )
    };
    let places = [
        "moved/codex/AGENTS.md",
        "moved/junie/AGENTS.md",
        "moved/config/opencode/roj.md",
        "moved/config/github-copilot/global-copilot-instructions.md",
    ];

    assert_eq!(run("--start-line")["start_line"], "on");
    for place in places {
        assert_eq!(read(&h, place), LINE, "{place}");
    }
    let config: serde_json::Value =
        serde_json::from_str(&read(&h, "moved/config/opencode/opencode.jsonc")).unwrap();
    assert_eq!(
        config["instructions"],
        serde_json::json!(["~/moved/config/opencode/roj.md"])
    );
    for folder in ALL {
        assert!(!there(&h, folder), "{folder} is not the person's");
    }
    assert_eq!(
        run("--start-line")["start_line_files"],
        serde_json::json!([]),
        "asking twice changes nothing"
    );

    assert_eq!(run("--remove-start-line")["start_line"], "off");
    for place in places {
        assert!(!there(&h, place), "{place} leaves with the line");
    }
    assert!(!read(&h, "moved/config/opencode/opencode.jsonc").contains("roj.md"));
}

/// Source: ADR-0059, "never a project's": a variable can name a folder inside the project, which
/// everyone who works on it would get.
#[test]
fn a_folder_moved_into_the_project_is_left_out_and_named() {
    let h = home_with(&[".codex"]);
    let dir = project(&h, "app");
    write(&dir, ".codex/AGENTS.md", "# The team's rules\n");
    let before = snapshot(&dir);
    let on = |codex: &std::path::Path| {
        ok_json(
            roj_in(&h, &dir, "work")
                .env("CODEX_HOME", codex)
                .args(["setup", "--start-line"]),
        )
    };
    let out = on(&dir.join(".codex"));
    assert_unchanged(&before, &snapshot(&dir));
    let skipped = out["start_line_skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(skipped[0].as_str().unwrap().contains("app/.codex"));
    assert_eq!(read(&h, ".codex/AGENTS.md"), LINE);

    let out = on(&dir);
    assert_eq!(out["start_line_skipped"], serde_json::json!([]));
    let own = std::fs::read_to_string(dir.join("AGENTS.md")).unwrap();
    assert_eq!(own, LINE, "the project is the app's own folder");
}
