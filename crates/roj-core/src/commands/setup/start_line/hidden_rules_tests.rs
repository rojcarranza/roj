//! Intent: turning the start line on never stops Codex, Gemini CLI, `OpenCode` or Junie reading a
//! rule of the person's that it read before, and turning it off gives back what there was
//! (ADR-0060). The same where a variable of the app moved its folder, however the folder got there
//! (ADR-0061).
//! Each app is stood in for by a function that reads files as that app was seen to do, in the
//! versions the architecture names in chapter 10, and every set of files it can find is tried.
//! Layer: unit, because 1,024 homes in a row are too many for the real program.
use super::*;
use std::collections::BTreeSet;
use std::fs;

const AGENTS: &str = ".config/opencode/AGENTS.md";
const CLAUDE: &str = ".claude/CLAUDE.md";
const MINE: &str = ".claude/mine.md";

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

fn text(folder: &Path, file: &str) -> String {
    fs::read_to_string(folder.join(file)).unwrap_or_default()
}

/// One app: where its folder is, and what it reads with its folder in the place of the second path.
struct App {
    usual: &'static str,
    /// The variable that moves the folder, and where the folder then is in the one it names.
    variable: Option<(&'static str, &'static str)>,
    /// A variable that is on.
    on: Option<&'static str>,
    reads: fn(&Path, &Path) -> String,
}

/// How an app's folder came to where its variable says.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Moved {
    /// It did not: no variable is set.
    No,
    BeforeTheLine,
    AfterTheLine,
    /// The old folder stays too, as it does for an app that is started without the variable.
    Copied,
    /// The usual place is a link to it.
    #[cfg(unix)]
    Linked,
}

const MOVES: &[Moved] = &[
    Moved::No,
    Moved::BeforeTheLine,
    Moved::AfterTheLine,
    Moved::Copied,
    #[cfg(unix)]
    Moved::Linked,
];

/// The first of two files that holds text, and that one alone.
const CODEX: App = App {
    usual: ".codex",
    variable: Some(("CODEX_HOME", "")),
    on: None,
    reads: |_, folder| {
        let instead = text(folder, "AGENTS.override.md");
        if instead.trim().is_empty() {
            text(folder, "AGENTS.md")
        } else {
            instead
        }
    },
};

/// `GEMINI_CLI_HOME` moves the skills too, so Roj leaves that one alone.
const GEMINI_CLI: App = App {
    usual: ".gemini",
    variable: None,
    on: None,
    reads: |_, folder| text(folder, "GEMINI.md"),
};

const JUNIE: App = App {
    usual: ".junie",
    variable: Some(("JUNIE_HOME", "")),
    on: None,
    reads: |_, folder| text(folder, "AGENTS.md"),
};

/// The global `AGENTS.md` if there is one, even an empty one, else Claude's file, and then each
/// file that the last list in the three configs names.
const OPENCODE: App = App {
    usual: ".config/opencode",
    variable: Some(("XDG_CONFIG_HOME", "opencode")),
    on: None,
    reads: |home, folder| opencode(home, folder, text(home, CLAUDE)),
};

const OPENCODE_WITHOUT_CLAUDE: App = App {
    on: Some("OPENCODE_DISABLE_CLAUDE_CODE"),
    reads: |home, folder| opencode(home, folder, String::new()),
    ..OPENCODE
};

fn opencode(home: &Path, folder: &Path, claude: String) -> String {
    let rules = if folder.join("AGENTS.md").exists() {
        text(folder, "AGENTS.md")
    } else {
        claude
    };
    let list = ["config.json", "opencode.json", "opencode.jsonc"]
        .iter()
        .filter_map(|name| {
            let config: serde_json::Value = serde_json::from_str(&text(folder, name)).ok()?;
            config.get("instructions").cloned()
        })
        .next_back();
    let listed = list.iter().flat_map(|l| l.as_array().unwrap());
    listed.fold(rules, |read, file| {
        let file = file.as_str().unwrap();
        // A full path takes the place of the home folder in `join`.
        read + &text(home, file.strip_prefix("~/").unwrap_or(file))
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

const SHARED: &[&str] = &["shared-agents"];
const FOUND: &[&str] = &[];

/// The environment of a shell with the app's variables, as the app was seen to take them.
fn shell(app: &App, moved: Option<PathBuf>) -> impl Fn(&str) -> Option<OsString> {
    let (folder, on) = (app.variable.map(|(name, _)| name), app.on);
    move |name| {
        if on == Some(name) {
            return Some("1".into());
        }
        let moved = moved.as_ref().filter(|_| folder == Some(name))?;
        Some(moved.into())
    }
}

/// Sets up the hosts named, or with none named each one found, and gives the files changed.
fn run(
    base: &Path,
    on: bool,
    hosts: &[&str],
    variable: impl Fn(&str) -> Option<OsString>,
) -> Vec<String> {
    let hosts = hosts.iter().map(|h| (*h).into()).collect();
    let args = SetupArgs {
        start_line: on,
        remove_start_line: !on,
        ..super::super::tests::start_line_args(hosts)
    };
    let ctx = super::super::tests::project_ctx(base);
    let folders = Folders::new(base.join("home"), &variable);
    let plan = plan_start_line(&ctx, &args, &folders, variable).unwrap();
    let line = apply_start_line(&plan).unwrap();
    assert!(line.skipped.is_empty(), "{:?}", line.skipped);
    assert_eq!(line.state, if on { "on" } else { "off" });
    line.files
}

/// Puts the folder where the app's variable says, and gives its new place and what the variable
/// then holds.
fn moved_folder(base: &Path, app: &App, moved: Moved) -> (PathBuf, Option<PathBuf>) {
    let home = base.join("home");
    let usual = home.join(app.usual);
    let (Some((_, below)), true) = (app.variable, moved != Moved::No) else {
        return (usual, None);
    };
    let folder = home.join("moved").join(below);
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    if matches!(moved, Moved::AfterTheLine | Moved::Copied) {
        run(base, true, SHARED, shell(app, None));
    }
    if moved == Moved::Copied {
        fs::create_dir_all(&folder).unwrap();
        for entry in fs::read_dir(&usual).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), folder.join(entry.file_name())).unwrap();
        }
    } else {
        fs::rename(&usual, &folder).unwrap();
    }
    #[cfg(unix)]
    if moved == Moved::Linked {
        std::os::unix::fs::symlink(&folder, &usual).unwrap();
    }
    (folder, Some(home.join("moved")))
}

/// Turns the line on, on again and off in one home, and looks at what the app reads each time.
/// It goes off for every app found, because one app can read the line in another one's file.
fn check(files: &[(&'static str, Held)], app: &App, moved: Moved) {
    let base = tempfile::tempdir().unwrap();
    let home = base.path().join("home");
    fs::create_dir_all(home.join(app.usual)).unwrap();
    for (file, held) in files {
        let file = home.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        if let Some(held) = held {
            fs::write(file, held).unwrap();
        }
    }
    let (folder, set) = moved_folder(base.path(), app, moved);
    let variable = shell(app, set);
    let run = |on, hosts| run(base.path(), on, hosts, &variable);
    let reads = |folder: &Path| split(&(app.reads)(&home, folder));
    // The app reads the usual folder when it is started without the variable.
    let usual = (moved == Moved::Copied).then(|| home.join(app.usual));
    let case = format!("{} {:?} {moved:?} {files:?}", app.usual, app.on);

    let (before, _) = reads(&folder);
    run(true, SHARED);
    let (with, lines) = reads(&folder);
    assert!(
        before.is_subset(&with),
        "{case}: read {before:?}, now {with:?}"
    );
    assert_eq!(lines, 1, "{case}: how often the line is read");
    if let Some(usual) = &usual {
        assert_eq!(reads(usual).1, 1, "{case}: without the variable");
    }
    assert!(run(true, SHARED).is_empty(), "{case}: twice");
    run(false, FOUND);
    let (without, lines) = reads(&folder);
    assert!(before.is_subset(&without), "{case}: off lost {before:?}");
    let left = lines + usual.map_or(0, |usual| reads(&usual).1);
    assert_eq!(left, 0, "{case}: the line stays behind");
}

/// Every home with each of these moves of the folder. Side by side: each save waits for the disk.
fn check_all(files: &[(&'static str, Vec<Held>)], app: &App, moves: &[Moved]) -> usize {
    let homes = homes(files);
    let cases: Vec<_> = homes
        .iter()
        .flat_map(|home| moves.iter().map(move |moved| (home, *moved)))
        .collect();
    std::thread::scope(|s| {
        for some in cases.chunks(cases.len().div_ceil(8)) {
            s.spawn(move || {
                for (home, moved) in some {
                    check(home, app, *moved);
                }
            });
        }
    });
    cases.len()
}

#[test]
fn codex_reads_the_persons_rules_and_the_line_whichever_of_its_files_are_there() {
    let files = [".codex/AGENTS.override.md", ".codex/AGENTS.md"].map(|f| (f, rules(f)));
    assert_eq!(check_all(&files, &CODEX, MOVES), 36 * MOVES.len());
}

#[test]
fn gemini_cli_and_junie_read_the_persons_rules_and_the_line() {
    let gemini = [(".gemini/GEMINI.md", rules(".gemini/GEMINI.md"))];
    assert_eq!(check_all(&gemini, &GEMINI_CLI, &[Moved::No]), 6);
    let junie = [(".junie/AGENTS.md", rules(".junie/AGENTS.md"))];
    assert_eq!(check_all(&junie, &JUNIE, MOVES), 6 * MOVES.len());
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
    let mut files = [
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
    for app in [&OPENCODE, &OPENCODE_WITHOUT_CLAUDE] {
        assert_eq!(check_all(&files, app, &[Moved::No]), 324);
    }
    // A move changes which folder's files count, and not what each text in them does.
    files[1].1.remove(1);
    files[2].1.remove(2);
    files[2].1.remove(0);
    files[3..].iter_mut().for_each(|(_, held)| {
        held.remove(1);
    });
    let moves = &MOVES[1..];
    assert_eq!(check_all(&files, &OPENCODE, moves), 32 * moves.len());
    // Claude's file is left out for both folders alike, so one pair of rule files is enough.
    files[1].1.truncate(1);
    files[2].1.remove(0);
    let off = &OPENCODE_WITHOUT_CLAUDE;
    assert_eq!(check_all(&files, off, moves), 8 * moves.len());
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
        let on = |app: &App| run(base.path(), true, hosts, shell(app, None));
        let read = |app: &App| split(&(app.reads)(&home, &home.join(app.usual))).1;
        let lines = || read(&OPENCODE);
        on(&OPENCODE);
        assert_eq!(lines(), 1, "{hosts:?}: only Claude's file");

        fs::write(home.join(AGENTS), "rule of mine\n").unwrap();
        on(&OPENCODE);
        assert_eq!(lines(), 1, "{hosts:?}: AGENTS.md came");

        fs::remove_file(home.join(AGENTS)).unwrap();
        assert_eq!(lines(), 2, "{hosts:?}: the line is in both places");
        on(&OPENCODE);
        assert_eq!(lines(), 1, "{hosts:?}: AGENTS.md went");

        let lines = || read(&OPENCODE_WITHOUT_CLAUDE);
        assert_eq!(lines(), 0, "{hosts:?}: the variable came");
        on(&OPENCODE_WITHOUT_CLAUDE);
        assert_eq!(lines(), 1, "{hosts:?}: the variable is seen");
    }
}
