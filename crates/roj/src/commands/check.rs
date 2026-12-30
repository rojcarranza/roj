//! `roj check` flags and their conversion into the core's arguments.

use roj_core::CheckArgs;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Names from [checks] to run; none runs them all in the order written, or with --run the step's own checks
    names: Vec<String>,
    /// The run whose ledger keeps the output as proof and stops on a failure; a direct run has no ledger, so its id changes nothing
    #[arg(long)]
    run: Option<String>,
    /// The ledger step the proof belongs to; default the first step that lists checks
    #[arg(long, requires = "run")]
    step: Option<usize>,
    /// Seconds a check may take before it counts as failed
    #[arg(long, default_value_t = 600)]
    timeout: u64,
    /// Run the checks after a failed one too
    #[arg(long)]
    keep_going: bool,
}

impl Args {
    pub(crate) fn to_core(&self) -> CheckArgs {
        CheckArgs {
            names: self.names.clone(),
            run: self.run.clone(),
            step: self.step,
            timeout_secs: self.timeout,
            keep_going: self.keep_going,
        }
    }
}
