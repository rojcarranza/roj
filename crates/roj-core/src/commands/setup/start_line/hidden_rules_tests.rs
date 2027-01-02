//! Intent: turning the start line on never stops Codex, Gemini CLI, `OpenCode` or Junie reading a
//! rule of the person's that it read before, and turning it off gives back what there was
//! (ADR-0060).
//! Each app is stood in for by a function that reads files as that app was seen to do, in the
//! versions the architecture names in chapter 10, and every set of files it can find is tried.
//! Layer: unit, because 696 homes in a row are too many for the real program.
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
    opencode_with(home, text(home, CLAUDE))
}

/// The same with `OPENCODE_DISABLE_CLAUDE_CODE` on.
fn opencode_without_claude(home: &Path) -> String {
    opencode_with(home, String::new())
}

fn opencode_with(home: &Path, claude: String) -> String {
    let rules = if home.join(AGENTS).exists() {
        text(home, AGENTS)
    } else {
        claude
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
    listed.fold(rules, |read, file| {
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

/// An environment that holds the one variable, if any, as `OpenCode` was seen to take it.
fn with(variable: Option<&'static str>) -> impl Fn(&str) -> Option<OsString> {
    move |name| (variable == Some(name)).then(|| "1".into())
}

/// Sets up the hosts named, or with none named each one found, and gives the files changed.
fn run(base: &Path, on: bool, hosts: &[&str], variable: Option<&'static str>) -> Vec<String> {
    let hosts = hosts.iter().map(|h| (*h).into()).collect();
    let args = SetupArgs {
        remove_start_line: !on,
        ..super::super::tests::start_line_args(hosts)
    };
    let args = SetupArgs {
        start_line: on,
        ..args
    };
    let ctx = super::super::tests::project_ctx(base);
    let plan = plan_start_line(&ctx, &args, &base.join("home"), with(variable)).unwrap();
    let line = apply_start_line(&plan).unwrap();
    assert!(line.skipped.is_empty(), "{:?}", line.skipped);
    assert_eq!(line.state, if on { "on" } else { "off" });
    line.files
}

const SHARED: &[&str] = &["shared-agents"];
const FOUND: &[&str] = &[];
const CLAUDE_OFF: Option<&str> = Some("OPENCODE_DISABLE_CLAUDE_CODE");

/// Turns the line on, on again and off in one home, and looks at what the app reads each time.
/// It goes off for every app found, because one app can read the line in another one's file.
fn check(
    files: &[(&'static str, Held)],
    folder: &str,
    app: fn(&Path) -> String,
    variable: Option<&'static str>,
) {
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
    run(base.path(), true, SHARED, variable);
    let (with, lines) = split(&app(&home));
    assert!(
        before.is_subset(&with),
        "{files:?}: read {before:?}, now {with:?}"
    );
    assert_eq!(lines, 1, "{files:?}: how often the line is read");
    assert!(
        run(base.path(), true, SHARED, variable).is_empty(),
        "{files:?}: twice"
    );
    run(base.path(), false, FOUND, variable);
    let (without, lines) = split(&app(&home));
    assert!(before.is_subset(&without), "{files:?}: off lost {before:?}");
    assert_eq!(lines, 0, "{files:?}: the line stays behind");
}

#[test]
fn codex_reads_the_persons_rules_and_the_line_whichever_of_its_files_are_there() {
    let files = [".codex/AGENTS.override.md", ".codex/AGENTS.md"].map(|f| (f, rules(f)));
    for home in homes(&files) {
        check(&home, ".codex", codex, None);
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
            check(&home, folder, app, None);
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
        // Roj up to 0.2.1 left its line in this one.
        (
            CLAUDE,
            vec![
                None,
                rule(CLAUDE),
                Some(host::with_start_line("")),
                rule(CLAUDE).map(|r| host::with_start_line(&r)),
            ],
        ),
        (".config/opencode/config.json", config()),
        (".config/opencode/opencode.json", config()),
        (".config/opencode/opencode.jsonc", config()),
    ];
    let homes = homes(&files);
    assert_eq!(homes.len(), 324);
    // Side by side: each save waits for the disk.
    std::thread::scope(|s| {
        for some in homes.chunks(41) {
            for (app, variable) in [
                (opencode as fn(&Path) -> String, None),
                (opencode_without_claude, CLAUDE_OFF),
            ] {
                s.spawn(move || {
                    for home in some {
                        check(home, ".config/opencode", app, variable);
                    }
                });
            }
        }
    });
}

/// Source: the goal, "`OpenCode` reads the line once, not twice", when what it reads changes after
/// setup: its `AGENTS.md` comes and goes, and with it Claude's file, or the person turns that file
/// off. Setup again brings the line back to once, also from a home that holds it in both places.
#[test]
fn setup_again_brings_the_line_back_to_once_when_opencode_starts_or_stops_reading_claudes_file() {
    for hosts in [SHARED, FOUND] {
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join("home");
        fs::create_dir_all(home.join(".config/opencode")).unwrap();
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(CLAUDE), host::with_start_line("rule of Claude\n")).unwrap();
        let lines = || split(&opencode(&home)).1;
        run(base.path(), true, hosts, None);
        assert_eq!(lines(), 1, "{hosts:?}: only Claude's file");

        fs::write(home.join(AGENTS), "rule of mine\n").unwrap();
        run(base.path(), true, hosts, None);
        assert_eq!(lines(), 1, "{hosts:?}: AGENTS.md came");

        fs::remove_file(home.join(AGENTS)).unwrap();
        assert_eq!(lines(), 2, "{hosts:?}: the line is in both places");
        run(base.path(), true, hosts, None);
        assert_eq!(lines(), 1, "{hosts:?}: AGENTS.md went");

        let lines = || split(&opencode_without_claude(&home)).1;
        assert_eq!(lines(), 0, "{hosts:?}: the variable came");
        run(base.path(), true, hosts, CLAUDE_OFF);
        assert_eq!(lines(), 1, "{hosts:?}: the variable is seen");
    }
}
