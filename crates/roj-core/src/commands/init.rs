//! `roj init`: the starter pack, the host files and doctor in one run (tech spec, `roj init`).
//! It adds no rule of its own beyond the order and the one trust question; each step is the
//! command it is named for, so a fact is owned once.

use super::setup::{SetupArgs, SetupResult, setup};
use super::starter::{StarterArgs, StarterResult, starter};
use crate::ask::Ask;
use crate::commands::doctor::{DoctorArgs, DoctorResult, doctor};
use crate::error::{Error, Kind, Result};
use crate::output::Report;
use crate::registry::Ctx;
use serde::Serialize;

pub struct InitArgs {
    /// Trust every collection without asking.
    pub yes: bool,
    /// The machine's profile, as `roj setup --profile`.
    pub profile: Option<String>,
    pub memory: Option<String>,
    pub remote: Option<String>,
    /// Hosts to write to; none means the hosts found on this machine.
    pub hosts: Vec<String>,
    pub start_line: bool,
}

#[derive(Debug, Serialize)]
pub struct InitResult {
    /// What `roj setup` did; none when it was refused after its flags were accepted.
    pub setup: Option<SetupResult>,
    /// Why setup stopped, with the way on; the rest of the run still happened.
    pub setup_problem: Option<String>,
    pub starter: StarterResult,
    pub doctor: DoctorResult,
    /// What only the person can do, each as one sentence.
    pub left_for_you: Vec<String>,
    /// The command that finishes the first of those that is one.
    #[serde(skip)]
    next_command: Option<String>,
}

/// Keeps the trust questions a starter run puts, answering no, so they can be shown together.
#[derive(Default)]
struct Gather {
    asked: Vec<(String, String)>,
}

impl Ask for Gather {
    fn confirm(&mut self, summary: &str, question: &str) -> bool {
        self.asked.push((question.to_string(), summary.to_string()));
        false
    }

    fn choose(&mut self, _question: &str, _options: &[String]) -> Option<usize> {
        None
    }
}

pub fn init(ctx: &Ctx, args: &InitArgs, ask: &mut dyn Ask) -> Result<InitResult> {
    init_with(ctx, args, ask, &mut |a, ask| starter(ctx, a, ask))
}

/// How the starter pack is registered; a test passes its own, since the pack's commits are
/// fixed and exist only upstream.
type RunStarter<'a> = dyn FnMut(&StarterArgs, &mut dyn Ask) -> Result<StarterResult> + 'a;

fn init_with(
    ctx: &Ctx,
    args: &InitArgs,
    ask: &mut dyn Ask,
    run: &mut RunStarter<'_>,
) -> Result<InitResult> {
    // A bad flag is refused here, before anything is changed; a file Roj did not write is not,
    // because the pack and doctor do not depend on it.
    let setup_args = SetupArgs {
        profile: args.profile.clone(),
        memory: args.memory.clone(),
        remote: args.remote.clone(),
        hosts: args.hosts.clone(),
        dir: None,
        start_line: args.start_line,
        remove_start_line: false,
        checks: false,
        yes: false,
    };
    let (setup_result, setup_problem) = match setup(ctx, &setup_args) {
        Ok(r) => (Some(r), None),
        Err(e) if e.kind == Kind::Usage => return Err(e),
        Err(e) => (
            None,
            Some(match e.next {
                Some(next) => format!("{}; {next}", e.message),
                None => e.message,
            }),
        ),
    };

    let starter_result = run_starter(run, args.yes, ask)?;
    let doctor_result = doctor(ctx, &DoctorArgs { fix: false })?;

    let mut left = vec![
        "Claude Duet reads no folder, so add Roj's skill to it once by hand; the steps are in docs/usage.md".to_string(),
    ];
    let mut next_command = None;
    if starter_result.rows.iter().any(|r| r.failed.is_some()) {
        left.push(
            "some collections were left out; read why above, then run roj starter --yes".into(),
        );
        next_command = Some("roj starter --yes".to_string());
    }
    if let Some(next) = setup_result.as_ref().and_then(Report::next) {
        left.push(format!(
            "this profile syncs its memory: sign in to its private repository, then run {next}"
        ));
        next_command.get_or_insert(next);
    }
    if let Some(next) = Report::next(&doctor_result) {
        left.push(format!("doctor found a problem; its way out is {next}"));
        next_command.get_or_insert(next);
    }
    Ok(InitResult {
        setup: setup_result,
        setup_problem,
        starter: starter_result,
        doctor: doctor_result,
        left_for_you: left,
        next_command,
    })
}

/// The starter pack with one trust question: a first pass collects what each collection asks,
/// and one yes from the person registers them all in the second. A collection that fails to
/// fetch is left out in either pass and does not stop the run.
fn run_starter(run: &mut RunStarter<'_>, yes: bool, ask: &mut dyn Ask) -> Result<StarterResult> {
    if yes {
        return run(
            &StarterArgs {
                dry_run: false,
                yes: true,
            },
            ask,
        );
    }
    let mut gather = Gather::default();
    let first = run(
        &StarterArgs {
            dry_run: false,
            yes: false,
        },
        &mut gather,
    )?;
    if gather.asked.is_empty() {
        return Ok(first);
    }
    let summary = gather
        .asked
        .iter()
        .map(|(question, summary)| format!("{question}  {summary}"))
        .collect::<Vec<_>>()
        .join("\n");
    let question = format!(
        "Trust these {} collections and register them?",
        gather.asked.len()
    );
    if !ask.confirm(&summary, &question) {
        return Ok(first);
    }
    let second = run(
        &StarterArgs {
            dry_run: false,
            yes: true,
        },
        ask,
    )?;
    // A collection the first pass registered keeps its row; one it refused takes the second's.
    let rows: Vec<_> = first
        .rows
        .into_iter()
        .zip(second.rows)
        .map(|(a, b)| if a.failed.is_some() { b } else { a })
        .collect();
    Ok(StarterResult {
        dry_run: false,
        registered: rows.iter().map(|r| r.skills.len()).sum(),
        rows,
    })
}

fn indented(lines: Vec<String>, into: &mut Vec<String>) {
    into.extend(lines.into_iter().map(|l| format!("  {l}")));
}

impl Report for InitResult {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec!["setup:".to_string()];
        match (&self.setup, &self.setup_problem) {
            (Some(s), _) => indented(s.lines(), &mut lines),
            (None, Some(why)) => lines.push(format!("  left out: {why}")),
            (None, None) => {}
        }
        lines.push("starter:".into());
        indented(self.starter.lines(), &mut lines);
        lines.push("doctor:".into());
        indented(self.doctor.lines(), &mut lines);
        lines.push(format!("left for you[{}]:", self.left_for_you.len()));
        for (n, step) in self.left_for_you.iter().enumerate() {
            lines.push(format!("  {}. {step}", n + 1));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        self.next_command.clone()
    }

    fn exit(&self) -> u8 {
        u8::from(
            self.setup_problem.is_some() || self.starter.exit() != 0 || self.doctor.exit() != 0,
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    //! Intent: the captain's answer to the trust question of the one-go install plan: the three
    //! collections that need a yes (superpowers, anthropic, kun) are asked as one question,
    //! `--yes` asks none, and with no terminal every answer stays no.
    //! Layer: unit, because the pack's commits exist only upstream (an end-to-end fixture cannot
    //! register them) and a terminal answer cannot be driven end to end.
    use super::*;
    use crate::commands::starter::StarterRow;

    const NEEDS_YES: [&str; 3] = ["superpowers", "anthropic", "kun"];
    const ALL: [&str; 6] = [
        "superpowers",
        "matt",
        "addy",
        "ponytail",
        "anthropic",
        "kun",
    ];

    /// A pack as upstream shows it: the three collections whose summary needs a yes put their
    /// question unless `yes`; the others register. Counts its runs.
    struct Pack {
        runs: usize,
    }

    impl Pack {
        fn run(&mut self, args: &StarterArgs, ask: &mut dyn Ask) -> StarterResult {
            self.runs += 1;
            let rows: Vec<StarterRow> = ALL
                .iter()
                .map(|source| {
                    let needs = NEEDS_YES.contains(source);
                    let trusted = !needs
                        || args.yes
                        || ask.confirm(
                            "licence none, 0 scripts",
                            &format!("Register {source} anyway?"),
                        );
                    StarterRow {
                        source: (*source).into(),
                        commit: "c".repeat(40),
                        held_elsewhere: false,
                        skills: if trusted {
                            vec![format!("{source}-skill")]
                        } else {
                            vec![]
                        },
                        already: 0,
                        failed: (!trusted).then(|| format!("{source} needs your yes")),
                    }
                })
                .collect();
            StarterResult {
                dry_run: false,
                registered: rows.iter().map(|r| r.skills.len()).sum(),
                rows,
            }
        }
    }

    /// Answers every question with `answer` and keeps what it was asked.
    struct Person {
        answer: bool,
        asked: Vec<(String, String)>,
    }

    impl Ask for Person {
        fn confirm(&mut self, summary: &str, question: &str) -> bool {
            self.asked.push((summary.to_string(), question.to_string()));
            self.answer
        }
        fn choose(&mut self, _question: &str, _options: &[String]) -> Option<usize> {
            None
        }
    }

    fn person(answer: bool) -> Person {
        Person {
            answer,
            asked: Vec::new(),
        }
    }

    #[test]
    fn three_collections_that_need_a_yes_are_asked_as_one_question() {
        let mut pack = Pack { runs: 0 };
        let mut me = person(true);
        let out = run_starter(&mut |a, ask| Ok(pack.run(a, ask)), false, &mut me).unwrap();
        assert_eq!(me.asked.len(), 1, "{:?}", me.asked);
        assert_eq!(
            me.asked[0].1,
            "Trust these 3 collections and register them?"
        );
        for source in NEEDS_YES {
            assert!(
                me.asked[0]
                    .0
                    .contains(&format!("Register {source} anyway?"))
            );
        }
        assert_eq!(out.registered, 6);
        assert!(out.rows.iter().all(|r| r.failed.is_none()));
        assert_eq!(out.exit(), 0);
    }

    #[test]
    fn a_no_to_the_one_question_leaves_the_three_out_and_keeps_the_rest() {
        let mut pack = Pack { runs: 0 };
        let mut me = person(false);
        let out = run_starter(&mut |a, ask| Ok(pack.run(a, ask)), false, &mut me).unwrap();
        assert_eq!(me.asked.len(), 1);
        assert_eq!(pack.runs, 1, "a no registers nothing more");
        assert_eq!(out.registered, 3);
        let left: Vec<&str> = out
            .rows
            .iter()
            .filter(|r| r.failed.is_some())
            .map(|r| r.source.as_str())
            .collect();
        assert_eq!(left, NEEDS_YES);
        assert_eq!(out.exit(), 1);
    }

    #[test]
    fn yes_asks_nothing() {
        let mut pack = Pack { runs: 0 };
        let mut me = person(false);
        let out = run_starter(&mut |a, ask| Ok(pack.run(a, ask)), true, &mut me).unwrap();
        assert_eq!(me.asked.len(), 0);
        assert_eq!(pack.runs, 1);
        assert_eq!(out.registered, 6);
    }
}
