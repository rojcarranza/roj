//! Intent: `roj route` names, offline, the skills that fit a need (PRD RTE-1 to RTE-4,
//! ADR-0013): fixed real needs return the job they should, an unrelated need returns none and
//! says so, and routing makes no network call.
//! Layer: end to end, because the answer is what the real program prints from real skill text.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};

fn route(h: &Home, dir: &std::path::Path, need: &str) -> Value {
    ok_json(roj_in(h, dir, "work").args(["route", need]))
}

fn steps(out: &Value) -> Vec<(String, Option<String>)> {
    out["playbook"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["job"].as_str().unwrap().to_string(),
                s["skill"].as_str().map(str::to_string),
            )
        })
        .collect()
}

/// Source: the captain's brief, "fixed real needs return the expected job".
#[test]
fn fixed_real_needs_return_the_playbook_and_skill_that_do_the_job() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let cases = [
        (
            "the login test fails with a bug",
            "bug",
            "debug",
            "pack/systematic-debugging",
        ),
        (
            "clean up and refactor the duplicated parser",
            "refactor",
            "tdd",
            "pack/test-driven-development",
        ),
        (
            "add a feature to export reports",
            "feature",
            "tdd",
            "pack/test-driven-development",
        ),
        (
            "review my changes before I merge",
            "review",
            "review",
            "pack/requesting-code-review",
        ),
    ];
    for (need, playbook, job, skill) in cases {
        let out = route(&h, &dir, need);
        assert_eq!(out["none_fits"], false, "{need}");
        assert_eq!(out["playbook"]["name"], playbook, "{need}");
        let steps = steps(&out);
        assert!(
            steps.contains(&(job.to_string(), Some(skill.to_string()))),
            "{need}: {steps:?}"
        );
    }

    let idea = route(&h, &dir, "explore an idea before building anything");
    assert_eq!(idea["candidates"][0]["name"], "pack/brainstorming");
    assert!(idea["candidates"].as_array().unwrap().len() <= 5);
}

/// Source: ADR-0053, "a small job runs direct: one skill, a one-line plan, no ledger", and PRD
/// PLN-2's `always`. A smaller model in VS Code Copilot took this line as its order and planned a
/// playbook for a one-file fix while it named the playbook's first skill. PLN-2 lets only a job that
/// "touches only the project" start without a yes, so the line says that too.
#[test]
fn the_next_line_offers_a_small_bug_or_feature_its_one_skill() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let small = |yes: &str, kind: &str| {
        format!(
            "small job in this project (at most two source files and their tests, nothing sent outside): go on {yes}, roj load pack/test-driven-development --kind {kind} --mode direct; larger: plan the playbook"
        )
    };
    let bug = "the login test fails with a bug";
    assert_eq!(route(&h, &dir, bug)["next"], small("without asking", "bug"));
    let feature = route(&h, &dir, "add a feature to export reports");
    assert_eq!(feature["next"], small("without asking", "feature"));
    let refactor = route(&h, &dir, "clean up and refactor the duplicated parser");
    assert!(!refactor["next"].as_str().unwrap().contains("small job"));

    std::fs::write(dir.join("roj.toml"), "ask = \"always\"\n").unwrap();
    assert_eq!(route(&h, &dir, bug)["next"], small("after a yes", "bug"));
}

/// Fixture: the starter pack's skills for a playbook's steps and those beside them in the same
/// three collections, with the descriptions they have at the pack's commits.
pub(super) fn starter_pack() -> [(&'static str, Vec<(&'static str, &'static str)>); 3] {
    let superpowers = vec![
        (
            "brainstorming",
            "\"You MUST use this before any creative work - creating features, building components, adding functionality, modifying behavior, or planning anything new, in software or out of it (a talk, a business, a renovation).\"",
        ),
        (
            "writing-plans",
            "Use when you have a spec or requirements for a multi-step task, before touching code",
        ),
        (
            "executing-plans",
            "Use when executing an implementation plan in the current session as the implementer yourself — your human partner chose inline execution, or no subagent tool is available",
        ),
        (
            "subagent-driven-development",
            "Use when executing implementation plans with independent tasks in the current session",
        ),
        (
            "test-driven-development",
            "Use when implementing any feature or bugfix, before writing implementation code",
        ),
        (
            "systematic-debugging",
            "Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes",
        ),
        (
            "receiving-code-review",
            "Use when receiving code review feedback, before implementing suggestions, especially if feedback seems unclear or technically questionable - requires technical rigor and verification, not performative agreement or blind implementation",
        ),
        (
            "verification-before-completion",
            "Use when about to claim work is complete, fixed, or passing, before committing or creating PRs - requires running verification commands and confirming output before making any success claims; evidence before assertions always",
        ),
        (
            "finishing-a-development-branch",
            "Use when implementation is complete, all tests pass, and you need to decide how to integrate the work",
        ),
    ];
    let addy = vec![
        (
            "spec-driven-development",
            "Creates specs before coding. Use when starting a new project, feature, or significant change and no specification exists yet. Use when drafting a PRD or requirements document with objectives and scope, or when requirements are unclear, ambiguous, or only exist as a vague idea.",
        ),
        (
            "git-workflow-and-versioning",
            "Structures git workflow practices. Use when making any code change. Use when committing, branching, resolving conflicts, splitting uncommitted work in a messy working tree into clean atomic commits, opening or reviewing a pull request (PR), pushing to a remote, or when you need to organize work across multiple parallel streams.",
        ),
        DOCS,
    ];
    let ponytail = vec![
        (
            "ponytail",
            ">\n  Lazy senior dev mode: the smallest change that fully solves the task, and a\n  reply a busy human understands in one read. Use on any coding task (writing,\n  fixing, refactoring, reviewing, choosing dependencies) and when the user says\n  \"ponytail\", \"be lazy\", \"simplest solution\", \"yagni\", or complains about\n  over-engineering or bloat. Levels: lite, full (default), ultra.",
        ),
        (
            "ponytail-review",
            ">\n  Quality review of a change: is the logic right, is it safe, does it hold\n  under real load, is risky code tested, is it fast enough, and is every line\n  needed. Use for \"review this\", \"code review\", \"review my PR\"",
        ),
    ];
    [
        ("superpowers", superpowers),
        ("addy", addy),
        ("ponytail", ponytail),
    ]
}

fn register_starter_pack(h: &Home) {
    for (source, skills) in starter_pack() {
        register(h, &collection(h.dir.path(), source, &skills));
    }
}

/// Source: issue #143; the starter pack's list, one skill per job (architecture, chapter 13); PRD
/// RTE-3, "the general pick, the starter pack". The plan step named `executing-plans`, whose
/// text says "plan" more often than the text of the skill that writes one.
#[test]
fn with_only_the_starter_pack_each_step_names_the_packs_skill_for_its_job() {
    let h = Home::new();
    register_starter_pack(&h);
    let dir = project(&h, "app");
    let brainstorm = ("brainstorm", "superpowers/brainstorming");
    let spec = ("spec", "addy/spec-driven-development");
    let plan = ("plan", "superpowers/writing-plans");
    let execute = ("execute", "superpowers/executing-plans");
    let tdd = ("tdd", "superpowers/test-driven-development");
    let simplify = ("simplify", "ponytail/ponytail");
    let debug = ("debug", "superpowers/systematic-debugging");
    let review = ("review", "ponytail/ponytail-review");
    let verify = ("verify", "superpowers/verification-before-completion");
    let land = ("land", "superpowers/finishing-a-development-branch");
    let receive = ("receive-review", "superpowers/receiving-code-review");
    let playbooks = [
        ("idea", vec![brainstorm, plan]),
        (
            "feature",
            vec![spec, plan, tdd, simplify, review, verify, land],
        ),
        ("bug", vec![debug, tdd, simplify, verify]),
        (
            "refactor",
            vec![plan, tdd, execute, simplify, review, verify],
        ),
        ("review", vec![review]),
        ("feedback", vec![receive, tdd, simplify, verify]),
    ];
    for (kind, want) in playbooks {
        let out = ok_json(roj_in(&h, &dir, "work").args([
            "route",
            "--kind",
            kind,
            "work on the login page",
        ]));
        // A review's `checks` step has no skill; the test below owns that.
        let named: Vec<(String, String)> = steps(&out)
            .into_iter()
            .filter_map(|(job, skill)| Some((job, skill?)))
            .collect();
        let want: Vec<(String, String)> = want
            .iter()
            .map(|(job, skill)| (job.to_string(), skill.to_string()))
            .collect();
        assert_eq!(named, want, "{kind}");
    }
}

/// Source: issue #300, "tests first, then ponytail, on every code change": a small bug or feature
/// has no playbook to bring the second skill, so its one command loads both, tests first.
#[test]
fn a_small_code_change_loads_tests_first_and_then_ponytail() {
    let h = Home::new();
    register_starter_pack(&h);
    let dir = project(&h, "app");
    for kind in ["bug", "feature"] {
        let args = ["route", "--kind", kind, "work on the login page"];
        let out = ok_json(roj_in(&h, &dir, "work").args(args));
        let next = out["next"].as_str().unwrap();
        let load = "roj load superpowers/test-driven-development ponytail/ponytail --kind";
        assert!(next.contains(load), "{kind}: {next}");
    }
}

/// Source: issue #299, by which a request to handle the comments someone left on a pull request loads
/// `receiving-code-review` in every wording. With no kind the words decide, and an agent that knows
/// more than the words say names the kind.
#[test]
fn comments_someone_left_on_a_change_load_the_skill_for_receiving_a_review() {
    let h = Home::new();
    register_starter_pack(&h);
    let dir = project(&h, "app");
    let needs: [(&[&str], &str); 5] = [
        (
            &[],
            "I got review comments on my pull request, help me address them",
        ),
        (
            &[],
            "a reviewer left this comment on my change, handle it: 'Order.pay() returns True even when the amount is wrong'",
        ),
        (
            &[],
            "a review comment says the login test is broken, fix it",
        ),
        (&[], "my PR got changes requested, sort it out"),
        (
            &["--kind", "feedback"],
            "Lena says the date format is wrong for people in Brazil, fix it",
        ),
    ];
    for (kind, need) in needs {
        let out = ok_json(roj_in(&h, &dir, "work").arg("route").args(kind).arg(need));
        assert_eq!(out["kind"], "feedback", "{need}");
        assert_eq!(out["playbook"]["name"], "feedback", "{need}");
        assert_eq!(
            steps(&out)[0].1.as_deref(),
            Some("superpowers/receiving-code-review"),
            "{need}"
        );
        assert_eq!(
            out["next"],
            "small job in this project (at most two source files and their tests, nothing sent outside): go on without asking, roj load superpowers/receiving-code-review superpowers/test-driven-development ponytail/ponytail --kind feedback --mode direct; larger: plan the playbook",
            "{need}"
        );
    }
}

/// Source: issue #299, by which a request to give a review still loads `ponytail-review`, also when
/// it speaks of comments.
#[test]
fn a_request_to_give_a_review_still_loads_the_review_skill() {
    let h = Home::new();
    register_starter_pack(&h);
    let dir = project(&h, "app");
    for need in [
        "review my changes before I merge",
        "review PR 12 and leave comments",
        "review my PR again, I addressed the comments",
        "can you give me feedback on my pull request",
    ] {
        for kind in [&[][..], &["--kind", "review"]] {
            let out = ok_json(roj_in(&h, &dir, "work").arg("route").args(kind).arg(need));
            assert_eq!(out["playbook"]["name"], "review", "{need} {kind:?}");
            assert_eq!(out["next"], "roj load ponytail/ponytail-review", "{need}");
        }
    }
}

/// Source: issue #299, by which a skill for giving a review never stands in for the missing one for
/// receiving it. The two share most of their words, so only words of receiving may choose it.
#[test]
fn a_skill_that_gives_reviews_never_stands_in_for_receiving_one() {
    let gives = (
        "pr-reviewer",
        "Review a pull request for bugs and post feedback, suggestions and review comments on its lines. Use for \"review this PR\"",
    );
    let receives = (
        "pr-comments",
        "Address the comments reviewers left on your pull request, one at a time",
    );
    for (skill, want) in [(gives, None), (receives, Some("extra/pr-comments"))] {
        let h = home_with(skill);
        let dir = project(&h, "app");
        let out = ok_json(roj_in(&h, &dir, "work").args([
            "route",
            "--kind",
            "feedback",
            "answer the comments on my pull request",
        ]));
        let (job, got) = &steps(&out)[0];
        assert_eq!(job, "receive-review");
        assert_eq!(got.as_deref(), want, "{}", skill.0);
    }
}

/// The starter pack's documentation skill, whose text says "check".
const DOCS: (&str, &str) = (
    "documentation-and-adrs",
    "Records decisions and documentation. Use when you need to document an architecture decision, or when setting up a check so docs cannot silently go out of date again",
);

fn home_with(extra: (&str, &str)) -> Home {
    let h = Home::new();
    register(&h, &real_pack(&h));
    register(&h, &collection(h.dir.path(), "extra", &[extra]));
    h
}

/// Source: issue #127, a review plan loaded a documentation skill for its `checks` step, and
/// ADR-0011, "tests, formatting and linting are commands, not skills". The words the step prints come
/// from issue #303: an agent took "the project's own commands" for a skill's name.
#[test]
fn the_review_playbook_leaves_its_checks_to_the_projects_own_commands() {
    let named_alike = (
        "checks",
        "Use before a commit to run the format, lint and test checks",
    );
    let args = ["route", "--kind", "review", "review my last commit"];
    for extra in [DOCS, named_alike] {
        let h = home_with(extra);
        let dir = project(&h, "app");
        let out = ok_json(roj_in(&h, &dir, "work").args(args));
        assert_eq!(
            steps(&out),
            [
                ("checks".to_string(), None),
                (
                    "review".to_string(),
                    Some("pack/requesting-code-review".to_string())
                ),
            ],
            "beside {}",
            extra.0
        );
        let next = out["next"].as_str().unwrap();
        assert!(
            next.ends_with("then roj load pack/requesting-code-review"),
            "{next}"
        );

        let commands = [("format", "git --version"), ("test", "git --version")];
        let with_checks = project_with_checks(&h, "with-checks", &commands);
        let run_them = "checks: format, test (no skill: run roj check)";
        let none_set = "no skill and no [checks] in roj.toml: run the project's own tests";
        for (dir, format, line) in [
            (
                &with_checks,
                "agent",
                format!("  1 checks  {run_them}  gate: evidence"),
            ),
            (&with_checks, "text", format!("  1  checks  {run_them}")),
            (
                &dir,
                "agent",
                format!("  1 checks  {none_set}  gate: evidence"),
            ),
            (&dir, "text", format!("  1  checks  {none_set}")),
        ] {
            let printed = roj_in(&h, dir, "work")
                .env("ROJ_FORMAT", format)
                .args(args)
                .output()
                .unwrap();
            let printed = String::from_utf8(printed.stdout).unwrap();
            assert!(
                printed.lines().any(|l| l.starts_with(&line)),
                "{format}: {printed}"
            );
        }
    }
}

/// Source: PRD RTE-4, "changing `[prefer]` changes the skill each step loads": a person's own
/// line still decides, for this step too.
#[test]
fn a_preference_for_checks_still_names_its_skill() {
    let h = home_with(DOCS);
    let skill = format!("extra/{}", DOCS.0);
    append_machine_config(&h, &format!("[prefer]\nchecks = \"{skill}\"\n"));
    let dir = project(&h, "app");
    let out = ok_json(roj_in(&h, &dir, "work").args([
        "route",
        "--kind",
        "review",
        "review my last commit",
    ]));
    let step = &out["playbook"]["steps"][0];
    assert_eq!(step["skill"], skill);
    assert_eq!(step["why"], "preferred");
}

/// Source: the captain's brief, "unrelated needs return none".
#[test]
fn an_unrelated_need_fits_nothing_and_says_so() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let out = route(&h, &dir, "bake a sourdough loaf");
    assert_eq!(out["none_fits"], true);
    assert_eq!(out["candidates"], serde_json::json!([]));
    assert_eq!(out["tools"], serde_json::json!([]));
    assert_eq!(out["playbook"], Value::Null);
    assert_eq!(
        out["next"],
        "answer without a skill, and say that none fits"
    );
}

/// Source: the captain's brief, "fixed real needs return the expected job", for a tool.
#[test]
fn a_registered_tool_that_fits_the_need_is_offered_with_it() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    ok_json(h.roj().args([
        "tool",
        "add",
        "lavish-axi",
        "--use",
        "open an HTML page for the person to review",
    ]));
    let dir = project(&h, "app");
    let out = route(&h, &dir, "show the person an HTML page to review");
    assert_eq!(out["tools"][0]["name"], "lavish-axi");
    assert_eq!(out["none_fits"], false);
}

/// Source: the captain's brief, "routing makes no network call". A `git` that records every
/// start stands where the real one is, and the source folder is gone, so a fetch would fail
/// as well as be seen. Reading the project's own Git setting is allowed: it is local.
// The recording `git` is a shell script.
#[cfg(unix)]
#[test]
fn routing_runs_only_local_git_reads() {
    let h = Home::new();
    let pack = real_pack(&h);
    register(&h, &pack);
    let dir = project(&h, "app");
    std::fs::remove_dir_all(&pack).unwrap();

    let bin = h.dir.path().join("spy-bin");
    std::fs::create_dir_all(&bin).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let spy = bin.join("git");
        let log = h.dir.path().join("spy.log");
        std::fs::write(
            &spy,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 1\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&spy, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = roj_in(&h, &dir, "work")
            .env("PATH", &bin)
            .args(["route", "the login test fails with a bug"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(json(&out.stdout)["playbook"]["name"], "bug");
        // Reading this project's own Git setting is local; any other call could reach a remote.
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        for call in calls.lines() {
            assert!(call.contains(" config --get "), "route ran git {call}");
        }
    }
}

/// Source: ADR-0045, `/<skill>` names a skill, and the skill text's "the user's words". Git Bash
/// hands a Windows program words that start with a slash as a path under Git's own folder; the
/// other tests start Roj with no shell, so they never saw it.
#[test]
fn a_skill_named_with_a_slash_in_the_agents_shell_is_the_whole_plan() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let skill = "pack/test-driven-development";
    let typed = "/test-driven-development for the parser";
    for need in ["/test-driven-development", typed] {
        let out = ok_json(&mut h.typed(&format!("route '{need}'")));
        assert_eq!(out["named"], json!([skill]), "{need}: {out}");
        assert_eq!(out["playbook"], Value::Null, "{need}: {out}");
    }
    let advice = ok_json(&mut h.typed(&format!("advise '{typed}'")));
    assert_eq!(advice["need"], typed, "{advice}");
}
