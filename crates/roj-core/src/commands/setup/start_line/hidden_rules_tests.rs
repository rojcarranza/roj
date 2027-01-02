//! Intent: turning the start line on never stops Codex, Gemini CLI, `OpenCode` or Junie reading a
//! rule of the person's that it read before, and turning it off gives back what there was
//! (ADR-0060).
//! Each app is stood in for by a function that reads files as that app was seen to do, in the
//! versions the architecture names in chapter 10, and every set of files it can find is tried.
//! Layer: unit, because 210 homes in a row are too many for the real program.
use super::*;
use std::collections::BTreeSet;
use std::fs;

const AGENTS: &str = ".config/opencode/AGENTS.md";
const CLAUDE: &str = ".claude/CLAUDE.md";
const MINE: &str = ".config/opencode/mine.md";

/// What a file holds before setup; none when there is no file.
type Held = Option<String>;

/// A file of rules as a person, an earlier run or a slip of the hand can leave it.
fn rules(file: &str) -> Vec<Held> {
    let text = format!("rule of {file}\n");
    vec![
        None,
        Some(String::new()),
        Some("\n \n".into()),
        Some(host::with_start_line("")),
        Some(host::with_start_line(&text)),
        Some(text),
    ]
}

/// Every home in which each file holds one of its texts.
fn homes(files: &[(&'static str, Vec<Held>)]) -> Vec<Vec<(&'static str, Held)>> {
    files.iter().fold(vec![Vec::new()], |homes, (file, held)| {
        homes
            .iter()
            .flat_map(|home| {
                held.iter().map(move |h| {
                    let mut home = home.clone();
                    home.push((*file, h.clone()));
                    home
                })
            })
            .collect()
    })
}

fn text(home: &Path, file: &str) -> String {
    fs::read_to_string(home.join(file)).unwrap_or_default()
}

/// The first of two files that holds text, and that one alone.
fn codex(home: &Path) -> String {
    let instead = text(home, ".codex/AGENTS.override.md");
    if instead.trim().is_empty() {
        text(home, ".codex/AGENTS.md")
    } else {
        instead
    }
}

/// The global `AGENTS.md` if there is one, even an empty one, else Claude's file, and then each
/// file that the last list in the three configs names.
fn opencode(home: &Path) -> String {
    let rules = if home.join(AGENTS).exists() {
        AGENTS
    } else {
        CLAUDE
    };
    let list = ["config.json", "opencode.json", "opencode.jsonc"]
        .iter()
        .filter_map(|name| {
            let config = text(home, &format!(".config/opencode/{name}"));
            let config: serde_json::Value = serde_json::from_str(&config).ok()?;
            config.get("instructions").cloned()
        })
        .next_back();
    let listed = list.iter().flat_map(|l| l.as_array().unwrap());
    listed.fold(text(home, rules), |read, file| {
        read + &text(home, file.as_str().unwrap().trim_start_matches("~/"))
    })
}

/// The person's rules in what an app read, and how often the start line is there.
fn split(read: &str) -> (BTreeSet<String>, usize) {
    let of_person = read.lines().filter(|l| l.starts_with("rule of "));
    (
        of_person.map(String::from).collect(),
        read.matches(host::START_LINE).count(),
    )
}

fn run(base: &Path, on: bool) -> Vec<String> {
    let args = SetupArgs {
        remove_start_line: !on,
        ..super::super::tests::start_line_args(vec!["shared-agents".into()])
    };
    let args = SetupArgs {
        start_line: on,
        ..args
    };
    let ctx = super::super::tests::project_ctx(base);
    let plan = plan_start_line(&ctx, &args, &base.join("home")).unwrap();
    let (_, changed, skipped) = apply_start_line(&plan).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    changed
}

/// Turns the line on, on again and off in one home, and looks at what the app reads each time.
fn check(files: &[(&'static str, Held)], folder: &str, app: fn(&Path) -> String) {
    let base = tempfile::tempdir().unwrap();
    let home = base.path().join("home");
    fs::create_dir_all(home.join(folder)).unwrap();
    for (file, held) in files {
        let file = home.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        if let Some(held) = held {
            fs::write(file, held).unwrap();
        }
    }
    let (before, _) = split(&app(&home));
    run(base.path(), true);
    let (with, lines) = split(&app(&home));
    assert!(
        before.is_subset(&with),
        "{files:?}: read {before:?}, now {with:?}"
    );
    assert_eq!(lines, 1, "{files:?}: how often the line is read");
    assert!(run(base.path(), true).is_empty(), "{files:?}: twice");
    run(base.path(), false);
    let (without, lines) = split(&app(&home));
    assert!(before.is_subset(&without), "{files:?}: off lost {before:?}");
    assert_eq!(lines, 0, "{files:?}: the line stays behind");
}

#[test]
fn codex_reads_the_persons_rules_and_the_line_whichever_of_its_files_are_there() {
    let files = [".codex/AGENTS.override.md", ".codex/AGENTS.md"].map(|f| (f, rules(f)));
    for home in homes(&files) {
        check(&home, ".codex", codex);
    }
}

#[test]
fn gemini_cli_and_junie_read_the_persons_rules_and_the_line() {
    for (file, folder, app) in [
        (
            ".gemini/GEMINI.md",
            ".gemini",
            (|h| text(h, ".gemini/GEMINI.md")) as fn(&Path) -> String,
        ),
        (".junie/AGENTS.md", ".junie", |h| {
            text(h, ".junie/AGENTS.md")
        }),
    ] {
        for home in homes(&[(file, rules(file))]) {
            check(&home, folder, app);
        }
    }
}

#[test]
fn opencode_reads_the_persons_rules_and_the_line_whichever_files_and_configs_are_there() {
    let rule = |file: &str| Some(format!("rule of {file}\n"));
    let config = || {
        vec![
            None,
            Some("{\"theme\": \"dark\"}".into()),
            Some(format!("{{\"instructions\": [\"~/{MINE}\"]}}")),
        ]
    };
    let files = [
        (MINE, vec![rule(MINE)]),
        (AGENTS, vec![None, Some(String::new()), rule(AGENTS)]),
        (CLAUDE, vec![None, rule(CLAUDE)]),
        (".config/opencode/config.json", config()),
        (".config/opencode/opencode.json", config()),
        (".config/opencode/opencode.jsonc", config()),
    ];
    let homes = homes(&files);
    assert_eq!(homes.len(), 162);
    // Side by side: each save waits for the disk.
    std::thread::scope(|s| {
        for some in homes.chunks(21) {
            s.spawn(move || {
                for home in some {
                    check(home, ".config/opencode", opencode);
                }
            });
        }
    });
}
