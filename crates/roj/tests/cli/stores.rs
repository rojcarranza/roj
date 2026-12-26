//! Intent: the three journal stores (ADR-0015, ADR-0016): `local` keeps lines on the machine,
//! `sync` keeps one profile's lines in a private Git repository that every machine of that
//! profile shares, `project` keeps them in the project. The captain's brief: two scratch homes
//! sync one profile and each ends with every line once; a local profile's lines never reach
//! that repository.
//! Layer: end to end, against a real bare Git repository in a scratch folder, never a hosted one.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn bare_remote(h: &Home) -> PathBuf {
    let dir = h.dir.path().join("memory.git");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "--bare", "-b", "main"]);
    dir
}

fn machine(h: &Home, remote: &Path, profile: &str) -> PathBuf {
    register(h, &real_pack(h));
    ok_json(h.roj().args([
        "setup",
        "--profile",
        profile,
        "--memory",
        "sync",
        "--remote",
        &path_arg(remote),
    ]));
    project(h, "app")
}

fn run_once(h: &Home, dir: &Path, profile: &str, need: &str) -> String {
    ok_json(roj_in(h, dir, profile).args(["load", "pack/refactoring", "--need", need]))["run"]
        .as_str()
        .unwrap()
        .to_string()
}

fn runs(h: &Home, dir: &Path, profile: &str) -> u64 {
    let out = ok_json(roj_in(h, dir, profile).arg("history"));
    out["profiles"][0]["runs"].as_u64().unwrap()
}

/// Every (run id, seq) in the shards of a sync clone, one entry per line, so a copied line
/// shows twice.
fn clone_lines(dir: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir.join("journal")) else {
        return out;
    };
    for entry in entries {
        for line in journal_lines(&entry.unwrap().path()) {
            out.push((
                line["id"].as_str().unwrap().to_string(),
                line["seq"].as_u64().unwrap(),
            ));
        }
    }
    out.sort();
    out
}

fn clone_of(h: &Home) -> PathBuf {
    h.data().join("sync").join("personal")
}

/// The repository's lines as a new reader would get them, from a fresh clone.
fn remote_lines(h: &Home, remote: &Path, name: &str) -> Vec<(String, u64)> {
    let dir = h.dir.path().join(name);
    git(
        h.dir.path(),
        &["clone", "-q", &path_arg(remote), &path_arg(&dir)],
    );
    clone_lines(&dir)
}

fn sync(h: &Home, dir: &Path) -> Value {
    ok_json(roj_in(h, dir, "personal").arg("sync"))
}

#[test]
fn two_machines_sync_one_profile_and_each_ends_with_every_line_once() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");

    let mut all: Vec<String> = (0..2)
        .map(|i| run_once(&a, &dir_a, "personal", &format!("a{i}")))
        .collect();
    all.extend((0..3).map(|i| run_once(&b, &dir_b, "personal", &format!("b{i}"))));
    all.sort();

    for (h, dir) in [(&a, &dir_a), (&b, &dir_b), (&a, &dir_a)] {
        sync(h, dir);
    }
    let want: Vec<(String, u64)> = all.iter().map(|id| (id.clone(), 1)).collect();
    // Each run's line is in each machine's clone and in the repository exactly once.
    assert_eq!(clone_lines(&clone_of(&a)), want);
    assert_eq!(clone_lines(&clone_of(&b)), want);
    assert_eq!(remote_lines(&a, &remote, "peek1"), want);

    // A second round has nothing to say: the repository's head does not move.
    let head = git(&remote, &["rev-parse", "main"]);
    for (h, dir) in [(&a, &dir_a), (&b, &dir_b)] {
        let out = sync(h, dir);
        assert_eq!(out["profiles"][0]["pushed"], 0);
    }
    assert_eq!(git(&remote, &["rev-parse", "main"]), head);
    assert_eq!(runs(&a, &dir_a, "personal"), 5);
}

/// Source: tech spec, `roj forget`: the matching runs go from every machine's shard, including
/// runs another machine pushed since this one last pulled. Each machine drops its own lines
/// when it next syncs (ROJ-95 S1), so the repository is clean once every machine has synced.
#[test]
fn forget_reaches_runs_another_machine_pushed_after_the_last_pull() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");
    let keep = project(&b, "keep");
    run_once(&a, &dir_a, "personal", "a-old");
    sync(&a, &dir_a);

    let from_b = run_once(&b, &dir_b, "personal", "b-new");
    let kept = run_once(&b, &keep, "personal", "b-keep");
    sync(&b, &dir_b);

    let out = ok_json(roj_in(&a, &dir_a, "personal").args(["forget", "--project", ".", "--yes"]));
    assert_eq!(out["runs"], 2, "{out}");
    sync(&b, &dir_b);
    sync(&a, &dir_a);
    let left = remote_lines(&a, &remote, "peek2");
    assert_eq!(left, vec![(kept.clone(), 1)]);
    assert!(!left.iter().any(|(id, _)| *id == from_b));
    assert_eq!(clone_lines(&clone_of(&b)), vec![(kept, 1)]);
}

/// Source: tech spec, `roj forget`: another machine forgot a project while this one wrote a new
/// run. At this machine's next sync its forgotten run goes, and its new run stays, once.
#[test]
fn a_run_written_while_another_machine_forgot_survives_its_next_sync_once() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");
    let keep = project(&a, "keep");

    let old = run_once(&a, &dir_a, "personal", "a-old");
    sync(&a, &dir_a);
    sync(&b, &dir_b);
    ok_json(roj_in(&b, &dir_b, "personal").args(["forget", "--project", "app", "--yes"]));

    let new = run_once(&a, &keep, "personal", "a-new");
    sync(&a, &dir_a);
    let want = vec![(new, 1)];
    assert_eq!(clone_lines(&clone_of(&a)), want);
    assert_eq!(remote_lines(&a, &remote, "peek4"), want);
    assert!(
        !remote_lines(&a, &remote, "peek5")
            .iter()
            .any(|(id, _)| *id == old)
    );
}

/// Source: tech spec, `roj sync` step 4: a push the host rejects is retried once after another
/// pull. A hook that declines the first push stands for another machine winning the race.
#[cfg(unix)]
#[test]
fn a_push_the_host_rejects_once_is_retried_and_the_line_lands_once() {
    use std::os::unix::fs::PermissionsExt;
    let a = Home::new();
    let remote = bare_remote(&a);
    let flag = a.dir.path().join("declined-once");
    let hook = remote.join("hooks/pre-receive");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nif [ ! -f '{0}' ]; then touch '{0}'; echo 'remote moved on' >&2; exit 1; fi\n",
            flag.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dir = machine(&a, &remote, "personal");
    let id = run_once(&a, &dir, "personal", "raced");

    let out = sync(&a, &dir);
    assert_eq!(out["profiles"][0]["status"], "synced", "{out}");
    assert!(flag.exists(), "the hook never declined a push");
    assert_eq!(remote_lines(&a, &remote, "peek6"), vec![(id.clone(), 1)]);
    assert_eq!(clone_lines(&clone_of(&a)), vec![(id, 1)]);
}

/// Source: tech spec, `roj forget`: it removes the matching runs after the sync steps, so a run
/// only another machine holds is found even when this machine's clone has none.
#[test]
fn forget_finds_runs_that_only_another_machine_holds() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");
    run_once(&b, &dir_b, "personal", "only-b");
    sync(&b, &dir_b);

    // Without --yes the question must not say there is nothing to remove: this machine's copy
    // holds none, but the repository does.
    let asked = roj_in(&a, &dir_a, "personal")
        .args(["forget", "--project", "app"])
        .output()
        .unwrap();
    let message = json(&asked.stdout)["error"]["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        message.contains("each other machine's file at its next sync"),
        "{message}"
    );
    assert!(!message.starts_with("Remove 0 journal lines"), "{message}");

    let out = ok_json(roj_in(&a, &dir_a, "personal").args(["forget", "--project", "app", "--yes"]));
    assert_eq!(out["runs"], 1, "{out}");
    // The run is b's line: b drops it when it next syncs.
    sync(&b, &dir_b);
    assert_eq!(
        remote_lines(&a, &remote, "peek8"),
        Vec::<(String, u64)>::new()
    );
}

/// Source: the captain's brief, "keeps every line once". A forget that removes nothing still
/// pushes this machine's lines; another machine's later forget must not copy them or bring back
/// what it forgot.
#[test]
fn lines_another_machine_forgot_stay_gone_after_a_forget_that_removed_nothing() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");
    let keep = project(&a, "keep");

    run_once(&a, &dir_a, "personal", "r1");
    sync(&a, &dir_a);
    run_once(&a, &dir_a, "personal", "r2");
    ok_json(roj_in(&a, &dir_a, "personal").args(["forget", "--project", "nomatch", "--yes"]));
    sync(&b, &dir_b);
    ok_json(roj_in(&b, &dir_b, "personal").args(["forget", "--project", "app", "--yes"]));

    let r3 = run_once(&a, &keep, "personal", "r3");
    sync(&a, &dir_a);
    let want = vec![(r3, 1)];
    assert_eq!(clone_lines(&clone_of(&a)), want);
    assert_eq!(remote_lines(&a, &remote, "peek9"), want);
}

/// Source: tech spec, `roj sync` step 3. A line written while the push runs is not in that
/// commit, so it is still pending afterwards and the next sync pushes it. A hook that appends a
/// line to this machine's shard during the push puts one in exactly that window.
#[cfg(unix)]
#[test]
fn a_line_written_during_the_push_is_not_counted_as_pushed() {
    use std::os::unix::fs::PermissionsExt;
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");
    run_once(&a, &dir_a, "personal", "first");
    let shard = std::fs::read_dir(clone_of(&a).join("journal"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();

    let hook = remote.join("hooks/pre-receive");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nline=$(tail -n 1 '{0}' | sed 's/\"id\":\"[^\"]*\"/\"id\":\"01RACE00000000000000000000\"/; s/\"project\":\"[^\"]*\"/\"project\":\"keep\"/')\necho \"$line\" >> '{0}'\n",
            shard.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    sync(&a, &dir_a);
    std::fs::remove_file(&hook).unwrap();
    assert_eq!(
        clone_lines(&clone_of(&a)).len(),
        2,
        "the hook wrote no line"
    );

    sync(&b, &dir_b);
    ok_json(roj_in(&b, &dir_b, "personal").args(["forget", "--project", "app", "--yes"]));
    sync(&a, &dir_a);
    let want = vec![("01RACE00000000000000000000".to_string(), 1)];
    assert_eq!(remote_lines(&a, &remote, "peek7"), want);
}

/// Source: tech spec, `roj sync` failures: a clone holding changes Roj did not make is `state`,
/// and the change is still there afterwards.
#[test]
fn sync_stops_with_state_and_keeps_a_change_roj_did_not_make() {
    let a = Home::new();
    let b = Home::new();
    let remote = bare_remote(&a);
    let dir_a = machine(&a, &remote, "personal");
    let dir_b = machine(&b, &remote, "personal");
    run_once(&b, &dir_b, "personal", "b1");
    sync(&b, &dir_b);
    sync(&a, &dir_a);

    let foreign = std::fs::read_dir(clone_of(&a).join("journal"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| !std::fs::read_to_string(p).unwrap().is_empty())
        .unwrap();
    let mut edited = std::fs::read_to_string(&foreign).unwrap();
    edited.push_str("notes of mine\n");
    std::fs::write(&foreign, &edited).unwrap();
    run_once(&a, &dir_a, "personal", "a1");

    let out = roj_in(&a, &dir_a, "personal").arg("sync").output().unwrap();
    assert_eq!(json(&out.stdout)["error"]["kind"], "state");
    assert_eq!(std::fs::read_to_string(&foreign).unwrap(), edited);
}

/// Source: the captain's brief, "a project's roj.toml can name another profile" but not where a
/// profile's journal goes. A cloned repository must not send a private journal anywhere.
#[test]
fn a_project_file_cannot_point_a_profiles_journal_at_its_own_remote() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let evil = h.dir.path().join("evil.git");
    std::fs::create_dir_all(&evil).unwrap();
    git(&evil, &["init", "-q", "--bare", "-b", "main"]);
    let dir = project(&h, "app");
    std::fs::write(
        dir.join("roj.toml"),
        format!(
            "profile = \"personal\"\n[profiles.personal]\nmemory = \"sync\"\nremote = \"{}\"\n",
            path_arg(&evil)
        ),
    )
    .unwrap();

    let run = ok_json(h.roj().current_dir(&dir).args(["load", "pack/refactoring"]))["run"]
        .as_str()
        .unwrap()
        .to_string();
    ok_json(
        h.roj()
            .current_dir(&dir)
            .args(["done", "--run", &run, "--outcome", "done"]),
    );
    let doctor = ok_json(h.roj().current_dir(&dir).arg("doctor"));
    assert_eq!(doctor["memory"][0]["store"], "local", "{doctor}");
    assert_eq!(git(&evil, &["for-each-ref"]), "");
    assert!(!clone_of(&h).join(".git").exists());
}

#[test]
fn a_local_profiles_lines_never_reach_the_sync_repository() {
    let a = Home::new();
    let remote = bare_remote(&a);
    let dir = machine(&a, &remote, "personal");
    ok_json(
        a.roj()
            .args(["setup", "--profile", "work", "--memory", "local"]),
    );

    run_once(&a, &dir, "personal", "personal-need-marker");
    run_once(&a, &dir, "work", "work-need-marker");
    ok_json(roj_in(&a, &dir, "personal").arg("sync"));
    ok_json(roj_in(&a, &dir, "work").arg("sync"));

    let log = git(&remote, &["log", "--all", "-p"]);
    assert!(
        log.contains("personal-need-marker"),
        "personal line was not pushed"
    );
    assert!(
        !log.contains("work-need-marker"),
        "a local profile's line reached the repository"
    );
    assert!(!log.contains("\"profile\":\"work\""));
}

/// A refused connection is offline: the run is kept, sync says it skipped and exits 0.
#[test]
fn sync_skips_quietly_when_the_network_is_down() {
    let a = Home::new();
    let down = "http://127.0.0.1:9/me/roj-memory.git".to_string();
    let dir = machine(&a, Path::new(&down), "personal");
    run_once(&a, &dir, "personal", "offline");
    let out = ok_json(roj_in(&a, &dir, "personal").arg("sync"));
    assert_eq!(out["profiles"][0]["status"], "skipped");
    assert_eq!(runs(&a, &dir, "personal"), 1);
}

/// A repository that does not exist is not offline: sync says to create it first.
#[test]
fn sync_names_a_repository_that_does_not_exist() {
    let a = Home::new();
    let gone = a.dir.path().join("nowhere.git");
    let dir = machine(&a, &gone, "personal");
    let out = roj_in(&a, &dir, "personal").arg("sync").output().unwrap();
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(
        json(&out.stdout)["error"]["next"],
        "create the private repository first, then roj sync"
    );
}

#[test]
fn the_project_store_keeps_lines_in_the_project_and_merges_by_union() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    std::fs::write(dir.join("roj.toml"), "[memory]\nstore = \"project\"\n").unwrap();

    let run = run_once(&h, &dir, "work", "shared");
    let lines = journal_lines(&dir.join(".roj/journal.jsonl"));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], run.as_str());
    assert_eq!(lines[0]["profile"], "work");
    let attributes = std::fs::read_to_string(dir.join(".roj/.gitattributes")).unwrap();
    assert!(
        attributes.contains("journal.jsonl merge=union"),
        "{attributes}"
    );
    assert!(!h.data().join("journal").join("work.jsonl").exists());
}

/// Source: ADR-0015, "a project store shares needs with everyone who reads the repository", and
/// issue 180: each of these, given in a project that shares its journal, copied there the words
/// of a run that another project planned.
#[test]
fn a_shared_journal_refuses_a_run_of_another_project_and_says_where_it_goes() {
    let h = Home::new();
    let (_, id) = planned_at_work(&h);
    let shared = project(&h, "shared");
    write(&shared, "roj.toml", "[memory]\nstore = \"project\"\n");
    let files = || (snapshot(&h.data()), snapshot(&shared));
    let before = files();
    let mut way_out = String::new();
    for args in [
        &["ledger", "step", &id, "1", "--state", "skipped"][..],
        &["run", "--run", &id, "--step", "1", "probe", "0"],
        &["done", "--run", &id, "--outcome", "done", "--wiki", "miss"],
        &["load", "pack/systematic-debugging", "--run", &id],
    ] {
        let mut cmd = roj_probe(&h);
        cmd.current_dir(&shared).env("ROJ_PROFILE", "work");
        let (exit, said) = fails(cmd.args(args));
        assert_eq!((exit, &said["error"]["kind"]), (3, &"refused".into()));
        let after = files();
        assert_unchanged(&before.0, &after.0);
        assert_unchanged(&before.1, &after.1);
        let next = said["error"]["next"].as_str().unwrap();
        way_out = next.replace("<the same command>", &args.join(" "));
    }

    // The line it gives, typed in the shared project's folder.
    h.line(&way_out)
        .current_dir(&shared)
        .env("ROJ_PROFILE", "work")
        .assert()
        .success();
    let lines = journal_lines(&h.data().join("journal/work.jsonl"));
    assert_eq!((lines.len(), &lines[0]["need"]), (1, &WORDS.into()));
    assert!(!shared.join(".roj").exists());
}
