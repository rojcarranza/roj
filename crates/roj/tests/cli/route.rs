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
/// ADR-0011, "tests, formatting and linting are commands, not skills".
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
        assert_eq!(out["next"], "roj load pack/requesting-code-review");

        // "no skill registered" here would read as something missing.
        for (format, line) in [
            ("agent", "  1 checks  the project's own commands"),
            ("text", "  1  checks  the project's own commands"),
        ] {
            let printed = roj_in(&h, &dir, "work")
                .env("ROJ_FORMAT", format)
                .args(args)
                .output()
                .unwrap();
            let printed = String::from_utf8(printed.stdout).unwrap();
            assert!(
                printed.lines().any(|l| l.starts_with(line)),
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
