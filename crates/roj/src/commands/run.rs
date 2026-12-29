//! `roj run` flags and the sink that passes the tool's bytes straight to this program's own
//! standard output and error.

use roj_core::{Input, RunArgs, Sink};
use std::ffi::OsString;
use std::io::Write;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// The run to record this call in, as `roj load` or `roj ledger new` printed it
    #[arg(long, value_name = "ID")]
    pub(crate) run: Option<String>,
    /// The plan step this call belongs to, when the run has several that use the tool
    #[arg(long, value_name = "N")]
    step: Option<usize>,
    /// The host agent, such as claude-code or copilot-vscode
    #[arg(long, env = "ROJ_HOST")]
    host: Option<String>,
    /// The registered tool, then its arguments exactly as it should get them
    #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true, value_name = "TOOL [ARGS]...")]
    command: Vec<OsString>,
}

impl Args {
    pub(crate) fn to_core(&self) -> RunArgs {
        let mut words = self.command.iter();
        let tool = words
            .next()
            .map(|t| t.to_string_lossy().into_owned())
            .unwrap_or_default();
        RunArgs {
            tool,
            args: words.cloned().collect(),
            run: self.run.clone(),
            step: self.step,
            host: self.host.clone(),
            input: Input::Inherit,
            no_terminal: false,
        }
    }
}

/// The tool's bytes, written as they arrive. A closed pipe is the reader's choice, so a write
/// error ends nothing: the tool still runs to its end and its exit code is still passed on.
pub(crate) struct Passthrough;

impl Sink for Passthrough {
    fn stdout(&mut self, bytes: &[u8]) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(bytes).and_then(|()| out.flush());
    }

    fn stderr(&mut self, bytes: &[u8]) {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(bytes).and_then(|()| err.flush());
    }
}
