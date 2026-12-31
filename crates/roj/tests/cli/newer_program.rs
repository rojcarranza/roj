//! Intent: the newer roj that the tests in `upgrade.rs` upgrade to. It gives a version no build
//! of the program under test has, and is the real program for every other command, so the
//! `roj setup` that an upgrade ends with is the real one.
//! Layer: not a test; `support::newer_roj` compiles it, because the tests have one build of roj.
// A command-line program for tests: it is allowed to print.
#![allow(clippy::print_stdout)]

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version") {
        println!("roj 9.9.9  commit: 3adabf5  target: the tests");
        return;
    }
    let real = std::env::var_os("ROJ_TEST_REAL_ROJ").unwrap();
    let ended = std::process::Command::new(real)
        .args(args)
        .status()
        .unwrap();
    std::process::exit(ended.code().unwrap_or(1));
}
