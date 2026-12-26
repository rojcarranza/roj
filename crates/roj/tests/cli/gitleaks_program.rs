//! Intent: the gitleaks the search-line tests start: it answers as gitleaks 8.30.1 did with
//! Roj's rules (exit code 77 and "leaks found" for a written password, 0 for the same word
//! without a value, 1 when it cannot read its rules), and refuses a command line that gitleaks
//! was not tried with, so a test cannot pass on a flag the real one does not have.
//! Layer: not a test; `support::gitleaks_dir` compiles it, because the real one is on no
//! runner. It does not show which secrets the real rules find.
// A command-line program for tests: it is allowed to print.
#![allow(clippy::print_stdout, clippy::print_stderr)]
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let tried = [
        "stdin",
        "--config",
        "rules.toml",
        "--no-banner",
        "--ignore-gitleaks-allow",
        "--redact",
        "--exit-code",
        "77",
    ];
    if args != tried {
        eprintln!("Error: unknown flag in {args:?}");
        std::process::exit(126);
    }
    let rules = std::fs::read_to_string("rules.toml").unwrap_or_default();
    if std::env::var_os("GITLEAKS_FAILS").is_some() || !rules.contains("written-password") {
        eprintln!("9:56PM FTL unable to load gitleaks config, err: open rules.toml");
        std::process::exit(1);
    }
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    if text.contains("password: hunter22x") {
        eprintln!("9:56PM WRN leaks found: 1");
        std::process::exit(77);
    }
    eprintln!("9:56PM INF no leaks found");
}
