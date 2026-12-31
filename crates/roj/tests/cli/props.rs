//! Intent: whatever a person or an agent types, roj answers with one of its own exit codes and
//! never with a panic (ADR-0027, tech spec chapter 6; issue #91, where it did panic).
//! Layer: property, on the real program, since only a started one is handed bytes that are no text.
#![cfg(unix)]

use super::support::*;
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

/// Commands that take a word and need no network.
const COMMANDS: [&str; 8] = [
    "list", "load", "show", "search", "route", "note", "history", "--format",
];

proptest! {
    // The same arguments on every run, so that no change is refused for one that main never saw.
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(1),
        ..ProptestConfig::default()
    })]

    #[test]
    fn no_argument_makes_roj_panic(
        command in prop::sample::select(COMMANDS.to_vec()),
        argument in prop::collection::vec(1_u8..=255, 0..6),
    ) {
        let home = Home::new();
        let typed = OsString::from_vec(argument);
        let out = home.command().arg(command).arg(typed).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        prop_assert!(matches!(out.status.code(), Some(0..=5)), "{:?}: {said}", out.status);
    }
}
