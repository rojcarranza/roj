//! Intent: where `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME` moved an app's folder, the
//! app finds `/roj`, its agent files and the start line that names it (ADR-0062).
//! Layer: end to end, because the files in a scratch HOME are what each app reads. Each place is
//! where the app was seen to look with its variable set.

use super::support::*;
use std::path::Path;

const VARIABLES: [(&str, &str); 3] = [
    ("CLAUDE_CONFIG_DIR", "moved/claude"),
    ("COPILOT_HOME", "moved/copilot"),
    ("GEMINI_CLI_HOME", "moved/gemini"),
];

/// What the three apps read, each in its moved folder.
const FILES: [&str; 7] = [
    "moved/claude/skills/roj/SKILL.md",
    "moved/claude/skills/roj-wiki/SKILL.md",
    "moved/claude/agents/roj-crew.md",
    "moved/claude/agents/roj-wiki.md",
    "moved/copilot/skills/roj/SKILL.md",
    "moved/copilot/agents/roj-wiki.agent.md",
    "moved/gemini/.agents/skills/roj/SKILL.md",
];
const LINES: [&str; 3] = [
    "moved/claude/rules/roj.md",
    "moved/copilot/copilot-instructions.md",
    "moved/gemini/.gemini/GEMINI.md",
];

/// `roj setup` in `dir`, with each variable naming its folder below `base`.
fn setup(h: &Home, dir: &Path, base: &Path, args: &[&str]) -> serde_json::Value {
    let mut roj = h.roj();
    roj.current_dir(dir).arg("setup").args(args);
    for (variable, folder) in VARIABLES {
        roj.env(variable, base.join(folder));
    }
    ok_json(&mut roj)
}

fn there(h: &Home, rel: &str) -> bool {
    h.dir.path().join(rel).exists()
}

/// Source: the issue, "the app sees neither the start line nor the skill and agent files".
#[test]
fn the_skill_the_agents_and_the_line_go_where_a_variable_moved_the_app() {
    let h = Home::new();
    let home = h.dir.path();
    for folder in ["moved/claude", "moved/copilot", "moved/gemini/.gemini"] {
        std::fs::create_dir_all(home.join(folder)).unwrap();
    }
    let out = setup(&h, home, home, &["--start-line"]);
    for file in FILES {
        assert!(there(&h, file), "{file} is missing: {out}");
    }
    for file in LINES {
        let text = std::fs::read_to_string(home.join(file)).unwrap();
        assert_eq!(text.matches("run /roj first").count(), 1, "{file}: {text}");
    }
    for folder in [".claude", ".copilot", ".gemini"] {
        assert!(!there(&h, folder), "{folder} is not the person's");
    }
    let again = setup(&h, home, home, &["--start-line"]);
    assert_eq!(again["start_line_files"], serde_json::json!([]));
    let rows = again["hosts"].as_array().unwrap();
    assert!(rows.iter().all(|r| r["written"] != "new"), "{again}");

    let doctor = ok_json(
        h.roj()
            .envs(VARIABLES.map(|(v, f)| (v, home.join(f))))
            .arg("doctor"),
    );
    for folder in [
        "moved/claude/skills",
        "moved/copilot/skills",
        "moved/gemini/.agents/skills",
    ] {
        let found = doctor["hosts"].as_array().unwrap().iter();
        assert!(
            found.clone().any(|f| f.as_str().unwrap().ends_with(folder)),
            "{doctor}"
        );
    }

    setup(&h, home, home, &["--remove-start-line"]);
    for file in LINES {
        assert!(!there(&h, file), "{file} leaves with the line");
    }
}

/// Source: ADR-0061, "an app that was not started from your terminal may not have the variable":
/// the usual folder keeps getting its files while it is there, and both say the same.
#[test]
fn a_usual_folder_that_is_still_there_gets_the_files_too() {
    let h = Home::new();
    let home = h.dir.path();
    for folder in [".claude", ".copilot", ".gemini"] {
        std::fs::create_dir_all(home.join(folder)).unwrap();
    }
    setup(&h, home, home, &[]);
    for (usual, moved) in [
        (".claude/skills/roj/SKILL.md", FILES[0]),
        (".claude/skills/roj-wiki/SKILL.md", FILES[1]),
        (".claude/agents/roj-crew.md", FILES[2]),
        (".claude/agents/roj-wiki.md", FILES[3]),
        (".agents/skills/roj/SKILL.md", FILES[4]),
        (".copilot/agents/roj-wiki.agent.md", FILES[5]),
        (".agents/skills/roj/SKILL.md", FILES[6]),
    ] {
        let read = |rel: &str| {
            std::fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
        };
        assert_eq!(read(usual), read(moved), "{moved}");
    }
}

/// Source: ADR-0061, "a moved folder inside the project you are in gets no line, because everyone
/// who works on the project would get it": the same for a skill that holds this computer's paths.
#[test]
fn a_folder_moved_into_the_project_gets_no_file_and_is_named() {
    let h = Home::new();
    let dir = project(&h, "app");
    for folder in ["moved/claude", "moved/copilot", "moved/gemini/.gemini"] {
        write(&dir, &format!("{folder}/theirs.md"), "# The team's\n");
    }
    let before = snapshot(&dir);
    let out = setup(&h, &dir, &dir, &["--start-line"]);
    assert_unchanged(&before, &snapshot(&dir));
    let left_out: Vec<&str> = out["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["written"] == "left-out")
        .map(|r| r["host"].as_str().unwrap())
        .collect();
    assert_eq!(left_out, ["claude-code", "copilot-vscode", "shared-agents"]);
    assert_eq!(out["start_line"], "off");
}

/// Source: rule R8, "Roj overwrites no file it did not write", in a moved folder too.
#[test]
fn a_skill_of_the_persons_in_a_moved_folder_stops_setup_with_nothing_changed() {
    for file in FILES {
        let h = Home::new();
        write(h.dir.path(), file, "# My own\n");
        std::fs::create_dir_all(h.dir.path().join("moved/gemini/.gemini")).unwrap();
        let before = snapshot(h.dir.path());
        let mut roj = h.roj();
        for (variable, folder) in VARIABLES {
            roj.env(variable, h.dir.path().join(folder));
        }
        let (code, said) = fails(roj.args(["setup", "--start-line"]));
        assert!(code == 3, "{file}: {code} {said}");
        assert_unchanged(&before, &snapshot(h.dir.path()));
    }
}
