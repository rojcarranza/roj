//! `roj tool` subcommands and their conversion into the core's arguments.

use roj_core::{ScopeKind, ToolAddArgs, ToolAllowArgs, ToolListArgs, ToolRemoveArgs};

#[derive(clap::Args)]
pub(crate) struct Args {
    #[command(subcommand)]
    pub(crate) command: ToolCmd,
}

#[derive(clap::Subcommand)]
pub(crate) enum ToolCmd {
    /// Register a program on the path; Roj never installs or runs it
    Add(AddArgs),
    /// Show each tool, found or missing, outside or not
    List,
    /// Forget a program registered with roj tool add
    Remove(NameArg),
    /// Allow the stored version of a collection's script
    Allow(AllowArgs),
}

#[derive(clap::Args)]
pub(crate) struct AddArgs {
    /// The program's name as it is started, such as chrome-devtools-axi
    name: String,
    /// What the tool does, in one line
    #[arg(long = "use", value_name = "TEXT")]
    use_line: String,
    /// How to install it, shown when it is missing; Roj does not run it
    #[arg(long, value_name = "HINT")]
    install: Option<String>,
    /// The tool acts outside this machine, such as sending or publishing
    #[arg(long)]
    outside: bool,
    /// Write the project's roj.toml instead of the machine's
    #[arg(long)]
    project: bool,
}

#[derive(clap::Args)]
pub(crate) struct NameArg {
    /// The tool's name, or its short name when only one tool has it
    name: String,
}

#[derive(clap::Args)]
pub(crate) struct AllowArgs {
    /// The tool's name, or its short name when only one tool has it
    name: String,
    /// The version roj show printed; refused if the stored script is another version now
    #[arg(long, value_name = "VERSION")]
    version: Option<String>,
}

impl AllowArgs {
    pub(crate) fn to_core(&self) -> ToolAllowArgs {
        ToolAllowArgs {
            name: self.name.clone(),
            version: self.version.clone(),
        }
    }
}

impl AddArgs {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> ToolAddArgs {
        ToolAddArgs {
            name: self.name.clone(),
            use_line: self.use_line.clone(),
            install: self.install.clone(),
            outside: self.outside,
            project: self.project || scope == Some(ScopeKind::Project),
        }
    }
}

pub(crate) fn list(scope: Option<ScopeKind>) -> ToolListArgs {
    ToolListArgs { scope }
}

impl NameArg {
    pub(crate) fn to_remove(&self, scope: Option<ScopeKind>) -> ToolRemoveArgs {
        ToolRemoveArgs {
            name: self.name.clone(),
            scope,
        }
    }
}
