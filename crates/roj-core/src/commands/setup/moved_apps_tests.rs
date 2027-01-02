//! Intent: an app that reads the start line also finds the `/roj` that the line names, and reads the
//! line once, wherever `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` or `GEMINI_CLI_HOME` moved its folder
//! (ADR-0062).
//! Each app is stood in for by a function that looks in the folders where that app was seen to look,
//! and every way the two folders can be there is tried.
//! Layer: unit, because 126 homes in a row are too many for the real program.
use super::tests::{project_ctx, start_line_args};
use super::*;
use crate::output::{Format, Output};
use std::fs;
use std::path::Path;

/// What an app finds when it starts.
#[derive(Debug, PartialEq)]
struct Found {
    lines: usize,
    skill: bool,
    /// Whether each of its agent files is there.
    agents: bool,
}

struct App {
    host: &'static str,
    variable: &'static str,
    /// Its folder in the one that the variable names.
    below: &'static str,
    usual: &'static str,
    /// Where Roj up to 0.2.1 wrote the line in that folder.
    earlier: Option<&'static str>,
    /// What it finds from a home folder, with the variable set to this.
    finds: fn(&Path, Option<&Path>) -> Found,
}

fn found(rules: &[PathBuf], skills: &[PathBuf], agents: &[PathBuf]) -> Found {
    let text = |file: &PathBuf| fs::read_to_string(file).unwrap_or_default();
    Found {
        lines: rules
            .iter()
            .map(|f| text(f).matches(host::START_LINE).count())
            .sum(),
        skill: skills
            .iter()
            .any(|dir| dir.join("roj/SKILL.md").is_file() && dir.join("roj/wiki.md").is_file()),
        agents: agents.iter().all(|f| f.is_file()),
    }
}

const APPS: [App; 3] = [
    App {
        host: "claude-code",
        variable: "CLAUDE_CONFIG_DIR",
        below: "",
        usual: ".claude",
        earlier: Some("CLAUDE.md"),
        finds: |home, set| {
            let folder = set.map_or(home.join(".claude"), Path::to_path_buf);
            let agents = [
                "agents/roj-crew.md",
                "agents/roj-wiki.md",
                "skills/roj-wiki/SKILL.md",
            ];
            found(
                &["CLAUDE.md", "rules/roj.md"].map(|f| folder.join(f)),
                &[folder.join("skills")],
                &agents.map(|f| folder.join(f)),
            )
        },
    },
    // It reads the shared folder only while its own is called by the usual name.
    App {
        host: "copilot-vscode",
        variable: "COPILOT_HOME",
        below: "",
        usual: ".copilot",
        earlier: None,
        finds: |home, set| {
            let usual = home.join(".copilot");
            let folder = set.unwrap_or(&usual);
            let mut skills = vec![folder.join("skills")];
            if folder == usual {
                skills.push(home.join(".agents/skills"));
            }
            found(
                &[folder.join("copilot-instructions.md")],
                &skills,
                &[folder.join("agents/roj-wiki.agent.md")],
            )
        },
    },
    App {
        host: "shared-agents",
        variable: "GEMINI_CLI_HOME",
        below: ".gemini",
        usual: ".gemini",
        earlier: None,
        finds: |home, set| {
            let home = set.unwrap_or(home);
            found(
                &[home.join(".gemini/GEMINI.md")],
                &[home.join(".gemini/skills"), home.join(".agents/skills")],
                &[],
            )
        },
    },
];

/// What the variable names.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Set {
    No,
    TheUsualFolder,
    Another,
    InTheProject,
    /// The person made the project their app's own.
    TheProjectItself,
    #[cfg(unix)]
    ALinkToTheUsualFolder,
}

const SETS: &[Set] = &[
    Set::No,
    Set::TheUsualFolder,
    Set::Another,
    Set::InTheProject,
    Set::TheProjectItself,
    #[cfg(unix)]
    Set::ALinkToTheUsualFolder,
];

/// How a folder of an app is when setup starts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Was {
    Missing,
    Empty,
    /// With the line of Roj up to 0.2.1.
    WithEarlierLine,
    /// As a run with no variable set left the usual folder. The moved one is then a copy, or the
    /// folder itself where the usual one is missing.
    SetUp,
}

const WAS: [Was; 4] = [Was::Missing, Was::Empty, Was::WithEarlierLine, Was::SetUp];

/// Sets up as `setup` does, but writes the planned files with no wait for the disk, which would take
/// most of the time here. `write_hosts` itself is under test end to end.
fn run(base: &Path, folders: &Folders, named: Option<&str>, on: bool) -> Vec<String> {
    let args = SetupArgs {
        start_line: on,
        remove_start_line: !on,
        ..start_line_args(named.map(String::from).into_iter().collect())
    };
    let plans = plan_hosts(&args, folders).unwrap();
    let lines = plan_start_line(&project_ctx(base), &args, folders, |_| None).unwrap();
    let mut changed = Vec::new();
    for plan in &plans {
        let Target::Folder {
            skill_file,
            skill,
            skill_plan,
            beside,
            wiki_files,
            ..
        } = &plan.target
        else {
            continue;
        };
        let files = beside.iter().chain(wiki_files).map(|(f, t, p)| (f, t, p));
        for (file, text, plan) in files.chain([(skill_file, skill, skill_plan)]) {
            if *plan != Write::Same {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, text).unwrap();
                changed.push(display(file));
            }
        }
    }
    changed.extend(apply_start_line(&lines).unwrap().files);
    changed
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let (from, to) = (
            entry.as_ref().unwrap().path(),
            to.join(entry.unwrap().file_name()),
        );
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(from, to).unwrap();
        }
    }
}

fn prepare(base: &Path, app: &App, folder: &Path, was: Was) {
    if was != Was::Missing {
        fs::create_dir_all(folder).unwrap();
    }
    if let (Was::WithEarlierLine, Some(file)) = (was, app.earlier) {
        fs::write(folder.join(file), host::with_start_line("# Mine\n")).unwrap();
    }
    if was == Was::SetUp {
        let home = base.join("home");
        let usual = home.join(app.usual);
        let was_there = usual.is_dir();
        fs::create_dir_all(&usual).unwrap();
        run(base, &Folders::new(home, |_| None), None, true);
        if folder != usual {
            copy(&usual, folder);
        }
        if !was_there {
            fs::remove_dir_all(usual).unwrap();
        }
    }
}

/// Sets one home up, again, and takes the line out, and looks at what the app finds each time.
fn check(app: &App, set: Set, usual: Was, moved: Was, named: bool) {
    let case = format!(
        "{} {set:?}, usual {usual:?}, moved {moved:?}, named {named}",
        app.host
    );
    let base = tempfile::tempdir().unwrap();
    let base = base.path();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let project = project_ctx(base).project_root();
    // In the home folder or the project, a folder that the variable names.
    let old = home.join(app.usual);
    prepare(base, app, &old, usual);
    let named_by_variable = match set {
        Set::No => None,
        Set::TheUsualFolder if app.below.is_empty() => Some(old.clone()),
        Set::TheUsualFolder => Some(home.clone()),
        Set::Another => Some(home.join("moved")),
        Set::InTheProject => Some(project.join("moved")),
        Set::TheProjectItself => Some(project.clone()),
        #[cfg(unix)]
        Set::ALinkToTheUsualFolder => {
            // With nothing after the last slash, which a link's own path must not end in.
            let link: PathBuf = home.join("moved").join(app.below).components().collect();
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&old, &link).unwrap();
            Some(home.join("moved"))
        }
    };
    let apart = matches!(
        set,
        Set::Another | Set::InTheProject | Set::TheProjectItself
    );
    if let (true, Some(folder)) = (apart, &named_by_variable) {
        prepare(base, app, &folder.join(app.below), moved);
    }
    let mut folders = Folders::new(home.clone(), |name| {
        named_by_variable
            .clone()
            .filter(|_| name == app.variable)
            .map(Into::into)
    });
    folders.project = Some(project);
    let finds = || (app.finds)(&home, named_by_variable.as_deref());
    let finds_without = || (app.finds)(&home, None);
    let host = named.then_some(app.host);
    let (usual_was_there, before) = (old.is_dir(), finds());

    let there = named_by_variable
        .as_ref()
        .map_or(usual_was_there, |n| n.join(app.below).is_dir());
    // Gemini CLI's host stands for more apps, so its folder alone says that it is here.
    let here = if app.host == "shared-agents" {
        there
    } else {
        named || there || usual_was_there
    };
    run(base, &folders, host, true);
    let with = finds();
    if set == Set::InTheProject {
        assert_eq!(with, before, "{case}: the project's files");
    } else if here {
        let all = Found {
            lines: 1,
            skill: true,
            agents: true,
        };
        assert_eq!(with, all, "{case}");
    }
    assert!(
        with.lines == 0 || with.skill || set == Set::InTheProject,
        "{case}: the line names no skill"
    );
    if usual_was_there {
        let all = Found {
            lines: 1,
            skill: true,
            agents: true,
        };
        assert_eq!(finds_without(), all, "{case}: without the variable");
    } else if apart && !named {
        assert!(
            !old.exists(),
            "{case}: made the folder that the person moved away"
        );
    }
    assert_eq!(
        run(base, &folders, host, true),
        Vec::<String>::new(),
        "{case}: twice"
    );
    run(base, &folders, host, false);
    if usual_was_there || here {
        assert_eq!(
            (finds().lines, finds_without().lines),
            (0, 0),
            "{case}: the line stays"
        );
    }
}

#[test]
fn an_app_that_reads_the_line_finds_the_skill_it_names_wherever_its_folder_is() {
    let mut cases = Vec::new();
    for app in &APPS {
        for (set, usual, moved) in SETS.iter().flat_map(|s| {
            WAS.iter()
                .flat_map(move |u| WAS.iter().map(move |m| (*s, *u, *m)))
        }) {
            let apart = matches!(
                set,
                Set::Another | Set::InTheProject | Set::TheProjectItself
            );
            let no_such = |was| was == Was::WithEarlierLine && app.earlier.is_none();
            // Where there is one folder, how a second one was says nothing, and the run that a copy
            // needs leaves no empty one.
            let same_as_another = (!apart && moved != Was::Missing)
                || (usual, moved) == (Was::Empty, Was::SetUp)
                || (set == Set::TheUsualFolder && usual != Was::Empty)
                // It is there, and it is never the folder in the one that the variable names.
                || (set == Set::TheProjectItself && (moved == Was::Missing || !app.below.is_empty()));
            #[cfg(unix)]
            let same_as_another = same_as_another
                // No app starts from a link to nothing.
                || (set == Set::ALinkToTheUsualFolder && usual == Was::Missing);
            if no_such(usual) || no_such(moved) || same_as_another {
                continue;
            }
            cases.push((app, set, usual, moved, false));
            // A name given changes only what happens to a folder that is not there.
            if usual == Was::Missing {
                cases.push((app, set, usual, moved, true));
            }
        }
    }
    // Side by side: each save waits for the disk.
    std::thread::scope(|s| {
        for some in cases.chunks(cases.len().div_ceil(8)) {
            s.spawn(move || {
                for (app, set, usual, moved, named) in some {
                    check(app, *set, *usual, *moved, *named);
                }
            });
        }
    });
    assert_eq!(cases.len(), if cfg!(unix) { 126 } else { 119 });
}

/// Source: ADR-0062, "a moved folder inside the project you are in gets no file. Setup lists it as
/// `left-out`", in each of the formats, and as no agent that has Roj.
#[test]
fn a_folder_in_the_project_is_named_as_left_out_and_not_counted() {
    let base = tempfile::tempdir().unwrap();
    let project = project_ctx(base.path()).project_root();
    let moved = project.join("claude");
    fs::create_dir_all(&moved).unwrap();
    let mut folders = Folders::new(base.path().join("home"), |name| {
        (name == "CLAUDE_CONFIG_DIR").then(|| moved.clone().into())
    });
    folders.project = Some(project);
    let plans = plan_hosts(&start_line_args(vec![]), &folders).unwrap();
    let hosts = write_hosts(&plans).unwrap();
    assert!(fs::read_dir(&moved).unwrap().next().is_none());
    let result = SetupResult {
        profile: "default".into(),
        memory: StoreKind::Local,
        remote: None,
        file: "roj.toml".into(),
        changed: false,
        hosts,
        start_line: "off",
        start_line_files: Vec::new(),
        start_line_skipped: Vec::new(),
        start_line_twice: Vec::new(),
        start_line_way_out: None,
        checks_proposed: Vec::new(),
        checks_written: false,
    };
    let output = Output::of(&result).unwrap();
    let skill = display(&moved.join("skills/roj/SKILL.md"));
    let agent = output.render(Format::Agent);
    let said = format!("claude-code  left-out: {skill} is in this project");
    assert!(agent.contains(&said), "{agent}");
    let text = output.render(Format::Text);
    assert!(text.contains("Roj is set up for 0 agents"), "{text}");
    assert!(text.contains("the folder is in this project"), "{text}");
    let json: serde_json::Value = serde_json::from_str(&output.render(Format::Json)).unwrap();
    assert_eq!(json["hosts"][0]["written"], "left-out");
}

/// Source: tech spec, `roj doctor` ("each host folder found"): a moved one too, and once where the
/// variable names a link.
#[test]
fn the_skills_folders_here_are_named_once_each() {
    let base = tempfile::tempdir().unwrap();
    let (home, moved) = (base.path().join("home"), base.path().join("moved"));
    let here = [home.join(".claude/skills"), home.join(".agents/skills")];
    for folder in here.iter().chain([&moved.join("skills")]) {
        fs::create_dir_all(folder).unwrap();
    }
    let found = |names: &Path| {
        Folders::new(home.clone(), |name| {
            (name == "CLAUDE_CONFIG_DIR").then(|| names.into())
        })
        .of_skills()
    };
    let all = [&here[..], &[moved.join("skills")]].concat();
    assert_eq!(found(&moved), all);
    #[cfg(unix)]
    {
        let link = base.path().join("link");
        std::os::unix::fs::symlink(home.join(".claude"), &link).unwrap();
        assert_eq!(found(&link), here);
    }
}
