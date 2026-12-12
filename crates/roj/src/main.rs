//! The thin program: read arguments, call `roj-core`, print the typed result.

use clap::{Args, Parser, Subcommand, ValueEnum};
use roj_core::add::{AddArgs, add};
use roj_core::doctor::{DoctorArgs, doctor};
use roj_core::list::{ListArgs, list};
use roj_core::paths::ScopeKind;
use roj_core::remove::{RemoveArgs, remove};
use roj_core::state::{ALL, State};
use roj_core::{Ctx, Error, Format, Kind, Output, render_error};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "roj", about = "Find, load and keep track of the skills your AI coding agents use", version = env!("CARGO_PKG_VERSION"), disable_version_flag = true)]
struct Cli {
    /// Print the version and the commit this program was built from
    #[arg(short = 'V', long = "version", global = true)]
    show_version: bool,
    /// Output format; the default is text on a terminal and agent otherwise
    #[arg(long, global = true, value_enum, env = "ROJ_FORMAT")]
    format: Option<FormatArg>,
    /// Same as --format agent
    #[arg(long, global = true)]
    agent: bool,
    /// Project root; default is the nearest folder with roj.toml or .git
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    /// Limit the command to the machine or the project
    #[arg(long, global = true, value_enum)]
    scope: Option<ScopeArg>,
    /// Profile name (reserved; profiles arrive with the journal)
    #[arg(long, global = true, env = "ROJ_PROFILE", hide = true)]
    profile: Option<String>,
    /// Print nothing on success
    #[arg(long, short, global = true)]
    quiet: bool,
    /// Accepted for compatibility; output has no colour yet
    #[arg(long, global = true, hide = true)]
    no_color: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Clone, Copy, ValueEnum)]
enum FormatArg {
    Text,
    Json,
    Agent,
}

#[derive(Clone, Copy, ValueEnum)]
enum ScopeArg {
    Machine,
    Project,
    All,
}

#[derive(Subcommand)]
enum Cmd {
    /// Register a source, a collection or one skill
    Add(AddCmd),
    /// Show what is registered, with state
    List(ListCmd),
    /// Remove skills; --undo restores the last removal
    Remove(RemoveCmd),
    /// Report problems and their fixes
    Doctor(DoctorCmd),
    /// Print the version, commit and target
    Version,
}

#[derive(Args)]
struct AddCmd {
    /// A known name, owner/repo, a Git address, a folder, or <source>/<skill>
    source: String,
    /// Write the project's roj.toml instead of the machine's
    #[arg(long)]
    project: bool,
    /// Branch, tag or commit to follow
    #[arg(long = "ref")]
    git_ref: Option<String>,
    /// Register only these skills
    #[arg(long = "skill")]
    skills: Vec<String>,
    /// Accept the trust summary without asking
    #[arg(long, short)]
    yes: bool,
}

#[derive(Args)]
struct ListCmd {
    #[arg(long, value_enum)]
    state: Option<StateArg>,
}

#[derive(Clone, Copy, ValueEnum)]
enum StateArg {
    Current,
    Edited,
    Behind,
    EditedBehind,
    Drifted,
    Conflicted,
    Missing,
    Unmanaged,
}

#[derive(Args)]
struct RemoveCmd {
    /// A skill (source/skill) or a source
    targets: Vec<String>,
    /// Remove although a preference names the skill
    #[arg(long)]
    force: bool,
    /// Restore the last removal, edited copies included
    #[arg(long)]
    undo: bool,
}

#[derive(Args)]
struct DoctorCmd {
    /// Repair what has one safe fix, after a backup
    #[arg(long)]
    fix: bool,
}

fn state_of(a: StateArg) -> State {
    ALL[match a {
        StateArg::Current => 0,
        StateArg::Edited => 1,
        StateArg::Behind => 2,
        StateArg::EditedBehind => 3,
        StateArg::Drifted => 4,
        StateArg::Conflicted => 5,
        StateArg::Missing => 6,
        StateArg::Unmanaged => 7,
    }]
}

fn version_output() -> Output {
    let commit = option_env!("ROJ_COMMIT").unwrap_or("unknown");
    let target = env!("ROJ_TARGET");
    let version = env!("CARGO_PKG_VERSION");
    Output::new(
        serde_json::json!({"version": version, "commit": commit, "target": target}),
        vec![format!("roj {version}  commit: {commit}  target: {target}")],
    )
}

fn confirm_on_terminal(summary: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{summary}\nRegister anyway? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok() && answer.trim().eq_ignore_ascii_case("y")
}

fn run(cli: &Cli) -> Result<Output, Error> {
    let scope = cli.scope.and_then(|s| match s {
        ScopeArg::Machine => Some(ScopeKind::Machine),
        ScopeArg::Project => Some(ScopeKind::Project),
        ScopeArg::All => None,
    });
    let command = match (&cli.command, cli.show_version) {
        (_, true) | (Some(Cmd::Version), _) => return Ok(version_output()),
        (Some(c), _) => c,
        (None, _) => return Err(Error::new(Kind::Usage, "no command given").next("roj --help")),
    };
    let ctx = Ctx::new(cli.root.clone())?;
    match command {
        Cmd::Add(a) => add(
            &ctx,
            &AddArgs {
                target: a.source.clone(),
                project: a.project || scope == Some(ScopeKind::Project),
                git_ref: a.git_ref.clone(),
                skills: a.skills.clone(),
                yes: a.yes,
            },
            &mut confirm_on_terminal,
        ),
        Cmd::List(l) => list(
            &ctx,
            &ListArgs {
                scope,
                state: l.state.map(state_of),
            },
        ),
        Cmd::Remove(r) => remove(
            &ctx,
            &RemoveArgs {
                targets: r.targets.clone(),
                force: r.force,
                undo: r.undo,
                scope,
            },
        ),
        Cmd::Doctor(d) => doctor(&ctx, &DoctorArgs { fix: d.fix }),
        Cmd::Version => Ok(version_output()),
    }
}

/// Prints an argument error in the format asked for, read from the raw arguments because
/// parsing failed before the flags were understood.
fn usage_error(e: &clap::Error) -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let json = args.iter().any(|a| a == "--format=json")
        || args
            .windows(2)
            .any(|w| w[0] == "--format" && w[1] == "json")
        || (!args.iter().any(|a| a.starts_with("--format"))
            && std::env::var("ROJ_FORMAT").is_ok_and(|v| v == "json"));
    let message = e.to_string();
    let first = message
        .lines()
        .next()
        .unwrap_or("bad arguments")
        .trim_start_matches("error: ")
        .to_string();
    let err = Error::new(Kind::Usage, first).next("roj --help");
    if json {
        print!("{}", render_error(&err, Format::Json));
    } else {
        eprint!("{message}");
    }
    ExitCode::from(err.kind.exit_code() as u8)
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            // --help and --version are not failures; clap prints them itself.
            if !e.use_stderr() {
                e.exit();
            }
            return usage_error(&e);
        }
    };
    let format = if cli.agent {
        Format::Agent
    } else {
        match cli.format {
            Some(FormatArg::Json) => Format::Json,
            Some(FormatArg::Agent) => Format::Agent,
            Some(FormatArg::Text) => Format::Text,
            None if std::io::stdout().is_terminal() => Format::Text,
            None => Format::Agent,
        }
    };
    match run(&cli) {
        Ok(out) => {
            if !cli.quiet || out.exit != 0 {
                print!("{}", out.render(format));
            }
            ExitCode::from(out.exit as u8)
        }
        Err(err) => {
            // JSON is read from standard output, errors included (spec chapter 6).
            if format == Format::Json {
                print!("{}", render_error(&err, format));
            } else {
                eprint!("{}", render_error(&err, format));
            }
            ExitCode::from(err.kind.exit_code() as u8)
        }
    }
}
