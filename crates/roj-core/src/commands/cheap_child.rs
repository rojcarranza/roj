//! Intent: the tests that try every order of commands keep every case and cost little: what
//! such a test never looks at, forcing saves to disk and naming a project with Git, is left
//! out. A test cannot change its own environment without unsafe code, so it runs itself again
//! in a child process that has the cheaper one.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;

/// Marks the child, which runs the test itself.
const CHILD: &str = "ROJ_TEST_CHEAP_CHILD";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Git {
    Found,
    /// No program is found by name, so Roj names a project after its folder, as it does for a
    /// folder that is no repository, and starts nothing to learn that.
    Missing,
}

/// True in the parent, once the child ran `test`, the calling test's path in this crate, and
/// passed: the caller has nothing left to do. Power cuts are for the tests of the saves
/// themselves, so the child's saves skip their flush.
pub(super) fn ran_cheaply(test: &str, git: Git) -> bool {
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([test, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .env("ROJ_TEST_FAIL_FILE_STEP", "sync:@*!unsupported");
    if git == Git::Missing {
        child.env("PATH", "");
    }
    let out = child.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    print!("{said}");
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    // A path that names no test would otherwise pass with nothing run.
    assert!(
        out.status.success() && said.contains("test result: ok. 1 passed"),
        "{test} failed in its child process"
    );
    true
}
