//! The program's own flags, which every command accepts except `--version`, which only
//! `roj --version` takes.

use crate::commands::Cmd;
use clap::{Parser, ValueEnum};
use roj_core::ScopeKind;
use std::path::PathBuf;

// Each bool is its own command-line flag; clap needs them as separate fields.
#[allow(clippy::struct_excessive_bools)]
#[derive(Parser)]
#[command(name = "roj", about = "Find, load and keep track of the skills your AI coding agents use", version = env!("CARGO_PKG_VERSION"), disable_version_flag = true)]
pub(crate) struct Cli {
    /// Print the version and the commit this program was built from
    // Not global: `roj tool allow --version <hash>` names a script version with the same word.
    #[arg(short = 'V', long = "version")]
    pub(crate) show_version: bool,
    /// Output format; the default is text on a terminal and agent otherwise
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
    /// Accepted for compatibility; output has no colour yet
    #[arg(long, global = true, hide = true)]
    no_color: bool,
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
