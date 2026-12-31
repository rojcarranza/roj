//! A scratch home for `roj-core`, with `jira` on its PATH and a project in it.

use roj_core::{
    AddArgs, Ask, Ctx, Error, Format, LedgerApproveArgs, LedgerIdArgs, LedgerNewArgs,
    LedgerStateArgs, LedgerStepArgs, Output, Report, Result, TicketArgs, TicketReadArgs,
    TicketReadResult, TicketSprintResult, ToolAddArgs, add, ledger_approve, ledger_new,
    ledger_show, ledger_state, ledger_step, render_error, ticket_read, ticket_sprint, tool_add,
};
use serde_json::Value;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Marks the child, which runs the test itself, and names its home.
const CHILD: &str = "INT_TICKET_HOME";
pub(crate) const TICKETS: &str = "\n[tickets]\ntool = \"jira\"\n";
pub(crate) const PLAN: &str = r#"{"steps":[{"job":"ticket","tool":"jira"},{"job":"build"}]}"#;

pub(crate) struct Home {
    pub(crate) dir: PathBuf,
    /// The profile that commands run as.
    pub(crate) profile: &'static str,
}

/// Runs `body` in a home whose computer's roj.toml holds `settings`, with `jira` registered as the
/// usage page says. `test` is the path of the calling test. `roj-core` learns its home and the PATH
/// from the environment, which a test cannot change for itself without unsafe code, so the test
/// starts itself again in a child process that has them.
pub(crate) fn in_home(test: &str, settings: &str, body: impl FnOnce(&Home)) {
    if let Some(dir) = std::env::var_os(CHILD) {
        let home = Home {
            dir: dir.into(),
            profile: "work",
        };
        home.add_tool("jira");
        home.add_settings(settings);
        return body(&home);
    }
    let dir = tempfile::tempdir().unwrap();
    let out = child(test, dir.path()).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    print!("{said}");
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    // A path that names no test would otherwise pass with nothing run.
    assert!(
        out.status.success() && said.contains("test result: ok. 1 passed"),
        "{test} failed in its child process"
    );
}

fn child(test: &str, dir: &Path) -> Command {
    let (project, bin) = (dir.join("app"), dir.join("bin"));
    std::fs::create_dir_all(&bin).unwrap();
    let mut init = Command::new("git");
    init.args(["init", "-q"]).arg(&project);
    assert!(init.status().unwrap().success());
    let jira = bin.join(format!("jira{}", std::env::consts::EXE_SUFFIX));
    let mut build = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    build
        .args(["--edition", "2021", "-o"])
        .arg(jira)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/cli/jira_program.rs"
        ));
    assert!(build.status().unwrap().success());

    let path = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path)));
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([test, "--exact", "--nocapture"])
        .current_dir(project)
        .env(CHILD, dir)
        .env("PATH", path.unwrap())
        .env("ROJ_HOME", dir.join("roj-home"))
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .env("JIRA_STAND_IN", dir)
        .env("ROJ_TEST_TIME_IS_UP", dir.join("time-is-up"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("INFINITARY_AXI_KEY");
    child
}

/// Made anew for each command, as the program does.
pub(crate) fn ctx_of(profile: &str) -> Ctx {
    Ctx::new(None, Some(profile.into())).unwrap()
}

pub(crate) struct Yes;

impl Ask for Yes {
    fn confirm(&mut self, _: &str, _: &str) -> bool {
        true
    }

    fn choose(&mut self, _: &str, _: &[String]) -> Option<usize> {
        None
    }
}

impl Home {
    pub(crate) fn ctx(&self) -> Ctx {
        ctx_of(self.profile)
    }

    pub(crate) fn add_tool(&self, name: &str) {
        let args = ToolAddArgs {
            name: name.into(),
            use_line: "reads Jira tickets".into(),
            install: Some(format!("scoop install {name}")),
            outside: true,
            project: false,
        };
        tool_add(&self.ctx(), &args).unwrap();
    }

    pub(crate) fn project(&self) -> PathBuf {
        self.dir.join("app")
    }

    pub(crate) fn put(&self, rel: &str, text: &str) {
        let path = self.dir.join(rel);
        let folder = path.parent().unwrap();
        std::fs::create_dir_all(folder).unwrap();
        let mut file = tempfile::NamedTempFile::new_in(folder).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        file.persist(&path).unwrap();
    }

    pub(crate) fn add_settings(&self, text: &str) {
        let file = "roj-home/config/roj.toml";
        let now = std::fs::read_to_string(self.dir.join(file)).unwrap();
        self.put(file, &(now + text));
    }

    /// How `jira` answers from now on; an empty name is no fault.
    pub(crate) fn fault(&self, name: &str) {
        self.put("fault", name);
    }

    /// Every command line `jira` was started with, one a line.
    pub(crate) fn asked(&self) -> String {
        std::fs::read_to_string(self.dir.join("asked")).unwrap_or_default()
    }

    /// Registers a folder of skills or tools, committed first.
    pub(crate) fn register(&self, folder: &str) {
        let dir = self.dir.join(folder);
        for args in [
            &["init", "-q"][..],
            &["add", "-A"],
            &["commit", "-qm", "all"],
        ] {
            let mut git = Command::new("git");
            git.current_dir(&dir)
                .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
                .args(args);
            assert!(git.status().unwrap().success());
        }
        let args = AddArgs {
            target: dir.to_string_lossy().replace('\\', "/"),
            project: false,
            git_ref: None,
            pin: None,
            skills: Vec::new(),
            prefer: Vec::new(),
            yes: true,
            follow: None,
            adopt: None,
        };
        add(&self.ctx(), &args, &mut Yes).unwrap();
    }

    pub(crate) fn planned(&self, kind: &str, plan: &str) -> String {
        let args = LedgerNewArgs {
            need: "do the ticket".into(),
            kind: kind.into(),
            design: None,
            plan: plan.into(),
        };
        ledger_new(&self.ctx(), &args).unwrap().id
    }

    pub(crate) fn approve(&self, id: &str, step: Option<usize>) {
        let args = LedgerApproveArgs {
            id: id.into(),
            step,
            by_setting: false,
            rev: Some(1),
        };
        ledger_approve(&self.ctx(), &args, &mut Yes).unwrap();
    }

    pub(crate) fn state(&self, id: &str, to: &str) {
        let args = LedgerStateArgs {
            id: id.into(),
            to: to.into(),
            reason: (to == "stopped").then(|| "test".into()),
        };
        ledger_state(&self.ctx(), &args).unwrap();
    }

    pub(crate) fn step(
        &self,
        id: &str,
        step: usize,
        state: &str,
        proof: Option<&str>,
    ) -> Result<()> {
        let args = LedgerStepArgs {
            id: id.into(),
            step,
            state: state.into(),
            proof: proof.map(str::to_string),
            lookup: None,
        };
        ledger_step(&self.ctx(), &args).map(drop)
    }

    /// A run whose plan has the person's yes, with its first step under way.
    pub(crate) fn reading(&self) -> String {
        let id = self.planned("feature", PLAN);
        self.approve(&id, None);
        self.approve(&id, Some(1));
        self.state(&id, "running");
        self.step(&id, 1, "running", None).unwrap();
        id
    }

    pub(crate) fn read(
        &self,
        key: &str,
        comments: usize,
        run: Option<&str>,
    ) -> Result<TicketReadResult> {
        let args = TicketReadArgs {
            key: key.into(),
            comments,
            at: at(run),
        };
        ticket_read(&self.ctx(), &args)
    }

    pub(crate) fn sprint(&self, run: Option<&str>) -> Result<TicketSprintResult> {
        ticket_sprint(&self.ctx(), &at(run))
    }

    /// The run's own file, as `roj ledger show` finds it.
    pub(crate) fn ledger(&self, id: &str) -> String {
        let shown = ledger_show(&self.ctx(), &LedgerIdArgs { id: id.into() }).unwrap();
        std::fs::read_to_string(&shown.path).unwrap()
    }

    /// Every byte the scratch home keeps outside the project's own folder.
    pub(crate) fn kept(&self) -> String {
        let mut all = String::new();
        for (path, bytes) in files(&self.dir.join("roj-home/data")) {
            writeln!(
                all,
                "{}\n{}",
                path.display(),
                String::from_utf8_lossy(&bytes)
            )
            .unwrap();
        }
        all
    }
}

fn at(run: Option<&str>) -> TicketArgs {
    TicketArgs {
        run: run.map(str::to_string),
        host: None,
    }
}

pub(crate) fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            all.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    all.sort();
    all
}

pub(crate) fn json(result: &impl Report) -> Value {
    let text = Output::of(result).unwrap().render(Format::Json);
    serde_json::from_str(&text).unwrap()
}

pub(crate) fn said(result: &impl Report, format: Format) -> String {
    Output::of(result).unwrap().render(format)
}

/// What a command that must fail says: `kind`, `message` and `next`.
pub(crate) fn error<T>(result: Result<T>) -> Value {
    let error: Error = result.err().expect("it did not fail");
    let said: Value = serde_json::from_str(&render_error(&error, Format::Json)).unwrap();
    said["error"].clone()
}
