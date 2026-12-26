//! Intent: one journal per profile and routing that reads only the current one (the captain's
//! words: "we should separate the history by profile"; ADR-0014): work history never ranks a
//! skill in personal, a work preference never applies in personal, `history` and `forget`
//! take `--profile`, the project's `roj.toml` can name another profile, and a run's words stay in
//! the profile that made its plan.
//! Layer: end to end, because the facts are what the real program routes and prints.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn candidate(out: &Value, name: &str) -> Value {
    out["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("{name} not a candidate in {out}"))
        .clone()
}

#[test]
fn work_history_never_ranks_a_skill_in_personal() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let need = "restructure and clean up duplication";
    let personal_before = ok_json(roj_in(&h, &dir, "personal").args(["route", need]));

    for _ in 0..3 {
        let run = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring"]))["run"]
            .as_str()
            .unwrap()
            .to_string();
        ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &run, "--outcome", "done"]));
    }

    let work = ok_json(roj_in(&h, &dir, "work").args(["route", need]));
    let personal = ok_json(roj_in(&h, &dir, "personal").args(["route", need]));
    let work_c = candidate(&work, "pack/refactoring");
    let personal_c = candidate(&personal, "pack/refactoring");
    assert_eq!(work_c["used_here"]["done"], 3);
    assert_eq!(personal_c["used_here"]["runs"], 0);
    assert!(work_c["score"].as_f64() > personal_c["score"].as_f64());
    // Personal reads the same as before work ever used the skill.
    assert_eq!(
        personal_c["score"],
        candidate(&personal_before, "pack/refactoring")["score"]
    );
}

#[test]
fn a_work_preference_never_applies_in_personal() {
    let h = Home::new();
    let main = real_pack(&h);
    register(&h, &main);
    let other = collection(
        h.dir.path(),
        "soundboard",
        &[(
            "test-driven-development",
            "Use when implementing any feature or bugfix, before writing implementation code",
        )],
    );
    register(&h, &other);
    append_machine_config(
        &h,
        "[profiles.work.prefer]\ntdd = \"soundboard/test-driven-development\"\n",
    );
    let dir = project(&h, "app");
    let need = "implement a feature, write the tests first";

    let work = ok_json(roj_in(&h, &dir, "work").args(["route", need]));
    let personal = ok_json(roj_in(&h, &dir, "personal").args(["route", need]));
    assert_eq!(
        candidate(&work, "soundboard/test-driven-development")["preferred_for"],
        "tdd"
    );
    assert_eq!(
        candidate(&personal, "soundboard/test-driven-development")["preferred_for"],
        Value::Null
    );
}

#[test]
fn history_and_forget_take_a_profile_and_touch_no_other() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    for profile in ["work", "personal"] {
        ok_json(roj_in(&h, &dir, profile).args(["load", "pack/refactoring"]));
    }

    let all = ok_json(roj_in(&h, &dir, "work").args(["history", "--all"]));
    let names: Vec<&str> = all["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["profile"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["personal", "work"]);

    ok_json(roj_in(&h, &dir, "work").args([
        "forget",
        "--project",
        ".",
        "--yes",
        "--profile",
        "personal",
    ]));
    let after = ok_json(roj_in(&h, &dir, "work").args(["history", "--all"]));
    let runs: Vec<u64> = after["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["runs"].as_u64().unwrap())
        .collect();
    assert_eq!(runs, [0, 1]);
}

/// Source: the captain's words, "setup --profile sets the machine's profile; a project's
/// roj.toml can name another". The flag and `ROJ_PROFILE` beat both.
#[test]
fn the_profile_comes_from_the_flag_then_the_project_then_the_machine() {
    let h = Home::new();
    let dir = project(&h, "app");
    let which = |args: &[&str], env: Option<&str>| -> String {
        let mut cmd = h.roj();
        cmd.current_dir(&dir).args(args).args(["route", "anything"]);
        if let Some(p) = env {
            cmd.env("ROJ_PROFILE", p);
        }
        ok_json(&mut cmd)["profile"].as_str().unwrap().to_string()
    };
    assert_eq!(which(&[], None), "default");

    let setup = ok_json(h.roj().args(["setup", "--profile", "personal"]));
    assert_eq!(setup["profile"], "personal");
    assert_eq!(which(&[], None), "personal");

    std::fs::write(dir.join("roj.toml"), "profile = \"client\"\n").unwrap();
    assert_eq!(which(&[], None), "client");
    assert_eq!(which(&["--profile", "work"], None), "work");
    assert_eq!(which(&[], Some("ci")), "ci");
}

/// Source: the captain's brief, preference order "project file, profile, general pick": a general
/// pick that a profile line overrides is not the preference and gets no lift.
#[test]
fn a_general_pick_that_a_profile_line_overrides_is_not_preferred() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    register(
        &h,
        &collection(
            h.dir.path(),
            "soundboard",
            &[(
                "test-driven-development",
                "Use when implementing any feature or bugfix, before writing implementation code",
            )],
        ),
    );
    append_machine_config(
        &h,
        "[prefer]\ntdd = \"pack/test-driven-development\"\n[profiles.work.prefer]\ntdd = \"soundboard/test-driven-development\"\n",
    );
    let dir = project(&h, "app");
    let need = "implement a feature, write the tests first";

    let work = ok_json(roj_in(&h, &dir, "work").args(["route", need]));
    assert_eq!(
        candidate(&work, "pack/test-driven-development")["preferred_for"],
        Value::Null
    );
    assert_eq!(
        candidate(&work, "soundboard/test-driven-development")["preferred_for"],
        "tdd"
    );
    let personal = ok_json(roj_in(&h, &dir, "personal").args(["route", need]));
    assert_eq!(
        candidate(&personal, "pack/test-driven-development")["preferred_for"],
        "tdd"
    );
}

/// Source: the brief, "`setup --profile` sets the machine's profile". Only the flag does: an
/// agent's environment with `ROJ_PROFILE` set must not rewrite the machine's profile.
#[test]
fn setup_changes_the_machines_profile_only_for_the_flag_not_for_the_environment() {
    let h = Home::new();
    ok_json(h.roj().args(["setup", "--profile", "personal"]));
    let out = ok_json(
        h.roj()
            .env("ROJ_PROFILE", "ci")
            .args(["setup", "--memory", "local"]),
    );
    assert_eq!(out["profile"], "ci");
    let plain = ok_json(h.roj().args(["route", "anything"]));
    assert_eq!(plain["profile"], "personal");
}

/// Source: the captain's brief, "routing reads only the current profile". A project store holds
/// every profile's lines in one file, so the profile on each line is what separates them.
#[test]
fn a_project_store_shared_by_two_profiles_shows_each_only_its_own_runs() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    std::fs::write(dir.join("roj.toml"), "[memory]\nstore = \"project\"\n").unwrap();
    for _ in 0..2 {
        let run = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring"]))["run"]
            .as_str()
            .unwrap()
            .to_string();
        ok_json(roj_in(&h, &dir, "work").args(["done", "--run", &run, "--outcome", "done"]));
    }
    ok_json(roj_in(&h, &dir, "personal").args(["load", "pack/writing-plans"]));
    assert_eq!(journal_lines(&dir.join(".roj/journal.jsonl")).len(), 5);

    let history = ok_json(roj_in(&h, &dir, "personal").arg("history"));
    assert_eq!(history["profiles"][0]["runs"], 1);
    assert_eq!(
        history["profiles"][0]["projects"][0]["skills"],
        serde_json::json!([{"name": "pack/writing-plans", "count": 1}])
    );
    let route = ok_json(
        roj_in(&h, &dir, "personal").args(["route", "restructure and clean up duplication"]),
    );
    assert_eq!(
        candidate(&route, "pack/refactoring")["used_here"]["runs"],
        0
    );
}

const WORDS: &str = "Maven fails with java.lang.OutOfMemoryError: Java heap space";

/// A run planned in `work`, its search for a known fix approved and under way, that has no
/// journal line yet.
fn planned_at_work(h: &Home) -> (PathBuf, String) {
    register(h, &real_pack(h));
    roj_probe(h)
        .args(["tool", "add", "probe", "--use", "search the wiki"])
        .assert()
        .success();
    let dir = project(h, "app");
    let plan = r#"{"steps":[
        {"job":"known-fix","tool":"probe"},
        {"job":"debug","skill":"pack/systematic-debugging"}]}"#;
    let made = ledger_new(h, &dir, "bug", WORDS, plan);
    let id = made["id"].as_str().unwrap().to_string();
    for args in [
        &["approve", &id, "--rev", "1"][..],
        &["approve", &id, "--rev", "1", "--step", "1"],
        &["state", &id, "--to", "running"],
        &["step", &id, "1", "--state", "running"],
    ] {
        ok_json(roj_in(h, &dir, "work").arg("ledger").args(args));
    }
    (dir, id)
}

/// Gives `args` in `personal`, where they must be refused with the way out and change nothing,
/// and then in `work`, whose journal alone gains the words.
fn only_work_takes(h: &Home, dir: &Path, args: &[&str]) {
    let before = snapshot(&h.data());
    let given_in = |profile: &str| {
        let mut cmd = roj_probe(h);
        cmd.current_dir(dir).env("ROJ_PROFILE", profile).args(args);
        cmd
    };
    let (exit, said) = fails(&mut given_in("personal"));
    assert_eq!((exit, &said["error"]["kind"]), (3, &"refused".into()));
    let next = said["error"]["next"].as_str().unwrap();
    assert!(next.contains("--profile work"), "{said}");
    assert_unchanged(&before, &snapshot(&h.data()));

    given_in("work").assert().success();
    let journal = h.data().join("journal");
    let lines = journal_lines(&journal.join("work.jsonl"));
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (&lines[0]["need"], &lines[0]["profile"]),
        (&WORDS.into(), &"work".into())
    );
    assert!(!journal.join("personal.jsonl").exists());
}

/// Source: ADR-0014, "each has its own journal", and the review of ADR-0047's change: a step
/// given in another profile copied the run's words into that profile's journal.
#[test]
fn a_search_of_another_profiles_run_ends_only_in_its_own() {
    let h = Home::new();
    let (dir, id) = planned_at_work(&h);
    let step = ["ledger", "step", &id, "1", "--state", "done"];
    only_work_takes(&h, &dir, &[&step[..], &["--lookup", "miss"]].concat());
}

/// Source: as above, for the first load of a run.
#[test]
fn a_skill_for_another_profiles_run_loads_only_in_its_own() {
    let h = Home::new();
    let (dir, id) = planned_at_work(&h);
    only_work_takes(
        &h,
        &dir,
        &["load", "pack/systematic-debugging", "--run", &id],
    );
}

/// Source: as above, for a tool, which is refused before it starts: an answer that is not the
/// error alone would fail to parse.
#[test]
fn a_tool_for_another_profiles_run_starts_only_in_its_own() {
    let h = Home::new();
    let (dir, id) = planned_at_work(&h);
    only_work_takes(
        &h,
        &dir,
        &["run", "--run", &id, "--step", "1", "probe", "0"],
    );
}

/// Source: as above. A tool can run for minutes, and the project's `roj.toml` may name another
/// profile by the time it ends.
#[test]
fn a_tool_is_recorded_in_the_profile_it_started_in() {
    use std::io::{BufRead as _, BufReader, Write as _};
    let h = Home::new();
    let (dir, id) = planned_at_work(&h);
    write(&dir, "roj.toml", "version = 1\nprofile = \"work\"\n");
    let mut tool = h
        .command()
        .current_dir(&dir)
        .env("PATH", path_with_git(probe_dir()))
        .env("PROBE_PAUSE", "1")
        .args(["run", "--run", &id, "--step", "1", "probe", "0"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(tool.stdout.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), "started");
    write(&dir, "roj.toml", "version = 1\nprofile = \"personal\"\n");
    tool.stdin.take().unwrap().write_all(b"go on\n").unwrap();
    std::io::copy(&mut said, &mut std::io::sink()).unwrap();
    assert!(tool.wait().unwrap().success());

    let journal = h.data().join("journal");
    assert!(!journal.join("personal.jsonl").exists());
    assert_eq!(journal_lines(&journal.join("work.jsonl"))[0]["need"], WORDS);
}
