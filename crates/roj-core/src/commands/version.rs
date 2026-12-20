//! `roj version`: the version, commit and target the program was built with.

use crate::output::Report;
use crate::view::{Mark, View};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct VersionResult {
    pub version: String,
    pub commit: String,
    pub target: String,
}

/// The build facts are the program's own, so the program passes them in.
pub fn version(version: &str, commit: &str, target: &str) -> VersionResult {
    VersionResult {
        version: version.into(),
        commit: commit.into(),
        target: target.into(),
    }
}

impl Report for VersionResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Plain, format!("roj {}", self.version))
            .context(format!("commit {} · {}", self.commit, self.target));
    }

    fn lines(&self) -> Vec<String> {
        vec![format!(
            "roj {}  commit: {}  target: {}",
            self.version, self.commit, self.target
        )]
    }
}
