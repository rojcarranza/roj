//! The thin program: read arguments, call `roj-core`, print the typed result.

use clap::{Args, Parser, Subcommand, ValueEnum};
use roj_core::add::{AddArgs, add};
use roj_core::doctor::{DoctorArgs, doctor};
use roj_core::list::{ListArgs, list};
use roj_core::load::{LoadArgs, load};
use roj_core::merge::Resolve;
use roj_core::outdated::{OutdatedArgs, outdated};
use roj_core::paths::ScopeKind;
use roj_core::remove::{RemoveArgs, remove};
use roj_core::state::State;
use roj_core::update::{UpdateArgs, update};
use roj_core::{Ctx, Error, Format, Kind, Output, render_error};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

// Each bool is its own command-line flag; clap needs them as separate fields.
#[allow(clippy::struct_excessive_bools)]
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
    /// Print where a registered skill's files are, ready to read
    Load(LoadCmd),
    /// Remove skills; --undo restores the last removal
    Remove(RemoveCmd),
    /// Say what changed upstream, without changing anything
    Outdated(OutdatedCmd),
    /// Bring upstream changes in and keep your edits; --undo restores the last update
    Update(UpdateCmd),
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
struct OutdatedCmd {
    /// Only this source
    source: Option<String>,
}

#[derive(Args)]
struct UpdateCmd {
    /// A source or one skill (source/skill); default every registered skill
    target: Option<String>,
    /// Restore the state saved before the last update
    #[arg(long, conflicts_with_all = ["target", "strict", "resolve"])]
    undo: bool,
    /// Any conflict stops the whole update, so nothing changes
    #[arg(long)]
    strict: bool,
    /// Where both sides changed the same lines of one skill, keep mine or take theirs
    #[arg(long, value_enum)]
    resolve: Option<ResolveArg>,
    /// Accept the trust summary of changed scripts without asking
    #[arg(long, short)]
    yes: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ResolveArg {
    Mine,
    Theirs,
}

#[derive(Args)]
struct LoadCmd {
    /// One or more skills as source/skill
    #[arg(required = true)]
    names: Vec<String>,
}

#[derive(Args)]
struct DoctorCmd {
    /// Repair what has one safe fix, after a backup
    #[arg(long)]
    fix: bool,
}

fn state_of(a: StateArg) -> State {
    match a {
        StateArg::Current => State::Current,
        StateArg::Edited => State::Edited,
        StateArg::Behind => State::Behind,
        StateArg::EditedBehind => State::EditedBehind,
        StateArg::Drifted => State::Drifted,
        StateArg::Conflicted => State::Conflicted,
        StateArg::Missing => State::Missing,
        StateArg::Unmanaged => State::Unmanaged,
    }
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

/// Asks on the terminal; with no terminal the answer is no, so a script needs `--yes`.
#[allow(clippy::print_stderr)] // the prompt is the program's own terminal output
fn ask_on_terminal(summary: &str, question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{summary}\n{question} [y/N] ");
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
            &mut |summary| ask_on_terminal(summary, "Register anyway?"),
        ),
        Cmd::List(l) => list(
            &ctx,
            &ListArgs {
                scope,
                state: l.state.map(state_of),
            },
        ),
        Cmd::Load(l) => load(
            &ctx,
            &LoadArgs {
                names: l.names.clone(),
                scope,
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
        Cmd::Outdated(o) => outdated(
            &ctx,
            &OutdatedArgs {
                source: o.source.clone(),
                scope,
            },
        ),
        Cmd::Update(u) => update(
            &ctx,
            &UpdateArgs {
                target: u.target.clone(),
                undo: u.undo,
                strict: u.strict,
                resolve: u.resolve.map(|r| match r {
                    ResolveArg::Mine => Resolve::Mine,
                    ResolveArg::Theirs => Resolve::Theirs,
                }),
                yes: u.yes,
                scope,
            },
            &mut |summary| ask_on_terminal(summary, "Update anyway?"),
        ),
        Cmd::Doctor(d) => doctor(&ctx, &DoctorArgs { fix: d.fix }),
        Cmd::Version => Ok(version_output()),
    }
}

/// The one rule for the output format: --agent, then --format, then the terminal.
fn pick_format(agent: bool, flag: Option<&str>) -> Format {
    if agent {
        return Format::Agent;
    }
    match flag {
        Some("json") => Format::Json,
        Some("agent") => Format::Agent,
        Some("text") => Format::Text,
        _ if std::io::stdout().is_terminal() => Format::Text,
        _ => Format::Agent,
    }
}

/// Prints an argument error in the format asked for, read from the raw arguments because
/// parsing failed before the flags were understood.
#[allow(clippy::print_stdout, clippy::print_stderr)] // the program prints its own errors
fn usage_error(e: &clap::Error) -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let from_args = args.iter().enumerate().find_map(|(n, a)| {
        a.strip_prefix("--format=").map(str::to_string).or_else(|| {
            (a == "--format")
                .then(|| args.get(n + 1).cloned())
                .flatten()
        })
    });
    let flag = from_args.or_else(|| std::env::var("ROJ_FORMAT").ok());
    let format = pick_format(args.iter().any(|a| a == "--agent"), flag.as_deref());
    let message = e.to_string();
    let first = message
        .lines()
        .next()
        .unwrap_or("bad arguments")
        .trim_start_matches("error: ")
        .to_string();
    let err = Error::new(Kind::Usage, first).next("roj --help");
    match format {
        Format::Json => print!("{}", render_error(&err, format)),
        Format::Agent => eprint!("{}", render_error(&err, format)),
        Format::Text => eprint!("{message}"),
    }
    ExitCode::from(err.kind.exit_code())
}

#[allow(clippy::print_stdout, clippy::print_stderr)] // the program prints its own results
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
    let flag = cli.format.map(|f| match f {
        FormatArg::Json => "json",
        FormatArg::Agent => "agent",
        FormatArg::Text => "text",
    });
    let format = pick_format(cli.agent, flag);
    match run(&cli) {
        Ok(out) => {
            if !cli.quiet || out.exit != 0 {
                print!("{}", out.render(format));
            }
            ExitCode::from(out.exit)
        }
        Err(err) => {
            // JSON is read from standard output, errors included (spec chapter 6).
            if format == Format::Json {
                print!("{}", render_error(&err, format));
            } else {
                eprint!("{}", render_error(&err, format));
            }
            ExitCode::from(err.kind.exit_code())
        }
    }
}
