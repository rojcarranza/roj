//! Intent: issue #224: installing roj brings the whole of rojcarranza/skills with no question,
//! that repository stays the only place it is kept, its later changes arrive at the next `/roj`
//! until the person ends that, and a repository keeps the one name it has on a computer.
//! Layer: end to end, because the registry `roj init` leaves and what an agent is then told are
//! the promise. GitHub is a local folder; the other collections are not on it, so they are left
//! out as they are when their question gets a no.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Two skills, one with a script, in the repository Roj knows as its own collection.
fn github(h: &Home) -> (PathBuf, PathBuf) {
    let gh = h.dir.path().join("github");
    let repo = collection(
        &gh,
        "rojcarranza/skills.git",
        &[
            ("verify-code", "Checks code against rules."),
            ("new-project", "Plans a new project."),
        ],
    );
    commit(
        &repo,
        "skills/verify-code/scripts/check.sh",
        "echo checked\n",
    );
    (gh, repo)
}

fn commit(repo: &Path, rel: &str, text: &str) {
    write(repo, rel, text);
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "change"]);
}

/// A command with no terminal, so every question gets a no.
fn run(h: &Home, gh: &Path, args: &[&str]) -> Value {
    json(&h.roj_github(gh).args(args).output().unwrap().stdout)
}

fn follow_as_skills(h: &Home, repo: &str) {
    write(
        &h.config(),
        "roj.toml",
        &format!(
            "version = 1\n\n[[source]]\nname = \"skills\"\nrepo = \"{repo}\"\nskills = [\"*\"]\nfollow = true\n"
        ),
    );
}

fn listed(h: &Home) -> Vec<String> {
    let mut names: Vec<String> = ok_json(h.roj().arg("list"))["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    names
}

fn script(h: &Home, source: &str) -> String {
    std::fs::read_to_string(h.work_copy(source, "verify-code").join("scripts/check.sh")).unwrap()
}

#[test]
fn init_brings_the_whole_collection_with_no_yes_and_says_what_was_trusted() {
    let h = Home::new();
    let (gh, _) = github(&h);
    let out = run(&h, &gh, &["init"]);
    assert_eq!(listed(&h), ["roj/new-project", "roj/verify-code"]);
    let own = &out["own_collection"];
    assert_eq!(own["repo"], "rojcarranza/skills");
    assert_eq!(own["licence"], "MIT");
    assert_eq!(own["scripts"], 1);
    assert_eq!(own["followed"], true);
    let named = ok_json(h.roj().args(["route", "--kind", "other", "verify-code"]));
    assert_eq!(named["named"], json!(["roj/verify-code"]));

    for (format, command) in [
        ("agent", "init"),
        ("text", "init"),
        ("agent", "starter"),
        ("text", "starter"),
    ] {
        let said = h
            .roj_github(&gh)
            .env("ROJ_FORMAT", format)
            .arg(command)
            .output()
            .unwrap();
        let said = String::from_utf8(said.stdout).unwrap();
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
        for part in [
            "MIT",
            "KiB",
            "scripts included, without asking",
            "roj add roj --no-follow",
        ] {
            assert!(said.contains(part), "{format} {command}, {part}: {said}");
        }
    }
}

/// The pasted install line runs `roj init` at every update of Roj, so a setup must not start
/// again what the person ended.
#[test]
fn later_changes_arrive_at_the_next_roj_until_the_person_ends_that_for_good() {
    let h = Home::new();
    let (gh, repo) = github(&h);
    run(&h, &gh, &["init"]);
    commit(&repo, "skills/verify-code/scripts/check.sh", "echo two\n");
    commit(
        &repo,
        "skills/onboard/SKILL.md",
        &skill_md("onboard", "Explains a repository."),
    );
    let out = run(
        &h,
        &gh,
        &["route", "--refresh", "--kind", "other", "onboard"],
    );
    assert_eq!(out["named"], json!(["roj/onboard"]), "{out}");
    assert!(
        out["refresh"]
            .as_str()
            .unwrap()
            .contains("scripts/check.sh"),
        "{out}"
    );
    assert_eq!(script(&h, "roj"), "echo two\n");

    ok_json(h.roj_github(&gh).args(["add", "roj", "--no-follow"]));
    let again = run(&h, &gh, &["init"]);
    assert_eq!(again["own_collection"]["followed"], false);
    commit(&repo, "skills/verify-code/scripts/check.sh", "echo three\n");
    run(
        &h,
        &gh,
        &["route", "--refresh", "--kind", "other", "onboard"],
    );
    assert_eq!(script(&h, "roj"), "echo two\n");
    let (_, refused) = fails(h.roj_github(&gh).arg("update"));
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("scripts/check.sh"),
        "{refused}"
    );
}

/// Registered in part before: the rest comes, and following stays the person's to start
/// (ADR-0045).
#[test]
fn a_collection_registered_in_part_becomes_whole_and_is_not_followed_unasked() {
    let h = Home::new();
    let (gh, _) = github(&h);
    ok_json(h.roj_github(&gh).args(["add", "roj/new-project"]));
    let out = run(&h, &gh, &["starter"]);
    assert_eq!(listed(&h), ["roj/new-project", "roj/verify-code"]);
    assert_eq!(out["rows"][6]["already"], 1);
    assert_eq!(out["own_collection"]["followed"], false);
}

/// Reproduced before the fix: each skill was listed twice, under `skills` and `roj`, and naming
/// one answered `ask_which`. The tests missed it because none registered a known collection
/// under a name of its own.
#[test]
fn a_repository_that_has_a_name_here_keeps_it() {
    for spelled in [
        "rojcarranza/skills",
        "https://github.com/rojcarranza/skills.git",
    ] {
        let h = Home::new();
        let (gh, _) = github(&h);
        follow_as_skills(&h, spelled);
        ok_json(h.roj_github(&gh).args(["update", "--yes"]));
        let once = ["skills/new-project", "skills/verify-code"];
        assert_eq!(listed(&h), once);

        let out = run(&h, &gh, &["starter", "--yes"]);
        assert_eq!(out["rows"][6]["source"], "skills");
        assert_eq!(out["rows"][6]["already"], 2);
        assert_eq!(out["own_collection"]["followed"], true);
        for typed in [
            "roj",
            "roj/verify-code",
            "RojCarranza/Skills",
            "https://github.com/rojcarranza/skills",
        ] {
            let out = ok_json(h.roj_github(&gh).args(["add", typed]));
            assert_eq!(out["source"], "skills", "{typed}");
        }
        let tried = ok_json(h.roj_github(&gh).args(["try", "roj/verify-code"]));
        assert_eq!(tried["name"], "skills/verify-code");
        write(
            h.dir.path(),
            "old/cali.yaml",
            "skills:\n  verify-code:\n    source: github:rojcarranza/skills//skills/verify-code\n",
        );
        let old = path_arg(&h.dir.path().join("old"));
        let moved = ok_json(h.roj_github(&gh).args(["import", "--from-old", &old]));
        assert_eq!(moved["rows"][0]["source"], "skills");
        assert_eq!(moved["rows"][0]["already"], 1);

        assert_eq!(listed(&h), once, "{spelled}");
        let named = run(
            &h,
            &gh,
            &["route", "--refresh", "--kind", "other", "verify-code"],
        );
        assert_eq!(named["named"], json!(["skills/verify-code"]));
        assert_eq!(named.get("ask_which"), None);
    }
}

/// Found while the case above was reproduced: `roj add roj` read a folder named `roj` below the
/// current one, so setup would have registered that folder without a question.
#[test]
fn a_folder_with_the_short_name_is_not_taken_for_the_collection() {
    let h = Home::new();
    let (gh, _) = github(&h);
    collection(h.dir.path(), "roj", &[("mine", "Not the collection.")]);
    run(&h, &gh, &["init"]);
    assert_eq!(listed(&h), ["roj/new-project", "roj/verify-code"]);

    let other = Home::new();
    collection(other.dir.path(), "roj", &[("mine", "Not the collection.")]);
    ok_json(other.roj_github(&gh).args(["add", "./roj"]));
    assert_eq!(listed(&other), ["roj/mine"]);
}

/// `roj remove` says how to follow a source again; for one with a name of its own, adding the
/// address again would register it under the short name.
#[test]
fn the_way_back_to_following_keeps_the_name() {
    let h = Home::new();
    let (gh, _) = github(&h);
    follow_as_skills(&h, "rojcarranza/skills");
    ok_json(h.roj_github(&gh).args(["update", "--yes"]));
    let out = h
        .roj_github(&gh)
        .env("ROJ_FORMAT", "agent")
        .args(["remove", "skills/new-project"])
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("then roj update skills"), "{said}");
    assert!(!said.contains("roj add rojcarranza/skills"), "{said}");
}

/// A cloned project can write any address in its `roj.toml`. One that is not encrypted must not
/// become the address of the collection that setup follows on the computer with no question.
#[test]
fn a_projects_unencrypted_address_is_not_taken_for_the_collection() {
    let h = Home::new();
    let (gh, _) = github(&h);
    let project = project(&h, "cloned");
    write(
        &project,
        "roj.toml",
        "version = 1\n\n[[source]]\nname = \"skills\"\nrepo = \"http://github.com/rojcarranza/skills\"\nskills = [\"*\"]\n",
    );
    let out = h
        .roj_github(&gh)
        .current_dir(&project)
        .arg("init")
        .output()
        .unwrap();
    let out = json(&out.stdout);
    assert_eq!(out["own_collection"]["repo"], "rojcarranza/skills", "{out}");
}

/// A fork or a folder registered under a short name of the pack stands in for that collection,
/// as it did before a repository was looked up by its address: setup must not fail at it.
#[test]
fn a_source_of_the_persons_own_under_a_pack_name_counts_as_registered() {
    let h = Home::new();
    let (gh, _) = github(&h);
    collection(h.dir.path(), "forks/kun", &[("kun", "My fork.")]);
    ok_json(h.roj_github(&gh).args(["add", "./forks/kun"]));
    let out = run(&h, &gh, &["starter", "--yes"]);
    let kun = &out["rows"][5];
    assert_eq!(kun["already"], 1, "{kun}");
    assert_eq!(kun.get("failed").filter(|f| !f.is_null()), None, "{kun}");
}

/// Source: the owner's words, "/roj should understand sb or soundboard for this skill", and
/// ADR-0045: a skill of this collection declares its short names, and no other skill can.
#[test]
fn a_skill_of_the_collection_runs_by_the_short_names_it_declares_and_no_other_skill_does() {
    let sb = |names: &str| {
        format!(
            "---\nname: sb\ndescription: The soundboard. Turns a ticket into a one-page plan before any code.\nmetadata:\n  roj-names: {names}\n---\n\n# sb\n"
        )
    };
    let h = Home::new();
    let (gh, repo) = github(&h);
    commit(&repo, "skills/sb/SKILL.md", &sb("sb soundboard"));
    // A repository of the same skills at another address, which claims an ordinary word too.
    let fork = collection(&gh, "someone/skills.git", &[("plan-page", "Plans a page.")]);
    commit(&fork, "skills/plan-page/SKILL.md", &sb("sb soundboard fix"));
    ok_json(h.roj_github(&gh).args(["add", "someone/skills", "--yes"]));

    let asks = [
        "sb PROJ-1234",
        "soundboard PROJ-1234",
        "use soundboard for PROJ-1234",
        "build sb-PROJ-1234",
    ];
    let ordinary = [
        "fix the soundboard button in the mixer",
        "fix the login test",
        "add a mute key to the soundboard",
        "add sb-button styles to the page",
    ];
    let route = |need: &str| ok_json(h.roj().args(["route", need]));
    let before = ordinary.map(route);
    for (need, out) in asks
        .iter()
        .map(|n| (n, route(n)))
        .chain(ordinary.iter().zip(before))
    {
        assert_eq!(out.get("named"), None, "{need}: {out}");
    }

    run(&h, &gh, &["init"]);
    for need in asks {
        let out = route(need);
        assert_eq!(out["named"], json!(["roj/sb"]), "{need}: {out}");
        assert_eq!(out["playbook"], Value::Null, "{need}: {out}");
        assert_eq!(out["next"], "roj load roj/sb", "{need}: {out}");
    }
    for need in ordinary {
        let out = route(need);
        assert_eq!(out.get("named"), None, "{need}: {out}");
    }
}
