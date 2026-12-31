//! Intent: `roj init` sets a computer up in one run, the way the one-line install needs it
//! (the captain's ask: "I want installation in one go"): the starter pack, the skill and crew
//! files for the hosts found exactly as `roj setup` writes them, doctor, and one summary that
//! ends with what only the person can do. It is safe to repeat, refreshes Roj's own skill files
//! and never replaces a file Roj did not write. A collection that cannot be fetched does not
//! stop the rest and makes the exit code 1, as for `roj starter`.
//! Layer: end to end, because the files in a scratch HOME and the exit code are what the
//! install line leaves behind. The pack's commits exist only upstream, so here every collection
//! is unreachable (an empty local GitHub); the one trust question is tested in the core.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::fmt::Write as _;
use std::process::Output;

const MARKER: &str = "<!-- written by roj setup -->";

/// `roj init` against a GitHub with nothing on it, with Claude Code found on the machine.
fn init(h: &Home, args: &[&str]) -> Output {
    let gh = h.dir.path().join("github");
    std::fs::create_dir_all(&gh).unwrap();
    std::fs::create_dir_all(h.dir.path().join(".claude")).unwrap();
    h.roj_github(&gh).arg("init").args(args).output().unwrap()
}

/// The starter pack already registered, so no collection is fetched and the exit code shows
/// only what setup and doctor found. Fixture: the sources of the pack, whole.
fn pack_registered(h: &Home) {
    let sources = [
        ("superpowers", "obra/superpowers"),
        ("matt", "mattpocock/skills"),
        ("addy", "addyosmani/agent-skills"),
        ("ponytail", "DietrichGebert/ponytail"),
        ("anthropic", "anthropics/skills"),
        ("kun", "kunchenguid/kun"),
        ("roj", "rojcarranza/skills"),
    ];
    let mut toml = String::from("version = 1\n");
    for (name, repo) in sources {
        writeln!(
            toml,
            "\n[[source]]\nname = \"{name}\"\nrepo = \"{repo}\"\nskills = [\"*\"]"
        )
        .unwrap();
    }
    write(&h.config(), "roj.toml", &toml);
}

fn read(h: &Home, rel: &str) -> String {
    std::fs::read_to_string(h.dir.path().join(rel)).unwrap()
}

/// Source: the brief, "in one run it registers the starter pack, writes the /roj skill and
/// crew file for the hosts found exactly as roj setup does, runs doctor, and prints one
/// summary"; "a collection that fails to fetch does not stop setup or doctor; the exit code is
/// then 1". And issue #301: the skills the jobs miss come with the collections left out, so the
/// summary gives the person that one command and not doctor's as well.
#[test]
fn an_unreachable_collection_does_not_stop_setup_or_doctor_and_the_exit_code_is_1() {
    let h = Home::new();
    let out = init(&h, &["--yes"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let v = json(&out.stdout);
    assert_eq!(v["starter"]["registered"], 0);
    let rows = v["starter"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().all(|r| r["failed"].is_string()), "{v}");
    assert_eq!(v["setup"]["hosts"][0]["host"], "claude-code");
    assert!(read(&h, ".claude/skills/roj/SKILL.md").contains(MARKER));
    assert!(read(&h, ".claude/agents/roj-crew.md").contains(MARKER));
    assert!(v["doctor"]["git"].is_string(), "doctor ran: {v}");
    assert_eq!(v["next"], "roj starter --yes");
    assert_eq!(v["doctor"]["missing"].as_array().unwrap().len(), 11, "{v}");
    let left = v["left_for_you"].to_string();
    assert!(!left.contains("doctor found"), "{left}");
}

/// Source: the brief, "prints one summary ending with what only the person can do (the Claude
/// Duet steps, named once, pointing at docs/usage.md)".
#[test]
fn the_summary_ends_with_the_claude_duet_step_once() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join("github")).unwrap();
    let out = h
        .roj_github(&h.dir.path().join("github"))
        .env("ROJ_FORMAT", "text")
        .args(["init", "--yes"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let steps: Vec<&str> = text
        .lines()
        .skip_while(|l| !l.starts_with("left for you"))
        .skip(1)
        .collect();
    assert!(
        steps[0].contains("Claude Duet") && steps[0].contains("docs/usage.md"),
        "{text}"
    );
    assert_eq!(text.matches("Claude Duet").count(), 1, "{text}");
}

/// Source: the brief, "Safe to repeat; after an update it refreshes Roj's own skill files."
#[test]
fn running_init_again_changes_no_file_and_an_older_skill_of_roj_is_refreshed() {
    let h = Home::new();
    init(&h, &["--yes"]);
    let skill = ".claude/skills/roj/SKILL.md";
    let fresh = read(&h, skill);
    let before = snapshot(&h.dir.path().join(".claude"));
    let again = json(&init(&h, &["--yes"]).stdout);
    assert_eq!(again["setup"]["hosts"][0]["written"], "unchanged");
    assert_unchanged(&before, &snapshot(&h.dir.path().join(".claude")));

    write(
        h.dir.path(),
        skill,
        &format!("---\nname: roj\n---\nan older Roj\n{MARKER}\n"),
    );
    let refreshed = json(&init(&h, &["--yes"]).stdout);
    assert_eq!(refreshed["setup"]["hosts"][0]["written"], "replaced");
    assert_eq!(read(&h, skill), fresh);
}

/// Source: the brief, "never replacing a file Roj did not write"; the pack and doctor still run.
#[test]
fn a_skill_file_roj_did_not_write_is_kept_and_the_rest_of_init_still_runs() {
    let h = Home::new();
    write(
        h.dir.path(),
        ".claude/skills/roj/SKILL.md",
        "my own roj skill\n",
    );
    let out = init(&h, &["--yes"]);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out.stdout);
    assert!(
        v["setup_problem"]
            .as_str()
            .unwrap()
            .contains("exists and Roj did not write it"),
        "{v}"
    );
    assert_eq!(
        read(&h, ".claude/skills/roj/SKILL.md"),
        "my own roj skill\n"
    );
    assert_eq!(v["starter"]["rows"].as_array().unwrap().len(), 7);
    assert!(v["doctor"]["git"].is_string());
}

/// Source: the brief, "the exit code is then 1" only for a collection; a run with the pack in
/// place and nothing wrong ends 0, and a refused host file alone makes it 1.
#[test]
fn with_the_pack_in_place_init_ends_0_and_a_refused_host_file_alone_makes_it_1() {
    let h = Home::new();
    pack_registered(&h);
    let out = init(&h, &["--yes"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v = json(&out.stdout);
    assert_eq!(v["starter"]["registered"], 0);
    assert_eq!(v["setup_problem"], serde_json::Value::Null);

    let h = Home::new();
    pack_registered(&h);
    write(
        h.dir.path(),
        ".claude/skills/roj/SKILL.md",
        "my own roj skill\n",
    );
    let out = init(&h, &["--yes"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let v = json(&out.stdout);
    assert!(v["setup_problem"].is_string(), "{v}");
    let steps = v["left_for_you"].as_array().unwrap();
    assert!(
        steps
            .iter()
            .any(|s| s.as_str().unwrap().contains("run roj init again")),
        "{steps:?}"
    );
}

/// Source: the brief lists no Duet flag for init; Duet reads no folder, so it is left to the
/// person's step and a request for it changes nothing.
#[test]
fn asking_init_for_claude_duet_is_refused_with_nothing_changed() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join("github")).unwrap();
    let before = snapshot(h.dir.path());
    let (code, err) = fails(h.roj().args(["init", "--hosts", "claude-duet"]));
    assert_eq!(code, 2);
    assert_eq!(
        err["error"]["next"],
        "roj setup --hosts claude-duet --dir <folder>"
    );
    assert_unchanged(&before, &snapshot(h.dir.path()));
}

/// Source: the brief, `--memory local|sync|project` and `--remote <repo>`: a bad combination
/// is refused before the pack is fetched or a file is written.
#[test]
fn a_syncing_profile_without_its_repository_is_refused_before_anything_changes() {
    let h = Home::new();
    std::fs::create_dir_all(h.dir.path().join(".claude")).unwrap();
    let before = snapshot(h.dir.path());
    let (code, _) = fails(h.roj().args(["init", "--memory", "sync"]));
    assert_eq!(code, 2);
    assert_unchanged(&before, &snapshot(h.dir.path()));
}

/// Source: the brief, "--start-line", and ADR-0059: the optional sentence goes into the person's
/// own instructions only when asked.
#[test]
fn the_start_line_is_written_only_when_asked() {
    let h = Home::new();
    init(&h, &["--yes"]);
    assert!(!h.dir.path().join(".claude/rules/roj.md").exists());
    init(&h, &["--yes", "--start-line"]);
    assert!(read(&h, ".claude/rules/roj.md").contains("run /roj first"));
}
