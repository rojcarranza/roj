//! The program's own flags, which every command accepts except `--version`, which only
//! `roj --version` takes.

use crate::commands::Cmd;
use clap::builder::Styles;
use clap::{Parser, ValueEnum};
use roj_core::ScopeKind;
use std::path::PathBuf;

// Each bool is its own command-line flag; clap needs them as separate fields.
#[allow(clippy::struct_excessive_bools)]
#[derive(Parser)]
#[command(name = "roj", about = "Find, load and keep track of the skills your AI coding agents use", version = env!("CARGO_PKG_VERSION"), disable_version_flag = true, help_template = HELP, styles = styles())]
pub(crate) struct Cli {
    /// Print the version and the commit this program was built from
    // Not global: `roj tool allow --version <hash>` names a script version with the same word.
    #[arg(short = 'V', long = "version")]
    pub(crate) show_version: bool,
    /// Output format; the default is text on a terminal and agent otherwise or under a known agent
    #[arg(long, global = true, value_enum, env = "ROJ_FORMAT")]
    pub(crate) format: Option<FormatArg>,
    /// Same as --format agent
    #[arg(long, global = true)]
    pub(crate) agent: bool,
    /// Project root; default is the nearest folder with roj.toml or .git
    #[arg(long, global = true)]
    pub(crate) root: Option<PathBuf>,
    /// Limit the command to the machine or the project
    #[arg(long, global = true, value_enum)]
    scope: Option<ScopeArg>,
    /// Run as this profile (work, personal, ...), whatever roj.toml says; `ROJ_PROFILE` does the same
    #[arg(long, global = true)]
    pub(crate) profile: Option<String>,
    /// Print nothing on success
    #[arg(long, short, global = true)]
    pub(crate) quiet: bool,
    /// Turn colour off; `NO_COLOR` does the same
    #[arg(long, global = true)]
    pub(crate) no_color: bool,
    #[command(subcommand)]
    pub(crate) command: Option<Cmd>,
}

impl Cli {
    /// The scope the flag limits a command to; `--scope all` and no flag both mean no limit.
    pub(crate) fn scope(&self) -> Option<ScopeKind> {
        self.scope.and_then(|s| match s {
            ScopeArg::Machine => Some(ScopeKind::Machine),
            ScopeArg::Project => Some(ScopeKind::Project),
            ScopeArg::All => None,
        })
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum FormatArg {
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

/// The top-level help, with the commands in five groups by purpose instead of one flat list.
/// A test keeps it in step with the command list.
const HELP: &str = "\
roj - find, load and keep track of the skills your AI coding agents use

Usage: roj <command> [options]

Skills
  add       Register a collection or one skill
  try       Use one skill once, nothing registered
  list      What is registered
  search    Find skills and tools by text
  show      One skill or tool in detail
  load      Where a skill's files are, and its text
  remove    Remove skills; --undo puts them back
  outdated  What changed upstream
  update    Bring upstream changes in, keep your edits

Runs
  route     The skills and tools that fit a need
  ledger    The plan of a multi-step run
  check     Run the project's format, lint and test
  done      Close a run with how it ended
  run       Start a registered tool
  ticket    Read a Jira ticket, or your sprint
  handoff   Hand big work to Infinitary

Tools
  tool      Register, list, remove and allow tools

History and notes
  history   What this profile used, by project
  stats     How often each skill was used
  note      Add a line to your notes
  learn     Propose note lines from your runs
  advise    Your notes on a question, then Kun's
  sync      Share history through a private repo
  forget    Delete journal lines
  wiki      Search your own Markdown files

Setting up
  init      Set this computer up in one go
  setup     Write /roj into your agents
  starter   Register the 19 starter skills
  doctor    Problems and their fixes
  import    Move the old tool's skills in
  mcp       Serve hosts with no terminal
  upgrade   Upgrade roj itself to the newest release
  version   Version, commit and target

Options for every command
  --format <text|json|agent>  text on a terminal, agent otherwise
  --agent                     same as --format agent
  --no-color                  no colour; NO_COLOR does the same
  --profile <name>            run as this profile
  --root <dir>                the project's folder
  --scope <machine|project>   limit to the machine or the project
  -q, --quiet                 print nothing on success
  -V, --version               the version and the commit
  -h, --help                  this help; roj <command> --help for a command

Run roj <command> --help for a command's own options.
";

fn styles() -> Styles {
    use anstyle::{AnsiColor, Effects};
    Styles::styled()
        .header(anstyle::Style::new().effects(Effects::BOLD))
        .usage(anstyle::Style::new().effects(Effects::BOLD))
        .literal(anstyle::Style::new().fg_color(Some(AnsiColor::Cyan.into())))
        .placeholder(anstyle::Style::new().effects(Effects::DIMMED))
        .error(
            anstyle::Style::new()
                .fg_color(Some(AnsiColor::Red.into()))
                .effects(Effects::BOLD),
        )
}

#[cfg(test)]
mod tests {
    //! Intent: the grouped help lists every command once, so a new command cannot be left
    //! out of it. Layer: unit, because it reads the command list and the template only.
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_grouped_help_names_every_command() {
        let help_commands: Vec<&str> = HELP
            .lines()
            .filter_map(|l| l.strip_prefix("  "))
            .filter(|l| !l.starts_with('-'))
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        let mut listed: Vec<&str> = help_commands.clone();
        listed.sort_unstable();
        let mut real: Vec<String> = Cli::command()
            .get_subcommands()
            .map(|c| c.get_name().to_string())
            .filter(|n| n != "help")
            .collect();
        real.sort_unstable();
        assert_eq!(listed, real);
    }
}
