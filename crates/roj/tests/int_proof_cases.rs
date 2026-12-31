//! Intent: the scripts that hold the shipped program to rules R16 and R17 report what it did, so a
//! proof that passes cannot rest on a script that answers wrongly or skips a case.
//! Source: rules R16 and R17 in chapter 16 of `docs/ARCHITECTURE.md`, by which each answer here is
//! worked out from its case. `scripts/proofs.sh` compares every case with the proved definitions; it
//! runs on GitHub's Linux, which has the `jq` the scripts need, and so do these tests.
#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::{Command, Output, Stdio};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The script's answer to `cases`. Bash runs it and not its own `sh`, since dod counts the lines
/// of a script only when Bash does.
fn answered(script: &str, cases: &str) -> std::io::Result<Output> {
    let mut bash = Command::new("bash")
        .arg(format!("proofs/cases/{script}"))
        .current_dir(ROOT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut typed) = bash.stdin.take() {
        typed.write_all(cases.as_bytes())?;
    }
    bash.wait_with_output()
}

fn check(script: &str, cases: &[(&str, &str)]) -> std::io::Result<()> {
    let given: Vec<&str> = cases.iter().map(|(case, _)| *case).collect();
    let out = answered(script, &(given.join("\n") + "\n"))?;
    let said = String::from_utf8_lossy(&out.stdout);
    let failed = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{failed}");
    let wanted: Vec<&str> = cases.iter().map(|(_, answer)| *answer).collect();
    assert_eq!(said.lines().collect::<Vec<_>>(), wanted, "{failed}");
    Ok(())
}

/// Source: rule R16: with its yes and its step under way, a read starts jira with one of two
/// requests that only read; nothing else starts it.
#[test]
fn the_case_script_of_r16_reports_each_argument_jira_is_started_with() {
    let sprint = "[issue][list][--raw][-q][project is not EMPTY AND assignee = currentUser() AND sprint in openSprints()]";
    check(
        "R16.sh",
        &[
            (
                "both|running|read|PROJ-1234",
                "[issue][view][PROJ-1234][--raw]",
            ),
            ("both|running|read|proj-7|5", "[issue][view][PROJ-7][--raw]"),
            ("both|running|sprint", sprint),
            ("both|running|read|1234", "nothing"),
            ("both|running|run|issue|comment|add|PROJ-1|done", "nothing"),
            ("both|running|check", "nothing"),
            ("both|planned|sprint", "nothing"),
            ("both|done|sprint", "nothing"),
            ("both|skipped|sprint", "nothing"),
            ("plan|planned|sprint", "nothing"),
            ("step|planned|sprint", "nothing"),
            ("none|planned|sprint", "nothing"),
        ],
    )
    .unwrap();
}

/// Source: rule R17: the step keeps the keys that were read, and no word of a ticket is in any
/// file. The journal's line holds the need, the skills, the count of calls and the outcome.
#[test]
fn the_case_script_of_r17_reports_what_every_file_holds() {
    check(
        "R17.sh",
        &[
            (
                "machine read:PAY-1:maple finish done:exported",
                "+++ journal=plan the payroll export|-|1|partial|exported kept=read: PAY-1 reached=-",
            ),
            (
                "sync sprint:PAY-1=maple,OPS-7=river load done:exported sync",
                "++++ journal=plan the payroll export|pack/review|1|partial|exported remote=plan the payroll export|pack/review|1|partial|exported kept=sprint: PAY-1, OPS-7 reached=-",
            ),
            (
                "project read:pay-2:river fail:PAY-9:stone",
                "+- project=plan the payroll export|-|2|started|- kept=read: PAY-2 reached=-",
            ),
            ("machine finish:maple", "- kept=- reached=-"),
            (
                "machine sprint:-",
                "+ journal=plan the payroll export|-|1|started|- kept=sprint: no tickets reached=-",
            ),
            ("sync read:12:stone", "- kept=- reached=-"),
        ],
    )
    .unwrap();
}

/// Source: rules R16 and R17: a case left out would prove nothing, so the script stops at one it
/// does not know.
#[test]
fn a_case_that_a_script_does_not_know_fails_it() {
    for (script, case) in [
        ("R16.sh", "both|running|delete|PROJ-1"),
        ("R17.sh", "machine delete:PAY-1"),
    ] {
        let out = answered(script, &format!("{case}\n")).unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{script}: {said}");
        assert!(said.contains("not a command: "), "{script}: {said}");
    }
}
