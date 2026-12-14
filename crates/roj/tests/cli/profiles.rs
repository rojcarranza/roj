//! Intent: one journal per profile and routing that reads only the current one (the captain's
//! words: "we should separate the history by profile"; ADR-0014): work history never ranks a
//! skill in personal, a work preference never applies in personal, `history` and `forget`
//! take `--profile`, and the project's `roj.toml` can name another profile.
//! Layer: end to end, because the facts are what the real program routes and prints.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;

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
