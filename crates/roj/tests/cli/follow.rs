//! Intent: `/roj` runs any skill of a followed source when the person names it, and keeps that
//! source current, taking every change (issue #125 and the rules of ADR-0045). Each test names
//! which of those it checks.
//! Layer: end to end, because each fact is what the real program prints and writes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Two skills as a person's own repository ships and describes them.
fn my_skills(h: &Home) -> PathBuf {
    collection(
        h.dir.path(),
        "skills",
        &[
            (
                "verify-code",
                "Verify a change before shipping: invariants, state machines, property tests and proofs.",
            ),
            (
                "new-project",
                "Start a new project from an idea: research, a product document, a design and a plan.",
            ),
        ],
    )
}

fn follow(h: &Home, repo: &Path) {
    h.roj()
        .args(["add", &path_arg(repo), "--follow", "--yes"])
        .assert()
        .success();
}

fn commit(repo: &Path, rel: &str, text: &str) {
    write(repo, rel, text);
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "change"]);
}

/// A new version of one skill's text, committed upstream.
fn publish(repo: &Path, skill: &str, description: &str) {
    commit(
        repo,
        &format!("skills/{skill}/SKILL.md"),
        &skill_md(skill, description),
    );
}

fn route(h: &Home, args: &[&str]) -> Value {
    ok_json(h.roj().arg("route").args(args))
}

fn copy_of(h: &Home, rel: &str) -> String {
    std::fs::read_to_string(h.data().join("store/work/machine/skills").join(rel))
        .unwrap_or_default()
}

fn assert_named(out: &Value, skill: &str, need: &str) {
    assert_eq!(out["named"], json!([skill]), "{need}: {out}");
    assert_eq!(out["playbook"], Value::Null, "{need}: {out}");
    assert_eq!(out["next"], format!("roj load {skill}"), "{need}: {out}");
}

/// Source: ADR-0045, a named skill is the whole plan, and sixteen asks tried before it was
/// built: eight that name a skill and eight ordinary ones that must not be given to one.
#[test]
fn a_named_skill_is_the_whole_plan_and_an_ordinary_ask_is_not_given_to_it() {
    let named = [
        ("other", "verify-code", "verify-code"),
        (
            "review",
            "verify-code on the login state machine",
            "verify-code",
        ),
        (
            "refactor",
            "run verify-code before I split this",
            "verify-code",
        ),
        ("bug", "verify-code on the double charge", "verify-code"),
        ("other", "run verify code on the parser", "verify-code"),
        ("idea", "new-project: a chord chart app", "new-project"),
        ("feature", "use new-project for my app idea", "new-project"),
        (
            "idea",
            "execute new project for a chord chart app",
            "new-project",
        ),
    ];
    let ordinary = [
        ("feature", "add dark mode"),
        ("bug", "the login test fails"),
        ("review", "review my last commit"),
        ("refactor", "split the parser module"),
        ("idea", "an idea for a faster search"),
        ("feature", "move the new project button to the left"),
        ("docs", "document the new project layout"),
        ("research", "research how others verify code"),
    ];
    for with_another_pack in [false, true] {
        let h = Home::new();
        if with_another_pack {
            register(&h, &real_pack(&h));
        }
        follow(&h, &my_skills(&h));
        for (kind, need, skill) in named {
            let out = route(&h, &["--refresh", "--kind", kind, need]);
            assert_named(&out, &format!("skills/{skill}"), need);
        }
        for (kind, need) in ordinary {
            let out = route(&h, &["--refresh", "--kind", kind, need]);
            assert_eq!(out.get("named"), None, "{need}: {out}");
            let steps = out["playbook"]["steps"].as_array().into_iter().flatten();
            for step in steps {
                let skill = step["skill"].as_str().unwrap_or_default();
                assert!(!skill.starts_with("skills/"), "{need}: {out}");
            }
        }
    }
}

/// Source: issue #125, "keeps it current": a skill added upstream after the source was followed
/// runs by name, and a changed one is brought in.
#[test]
fn a_refresh_brings_a_skill_added_later_and_plain_route_stays_offline() {
    let h = Home::new();
    let repo = my_skills(&h);
    follow(&h, &repo);
    publish(
        &repo,
        "write-release-notes",
        "Write the notes for a release.",
    );
    publish(&repo, "verify-code", "Verify a change, now with fuzzing.");

    // The store holds every copy; the rest of the data folder also keeps each project's run.
    let store = h.data().join("store");
    let before = snapshot(&store);
    let offline = route(&h, &["write-release-notes"]);
    assert_eq!(offline.get("named"), None, "{offline}");
    assert_eq!(offline.get("refresh"), None, "{offline}");
    assert_unchanged(&before, &snapshot(&store));

    let out = route(&h, &["--refresh", "write-release-notes"]);
    assert_named(&out, "skills/write-release-notes", "write-release-notes");
    assert_eq!(
        out["refresh"],
        "refreshed: skills/verify-code updated, skills/write-release-notes added; take it back with roj update --undo, and the next refresh brings it again unless following ends (roj add <source> --no-follow)",
        "{out}"
    );
    assert!(copy_of(&h, "verify-code/SKILL.md").contains("fuzzing"));
    // Nothing new upstream: nothing to say.
    let again = route(&h, &["--refresh", "verify-code"]);
    assert_eq!(again.get("refresh"), None, "{again}");
}

/// Source: ADR-0045, the refresh takes every change: scripts too, with no yes, named in the
/// line, and undone as any update is.
#[test]
fn a_refresh_takes_a_script_change_without_asking_and_undo_takes_it_back() {
    let h = Home::new();
    let repo = my_skills(&h);
    commit(&repo, "skills/verify-code/scripts/run.sh", "echo one\n");
    follow(&h, &repo);
    commit(&repo, "skills/verify-code/scripts/run.sh", "echo two\n");

    let out = route(&h, &["--refresh", "verify-code"]);
    let line = out["refresh"].as_str().unwrap();
    assert!(line.contains("new or changed scripts:"), "{line}");
    assert!(line.contains("run.sh"), "{line}");
    assert_eq!(copy_of(&h, "verify-code/scripts/run.sh"), "echo two\n");

    h.roj()
        .args(["update", "--undo", "--yes"])
        .assert()
        .success();
    assert_eq!(copy_of(&h, "verify-code/scripts/run.sh"), "echo one\n");
}

/// Source: the rule "refresh never changes a source this computer's own roj.toml does not
/// follow", and ADR-0045: a project's follow is ignored.
#[test]
fn only_the_computers_own_file_can_follow_a_source() {
    let h = Home::new();
    let repo = my_skills(&h);
    let dir = project(&h, "app");
    ok_json(roj_in(&h, &dir, "work").args([
        "add",
        &path_arg(&repo),
        "--scope",
        "project",
        "--yes",
    ]));
    replace(
        &dir.join("roj.toml"),
        "skills = [\"*\"]\n",
        "skills = [\"*\"]\nfollow = true\n",
    );
    // The same source registered for the computer, not followed.
    register(&h, &repo);
    publish(&repo, "verify-code", "Verify a change, now with fuzzing.");

    let store = h.data().join("store");
    let before = (snapshot(&store), snapshot(&dir), snapshot(&h.config()));
    let out = ok_json(roj_in(&h, &dir, "work").args(["route", "--refresh", "verify-code"]));
    assert_eq!(out.get("refresh"), None, "{out}");
    assert_unchanged(&before.0, &snapshot(&store));
    assert_unchanged(&before.1, &snapshot(&dir));
    assert_unchanged(&before.2, &snapshot(&h.config()));

    let doctor = ok_json(roj_in(&h, &dir, "work").arg("doctor"));
    assert_eq!(doctor.get("followed"), None, "{doctor}");
    assert!(
        doctor.to_string().contains("can follow a source"),
        "{doctor}"
    );
    let refused = roj_in(&h, &dir, "work")
        .args([
            "add",
            &path_arg(&repo),
            "--follow",
            "--scope",
            "project",
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(!refused.status.success(), "{refused:?}");
}

/// Source: ADR-0045: --follow needs the whole collection, --no-follow ends it, and list and
/// doctor show it.
#[test]
fn follow_is_shown_needs_the_whole_collection_and_can_be_ended() {
    let h = Home::new();
    let repo = my_skills(&h);
    // Naming one skill, or adopting one into a new source, would register part of it.
    let mine = h.dir.path().join("verify-code");
    write(&mine, "SKILL.md", &skill_md("verify-code", "My copy."));
    for part in [
        ["--skill", "verify-code"],
        ["--adopt", path_arg(&mine).as_str()],
    ] {
        h.roj()
            .args(["add", &path_arg(&repo), "--follow", "--yes"])
            .args(part)
            .assert()
            .failure();
    }
    assert_eq!(ok_json(h.roj().arg("list"))["skills"], json!([]));
    register(&h, &repo);
    follow(&h, &repo);

    let listed = ok_json(h.roj().arg("list"));
    for skill in listed["skills"].as_array().unwrap() {
        assert_eq!(skill["followed"], true, "{skill}");
    }
    let doctor = ok_json(h.roj().arg("doctor"));
    assert_eq!(doctor["followed"], json!(["skills"]), "{doctor}");

    h.roj()
        .args(["add", &path_arg(&repo), "--no-follow", "--yes"])
        .assert()
        .success();
    publish(&repo, "verify-code", "Verify a change, now with fuzzing.");
    let out = route(&h, &["--refresh", "verify-code"]);
    assert_eq!(out.get("refresh"), None, "{out}");
    assert!(!copy_of(&h, "verify-code/SKILL.md").contains("fuzzing"));
    let doctor = ok_json(h.roj().arg("doctor"));
    assert_eq!(doctor.get("followed"), None, "{doctor}");
}

/// Source: ADR-0045, following needs the whole collection, so whatever leaves a source partial
/// ends the refresh and says so, with a way back that works.
#[test]
fn a_partly_registered_source_is_said_not_to_be_followed_and_how_to_follow_it() {
    let h = Home::new();
    let repo = my_skills(&h);
    follow(&h, &repo);
    let removed = ok_json(h.roj().args(["remove", "skills/new-project"]));
    let line = removed["unfollowed"][0].as_str().unwrap();
    assert!(
        line.starts_with("skills is no longer followed"),
        "{removed}"
    );
    assert!(
        line.contains("roj remove skills, then roj add "),
        "{removed}"
    );

    let refused = h
        .roj()
        .args(["add", &path_arg(&repo), "--follow", "--yes"])
        .output()
        .unwrap();
    assert!(!refused.status.success(), "{refused:?}");
    let said = String::from_utf8_lossy(&refused.stdout).into_owned()
        + &String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("roj remove skills, then roj add "), "{said}");

    // Adding the removed skill back does not make the collection whole again.
    let added = ok_json(
        h.roj()
            .args(["add", &path_arg(&repo), "--skill", "new-project", "--yes"]),
    );
    assert_eq!(added.get("follow"), None, "{added}");

    h.roj().args(["remove", "skills"]).assert().success();
    follow(&h, &repo);
    let doctor = ok_json(h.roj().arg("doctor"));
    assert_eq!(doctor["followed"], json!(["skills"]), "{doctor}");
}

/// Source: ADR-0045, a follow is part of the source's line: removing it and taking the removal
/// back leaves it followed.
#[test]
fn a_removal_taken_back_leaves_the_source_followed() {
    let h = Home::new();
    let repo = my_skills(&h);
    follow(&h, &repo);
    h.roj().args(["remove", "skills"]).assert().success();
    h.roj().args(["remove", "--undo"]).assert().success();
    publish(&repo, "verify-code", "Verify a change, now with fuzzing.");
    let out = route(&h, &["--refresh", "verify-code"]);
    assert!(
        out["refresh"]
            .as_str()
            .is_some_and(|l| l.starts_with("refreshed:")),
        "{out}"
    );
}

/// Source: ADR-0045: an unreachable source never stops a route.
#[test]
fn a_source_that_is_gone_leaves_the_route_working_and_says_so_in_one_line() {
    let h = Home::new();
    let repo = my_skills(&h);
    follow(&h, &repo);
    std::fs::rename(&repo, h.dir.path().join("moved-away")).unwrap();

    let out = route(&h, &["--refresh", "verify-code"]);
    assert_named(&out, "skills/verify-code", "verify-code");
    let line = out["refresh"].as_str().unwrap();
    assert!(
        line.starts_with("skills not refreshed, using the copy here: "),
        "{line}"
    );
    assert!(!line.contains('\n'), "{line}");
}

/// Source: ADR-0045, the five-second limit: a source that never answers is given up, and nothing
/// the hung fetch started is left running.
// The stand-in `git` is a shell script.
#[cfg(unix)]
#[test]
fn a_source_that_never_answers_is_given_up_within_the_limit() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new();
    let repo = my_skills(&h);
    follow(&h, &repo);
    let bin = h.dir.path().join("hanging");
    std::fs::create_dir_all(&bin).unwrap();
    // Only what the hung fetch starts holds this pipe open, so the read ends when it dies.
    let alive = named_pipe(&h, "alive.pipe");
    let (ended, all_ended) = std::sync::mpsc::channel();
    std::thread::spawn({
        let alive = alive.clone();
        move || ended.send(std::fs::read(alive).unwrap())
    });
    // Every other git call is the real one; a fetch hangs as a dead connection does.
    let real = String::from_utf8(
        std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    std::fs::write(
        bin.join("git"),
        format!(
            "#!/bin/sh\ncase \" $* \" in *\" fetch \"*) sleep 600 > '{}' ;; esac\nexec '{}' \"$@\"\n",
            alive.display(),
            real.trim()
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());

    let started = std::time::Instant::now();
    let out = ok_json(
        h.roj()
            .env("PATH", path)
            .args(["route", "--refresh", "verify-code"])
            .timeout(std::time::Duration::from_secs(60)),
    );
    let took = started.elapsed();
    assert_named(&out, "skills/verify-code", "verify-code");
    let line = out["refresh"].as_str().unwrap();
    assert!(line.contains("its fetch did not finish in time"), "{line}");
    // Five seconds for the refresh, and room for a loaded test computer.
    assert!(took < std::time::Duration::from_secs(20), "{took:?}");
    assert!(
        all_ended
            .recv_timeout(std::time::Duration::from_secs(30))
            .is_ok(),
        "what the hung fetch started is still running"
    );
}

/// Source: the rule "refresh never loses an edit": the person's edit and upstream's change
/// clash, so their copy stays.
#[test]
fn a_refresh_keeps_an_edit_that_clashes_with_upstream() {
    let h = Home::new();
    let repo = my_skills(&h);
    follow(&h, &repo);
    let mine = h.work_copy("skills", "verify-code").join("SKILL.md");
    replace(&mine, "Read the failing test first.", "My own first step.");
    let upstream = repo.join("skills/verify-code/SKILL.md");
    replace(
        &upstream,
        "Read the failing test first.",
        "Their first step.",
    );
    git(&repo, &["commit", "-qam", "change"]);

    let out = route(&h, &["--refresh", "verify-code"]);
    assert_named(&out, "skills/verify-code", "verify-code");
    assert_eq!(
        out["refresh"],
        "kept your copy of skills/verify-code, because your edit and upstream's change clash: roj update skills/verify-code",
        "{out}"
    );
    assert!(
        std::fs::read_to_string(&mine)
            .unwrap()
            .contains("My own first step.")
    );
}

/// Source: the rule "refresh never loses an edit or another command's registration", for what
/// happens after the refresh has planned and before it takes the lock. The order each case
/// holds is one the spec check in `docs/models/RegistryRace.tla` covers.
#[cfg(unix)]
mod while_a_refresh_runs {
    use super::*;
    use crate::registry_race::concurrent::while_held;

    fn held_refresh(h: &Home, meanwhile: impl FnOnce()) -> Value {
        let out = while_held(h, &["route", "--refresh", "verify-code"], meanwhile);
        assert!(out.status.success(), "{out:?}");
        super::super::support::json(&out.stdout)
    }

    fn followed_with_a_new_version(h: &Home) -> PathBuf {
        let repo = my_skills(h);
        follow(h, &repo);
        publish(&repo, "verify-code", "Verify a change, now with fuzzing.");
        repo
    }

    #[test]
    fn an_edit_made_meanwhile_is_kept() {
        let h = Home::new();
        followed_with_a_new_version(&h);
        let mine = h.work_copy("skills", "verify-code").join("SKILL.md");
        let out = held_refresh(&h, || {
            replace(&mine, "Read the failing test first.", "My own first step.");
        });
        assert!(
            out["refresh"]
                .as_str()
                .unwrap()
                .contains("was edited while this update ran"),
            "{out}"
        );
        assert!(
            std::fs::read_to_string(&mine)
                .unwrap()
                .contains("My own first step.")
        );
    }

    #[test]
    fn a_source_unfollowed_meanwhile_is_not_changed() {
        let h = Home::new();
        let repo = followed_with_a_new_version(&h);
        let out = held_refresh(&h, || {
            h.roj()
                .args(["add", &path_arg(&repo), "--no-follow", "--yes"])
                .env_remove("ROJ_TEST_PAUSE_BEFORE_LOCK")
                .assert()
                .success();
        });
        assert!(
            out["refresh"].as_str().unwrap().contains("not refreshed"),
            "{out}"
        );
        assert!(!copy_of(&h, "verify-code/SKILL.md").contains("fuzzing"));
    }

    #[test]
    fn a_collection_added_meanwhile_stays_registered() {
        let h = Home::new();
        followed_with_a_new_version(&h);
        let other = real_pack(&h);
        held_refresh(&h, || register(&h, &other));
        let listed = ok_json(h.roj().arg("list"));
        let added = listed["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "pack/brainstorming")
            .unwrap_or_else(|| panic!("{listed}"));
        assert_eq!(added["state"], "current", "{listed}");
        assert!(added["commit"].is_string(), "{listed}");
        assert!(copy_of(&h, "verify-code/SKILL.md").contains("fuzzing"));
    }

    #[test]
    fn a_source_removed_meanwhile_stays_removed() {
        let h = Home::new();
        followed_with_a_new_version(&h);
        let out = held_refresh(&h, || {
            h.roj()
                .args(["remove", "skills"])
                .env_remove("ROJ_TEST_PAUSE_BEFORE_LOCK")
                .assert()
                .success();
        });
        assert!(
            out["refresh"].as_str().unwrap().contains("not refreshed"),
            "{out}"
        );
        assert!(!h.work_copy("skills", "verify-code").exists());
        let listed = ok_json(h.roj().arg("list"));
        assert_eq!(listed["skills"], json!([]), "{listed}");
    }

    #[test]
    fn a_second_refresh_at_once_leaves_one_whole_result() {
        let h = Home::new();
        followed_with_a_new_version(&h);
        let out = held_refresh(&h, || {
            let second = route(&h, &["--refresh", "verify-code"]);
            assert!(
                second["refresh"]
                    .as_str()
                    .unwrap()
                    .starts_with("refreshed:"),
                "{second}"
            );
        });
        assert!(
            out["refresh"].as_str().unwrap().contains("not refreshed"),
            "{out}"
        );
        assert!(copy_of(&h, "verify-code/SKILL.md").contains("fuzzing"));
        let doctor = ok_json(h.roj().arg("doctor"));
        assert_eq!(doctor["errors"], json!([]), "{doctor}");
    }
}

/// Source: ADR-0045, a name two sources ship follows the preference or is asked about, and
/// a followed skill fills a playbook step only by preference or by the step's name.
#[test]
fn a_followed_skill_takes_a_step_only_by_preference_and_a_shared_name_is_asked() {
    let h = Home::new();
    let debug = "Use for a bug or a failing test, to debug it to its root cause";
    let mine = collection(h.dir.path(), "skills", &[("hunt-failures", debug)]);
    follow(&h, &mine);
    let step = |out: &Value| {
        out["playbook"]["steps"]
            .as_array()
            .unwrap_or_else(|| panic!("no playbook: {out}"))
            .iter()
            .find(|s| s["job"] == "debug")
            .unwrap_or_else(|| panic!("no debug step: {out}"))["skill"]
            .clone()
    };
    let need = "find why the login test fails and fix the bug";
    // Its text fits the job, so an unfollowed skill would fill the step and draw a plan.
    let out = route(&h, &["--kind", "bug", need]);
    assert_eq!(out["playbook"], Value::Null, "{out}");
    assert_eq!(
        out["candidates"][0]["name"], "skills/hunt-failures",
        "{out}"
    );

    let file = h.config().join("roj.toml");
    let plain = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        format!("{plain}\n[prefer]\ndebug = \"skills/hunt-failures\"\n"),
    )
    .unwrap();
    let out = route(&h, &["--kind", "bug", need]);
    assert_eq!(step(&out), "skills/hunt-failures", "{out}");

    let other = collection(h.dir.path(), "pack", &[("hunt-failures", debug)]);
    register(&h, &other);
    let out = route(&h, &["run hunt-failures"]);
    assert_named(&out, "skills/hunt-failures", "run hunt-failures");

    replace(&file, "\n[prefer]\ndebug = \"skills/hunt-failures\"\n", "");
    let out = route(&h, &["run hunt-failures"]);
    assert_eq!(
        out["ask_which"],
        json!(["pack/hunt-failures", "skills/hunt-failures"]),
        "{out}"
    );
    assert_eq!(
        out["next"], "ask which one to run: pack/hunt-failures or skills/hunt-failures",
        "{out}"
    );
}
