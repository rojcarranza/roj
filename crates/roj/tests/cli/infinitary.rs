//! Intent: the Infinitary bridge (PRD INF-1, INF-2; ADR-0019): a crew task leaves a journal
//! line with host `infinitary`, no handoff is offered inside a crew task or on a computer with
//! no `infinitary-axi` or no local door (the command works only on the first mate's computer,
//! through that door, and may sit in the app's folder with nothing on the path), and the user's
//! own shell there is offered one whose journal line has mode `handoff`. Roj itself runs nothing of Infinitary's and writes no skill of its own for it.
//! Layer: end to end, because the facts are the environment the real program reads and the
//! journal line it writes. A stand-in `infinitary-axi` file only has to be found and runnable on the path;
//! the real command refuses a crew's shell by design and the user sends the real handoff.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::{Path, PathBuf};

/// A folder holding a file named `infinitary-axi`, as the user's shell would find it.
fn path_with_axi(h: &Home) -> PathBuf {
    let bin = h.dir.path().join("bin-with-axi");
    write(&bin, "infinitary-axi", "#!/bin/sh\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            bin.join("infinitary-axi"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    bin
}

fn path_without_axi(h: &Home) -> PathBuf {
    let bin = h.dir.path().join("bin-empty");
    std::fs::create_dir_all(&bin).unwrap();
    bin
}

/// The user's shell on the first mate's computer: `infinitary-axi` is found on `bin`, no app
/// folder holds it, and Infinitary's data folder has the local door's address file.
fn on_path(h: &Home, bin: &Path) -> assert_cmd::Command {
    let data = h.dir.path().join("infinitary-data");
    write(&data, "local-door/address", "127.0.0.1:1\n");
    let mut cmd = roj_in(h, &project(h, "app"), "work");
    cmd.env("PATH", bin)
        .env("INFINITARY_DATA", data)
        .env("ROJ_INFINITARY_BIN_DIRS", path_without_axi(h))
        .env_remove("INFINITARY_AXI_KEY");
    cmd
}

/// The same shell on a computer where Infinitary runs no first mate, so no door was written.
fn without_door(h: &Home, mut cmd: assert_cmd::Command) -> assert_cmd::Command {
    cmd.env("INFINITARY_DATA", h.dir.path().join("no-infinitary-data"));
    cmd
}

fn journal(h: &Home) -> Vec<serde_json::Value> {
    journal_lines(&h.data().join("journal/work.jsonl"))
}

/// Source: PRD INF-2, "a crew task leaves a journal line with host `infinitary`".
#[test]
fn a_crew_task_leaves_a_journal_line_with_host_infinitary_whatever_host_it_names() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let bin = path_with_axi(&h);
    let load = ok_json(
        on_path(&h, &bin)
            .env("INFINITARY_AXI_KEY", "a-task-key")
            .args([
                "load",
                "pack/systematic-debugging",
                "--need",
                "login test fails",
                "--host",
                "claude-code",
            ]),
    );
    let lines = journal(&h);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], load["run"]);
    assert_eq!(lines[0]["host"], "infinitary");
}

#[test]
fn route_in_a_crew_task_says_host_infinitary_and_the_users_own_shell_keeps_its_flag() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let bin = path_with_axi(&h);
    let args = [
        "route",
        "the login test fails with a bug",
        "--host",
        "claude-code",
    ];
    let crew = ok_json(on_path(&h, &bin).env("INFINITARY_AXI_KEY", "k").args(args));
    assert_eq!(crew["host"], "infinitary");
    let own = ok_json(on_path(&h, &bin).args(args));
    assert_eq!(own["host"], "claude-code");
}

/// Source: PRD INF-1, "no handoff is offered in a crew task or without Infinitary".
#[test]
fn no_handoff_is_offered_in_a_crew_task_or_without_infinitary_axi() {
    let h = Home::new();
    let crew = ok_json(
        on_path(&h, &path_with_axi(&h))
            .env("INFINITARY_AXI_KEY", "k")
            .args(["handoff", "check"]),
    );
    assert_eq!(crew["offered"], false);
    assert!(crew["reason"].as_str().unwrap().contains("crew task"));

    let absent = ok_json(on_path(&h, &path_without_axi(&h)).args(["handoff", "check"]));
    assert_eq!(absent["offered"], false);
    assert!(absent["reason"].as_str().unwrap().contains("not found"));
}

#[test]
fn a_handoff_cannot_be_recorded_in_a_crew_or_without_the_command() {
    let h = Home::new();
    let crew = on_path(&h, &path_with_axi(&h))
        .env("INFINITARY_AXI_KEY", "k")
        .args(["handoff", "record", "--need", "move the services"])
        .output()
        .unwrap();
    assert!(!crew.status.success());
    let absent = on_path(&h, &path_without_axi(&h))
        .args(["handoff", "record", "--need", "move the services"])
        .output()
        .unwrap();
    assert!(!absent.status.success());
    assert!(!h.data().join("journal/work.jsonl").exists());
}

/// Source: ADR-0019 and the brief, "adds no second copy": Roj points at the skill
/// `infinitary-axi setup` wrote and never writes one.
#[test]
fn the_users_shell_is_offered_a_handoff_that_points_at_the_skill_infinitary_wrote() {
    let h = Home::new();
    let bin = path_with_axi(&h);

    let before = ok_json(on_path(&h, &bin).args(["handoff", "check"]));
    assert_eq!(before["offered"], true);
    assert!(before["skill"].is_null());
    assert!(before["next"].as_str().unwrap().contains("setup"));

    // Setup writes only to the Claude folder, so a file elsewhere is not its skill.
    write(
        h.dir.path(),
        ".agents/skills/infinitary-axi/SKILL.md",
        "---\nname: infinitary-axi\n---\n",
    );
    let elsewhere = ok_json(on_path(&h, &bin).args(["handoff", "check"]));
    assert!(elsewhere["skill"].is_null());

    write(
        h.dir.path(),
        ".claude/skills/infinitary-axi/SKILL.md",
        "---\nname: infinitary-axi\n---\n",
    );
    let after = ok_json(on_path(&h, &bin).args(["handoff", "check"]));
    assert!(
        after["skill"]
            .as_str()
            .unwrap()
            .ends_with("infinitary-axi/SKILL.md")
    );
    assert!(after["next"].as_str().unwrap().contains("say"));
}

/// Source: flows chapter 11, step 5, "the journal gets a line with host and mode `handoff`".
#[test]
fn a_recorded_handoff_is_one_journal_line_with_the_users_words_and_mode_handoff() {
    let h = Home::new();
    let bin = path_with_axi(&h);
    let words = "move the three services to the new logger and open one pull request each";
    let out = ok_json(on_path(&h, &bin).args([
        "handoff",
        "record",
        "--need",
        words,
        "--host",
        "claude-code",
        "--note",
        "Starting three tasks, one per service.",
    ]));
    let lines = journal(&h);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], out["run"]);
    assert_eq!(lines[0]["mode"], "handoff");
    assert_eq!(lines[0]["host"], "claude-code");
    assert_eq!(lines[0]["need"], words);
    assert_eq!(lines[0]["outcome"], "done");
    assert_eq!(lines[0]["skills"], serde_json::json!([]));
}

/// Source: the brief of the Claude Duet build, "accept claude-duet wherever a host name is
/// checked"; its approved plan, "the journal shows the host".
#[test]
fn a_handoff_from_claude_duet_is_journalled_under_that_host() {
    let h = Home::new();
    let bin = path_with_axi(&h);
    ok_json(on_path(&h, &bin).args([
        "handoff",
        "record",
        "--need",
        "add a dark mode to the docs site",
        "--host",
        "claude-duet",
    ]));
    assert_eq!(journal(&h)[0]["host"], "claude-duet");
}

/// Source: the captain's answer on the review of where Roj can hand work to the first mate,
/// "look in Infinitary's app folders and offer only where the door is".
#[test]
fn the_app_folder_counts_as_installed_and_only_the_first_mates_computer_is_offered() {
    let h = Home::new();
    let app = path_with_axi(&h);

    let mut cmd = on_path(&h, &path_without_axi(&h));
    cmd.env("ROJ_INFINITARY_BIN_DIRS", &app);
    let found = ok_json(cmd.args(["handoff", "check"]));
    assert_eq!(found["offered"], true);
    let program = found["program"].as_str().unwrap().to_string();
    assert!(
        program.ends_with("bin-with-axi/infinitary-axi"),
        "{program}"
    );
    assert!(found["next"].as_str().unwrap().contains(&program));

    let mut other = without_door(&h, on_path(&h, &app));
    let off = ok_json(other.args(["handoff", "check"]));
    assert_eq!(off["offered"], false);
    assert!(
        off["reason"]
            .as_str()
            .unwrap()
            .contains("local door is not open")
    );
    // A computer with no door and no copy of the command is told about the door first.
    let mut bare = without_door(&h, on_path(&h, &path_without_axi(&h)));
    let bare = ok_json(bare.args(["handoff", "check"]));
    assert!(bare["reason"].as_str().unwrap().contains("local door"));
    let begin = without_door(&h, on_path(&h, &app))
        .args(["handoff", "begin", "--need", "move the services"])
        .output()
        .unwrap();
    assert!(!begin.status.success());
    assert!(!h.data().join("journal/work.jsonl").exists());
}

fn begin(h: &Home, bin: &Path, words: &str) -> String {
    let out = ok_json(on_path(h, bin).args([
        "handoff",
        "begin",
        "--need",
        words,
        "--kind",
        "feature",
        "--host",
        "claude-code",
    ]));
    out["run"].as_str().unwrap().to_string()
}

/// Source: ROJ-95 finding B1, "write a handoff begin line": the line exists before the words
/// are sent, so words that arrive and then lose their session still have a line.
#[test]
fn a_begun_handoff_is_a_started_line_before_anything_is_sent() {
    let h = Home::new();
    let words = "move the three services to the new logger";
    let run = begin(&h, &path_with_axi(&h), words);
    let lines = journal(&h);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], run);
    assert_eq!(lines[0]["mode"], "handoff");
    assert_eq!(lines[0]["outcome"], "started");
    assert_eq!(lines[0]["need"], words);
    assert_eq!(lines[0]["kind"], "feature");
    assert_eq!(lines[0]["host"], "claude-code");
}

/// Source: ROJ-95 finding B1, "record without the app's door": the app quits after the words
/// were sent, and the line still ends, as the same run with the next seq.
#[test]
fn a_handoff_ends_its_line_after_the_app_has_quit() {
    let h = Home::new();
    let app = path_with_axi(&h);
    let run = begin(&h, &app, "move the services");
    let ended = ok_json(without_door(&h, on_path(&h, &app)).args([
        "handoff",
        "record",
        "--run",
        &run,
        "--note",
        "sent with no reply yet",
    ]));
    assert_eq!(ended["run"], run);
    assert_eq!(ended["outcome"], "done");
    let lines = journal(&h);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1]["id"], run);
    assert_eq!(lines[1]["seq"], 2);
    assert_eq!(lines[1]["outcome"], "done");
    assert_eq!(lines[1]["note"], "sent with no reply yet");
    assert_eq!(lines[1]["need"], "move the services");
    assert_eq!(lines[1]["kind"], "feature");
}

/// Source: ROJ-95 finding B1: a handoff that was never sent ends dropped, and ends only once.
#[test]
fn a_handoff_ends_once_and_only_a_begun_handoff_can_end() {
    let h = Home::new();
    let app = path_with_axi(&h);
    let run = begin(&h, &app, "move the services");
    ok_json(on_path(&h, &app).args([
        "handoff",
        "record",
        "--run",
        &run,
        "--outcome",
        "dropped",
        "--note",
        "the command failed before sending",
    ]));
    assert_eq!(journal(&h)[1]["outcome"], "dropped");
    // A run that is not a handoff, such as a skill load, is no handoff to end.
    register(&h, &real_pack(&h));
    let load = ok_json(on_path(&h, &app).args(["load", "pack/refactoring"]))["run"]
        .as_str()
        .unwrap()
        .to_string();
    let lines_before = journal(&h).len();
    for id in [run.as_str(), "no-such-run", load.as_str()] {
        let again = on_path(&h, &app)
            .args(["handoff", "record", "--run", id])
            .output()
            .unwrap();
        assert!(!again.status.success(), "{id}");
    }
    assert_eq!(journal(&h).len(), lines_before);
}

/// Source: ROJ-95 finding B1: a record with no begun line still works without the door, but
/// only on a computer that holds the command, and never in a crew task.
#[test]
fn a_handoff_with_no_begun_line_is_recorded_without_the_door_but_not_in_a_crew() {
    let h = Home::new();
    let app = path_with_axi(&h);
    let args = ["handoff", "record", "--need", "move the services"];
    ok_json(without_door(&h, on_path(&h, &app)).args(args));
    assert_eq!(journal(&h).len(), 1);
    let run = begin(&h, &app, "move the services");
    let crew = on_path(&h, &app)
        .env("INFINITARY_AXI_KEY", "k")
        .args(["handoff", "record", "--run", &run])
        .output()
        .unwrap();
    assert!(!crew.status.success());
    assert_eq!(journal(&h).len(), 2, "the crew's refusal wrote nothing");
    assert_eq!(journal(&h)[1]["outcome"], "started");
    let bare = without_door(&h, on_path(&h, &path_without_axi(&h)))
        .args(args)
        .output()
        .unwrap();
    assert!(!bare.status.success());
    assert_eq!(journal(&h).len(), 2);
}
