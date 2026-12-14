//! `roj add` flags and their conversion into the core's arguments.

use roj_core::{AddArgs, ScopeKind};

#[derive(clap::Args)]
pub(crate) struct Args {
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

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> AddArgs {
        AddArgs {
            target: self.source.clone(),
            project: self.project || scope == Some(ScopeKind::Project),
            git_ref: self.git_ref.clone(),
            skills: self.skills.clone(),
            yes: self.yes,
        }
    }
}
