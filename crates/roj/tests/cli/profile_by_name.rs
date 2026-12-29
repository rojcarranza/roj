//! Intent: issue #220: with no profile set, a wiki or run that a command names picks the one
//! profile that has it and the answer says so; several are a conflict; none gives a hint that
//! fits; a profile that is set wins (ADR-0050).
//! Layer: end to end, because each claim is about what the real program prints and writes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::infinitary::{begin, path_with_axi};
use super::support::*;
use super::wiki::{home, wiki_folder};
use serde_json::{Value, json};
use std::path::Path;

const PAGE: &str = "notes:errors/OutOfMemoryError.md";

/// `roj` in `dir` with no profile set anywhere but in the files a test writes.
fn unset(h: &Home, dir: &Path) -> assert_cmd::Command {
    let mut cmd = roj_probe(h);
    cmd.current_dir(dir).env_remove("ROJ_PROFILE");
    cmd
}

/// Adds the Maven pages as the wiki `name` of `profile`.
fn also_in(h: &Home, dir: &Path, profile: &str, name: &str) {
    let folder = wiki_folder(h, "maven");
    let mut cmd = roj_in(h, dir, profile);
    ok_json(cmd.args(["wiki", "add", name, "--folder"]).arg(folder));
}

fn by_name() -> [Vec<&'static str>; 4] {
    [
        vec!["wiki", "read", PAGE],
        vec!["wiki", "update", "notes"],
        vec!["wiki", "lines", "next", "notes", "--yes"],
        vec!["wiki", "remove", "notes"],
    ]
}

fn next_of(said: &Value) -> &str {
    said["error"]["next"]
        .as_str()
        .unwrap_or_else(|| panic!("{said}"))
}

/// Types each of the lines a refusal offers.
fn each_line_works(h: &Home, dir: &Path, said: &Value) {
    for line in next_of(said).split(" or ") {
        let mut cmd = h.line(line);
        cmd.current_dir(dir).env_remove("ROJ_PROFILE");
        ok_json(&mut cmd);
    }
}

/// The search line for the first page that needs one, as an AI hands it in.
fn a_line(h: &Home, dir: &Path, profile: &str, wiki: &str) -> String {
    let next = ["wiki", "lines", "next", wiki, "--yes"];
    let due = ok_json(roj_in(h, dir, profile).args(next))["show"][0].clone();
    json!({"page": due["page"], "version": due["version"], "phrases": ["x"], "words": []})
        .to_string()
        + "\n"
}

#[test]
fn a_wiki_that_one_profile_has_is_used_there_and_the_answer_says_so() {
    let (h, dir, _) = home();
    let from = "profile: work (from wiki notes)";
    for args in &by_name()[..3] {
        let answer = ok_json(unset(&h, &dir).args(args));
        let said = (&answer["profile"], &answer["profile_from"]);
        assert_eq!(said, (&json!("work"), &json!("wiki notes")), "{args:?}");
        for format in ["agent", "text"] {
            let out = unset(&h, &dir)
                .args(args)
                .args(["--format", format])
                .output();
            let text = String::from_utf8(out.unwrap().stdout).unwrap();
            assert_eq!(text.lines().next(), Some(from), "{args:?}");
        }
    }
    // The next step names no wiki, so it carries the profile that the page's name led to.
    let (_, said) = fails(unset(&h, &dir).args(["wiki", "read", "notes:gone.md"]));
    assert_eq!(
        next_of(&said),
        "roj --profile work wiki search \"<a problem>\""
    );
    each_line_works(&h, &dir, &said);

    let given = a_line(&h, &dir, "work", "notes");
    let kept = ok_json(
        unset(&h, &dir)
            .args(["wiki", "lines", "save"])
            .write_stdin(given),
    );
    assert_eq!(
        (&kept["saved"], &kept["profile"]),
        (&json!(1), &json!("work"))
    );
    assert_eq!(kept["profile_from"], "wiki notes");
    assert!(h.data().join("wiki/work/notes.lines").is_file());

    let gone = ok_json(unset(&h, &dir).args(&by_name()[3]));
    assert_eq!(
        (&gone["profile"], &gone["profile_from"]),
        (&json!("work"), &json!("wiki notes"))
    );
    // With the profile given, the answer has no line about where it came from.
    also_in(&h, &dir, "work", "notes");
    let set = ok_json(roj_in(&h, &dir, "work").args(&by_name()[1]));
    assert_eq!(set["profile_from"], Value::Null);
}

#[test]
fn a_wiki_name_that_two_profiles_have_is_a_conflict_with_a_command_for_each() {
    let (h, dir, _) = home();
    also_in(&h, &dir, "default", "notes");
    also_in(&h, &dir, "work", "ops");
    for args in by_name() {
        let before = snapshot(&h.data());
        let (exit, said) = fails(unset(&h, &dir).args(&args));
        assert_eq!((exit, &said["error"]["kind"]), (4, &json!("conflict")));
        let line = args.join(" ");
        assert_eq!(
            said["error"]["message"],
            "wiki notes is in the profiles default and work"
        );
        assert_eq!(
            next_of(&said),
            format!("roj --profile default {line} or roj --profile work {line}")
        );
        assert_unchanged(&before, &snapshot(&h.data()));
        if args[1] != "remove" {
            each_line_works(&h, &dir, &said);
        }
    }

    // The shared name costs only its own lines.
    let clear = a_line(&h, &dir, "work", "ops");
    let given = a_line(&h, &dir, "work", "notes") + &clear;
    let out = unset(&h, &dir)
        .args(["wiki", "lines", "save"])
        .write_stdin(given)
        .output()
        .unwrap();
    let said = json(&out.stdout);
    assert_eq!((out.status.code(), &said["saved"]), (Some(3), &json!(1)));
    assert_eq!(said["profile_from"], "wiki ops");
    assert_eq!(said["refused"].as_array().unwrap().len(), 1);
    assert_eq!(
        said["refused"][0]["why"],
        "wiki notes is in the profiles default and work: roj --profile default wiki lines save or roj --profile work wiki lines save"
    );
}

/// Lines for wikis of two profiles go each to its own, and the answer names both.
#[test]
fn search_lines_for_two_profiles_go_each_to_its_own() {
    let (h, dir, _) = home();
    also_in(&h, &dir, "home", "recipes");
    let given = a_line(&h, &dir, "work", "notes") + &a_line(&h, &dir, "home", "recipes");
    let save = |format: &str| {
        let mut cmd = unset(&h, &dir);
        cmd.args(["wiki", "lines", "save", "--format", format])
            .write_stdin(given.clone());
        String::from_utf8(cmd.output().unwrap().stdout).unwrap()
    };
    let said = json(save("json").as_bytes());
    assert_eq!(
        (&said["saved"], &said["profile"]),
        (&json!(2), &Value::Null)
    );
    assert_eq!(
        said["profiles"],
        json!([
            {"profile": "work", "profile_from": "wiki notes"},
            {"profile": "home", "profile_from": "wiki recipes"}
        ])
    );
    let text = save("agent");
    assert!(
        text.starts_with(
            "profile: work (from wiki notes)\nprofile: home (from wiki recipes)\nsaved: 2"
        ),
        "{text}"
    );
    for file in ["work/notes.lines", "home/recipes.lines"] {
        let lines = std::fs::read_to_string(h.data().join("wiki").join(file)).unwrap();
        assert_eq!(lines.lines().count(), 1, "{file}");
    }
}

#[test]
fn a_wiki_that_no_profile_has_gets_a_hint_that_fits_and_names_no_other_wiki() {
    let (h, dir, _) = home();
    let ask = |args: &[&str]| {
        let (exit, said) = fails(unset(&h, &dir).args(args));
        assert_eq!((exit, &said["error"]["kind"]), (5, &json!("not-found")));
        assert_eq!(said["error"]["message"], "no profile has a wiki pst");
        said
    };
    for args in [
        &["wiki", "read", "pst:login.md"][..],
        &["wiki", "update", "pst"],
        &["wiki", "lines", "next", "pst"],
        &["wiki", "remove", "pst"],
    ] {
        let said = ask(args);
        assert_eq!(next_of(&said), "roj wiki list --profile work");
        assert!(!said.to_string().contains("notes"), "{said}");
        each_line_works(&h, &dir, &said);
    }
    ok_json(unset(&h, &dir).args(["wiki", "remove", "notes"]));
    assert_eq!(
        next_of(&ask(&["wiki", "update", "pst"])),
        "roj wiki add pst --space <KEY> --repo <address>"
    );
}

/// Source: the issue, "A project roj.toml that sets a profile ... should still win". So do the
/// option, the environment and the computer's own file, and the error says where the name is.
#[test]
fn a_profile_that_is_set_wins_and_the_error_names_the_one_that_has_it() {
    let (h, dir, _) = home();
    let run = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring"]))["run"].clone();
    let done = ["done", "--run", run.as_str().unwrap(), "--outcome", "done"];
    let refused = |cmd: &mut assert_cmd::Command, args: &[&str], what: &str| {
        let (exit, said) = fails(cmd.args(args));
        assert_eq!((exit, &said["error"]["kind"]), (5, &json!("not-found")));
        assert_eq!(
            said["error"]["message"],
            format!("profile personal has no {what}, work has one")
        );
        let line = format!("roj --profile work {}", args.join(" "));
        assert_eq!(next_of(&said), line);
    };
    let what = format!("run {}", run.as_str().unwrap());
    let every = |set: &dyn Fn() -> assert_cmd::Command| {
        let before = snapshot(&h.data());
        for args in by_name() {
            refused(&mut set(), &args, "wiki notes");
        }
        refused(&mut set(), &done, &what);
        assert_unchanged(&before, &snapshot(&h.data()));
    };
    every(&|| roj_in(&h, &dir, "personal"));
    every(&|| {
        let mut cmd = unset(&h, &dir);
        cmd.args(["--profile", "personal"]);
        cmd
    });
    write(&dir, "roj.toml", "version = 1\nprofile = \"personal\"\n");
    every(&|| unset(&h, &dir));
    std::fs::remove_file(dir.join("roj.toml")).unwrap();
    ok_json(h.roj().args(["setup", "--profile", "personal"]));
    every(&|| unset(&h, &dir));
}

/// Source: the person's answer to the plan's question: "Record it in the profile that planned
/// it". `only_work_takes` in `profiles` owns that a profile that is set still refuses.
#[test]
fn a_run_is_recorded_in_the_profile_that_planned_it_and_the_answer_says_so() {
    let h = Home::new();
    let (dir, id) = planned_at_work(&h);
    let from = json!(format!("run {id}"));
    let line = format!("profile: work (from run {id})");
    let lines = || journal_lines(&h.data().join("journal/work.jsonl"));

    // The tool's own output is the result, so the line about the profile stays out of it.
    let mut tool = unset(&h, &dir);
    let ran = tool
        .args(["run", "--run", &id, "probe", "0"])
        .output()
        .unwrap();
    assert!(ran.status.success());
    assert_eq!(ran.stdout, direct_probe(&["0"]).stdout);
    let said = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(said.lines().next(), Some(line.as_str()));
    assert_eq!(lines().len(), 1);

    let step = [
        "ledger", "step", &id, "1", "--state", "done", "--lookup", "miss",
    ];
    for (n, args) in [
        &step[..],
        &["load", "pack/systematic-debugging", "--run", &id],
        &["done", "--run", &id, "--outcome", "partial"],
    ]
    .iter()
    .enumerate()
    {
        let answer = ok_json(unset(&h, &dir).args(*args));
        let said = (&answer["profile"], &answer["profile_from"]);
        assert_eq!(said, (&json!("work"), &from), "{args:?}");
        assert_eq!(lines().len(), n + 2, "{args:?}");
    }
    assert!(!h.data().join("journal/default.jsonl").exists());
}

/// A run that no plan made has no ledger, so the journals say whose it is; so has a handoff.
#[test]
fn a_run_with_no_plan_is_found_in_the_journal_that_has_it() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let run = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring"]))["run"].clone();
    let run = run.as_str().unwrap();
    let more = ok_json(unset(&h, &dir).args(["load", "pack/writing-plans", "--run", run]));
    assert_eq!(more["profile"], "work");
    let ended = ok_json(unset(&h, &dir).args(["done", "--run", run, "--outcome", "done"]));
    assert_eq!(ended["profile_from"], format!("run {run}"));

    let handoff = begin(&h, &path_with_axi(&h), "move the services");
    let sent = ok_json(unset(&h, &dir).args(["handoff", "record", "--run", &handoff]));
    assert_eq!(
        (&sent["profile"], &sent["run"]),
        (&json!("work"), &json!(handoff))
    );
    assert!(!h.data().join("journal/default.jsonl").exists());

    // An older Roj could copy a run's line to another journal.
    let journal = h.data().join("journal");
    let copied = std::fs::read_to_string(journal.join("work.jsonl")).unwrap();
    let copied = copied.replace("\"profile\":\"work\"", "\"profile\":\"home\"");
    std::fs::write(journal.join("home.jsonl"), copied).unwrap();
    let before = snapshot(&h.data());
    let note = "it's the export; not the login";
    let done = ["done", "--run", run, "--outcome", "done", "--note", note];
    let (exit, said) = fails(unset(&h, &dir).args(done));
    assert_eq!((exit, &said["error"]["kind"]), (4, &json!("conflict")));
    assert_eq!(
        said["error"]["message"],
        format!("run {run} is in the profiles home and work")
    );
    assert_unchanged(&before, &snapshot(&h.data()));
    each_line_works(&h, &dir, &said);
    for profile in ["home", "work"] {
        let lines = journal_lines(&journal.join(format!("{profile}.jsonl")));
        assert_eq!(lines.last().unwrap()["note"], note);
    }
}

/// Source: the review of this change: `roj run` goes on with a run that another computer began
/// in a synced journal, as it did before, and looking for it writes nothing.
#[test]
fn a_run_that_another_computer_began_is_found_for_a_tool() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    ok_json(roj_probe(&h).args(["tool", "add", "probe", "--use", "search the wiki"]));
    let run = ok_json(roj_in(&h, &dir, "work").args(["load", "pack/refactoring"]))["run"].clone();
    let run = run.as_str().unwrap();
    let clone = h.data().join("sync/work/journal");
    std::fs::create_dir_all(&clone).unwrap();
    let local = h.data().join("journal/work.jsonl");
    std::fs::rename(&local, clone.join("another-computer.jsonl")).unwrap();
    append_machine_config(
        &h,
        "[profiles.work]\nmemory = \"sync\"\nremote = \"https://git.example.com/memory.git\"\n",
    );
    let before = snapshot(&h.data());
    let done = ["done", "--run", run, "--outcome", "done"];
    assert_eq!(fails(unset(&h, &dir).args(done)).0, 5);
    assert_unchanged(&before, &snapshot(&h.data()));

    // First with no name for this computer yet, then with the one the first call made.
    for _ in 0..2 {
        let mut tool = unset(&h, &dir);
        let ran = tool
            .args(["run", "--run", run, "probe", "0"])
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{said}");
        let line = format!("profile: work (from run {run})");
        assert_eq!(said.lines().next(), Some(line.as_str()));
    }
}

/// Looking for a run writes nothing, not even the name of this computer that a synced journal
/// needs, and a run that nobody has gets a hint for the command that asked.
#[test]
fn a_run_that_no_profile_has_changes_nothing_and_gets_a_hint_that_fits() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    append_machine_config(
        &h,
        "[profiles.work]\nmemory = \"sync\"\nremote = \"https://git.example.com/memory.git\"\n",
    );
    // Beside the synced journal, a local one; its lock is gone, so a search that locks shows.
    ok_json(roj_in(&h, &dir, "home").args(["load", "pack/refactoring"]));
    std::fs::remove_dir_all(h.data().join("locks")).unwrap();
    let asked = [
        (
            &["done", "--run", "k7m2", "--outcome", "done"][..],
            "roj history --all shows the runs of every profile",
        ),
        (
            &["load", "pack/refactoring", "--run", "k7m2"],
            "roj load <skill> starts a run and prints its id",
        ),
        (
            &["handoff", "record", "--run", "k7m2"],
            "roj handoff begin writes the line before the words are sent",
        ),
        (
            &["run", "--run", "k7m2", "probe", "0"],
            "roj load <skill> starts a run and prints its id",
        ),
    ];
    for computer_has_a_name in [false, true] {
        if computer_has_a_name {
            write(&h.data(), "machine-id", "this-computer\n");
        }
        let before = snapshot(&h.data());
        for (args, next) in asked {
            let (exit, said) = fails(unset(&h, &dir).args(args));
            assert_eq!((exit, &said["error"]["kind"]), (5, &json!("not-found")));
            assert_eq!(
                said["error"]["message"],
                "no profile has a run k7m2 on this machine"
            );
            assert_eq!(next_of(&said), next);
            assert_unchanged(&before, &snapshot(&h.data()));
        }
    }
    ok_json(unset(&h, &dir).args(["history", "--all"]));
}

/// Source: the issue, "Output: always print the profile used".
#[test]
fn every_answer_about_a_ledger_names_its_profile() {
    let h = Home::new();
    let (dir, id) = planned_at_work(&h);
    let answer = |args: &[&str], format: &str| {
        let mut cmd = unset(&h, &dir);
        cmd.arg("ledger").args(args).args(["--format", format]);
        String::from_utf8(cmd.output().unwrap().stdout).unwrap()
    };
    for args in [["show", &id], ["page", &id]] {
        assert!(answer(&args, "agent").contains("profile: work"), "{args:?}");
        let text = answer(&args, "text");
        let named = |l: &str| l.trim_start().starts_with("Profile") && l.ends_with("work");
        assert!(text.lines().any(named), "{args:?}: {text}");
    }
    for args in [
        &["show", &id][..],
        &["page", &id],
        &["step", &id, "1", "--state", "skipped"],
        &["step", &id, "2", "--state", "skipped"],
        &["state", &id, "--to", "checking"],
    ] {
        let said = json(answer(args, "json").as_bytes());
        assert_eq!(said["profile"], "work", "{said}");
    }
}
