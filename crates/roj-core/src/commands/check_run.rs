//! `roj check` with the run it was given. Only a planned run has a ledger for `check.rs` to keep
//! the proof in, but an agent knows a direct run by its id too, from `roj load`, and the other
//! commands that take a run take that one.

use crate::again;
use crate::commands::check::{self, CheckArgs, CheckResult};
use crate::error::{Error, Kind, Result};
use crate::ledger;
use crate::profile;
use crate::registry::Ctx;

pub fn check_run(ctx: &Ctx, args: &CheckArgs) -> Result<CheckResult> {
    let Some(id) = &args.run else {
        return check::check(ctx, args);
    };
    if ledger::find(ctx, id).is_ok() || !profile::has_direct_run(ctx, id)? {
        return check::check(ctx, args);
    }
    if args.step.is_some() {
        let without: Vec<String> = args.names.iter().map(|n| again::word(n)).collect();
        return Err(Error::new(
            Kind::Usage,
            format!("run {id} is a direct run, which has no steps"),
        )
        .next(format!("roj check {}", without.join(" ")).trim_end()));
    }
    let without_run = CheckArgs {
        names: args.names.clone(),
        run: None,
        ..*args
    };
    check::check(ctx, &without_run)
}
