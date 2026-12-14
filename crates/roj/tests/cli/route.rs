//! Intent: `roj route` names, offline, the skills that fit a need (PRD RTE-1 to RTE-4,
//! ADR-0013): fixed real needs return the job they should, an unrelated need returns none and
//! says so, and routing makes no network call.
//! Layer: end to end, because the answer is what the real program prints from real skill text.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;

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
