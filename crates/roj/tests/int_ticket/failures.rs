//! Intent: a read starts `jira` only under a yes to its step and only for a real key, and one that
//! fails says why with the way out (rule R16, ADR-0056).
//! Layer: integration, because each claim is about whether `roj-core` starts the program and what
//! it makes of the program's failure.

use crate::support::{PLAN, TICKETS, error, in_home, said};
use roj_core::{
    CheckArgs, DoctorArgs, Format, Input, LedgerNewArgs, RunArgs, Sink, ToolAllowArgs, check,
    doctor, ledger_new, run, tool_allow,
};
use serde_json::json;

struct Unheard;

impl Sink for Unheard {
    fn stdout(&mut self, _: &[u8]) {}
    fn stderr(&mut self, _: &[u8]) {}
}

/// Source: the approved plan: a read needs a plan, its one yes, and a ticket step under way. It
/// covers the read and the next skill, and ends with the step.
#[test]
fn a_read_waits_for_the_plans_yes_and_ends_with_its_step() {
    in_home(
        "failures::a_read_waits_for_the_plans_yes_and_ends_with_its_step",
        TICKETS,
        |h| {
            let refused = |run: Option<&str>, why: &str| {
                for error in [error(h.read("FLINK-24847", 0, run)), error(h.sprint(run))] {
                    assert!(error["message"].as_str().unwrap().contains(why), "{error}");
                    assert!(["refused", "state"].contains(&error["kind"].as_str().unwrap()));
                }
                assert_eq!(h.asked(), "", "jira was started without a yes");
            };
            refused(None, "needs a plan with a ticket step and a yes");
            let id = h.planned("feature", PLAN);
            refused(Some(&id), "the plan has no yes");
            h.approve(&id, None);
            refused(Some(&id), "step 1 has no yes of its own");
            h.approve(&id, Some(1));
            refused(Some(&id), "step 1 (ticket) is planned");
            h.state(&id, "running");
            h.step(&id, 1, "running", None).unwrap();
            h.read("FLINK-24847", 0, Some(&id)).unwrap();
            std::fs::remove_file(h.dir.join("asked")).unwrap();
            h.step(&id, 1, "done", None).unwrap();
            refused(Some(&id), "step 1 (ticket) is done");
            // The next step goes on under the same yes.
            h.step(&id, 2, "running", None).unwrap();

            let other = r#"{"steps":[{"job":"build"}]}"#;
            refused(Some(&h.planned("feature", other)), "has no ticket step");
        },
    );
}

/// Source: rule R16 and ADR-0056: a yes to read a ticket starts the program for nothing else, so
/// neither `roj run` nor a check may use that step, and Jira's text cannot be put in it.
#[test]
fn a_yes_to_read_lets_nothing_else_through() {
    in_home(
        "failures::a_yes_to_read_lets_nothing_else_through",
        TICKETS,
        |h| {
            h.put(
                "app/roj.toml",
                "version = 1\n[checks]\ntest = \"jira issue list\"\n",
            );
            let id = h.reading();
            let args = RunArgs {
                tool: "jira".into(),
                args: ["issue", "comment", "add", "A-1", "x"]
                    .map(Into::into)
                    .into(),
                run: Some(id.clone()),
                step: Some(1),
                host: None,
                input: Input::Null,
                no_terminal: false,
            };
            let comment = error(run(&h.ctx(), &args, &mut Unheard));
            assert_eq!(comment["kind"], "refused");
            let said = comment.to_string();
            assert!(
                said.contains("roj ticket"),
                "it says what does read: {said}"
            );
            let args = CheckArgs {
                names: vec!["test".into()],
                run: Some(id.clone()),
                step: Some(1),
                timeout_secs: 60,
                keep_going: false,
            };
            error(check(&h.ctx(), &args));
            let plan = LedgerNewArgs {
                need: "do the ticket".into(),
                kind: "feature".into(),
                design: None,
                plan: r#"{"steps":[{"job":"ticket","tool":"jira","checks":["test"]}]}"#.into(),
            };
            assert_eq!(
                error(ledger_new(&h.ctx(), &plan))["message"],
                "a ticket step lists no checks: it only reads tickets"
            );
            error(h.step(&id, 1, "done", Some("overflows")));
            assert!(!h.kept().contains("overflows"));
            assert_eq!(h.asked(), "");
        },
    );
}

/// Source: ADR-0056: jira-cli completes a bare number with a project of its own choice, and a word
/// that begins with a hyphen would be a flag of its own, such as `--web`.
#[test]
fn what_is_no_key_never_reaches_the_program() {
    in_home(
        "failures::what_is_no_key_never_reaches_the_program",
        TICKETS,
        |h| {
            let id = h.reading();
            for typed in [
                "24847",
                "FLINK-24847 --web",
                "--web-1",
                "FLINK-24847/../1",
                "",
            ] {
                let error = error(h.read(typed, 0, Some(&id)));
                assert_eq!(error["kind"], "usage", "{typed:?}: {error}");
            }
            assert_eq!(h.asked(), "");
        },
    );
}

/// Source: ADR-0056, what a failed read says: each is what jira-cli printed, in Roj's words with
/// the way out where there is one, and nothing of it is kept.
#[test]
fn a_read_that_fails_says_why() {
    in_home("failures::a_read_that_fails_says_why", TICKETS, |h| {
        let id = h.reading();
        let read = |fault: &str, key: &str| {
            h.fault(fault);
            error(h.read(key, 0, Some(&id)))
        };
        for (fault, key, kind, said) in [
            (
                "",
                "FLINK-1",
                "not-found",
                "Jira has no ticket FLINK-1, or your sign-in may not see it",
            ),
            (
                "signed-out",
                "FLINK-24847",
                "io",
                "Jira refused the sign-in",
            ),
            ("forbidden", "FLINK-24847", "io", "Jira refused the sign-in"),
            (
                "no-token",
                "FLINK-24847",
                "io",
                "jira is not signed in to Jira",
            ),
            (
                "unreachable",
                "FLINK-24847",
                "io",
                "jira could not read Jira: Error: Get \"http://127.0.0.1:18431/jira/rest/api/2/issue/HUDI-1\": dial tcp 127.0.0.1:18431: connect: connection refused",
            ),
            (
                "another-program",
                "FLINK-24847",
                "parse",
                "jira did not hand over a Jira answer Roj can read",
            ),
        ] {
            let error = read(fault, key);
            assert_eq!(
                (&error["kind"], &error["message"]),
                (&json!(kind), &json!(said)),
                "{fault}"
            );
        }
        let sprint = |fault: &str| {
            h.fault(fault);
            error(h.sprint(Some(&id)))
        };
        let refused = "Jira refused the sign-in";
        for (error, said) in [
            (read("signed-out", "FLINK-24847"), refused),
            (sprint("signed-out"), refused),
            (sprint("not-public"), refused),
            (sprint("no-token"), "jira is not signed in to Jira"),
        ] {
            assert_eq!(error["message"], said, "{error}");
            let next = error["next"].to_string();
            assert!(next.contains("usage.md#your-jira-tickets"), "{next}");
        }
        let file = h.ledger(&id);
        assert!(!file.contains("read: "), "{file}");
        assert!(!h.kept().contains("connection refused"));
    });
}

/// Source: ADR-0056: jira-cli limits only the time to connect, so Roj ends a read that has no
/// answer, and the step can be tried again.
#[test]
fn a_jira_that_never_answers_is_ended() {
    in_home(
        "failures::a_jira_that_never_answers_is_ended",
        TICKETS,
        |h| {
            let id = h.reading();
            h.fault("stall");
            let error = error(h.sprint(Some(&id)));
            assert_eq!(error["kind"], "network", "{error}");
            assert_eq!(
                error["message"],
                "jira had no answer from Jira within 2 minutes"
            );
            h.fault("");
            h.sprint(Some(&id)).unwrap();
        },
    );
}

/// Source: ADR-0056: only the computer's own file says what reads tickets, since a project's file
/// comes with a clone, and only an installed program does.
#[test]
fn a_projects_file_and_a_script_cannot_read_tickets() {
    in_home(
        "failures::a_projects_file_and_a_script_cannot_read_tickets",
        "",
        |h| {
            h.put("app/roj.toml", "version = 1\n[tickets]\ntool = \"jira\"\n");
            assert_eq!(
                error(h.read("FLINK-24847", 0, Some("x")))["message"],
                "no [tickets] in this computer's roj.toml for the work profile"
            );
            h.put(
                "pack/skills/debug/SKILL.md",
                "---\nname: debug\ndescription: Bisect.\n---\n",
            );
            let entry = "use = \"reads Jira tickets\"\nrun = [\"git\", \"tools/mine.txt\"]\n";
            h.put("pack/tools/mine.toml", entry);
            h.put("pack/tools/mine.txt", "hello\n");
            h.register("pack");
            let allow = ToolAllowArgs {
                name: "mine".into(),
                version: None,
            };
            tool_allow(&h.ctx(), &allow).unwrap();
            h.add_settings("\n[tickets]\ntool = \"mine\"\n");
            assert_eq!(
                error(h.read("FLINK-24847", 0, Some("x")))["message"],
                "program mine is not registered on this computer"
            );
            let doctor = doctor(&h.ctx(), &DoctorArgs { fix: false }).unwrap();
            let doctor = said(&doctor, Format::Agent);
            let wanted = "tool mine is a script, and tickets are read with jira-cli";
            assert!(doctor.contains(wanted), "{doctor}");
        },
    );
}
