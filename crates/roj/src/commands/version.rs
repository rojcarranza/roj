//! `roj version`: the version, commit and target this program was built with.

use roj_core::Output;

pub(crate) fn output() -> Output {
    let commit = option_env!("ROJ_COMMIT").unwrap_or("unknown");
    let target = env!("ROJ_TARGET");
    let version = env!("CARGO_PKG_VERSION");
    Output::new(
        serde_json::json!({"version": version, "commit": commit, "target": target}),
        vec![format!("roj {version}  commit: {commit}  target: {target}")],
    )
}
