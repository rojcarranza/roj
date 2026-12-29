//! Intent: a person's own documentation, kept as Markdown files, is searched on their computer
//! when they bring a problem, and only one word about it is kept (ADR-0047; the request, "stores
//! about the content for my work confluence wiki"; the approved plan's part 1).
//! Layer: end to end, because each claim is about what the real program prints, reads and keeps.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

const NEED: &str = "Maven fails with java.lang.OutOfMemoryError: Java heap space";
/// The page of the fixture wiki that answers it, as a search names it.
const ANSWER: &str = "notes:errors/OutOfMemoryError.md";
/// Words of the fixture pages, by which a test knows their text when it sees it.
const WIKI_WORDS: [&str; 4] = [
    "PermGen",
    "MAVEN_OPTS",
    "multi-module",
    "OutOfMemoryError.md",
];

pub(super) const NOTHING: [&str; 0] = [];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/wiki")
        .join(name)
}

/// A copy of a fixture wiki, as the folder a person keeps.
pub(super) fn wiki_folder(h: &Home, fixture_name: &str) -> PathBuf {
    let from = fixture(fixture_name);
    let to = h.dir.path().join("docs").join(fixture_name);
    for (rel, bytes) in snapshot(&from) {
        if let Some(bytes) = bytes {
            write(&to, &rel, std::str::from_utf8(&bytes).unwrap());
        }
    }
    to
}

pub(super) fn add(h: &Home, dir: &Path, name: &str, folder: &Path) -> Value {
    ok_json(
        roj_in(h, dir, "work")
            .args(["wiki", "add", name, "--folder"])
            .arg(folder),
    )
}

/// A home with the usual skills, a project, and the Maven pages as the work profile's wiki.
pub(super) fn home() -> (Home, PathBuf, PathBuf) {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let folder = wiki_folder(&h, "maven");
    assert_eq!(add(&h, &dir, "notes", &folder)["pages"], 4);
    (h, dir, folder)
}

pub(super) fn run(h: &Home, dir: &Path, args: &[&str]) -> Value {
    ok_json(roj_in(h, dir, "work").args(args))
}

/// The files a search found, best first, without their section numbers.
pub(super) fn found(h: &Home, dir: &Path, need: &str) -> Vec<String> {
    let hits = run(h, dir, &["wiki", "search", need])["hits"].clone();
    let page = |hit: &Value| hit["page"].as_str().unwrap().to_string();
    hits.as_array()
        .unwrap()
        .iter()
        .map(|hit| page(hit).rsplit_once('#').unwrap().0.to_string())
        .collect()
}

/// Source: the approved plan, "prints five sections with title, heading, link, last change and
/// one fitting line" and "prints a page of up to about 1,000 tokens whole"; "Roj reads it and
/// never writes in it". The project is no place for a trace of the wiki either.
#[test]
fn a_page_is_found_and_read_whole_and_its_folder_stays_as_it_was() {
    let (h, dir, folder) = home();
    let front = "---\ntitle: Building behind a proxy\nlink: https://wiki.example.com/pages/42\nchanged: 2024-03-05\n---\n\nSet the proxy in settings.xml.\n";
    write(&folder, "proxy.md", front);
    let before = snapshot(&folder);
    let project = snapshot(&dir);
    let result = run(&h, &dir, &["wiki", "search", NEED]);
    let first = &result["hits"][0];
    assert_eq!(first["title"], "OutOfMemoryError");
    let page = first["page"].as_str().unwrap();
    assert!(page.starts_with(ANSWER), "{page}");
    assert!(
        first["line"].as_str().unwrap().contains("heap space"),
        "{first}"
    );
    let read = run(&h, &dir, &["wiki", "read", page]);
    let whole = std::fs::read_to_string(folder.join("errors/OutOfMemoryError.md")).unwrap();
    assert_eq!(read["text"].as_str().unwrap().trim(), whole.trim());
    assert_eq!(read["heading"], Value::Null);

    let proxy = &run(&h, &dir, &["wiki", "search", "build behind the proxy"])["hits"][0];
    assert_eq!(proxy["title"], "Building behind a proxy");
    assert_eq!(proxy["link"], "https://wiki.example.com/pages/42");
    assert_eq!(proxy["changed"], "2024-03-05");
    run(&h, &dir, &["wiki", "update"]);
    assert_unchanged(&before, &snapshot(&folder));
    assert_unchanged(&project, &snapshot(&dir));
}

/// Source: the approved plan, "else its matching section and its other headings", "never inside
/// a code block". The page is one of Hive's, longer than 1,000 tokens.
#[test]
fn a_long_page_gives_the_section_that_fits_with_its_command_whole() {
    let h = Home::new();
    let dir = project(&h, "app");
    add(&h, &dir, "hive", &wiki_folder(&h, "hive"));
    let need = "how do I launch HiveServer2 with an embedded metastore";
    let hit = run(&h, &dir, &["wiki", "search", need])["hits"][0].clone();
    let heading = "Introduction > STEP 3: Launch the HiveServer2 with an embedded Metastore.";
    assert_eq!(hit["heading"], heading);
    let read = run(&h, &dir, &["wiki", "read", hit["page"].as_str().unwrap()]);
    assert_eq!(read["heading"], heading);
    let text = read["text"].as_str().unwrap();
    assert!(text.contains(
        "```\ndocker run -d -p 10000:10000 -p 10002:10002 --env SERVICE_NAME=hiveserver2 --name hive4 apache/hive:${HIVE_VERSION}\n```"
    ), "{text}");
    assert!(
        !text.contains("beeline"),
        "the next section came too: {text}"
    );
    let next = read["others"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["heading"] == "STEP 4: Connect to beeline")
        .unwrap();
    let page = format!("{}#{}", read["page"].as_str().unwrap(), next["section"]);
    let other = run(&h, &dir, &["wiki", "read", &page]);
    assert!(other["text"].as_str().unwrap().contains("beeline"));

    // Source: ADR-0050, "a page opened without a section number comes whole up to about 6,000 tokens".
    let whole = run(&h, &dir, &["wiki", "read", read["page"].as_str().unwrap()]);
    assert_eq!(whole["heading"], Value::Null);
    assert_eq!(whole["others"], serde_json::json!([]));
    let text = whole["text"].as_str().unwrap();
    assert!(text.contains("STEP 1") && text.contains("beeline"));

    // Source: ADR-0050, "--whole takes a page's name as a search prints it": with the section.
    let page = hit["page"].as_str().unwrap();
    assert!(page.contains('#'), "{page}");
    let named = run(&h, &dir, &["wiki", "read", "--whole", page]);
    assert_eq!(named["text"], whole["text"]);
}

/// Source: the approved plan, "a search first checks which files changed": what the person
/// saved a moment ago is found, and a page they deleted is not.
#[test]
fn a_search_knows_pages_added_changed_and_deleted_since_the_last_one() {
    let (h, dir, folder) = home();
    assert_eq!(found(&h, &dir, "zebra outage"), NOTHING);
    write(&folder, "ops/outage.md", "# Zebra outage\n\nRestart it.\n");
    assert_eq!(found(&h, &dir, "zebra outage"), ["notes:ops/outage.md"]);
    write(&folder, "ops/outage.md", "# Otter outage\n\nRestart it.\n");
    assert_eq!(found(&h, &dir, "otter outage"), ["notes:ops/outage.md"]);
    assert_eq!(found(&h, &dir, "zebra"), NOTHING);
    std::fs::remove_file(folder.join("ops/outage.md")).unwrap();
    assert_eq!(found(&h, &dir, "otter outage"), NOTHING);
}

/// Source: ADR-0047, "nothing outside the folder is read": a page's name comes from an agent,
/// and a link in the folder may lead anywhere on the computer.
#[test]
fn nothing_outside_the_folder_is_read() {
    let (h, dir, folder) = home();
    write(
        h.dir.path(),
        "docs/secret.md",
        "# Zebra password\n\nhunter2\n",
    );
    let secret = h.dir.path().join("docs/secret.md");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&secret, folder.join("link.md")).unwrap();
        std::os::unix::fs::symlink(h.dir.path().join("docs"), folder.join("up")).unwrap();
    }
    assert_eq!(found(&h, &dir, "zebra password"), NOTHING);
    for page in [
        "notes:../secret.md".to_string(),
        "notes:errors/../../secret.md".into(),
        "notes:link.md".into(),
        "notes:up/secret.md".into(),
        format!("notes:{}", secret.display()),
        format!("notes:{}", folder.join("../secret.md").display()),
    ] {
        let (code, err) = fails(roj_in(&h, &dir, "work").args(["wiki", "read", &page]));
        assert_eq!(
            (code, &err["error"]["kind"]),
            (5, &"not-found".into()),
            "{page}"
        );
        assert!(!err.to_string().contains("hunter2"), "{err}");
    }
}

/// Every byte Roj keeps in the scratch home, but for the index of the wiki itself.
pub(super) fn kept(h: &Home) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for (root, at) in [("data", h.data()), ("config", h.config())] {
        for (name, bytes) in snapshot(&at) {
            if !name.starts_with("wiki/")
                && let Some(bytes) = bytes
            {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                all.push((format!("{root}/{name}"), text));
            }
        }
    }
    all
}

/// Source: the approved plan, "the journal gains one word and no title, link or text", also in
/// a journal kept in a private repository or in the project; ADR-0047, stats counts the words.
#[test]
fn one_word_is_kept_of_a_page_that_fitted() {
    let (h, dir, _) = home();
    let project = snapshot(&dir);
    let routed = run(&h, &dir, &["route", "--kind", "bug", NEED]);
    assert!(
        routed["wiki"]["hits"][0]["page"]
            .as_str()
            .unwrap()
            .starts_with(ANSWER)
    );
    run(&h, &dir, &["wiki", "read", ANSWER]);
    for word in ["hit", "miss", "hit"] {
        let loaded = run(
            &h,
            &dir,
            &[
                "load",
                "pack/systematic-debugging",
                "--need",
                "a failed build",
                "--kind",
                "bug",
            ],
        );
        let id = loaded["run"].as_str().unwrap().to_string();
        run(
            &h,
            &dir,
            &["done", "--run", &id, "--outcome", "done", "--wiki", word],
        );
    }
    let kept = kept(&h);
    let journal: Vec<&str> = kept
        .iter()
        .filter(|(name, _)| name.contains("journal"))
        .flat_map(|(_, text)| text.lines())
        .collect();
    let words = |word: &str| {
        let field = format!("\"wiki\":\"{word}\"");
        journal.iter().filter(|l| l.contains(&field)).count()
    };
    assert_eq!((words("hit"), words("miss")), (2, 1), "{journal:?}");
    for (name, text) in &kept {
        for word in WIKI_WORDS {
            assert!(!text.contains(word), "{name} keeps wiki text: {word}");
        }
    }
    assert_unchanged(&project, &snapshot(&dir));
    let stats = run(&h, &dir, &["stats"]);
    assert_eq!(stats["wiki"], serde_json::json!({"hit": 2, "miss": 1}));
}

/// Source: the approved plan, "Using a fix still shows its commands and waits for your yes": that
/// plan may load no skill, and its word about the wiki counts all the same.
#[test]
fn a_run_that_only_used_a_page_keeps_its_word() {
    let (h, dir, _) = home();
    let plan = r#"{"steps":[{"job":"apply the fix"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "a failed build", plan)["id"].clone();
    let id = id.as_str().unwrap();
    run(&h, &dir, &["ledger", "approve", id, "--rev", "1"]);
    for args in [
        ["ledger", "state", id, "--to", "running"].as_slice(),
        &["ledger", "step", id, "1", "--state", "running"],
        &[
            "ledger",
            "step",
            id,
            "1",
            "--state",
            "done",
            "--proof",
            "it builds",
        ],
        &["ledger", "state", id, "--to", "checking"],
        &["done", "--run", id, "--outcome", "done", "--wiki", "hit"],
    ] {
        run(&h, &dir, args);
    }
    let stats = run(&h, &dir, &["stats"]);
    assert_eq!(stats["wiki"], serde_json::json!({"hit": 1, "miss": 0}));
}

/// Source: the independent review of this change; ADR-0047, no profile sees another's wiki, and
/// `roj done` refuses a run of another profile. With `--wiki` it ended that run and copied the
/// person's words into this profile's journal.
#[test]
fn a_run_of_another_profile_is_refused_and_stays_as_it_was() {
    let (h, dir, _) = home();
    let plan = r#"{"steps":[{"job":"apply the fix"}]}"#;
    let id = ledger_new(&h, &dir, "bug", "a failed build", plan)["id"].clone();
    let id = id.as_str().unwrap();
    let before = snapshot(&h.data());
    let args = ["done", "--run", id, "--outcome", "dropped", "--wiki", "hit"];
    let (exit, error) = fails(roj_in(&h, &dir, "personal").args(args));
    assert_eq!(exit, 5, "{error}");
    assert_unchanged(&before, &snapshot(&h.data()));
    run(&h, &dir, &args);
}

pub(super) fn agent(h: &Home, dir: &Path, args: &[&str]) -> String {
    let out = roj_in(h, dir, "work")
        .env("ROJ_FORMAT", "agent")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Source: the approved plan, "`roj route` puts the five into the plan of a problem or of \"check
/// the wiki\"", and "the skill opens at most three pages".
#[test]
fn a_problem_or_check_the_wiki_brings_the_pages_into_the_plan() {
    let (h, dir, _) = home();
    let text = agent(&h, &dir, &["route", "--kind", "bug", NEED]);
    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("no {needle:?} in\n{text}"))
    };
    assert!(at("wiki: notes  pages: 4  found: ") < at("debug"), "{text}");
    assert!(at(ANSWER) < at("debug"), "{text}");
    at("next: read wiki.md beside the skill, then open the pages that fit, at most three\n");
    for kind in ["idea", "feature", "review", "research", "docs", "act"] {
        let plain = run(&h, &dir, &["route", "--kind", kind, "raise the heap space"]);
        assert_eq!(plain.get("wiki"), None, "{kind} is no problem");
        let need = "check the wiki, then raise the heap space";
        let asked = run(&h, &dir, &["route", "--kind", kind, need]);
        let page = asked["wiki"]["hits"][0]["page"].as_str().unwrap();
        assert!(page.starts_with(ANSWER), "{kind} with the words: {asked}");
    }
}

/// Source: the approved plan, "takes the need and up to three short lines of search words from
/// the AI": the words find a page the need shares no word with.
#[test]
fn search_words_find_a_page_the_need_does_not_name() {
    let (h, dir, _) = home();
    let need = "the nightly job dies halfway";
    assert!(!found(&h, &dir, need).contains(&ANSWER.to_string()));
    let words = ["--words", "java heap space", "--words", "MAVEN_OPTS memory"];
    for command in [&["wiki", "search"][..], &["route", "--kind", "bug"]] {
        let result = run(&h, &dir, &[command, &[need], &words].concat());
        let hits = result.get("wiki").unwrap_or(&result)["hits"].clone();
        let page = hits[0]["page"].as_str().unwrap().to_string();
        assert!(page.starts_with(ANSWER), "{command:?}: {hits}");
        let four = [command, &[need], &words, &words].concat();
        let (code, err) = fails(roj_in(&h, &dir, "work").args(four));
        assert_eq!((code, &err["error"]["kind"]), (2, &"usage".into()), "{err}");
    }
}

/// Source: the approved plan, "with no wiki set, route answers byte for byte as before". What it
/// printed before is pinned by `lookup`'s fixture; the skill now adds search words to each bug,
/// which must change nothing either.
#[test]
fn search_words_change_nothing_with_no_wiki() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let words = ["--words", "java heap space"];
    for need in [NEED, "check the wiki before you fix the login test"] {
        let plain = agent(&h, &dir, &["route", need]);
        let with = agent(&h, &dir, &[&["route", need][..], &words].concat());
        assert_eq!(with, plain);
    }
}

/// Source: ADR-0047: a wiki that cannot be read never costs the person their plan, and says why;
/// doctor names it with the way out.
#[test]
fn a_folder_that_is_gone_leaves_the_plan_and_says_why() {
    let (h, dir, folder) = home();
    std::fs::rename(&folder, h.dir.path().join("moved")).unwrap();
    let routed = run(&h, &dir, &["route", "--kind", "bug", NEED]);
    assert_eq!(routed["playbook"]["name"], "bug", "{routed}");
    let problem = routed["wiki"]["problems"][0].as_str().unwrap();
    assert!(
        problem.starts_with("wiki notes cannot be read: "),
        "{problem}"
    );
    assert_eq!(routed["wiki"]["hits"], serde_json::json!([]));
    let (code, _) = fails(roj_in(&h, &dir, "work").args(["wiki", "search", NEED]));
    assert_eq!(code, 5);
    let doctor = agent(&h, &dir, &["doctor"]);
    assert!(doctor.contains("[profiles.work.wikis.notes]"), "{doctor}");
    assert!(
        doctor.contains("next: roj wiki remove notes --profile work"),
        "{doctor}"
    );
    run(&h, &dir, &["wiki", "remove", "notes", "--profile", "work"]);
    assert!(!agent(&h, &dir, &["doctor"]).contains("wikis.notes"));
}

/// Source: the approved plan, "a project's file cannot" name a wiki: it comes with a clone, and
/// doctor says it is not read.
#[test]
fn doctor_names_a_projects_own_wiki_as_ignored() {
    let h = Home::new();
    let dir = project(&h, "app");
    let table = "version = 1\n[profiles.work.wikis.notes]\nfolder = \"/etc\"\n";
    write(&dir, "roj.toml", table);
    let doctor = agent(&h, &dir, &["doctor"]);
    let said = "is ignored: only the computer's own roj.toml names a wiki";
    assert!(doctor.contains(said), "{doctor}");
}

/// Source: the approved plan, "last change", and the answer "Markdown files in a folder or a Git
/// repository": a clone gives every file the time of the clone, so the commit's day counts,
/// until the person edits the file.
#[test]
fn a_page_in_a_repository_shows_the_day_it_was_last_committed() {
    let (h, dir, folder) = home();
    git(&folder, &["init", "-q"]);
    git(&folder, &["add", "-A"]);
    let day = "2024-03-05T12:00:00Z";
    let committed = std::process::Command::new("git")
        .current_dir(&folder)
        .envs([("GIT_COMMITTER_DATE", day), ("GIT_AUTHOR_DATE", day)])
        .envs([
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ])
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "commit", "-q", "-m", "pages"])
        .status()
        .unwrap();
    assert!(committed.success());
    let changed = |page: &str| run(&h, &dir, &["wiki", "read", page])["changed"].clone();
    assert_eq!(changed(ANSWER), "2024-03-05");
    let hits = run(&h, &dir, &["wiki", "search", NEED])["hits"].clone();
    assert_eq!(hits[0]["changed"], "2024-03-05");
    let file = folder.join("errors/OutOfMemoryError.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text + "\nAlso true of Maven 4.\n").unwrap();
    assert_ne!(changed(ANSWER), "2024-03-05");
    assert_eq!(changed("notes:errors/ConnectException.md"), "2024-03-05");
}

/// Source: ADR-0047: a name stands for one folder until the person removes it, and removing it
/// takes Roj's index and leaves their files.
#[test]
fn a_name_keeps_its_folder_until_it_is_removed() {
    let (h, dir, folder) = home();
    assert_eq!(add(&h, &dir, "notes", &folder)["already"], true);
    let other = wiki_folder(&h, "hive");
    let mut again = roj_in(&h, &dir, "work");
    let (code, _) = fails(again.args(["wiki", "add", "notes", "--folder"]).arg(&other));
    assert_eq!(code, 4);
    let before = snapshot(&folder);
    let index = h.data().join("wiki/work/notes.jsonl");
    assert!(index.is_file());
    run(&h, &dir, &["wiki", "remove", "notes"]);
    assert!(!index.exists());
    assert_unchanged(&before, &snapshot(&folder));
    let list = run(&h, &dir, &["wiki", "list"]);
    assert_eq!(list["wikis"], serde_json::json!([]));
}

/// Source: ADR-0046 and ADR-0047 together: the pages on this computer are already there, so they
/// come before a search that waits for a yes, and that search stays step 1 of the plan.
#[test]
fn with_a_lookup_too_the_own_pages_come_first_and_the_search_stays() {
    let (h, dir, _) = home();
    append_machine_config(&h, "\n[lookup]\ntool = \"confluence\"\n");
    let text = agent(&h, &dir, &["route", "--kind", "bug", NEED]);
    let own = text.find("wiki: notes").unwrap();
    assert!(own < text.find("known_fix: step 1").unwrap(), "{text}");
    assert!(text.contains("next: read wiki.md"), "{text}");
}
