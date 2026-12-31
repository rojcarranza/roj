//! Intent: the program that ships starts, the smoke layer that dod's standard asks of a program.
//! Layer: smoke. `scripts/install-smoke.sh` tests the release files themselves.

use super::support::*;

/// `dod release` reads this line to see that the released program is the version its tag names.
#[test]
fn the_program_starts_and_says_its_version() {
    let home = Home::new();
    let mut roj = home.command();
    let out = roj.env_remove("ROJ_FORMAT").arg("--version").output();
    let out = out.unwrap();
    assert!(out.status.success());
    let said = String::from_utf8(out.stdout).unwrap();
    let version = concat!("roj ", env!("CARGO_PKG_VERSION"), " ");
    assert!(said.starts_with(version), "{said}");
}
