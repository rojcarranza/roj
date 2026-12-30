//! `roj upgrade`: hands the core the version and target this program was built with.

use roj_core::UpgradeArgs;

pub(crate) fn args() -> UpgradeArgs<'static> {
    UpgradeArgs {
        version: env!("CARGO_PKG_VERSION"),
        target: env!("ROJ_TARGET"),
    }
}
