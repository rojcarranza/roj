//! Intent: the gitleaks the tests start, with the two command lines gitleaks 8.30.1 was tried
//! with, so a test cannot pass on a flag the real one does not have. It answers each as that one
//! did: `stdin`, for search lines, 77 and "leaks found" or 0, and 1 when it cannot read its
//! rules; `dir`, for a space's copy, 42 or 0 and a report with each file and line. It knows the
//! planted secrets below and no rules, so it does not show which secrets the real rules find.
//! Layer: not a test; `support::gitleaks_dir` compiles it, because the real one is on no runner.
// A command-line program for tests: it is allowed to print.
#![allow(clippy::print_stdout, clippy::print_stderr)]
use std::io::Read;
use std::path::Path;

/// The one a real password is planted as, and two in the shapes its own rules know.
const PLANTED: [&str; 3] = ["Tulip-4417-river", "glpat-", "AKIA"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [
            "stdin",
            "--config",
            "rules.toml",
            "--no-banner",
            "--ignore-gitleaks-allow",
            "--redact",
            "--exit-code",
            "77",
        ] => lines(),
        [
            "dir",
            ".",
            "--config",
            rules,
            "--report-format",
            "json",
            "--report-path",
            report,
            "--redact",
            "--ignore-gitleaks-allow",
            "--no-banner",
            "--log-level",
            "error",
            "--exit-code",
            "42",
            "--gitleaks-ignore-path",
            _,
        ] => copy(rules, report),
        _ => {
            eprintln!("not a command line that was tried: {args:?}");
            std::process::exit(126);
        }
    }
}

fn lines() {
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

fn copy(rules: &str, report: &str) {
    assert!(
        std::fs::read_to_string(rules)
            .unwrap()
            .contains("useDefault = true")
    );
    let mut found = Vec::new();
    if std::env::var_os("GITLEAKS_BLIND").is_none() {
        look(Path::new("."), &mut found);
    }
    std::fs::write(report, format!("[{}]", found.join(","))).unwrap();
    std::process::exit(if found.is_empty() { 0 } else { 42 });
}

fn look(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            look(&path, found);
            continue;
        }
        let name = path
            .strip_prefix(".")
            .unwrap()
            .to_string_lossy()
            .replace('\\', "\\\\");
        for (n, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
            if PLANTED.iter().any(|p| line.contains(p)) {
                found.push(format!(
                    r#"{{"RuleID":"planted","StartLine":{},"File":"{name}"}}"#,
                    n + 1
                ));
            }
        }
    }
}
