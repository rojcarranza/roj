//! `roj version`: the version, commit and target this program was built with.

use roj_core::VersionResult;

pub(crate) fn result() -> VersionResult {
    roj_core::version(
        env!("CARGO_PKG_VERSION"),
        option_env!("ROJ_COMMIT").unwrap_or("unknown"),
        env!("ROJ_TARGET"),
    )
}
