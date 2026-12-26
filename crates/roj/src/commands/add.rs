//! `roj add` flags and their conversion into the core's arguments.

use roj_core::{AddArgs, PreferArgs, ScopeKind};
use std::path::PathBuf;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// A known name, owner/repo, a Git address, a folder, or <source>/<skill>; leave it out
    /// to record only --prefer lines
    pub(crate) source: Option<String>,
    /// Write the project's roj.toml instead of the machine's
    #[arg(long)]
    project: bool,
    /// Branch, tag or commit to follow
    #[arg(long = "ref", requires = "source")]
    git_ref: Option<String>,
    /// Register only these skills
    #[arg(long = "skill", requires = "source")]
    skills: Vec<String>,
    /// Record which skill does a job, as <job>=<source>/<skill>
    #[arg(long, value_name = "JOB=SKILL")]
    prefer: Vec<String>,
    /// Accept the trust summary without asking
    #[arg(long, short, requires = "source")]
    yes: bool,
    #[command(flatten)]
    following: Following,
    /// Use this folder of one skill's files as that skill's working copy, recorded as edited
    /// against the nearest stored copy; the folder itself is left as it is
    #[arg(long, value_name = "PATH", requires = "source")]
    adopt: Option<PathBuf>,
}

/// The two flags that start and end following a source.
#[derive(clap::Args)]
struct Following {
    /// Keep the source current as /roj routes, taking its changes without asking, scripts
    /// included; needs the whole collection, and only the computer's roj.toml can follow
    #[arg(long, requires = "source", conflicts_with = "no_follow")]
    follow: bool,
    /// Stop following the source
    #[arg(long, requires = "source")]
    no_follow: bool,
}

impl Following {
    /// What these flags ask for; neither leaves the source as it is.
    fn asked(&self) -> Option<bool> {
        (self.follow || self.no_follow).then_some(self.follow)
    }
}

impl Args {
    pub(crate) fn to_core(&self, source: &str, scope: Option<ScopeKind>) -> AddArgs {
        AddArgs {
            target: source.to_string(),
            project: self.project(scope),
            git_ref: self.git_ref.clone(),
            pin: None,
            skills: self.skills.clone(),
            prefer: self.prefer.clone(),
            yes: self.yes,
            follow: self.following.asked(),
            adopt: self.adopt.clone(),
        }
    }

    pub(crate) fn to_prefer(&self, scope: Option<ScopeKind>) -> PreferArgs {
        PreferArgs {
            prefer: self.prefer.clone(),
            project: self.project(scope),
        }
    }

    fn project(&self, scope: Option<ScopeKind>) -> bool {
        self.project || scope == Some(ScopeKind::Project)
    }
}
