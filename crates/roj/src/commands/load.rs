//! `roj load` flags and their conversion into the core's arguments.

use roj_core::{LoadArgs, ScopeKind};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// One or more skills as source/skill
    #[arg(required = true)]
    names: Vec<String>,
    /// Add these skills to the run an earlier `roj load` started
    #[arg(long)]
    pub(crate) run: Option<String>,
    /// What the work needs, in words, for the journal
    #[arg(long, value_parser = super::words())]
    need: Option<String>,
    /// The kind of need: idea, feature, bug, refactor, review, feedback, research, docs, other or act
    #[arg(long)]
    kind: Option<String>,
    /// The host agent, such as claude-code or copilot-vscode
    #[arg(long, env = "ROJ_HOST")]
    host: Option<String>,
    /// The playbook the work follows
    #[arg(long)]
    playbook: Option<String>,
    /// How the work runs: direct, playbook, crew or handoff
    #[arg(long)]
    mode: Option<String>,
}

impl Args {
    pub(crate) fn to_core(&self, scope: Option<ScopeKind>) -> LoadArgs {
        LoadArgs {
            names: self.names.clone(),
            scope,
            run: self.run.clone(),
            need: self.need.clone(),
            kind: self.kind.clone(),
            host: self.host.clone(),
            playbook: self.playbook.clone(),
            mode: self.mode.clone(),
        }
    }
}
