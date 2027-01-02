//! Intent: setup writes what it planned, keeps an edit made meanwhile, and puts the start line in
//! each host's own file and no project's (rule R8; ADR-0059).
//! Layer: unit, because each test looks at one step of setup in a scratch home.
use super::start_line::{Intent, LineEdit};
use super::*;

/// Source: the bug where an edit made between setup's read and its write was lost: an edit
/// made after the plan is kept, not overwritten with the plan's old copy. The same holds for the
/// list in `OpenCode`'s config: a file the person names there stays named beside Roj's.
#[test]
fn an_edit_made_after_the_plan_survives_the_start_line_write() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("CLAUDE.md");
    std::fs::write(&file, "# Mine\n").unwrap();
    let plan = (
        vec![LineEdit {
            file: file.clone(),
            intent: Intent::Add,
            listed_in: None,
            of_project: false,
        }],
        Vec::new(),
    );
    std::fs::write(&file, "# Mine\n\nAdded meanwhile.\n").unwrap();
    let line = apply_start_line(&plan).unwrap();
    assert_eq!(line.state, "on");
    assert_eq!(line.files.len(), 1);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("Added meanwhile."), "edit lost: {text}");
    assert!(host::has_start_line(&text));

    let config = dir.path().join("home/.config/opencode/opencode.json");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, "{}").unwrap();
    let args = start_line_args(vec!["shared-agents".into()]);
    let home = dir.path().join("home");
    let plan = plan_start_line(&project_ctx(dir.path()), &args, &at(&home), |_| None).unwrap();
    std::fs::write(&config, r#"{"instructions": ["~/mine.md"]}"#).unwrap();
    apply_start_line(&plan).unwrap();
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("~/mine.md"), "edit lost: {text}");
    assert!(text.contains("roj.md"), "{text}");
}

/// Source: ADR-0059, "a dotfiles tool often links" such a file "to a read-only copy. Setup then
/// stopped halfway": the app of that file is named and left out, and the others get the line.
#[cfg(unix)]
#[test]
fn a_read_only_file_keeps_the_line_from_its_own_app_alone() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let base = tempfile::tempdir().unwrap();
    let (home, managed) = (base.path().join("home"), base.path().join("managed"));
    for folder in [&home.join(".codex"), &home.join(".gemini"), &managed] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let theirs = managed.join("AGENTS.md");
    std::fs::write(&theirs, "# Managed\n").unwrap();
    symlink(&theirs, home.join(".codex/AGENTS.md")).unwrap();
    let args = start_line_args(vec!["shared-agents".into()]);
    let plan = plan_start_line(&project_ctx(base.path()), &args, &at(&home), |_| None).unwrap();
    let lock = |mode| {
        std::fs::set_permissions(&managed, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    lock(0o555);
    let applied = apply_start_line(&plan);
    lock(0o755);
    let line = applied.unwrap();
    let (state, files, skipped) = (line.state, line.files, line.skipped);
    assert_eq!((state, files.len(), skipped.len()), ("on", 1, 1));
    assert!(files[0].contains("GEMINI.md"), "{files:?}");
    assert!(skipped[0].contains("AGENTS.md"), "{skipped:?}");
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "# Managed\n");
}

/// Source: the same lost-edit bug for the MCP config: an entry another program adds after
/// the plan is kept beside Roj's.
#[test]
fn an_entry_added_after_the_plan_survives_the_mcp_config_write() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("claude_desktop_config.json");
    std::fs::write(&config, "{}").unwrap();
    let roj = std::path::PathBuf::from("/bin/roj");
    let plans = vec![HostPlan {
        host: host::HOSTS[0],
        target: Target::Mcp {
            config: config.clone(),
            roj,
            plan: Write::Replace,
        },
    }];
    std::fs::write(&config, r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
    write_hosts(&plans).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(v["mcpServers"]["other"]["command"], "x");
    assert!(v["mcpServers"]["roj"].is_object());
}

/// Source: PRD ADV-2 and rule R8, "Roj overwrites no file it did not write": a file a person
/// makes at one of Roj's places after the plan is kept, and setup stops there.
#[test]
fn a_file_a_person_makes_after_the_plan_is_kept() {
    let args = SetupArgs {
        profile: None,
        memory: None,
        remote: None,
        hosts: vec!["claude-code".into(), "copilot-vscode".into()],
        dir: None,
        start_line: false,
        remove_start_line: false,
        checks: false,
        yes: false,
    };
    let home = tempfile::tempdir().unwrap();
    let plans = plan_hosts(&args, &at(home.path())).unwrap();
    write_hosts(&plans).unwrap();
    let written = files_below(home.path());
    assert!(written.len() > 4, "{written:?}");
    for file in &written {
        let home = tempfile::tempdir().unwrap();
        let plans = plan_hosts(&args, &at(home.path())).unwrap();
        let theirs = home.path().join(file);
        std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        std::fs::write(&theirs, "# Mine\n").unwrap();
        let refused = write_hosts(&plans);
        assert_eq!(
            std::fs::read_to_string(&theirs).unwrap(),
            "# Mine\n",
            "{} was overwritten",
            file.display()
        );
        assert_eq!(refused.unwrap_err().kind, Kind::Refused);
    }
}

/// Source: the owner's choice, "through my personal settings, never a project's files"
/// (ADR-0059): for every set of hosts and each place that can hold an earlier Roj's line, the
/// flag adds the line to each host's personal file and nowhere else. A project's file that holds
/// the line beside one of your own is named and left as it is. The run on real files is in the
/// end-to-end tests.
#[test]
fn every_set_of_hosts_adds_the_start_line_to_personal_files_alone() {
    let jetbrains = [".config", "AppData/Local"][usize::from(cfg!(windows))];
    let jetbrains = format!("{jetbrains}/github-copilot/intellij/global-copilot-instructions.md");
    let places = [
        ("claude-code", Some(".claude/rules/roj.md")),
        ("copilot-vscode", Some(".copilot/copilot-instructions.md")),
        ("copilot-jetbrains", Some(jetbrains.as_str())),
        ("shared-agents", None),
        ("claude-desktop-chat", None),
    ];
    let line = host::with_start_line("");
    let earlier = [
        "home/.claude/CLAUDE.md",
        "project/.github/copilot-instructions.md",
        "project/AGENTS.md",
    ];
    let check = |set: u32, held: u32| {
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join("home");
        for (_, file) in earlier
            .iter()
            .enumerate()
            .filter(|(i, _)| held >> i & 1 == 1)
        {
            let file = base.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, &line).unwrap();
        }
        let on_in_claude = held & 1 == 1;
        let chosen: Vec<_> = places
            .iter()
            .enumerate()
            .filter(|(i, _)| set >> i & 1 == 1)
            .map(|(_, place)| *place)
            .collect();
        let args = start_line_args(chosen.iter().map(|(id, _)| (*id).into()).collect());
        let plan = plan_start_line(&project_ctx(base.path()), &args, &at(&home), |_| None).unwrap();
        let (edits, skipped) = &plan;
        let added: Vec<_> = edits
            .iter()
            .filter(|e| matches!(e.intent, Intent::Add))
            .map(|e| e.file.clone())
            .collect();
        let expected: Vec<_> = chosen
            .iter()
            .filter(|(id, _)| !(on_in_claude && *id == "claude-code"))
            .filter_map(|(_, file)| file.map(|f| home.join(f)))
            .collect();
        assert_eq!(added, expected, "{chosen:?}, earlier lines {held:03b}");
        let named = chosen.iter().any(|(id, _)| *id == "shared-agents");
        assert_eq!(skipped.len(), usize::from(named), "{skipped:?}");

        let has = |ids: &[&str]| chosen.iter().any(|(id, _)| ids.contains(id));
        let in_own = has(&["claude-code", "copilot-vscode", "copilot-jetbrains"]);
        let real = atomic_file::canonicalize(base.path()).unwrap();
        let twice: Vec<_> = [
            (1, has(&["copilot-vscode", "copilot-jetbrains"])),
            (2, has(&["shared-agents"])),
        ]
        .iter()
        .filter(|(i, looked_at)| in_own && *looked_at && held >> i & 1 == 1)
        .map(|(i, _)| display(&real.join(earlier[*i])))
        .collect();
        let applied = apply_start_line(&plan).unwrap();
        assert_eq!(applied.twice, twice, "{chosen:?}, earlier lines {held:03b}");
        for (i, file) in earlier.iter().enumerate() {
            let left = std::fs::read_to_string(base.path().join(file)).unwrap_or_default();
            let before = if held >> i & 1 == 1 {
                line.as_str()
            } else {
                ""
            };
            assert_eq!(left, before, "{file}, {chosen:?}");
        }
    };
    // Side by side: each save waits for the disk.
    std::thread::scope(|s| {
        for held in 0..8 {
            let check = &check;
            s.spawn(move || (1..1_u32 << places.len()).for_each(|set| check(set, held)));
        }
    });
}

/// Source: the issue, "setup does not say so": the person and the agent both read which file of
/// the project holds the line too, and what takes it out.
#[test]
fn both_outputs_name_the_projects_file_and_the_way_out() {
    let base = tempfile::tempdir().unwrap();
    let home = base.path().join("home");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let ctx = project_ctx(base.path());
    std::fs::write(ctx.cwd.join("AGENTS.md"), host::with_start_line("")).unwrap();
    let args = start_line_args(vec!["claude-code".into(), "shared-agents".into()]);
    let result = setup_in(&ctx, &args, || Ok(home), |_| None).unwrap();
    let mut v = View::new();
    result.view(&mut v);
    for text in [result.lines().join("\n"), crate::view::plain(&v.lines(300))] {
        let hosts = "--hosts claude-code,shared-agents";
        let way_out =
            format!("roj setup {hosts} --remove-start-line, then roj setup {hosts} --start-line");
        for part in ["AGENTS.md", &way_out] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }
}

/// Source: `Host::has_own_folder`, "that one alone does not say this host is here": with no
/// host named, the shared folder brings no line for Copilot, and Copilot's own folder does.
#[test]
fn with_no_host_named_only_a_hosts_own_folder_brings_the_line() {
    let base = tempfile::tempdir().unwrap();
    let home = base.path().join("home");
    let adds = || {
        let ctx = project_ctx(base.path());
        let (edits, _) =
            plan_start_line(&ctx, &start_line_args(vec![]), &at(&home), |_| None).unwrap();
        edits
            .iter()
            .filter(|e| matches!(e.intent, Intent::Add))
            .count()
    };
    std::fs::create_dir_all(home.join(".agents")).unwrap();
    assert_eq!(adds(), 0);
    std::fs::create_dir_all(home.join(".copilot")).unwrap();
    assert_eq!(adds(), 1);
}

/// This home folder, with no folder moved out of it, whatever the developer's shell sets.
fn at(home: &std::path::Path) -> Folders {
    Folders::new(home.to_path_buf(), |_| None)
}

pub(super) fn start_line_args(hosts: Vec<String>) -> SetupArgs {
    SetupArgs {
        profile: None,
        memory: None,
        remote: None,
        hosts,
        dir: None,
        start_line: true,
        remove_start_line: false,
        checks: false,
        yes: false,
    }
}

pub(super) fn project_ctx(base: &std::path::Path) -> Ctx {
    let project = base.join("project");
    std::fs::create_dir_all(&project).unwrap();
    Ctx {
        dirs: crate::paths::Dirs {
            config: base.join("config"),
            data: base.join("data"),
        },
        cwd: project.clone(),
        root_override: Some(project),
        profile_override: None,
        folder_names_project: false,
        progress: crate::progress::FetchProgress::default(),
    }
}

fn files_below(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    found
}
