//! Intent: a problem brought to `/roj` is looked up on the person's own wiki before anything new
//! is tried: the plan starts with that search, the search waits for its own yes, its verdict is
//! counted and no wiki text is kept (ADR-0046; the request, "check first if it's already exist in
//! my company's wiki"). With no `[lookup]` nothing changes.
//! Layer: end to end, because each claim is about what the real program prints, starts and saves.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// What `roj route` prints for a person, an agent and a program, one block per case.
fn routes_with_no_lookup(h: &Home, dir: &Path) -> String {
    let kinds = [
        "idea", "feature", "bug", "refactor", "review", "research", "docs", "other", "act",
    ];
    let needs = [
        "Maven fails with java.lang.OutOfMemoryError: Java heap space",
        "check the wiki before you fix the login test",
    ];
    let mut cases: Vec<(&str, Vec<&str>)> = Vec::new();
    for need in needs {
        for format in ["agent", "text", "json"] {
            cases.push((format, vec!["route", need]));
        }
        for kind in kinds {
            cases.push(("agent", vec!["route", "--kind", kind, need]));
        }
    }
    let mut out = String::new();
    for (format, args) in cases {
        let ran = roj_in(h, dir, "work")
            .env("ROJ_FORMAT", format)
            .env("PATH", path_with_git(&h.dir.path().join("bin")))
            .args(&args)
            .output()
            .unwrap();
        assert!(ran.status.success(), "{args:?}");
        writeln!(out, "$ {format}: {}", args.join(" ")).unwrap();
        out.push_str(&String::from_utf8(ran.stdout).unwrap());
        out.push_str(&String::from_utf8(ran.stderr).unwrap());
    }
    out
}

/// Source: the approved plan, "with no lookup prints what 1.2.0 prints, byte for byte". The
/// fixture is what the program printed before it knew `[lookup]`, with the later `next:` for a
/// small job (ADR-0053), `simplify` step (PRD PLN-9) and lines on a missing skill (ADR-0058).
#[test]
fn with_no_lookup_route_prints_what_it_printed_before() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    register_wiki(&h);
    let dir = project(&h, "app");
    let now = routes_with_no_lookup(&h, &dir);
    let before = include_str!("../../../../fixtures/lookup/route-without-lookup.txt");
    assert_eq!(now, before);
}

pub(super) const NEED: &str = "Maven fails with java.lang.OutOfMemoryError: Java heap space";
const PLAN: &str = r#"{"steps":[
    {"job":"known-fix","tool":"confluence"},
    {"job":"debug","skill":"pack/systematic-debugging"}]}"#;
pub(super) const SEARCH: [&str; 5] = [
    "search",
    r#"space in (MAVEN) AND type = page AND text ~ "\"Java heap space\"""#,
    "--cql",
    "--limit",
    "5",
];
/// Words of the recorded page and search, by which a test knows wiki text when it sees it.
const WIKI_WORDS: [&str; 4] = [
    "PermGen",
    "MAVEN_OPTS",
    "multi-module",
    "OutOfMemoryError (ID",
];

/// The wiki tool, registered as the usage page says.
fn register_wiki(h: &Home) {
    h.roj()
        .args([
            "tool",
            "add",
            "confluence",
            "--use",
            "Search and read our Confluence wiki",
            "--install",
            "npm install -g confluence-cli",
            "--outside",
        ])
        .assert()
        .success();
}

/// A home with the usual skills, the wiki tool registered and installed, and `settings` in
/// the computer's roj.toml.
pub(super) fn home(settings: &str) -> (Home, PathBuf) {
    let h = Home::new();
    register(&h, &real_pack(&h));
    register_wiki(&h);
    append_machine_config(&h, settings);
    let dir = project(&h, "app");
    (h, dir)
}

pub(super) const LOOKUP: &str = "\n[lookup]\ntool = \"confluence\"\nspaces = [\"MAVEN\"]\n";

/// `roj` in the project, with the wiki tool on its PATH.
pub(super) fn roj(h: &Home, dir: &Path) -> assert_cmd::Command {
    let mut cmd = roj_in(h, dir, "work");
    cmd.env("PATH", path_with_git(wiki_dir()))
        .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
        .env("CONFLUENCE_MARK", h.dir.path().join("mark"));
    cmd
}

pub(super) fn new_run(h: &Home, dir: &Path) -> String {
    let made = ok_json(
        roj(h, dir)
            .args(["ledger", "new", "--need", NEED, "--kind", "bug"])
            .write_stdin(PLAN),
    );
    made["id"].as_str().unwrap().to_string()
}

pub(super) fn ledger(h: &Home, dir: &Path, args: &[&str]) -> Value {
    ok_json(roj(h, dir).arg("ledger").args(args))
}

/// A run whose plan and search both have the person's yes, with the search under way.
pub(super) fn searching(h: &Home, dir: &Path) -> String {
    let id = new_run(h, dir);
    ledger(h, dir, &["approve", &id, "--rev", "1"]);
    ledger(h, dir, &["approve", &id, "--rev", "1", "--step", "1"]);
    ledger(h, dir, &["state", &id, "--to", "running"]);
    ledger(h, dir, &["step", &id, "1", "--state", "running"]);
    id
}

pub(super) fn wiki(h: &Home, dir: &Path, id: &str, args: &[&str]) -> std::process::Output {
    let mut cmd = roj(h, dir);
    cmd.args(["run", "--run", id, "--step", "1", "--host", "claude"]);
    cmd.arg("confluence").args(args).output().unwrap()
}

/// Every byte the scratch home keeps outside the project's own folder and the skills.
pub(super) fn kept(h: &Home) -> String {
    let mut all = String::new();
    for (name, bytes) in snapshot(&h.data()) {
        if let Some(bytes) = bytes {
            writeln!(all, "{name}\n{}", String::from_utf8_lossy(&bytes)).unwrap();
        }
    }
    all
}

pub(super) fn journal(h: &Home) -> Vec<Value> {
    let mut lines = Vec::new();
    for name in snapshot(&h.data()).keys() {
        let file = h.data().join(name);
        if name.contains("journal") && file.extension().is_some_and(|e| e == "jsonl") {
            lines.extend(journal_lines(&file));
        }
    }
    lines
}

fn no_wiki_text(text: &str) {
    for word in WIKI_WORDS {
        assert!(!text.contains(word), "wiki text was kept: {word}");
    }
}

fn first_step(h: &Home, dir: &Path, args: &[&str]) -> Value {
    ok_json(roj(h, dir).arg("route").args(args))["known_fix"].clone()
}

/// Source: the approved plan, "route starts the plan with a known-fix step naming the tool, the
/// spaces and that it asks first", and the answer "problems only, and any request where you say
/// \"check the wiki\"".
#[test]
fn a_problem_or_check_the_wiki_puts_the_search_first() {
    let (h, dir) = home(LOOKUP);
    let step = first_step(&h, &dir, &[NEED]);
    assert_eq!(
        step,
        serde_json::json!({"n": 1, "job": "known-fix", "tool": "confluence",
            "spaces": ["MAVEN"], "asks_first": true, "ready": true, "not_ready": null})
    );
    let out = roj(&h, &dir)
        .env("ROJ_FORMAT", "agent")
        .args(["route", "--kind", "bug", NEED])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("no {needle:?} in\n{text}"))
    };
    let search = at("known_fix: step 1  tool confluence  spaces MAVEN  asks first\n");
    assert!(search < at("debug"), "the search comes before debugging");
    assert!(text.contains("known-fix.md"), "{text}");

    for kind in ["idea", "feature", "review", "research", "docs", "act"] {
        let plain = first_step(&h, &dir, &["--kind", kind, "plan the export"]);
        assert_eq!(plain, Value::Null, "{kind} is no problem");
        let asked = first_step(
            &h,
            &dir,
            &["--kind", kind, "check the wiki, then the export"],
        );
        assert_eq!(asked["tool"], "confluence", "{kind} with the words");
    }
    assert!(
        !h.dir.path().join("mark").exists(),
        "route searches nothing"
    );
}

/// Source: ADR-0045, "when the need names registered skills, they are the whole plan": a lookup
/// adds no step to one unless the words ask for the wiki.
#[test]
fn a_named_skill_stays_the_whole_plan_unless_the_words_ask_for_the_wiki() {
    let (h, dir) = home(LOOKUP);
    let route = |need: &str| ok_json(roj(&h, &dir).args(["route", "--kind", "bug", need]));
    let named = route("run systematic-debugging on the login failure");
    assert_eq!(named["named"][0], "pack/systematic-debugging");
    assert_eq!(named.get("known_fix"), None);
    let asked = route("check the wiki, then run systematic-debugging on the login failure");
    assert_eq!(asked["named"][0], "pack/systematic-debugging");
    assert_eq!(asked["known_fix"]["tool"], "confluence");
}

/// Source: the approved plan, "roj.toml accepts [lookup] and [profiles.<name>.lookup] with
/// tool, kinds and optional spaces"; the work profile searches the work wiki, others do not.
#[test]
fn each_profile_searches_with_its_own_lookup() {
    let (h, dir) =
        home("\n[profiles.work.lookup]\ntool = \"confluence\"\nkinds = [\"bug\", \"research\"]\n");
    let work = first_step(&h, &dir, &["--kind", "research", "how do we sign releases"]);
    assert_eq!(work["tool"], "confluence");
    assert_eq!(work["spaces"], serde_json::json!([]));
    let home_profile = ok_json(
        roj(&h, &dir)
            .env("ROJ_PROFILE", "personal")
            .args(["route", "--kind", "bug", NEED]),
    );
    assert_eq!(home_profile.get("known_fix"), None);

    append_machine_config(&h, "\n[lookup]\ntool = \"notes\"\nspaces = [\"HOME\"]\n");
    let work = first_step(&h, &dir, &["--kind", "bug", NEED]);
    assert_eq!(
        (&work["tool"], &work["spaces"]),
        (&"confluence".into(), &serde_json::json!([]))
    );
    let other = ok_json(
        roj(&h, &dir)
            .env("ROJ_PROFILE", "personal")
            .args(["route", "--kind", "bug", NEED]),
    );
    assert_eq!(other["known_fix"]["tool"], "notes");
}

/// Source: ADR-0046, "a project's file comes with a clone": it must not choose the tool a
/// person's error is given to, and doctor says it is not read.
#[test]
fn a_projects_own_lookup_is_not_followed_and_doctor_says_so() {
    let (h, dir) = home("");
    write(
        &dir,
        "roj.toml",
        "version = 1\n[lookup]\ntool = \"confluence\"\n",
    );
    assert_eq!(first_step(&h, &dir, &["--kind", "bug", NEED]), Value::Null);
    let doctor = roj(&h, &dir)
        .env("ROJ_FORMAT", "agent")
        .arg("doctor")
        .output()
        .unwrap();
    let text = String::from_utf8(doctor.stdout).unwrap();
    assert!(
        text.contains("is ignored: only the computer's own roj.toml sets a lookup"),
        "{text}"
    );
}

/// Source: the approved plan, "doctor names a lookup whose tool is unregistered or missing",
/// with the install hint; the plan says the same, so the person hears it without doctor.
#[test]
fn doctor_and_route_name_a_lookup_that_cannot_search() {
    let missing = "tool confluence is not installed; way out: npm install -g confluence-cli";
    let unknown = "tool wiki-search is not registered; way out: roj tool add wiki-search --use \"<what it searches>\" --outside";
    for (settings, on_path, said) in [
        (LOOKUP, false, Some(missing)),
        ("\n[lookup]\ntool = \"wiki-search\"\n", true, Some(unknown)),
        (LOOKUP, true, None),
    ] {
        let (h, dir) = home(settings);
        let path = if on_path {
            wiki_dir().to_path_buf()
        } else {
            h.dir.path().join("bin")
        };
        let run = |args: &[&str]| {
            let out = roj(&h, &dir)
                .env("PATH", path_with_git(&path))
                .env("ROJ_FORMAT", "agent")
                .args(args)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        let doctor = run(&["doctor"]);
        let route = run(&["route", "--kind", "bug", NEED]);
        let Some(said) = said else {
            assert!(!doctor.contains("[lookup]"), "{doctor}");
            assert!(!route.contains("cannot search"), "{route}");
            continue;
        };
        assert!(doctor.contains(&format!("[lookup] {said}")), "{doctor}");
        assert_eq!(
            doctor.matches("confluence is not installed").count(),
            usize::from(said == missing)
        );
        assert!(
            !doctor.contains("tool confluence missing"),
            "named twice: {doctor}"
        );
        assert!(route.contains(&format!("cannot search: {said}")), "{route}");
    }
}

/// Source: ADR-0046: a lookup with a value Roj cannot read is refused, because a search run on
/// a setting the person did not write sends their words to the wrong place.
#[test]
fn a_lookup_with_a_bad_value_is_refused_by_name() {
    for (settings, said) in [
        (
            "\n[lookup]\nspaces = [\"MAVEN\"]\n",
            "tool names the registered tool",
        ),
        (
            "\n[lookup]\ntool = \"confluence\"\nkinds = [\"problem\"]\n",
            "kinds holds problem",
        ),
        (
            "\n[profiles.work.lookup]\ntool = \"confluence\"\nspaces = [\"A) OR (type = page\"]\n",
            "[profiles.work.lookup]: spaces holds",
        ),
    ] {
        let h = Home::new();
        register_wiki(&h);
        append_machine_config(&h, settings);
        let dir = project(&h, "app");
        let (code, err) = fails(roj(&h, &dir).args(["route", NEED]));
        let message = err["error"]["message"].as_str().unwrap();
        assert!(message.contains(said), "{message}");
        assert_eq!((code, &err["error"]["kind"]), (1, &"parse".into()), "{err}");
    }
}

/// Source: the approved plan, "the search step never starts without its own recorded yes", also
/// for a tool registered without `--outside`, because the words searched for leave the machine.
#[test]
fn the_search_waits_for_its_own_yes_however_the_tool_is_registered() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    h.roj()
        .args(["tool", "add", "confluence", "--use", "search the wiki"])
        .assert()
        .success();
    append_machine_config(&h, LOOKUP);
    let dir = project(&h, "app");
    let id = new_run(&h, &dir);
    let shown = ledger(&h, &dir, &["show", &id]);
    assert_eq!(shown["steps"][0]["outside"], true, "{shown}");
    let mark = h.dir.path().join("mark");
    let refused = |why: &str| {
        let out = wiki(&h, &dir, &id, &SEARCH);
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(said.contains(why), "{said}");
        assert!(!mark.exists(), "the wiki tool was started with no yes");
    };
    refused("the plan has no yes");
    ledger(&h, &dir, &["approve", &id, "--rev", "1"]);
    refused("step 1 has no yes of its own");
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    let (code, _) = fails(roj(&h, &dir).args(["ledger", "step", &id, "1", "--state", "running"]));
    assert_eq!(code, 3);
    ledger(&h, &dir, &["approve", &id, "--rev", "1", "--step", "1"]);
    ledger(&h, &dir, &["step", &id, "1", "--state", "running"]);
    assert!(wiki(&h, &dir, &id, &SEARCH).status.success());
    assert!(mark.exists());
}

/// Source: the approved plan, "the step's proof ends as titles, links and verdict in place of
/// raw output; the journal gains lookup hit, miss or skipped, with no wiki text", and the
/// request, "use the solution that can be found at work": the plan is then changed to apply it.
#[test]
fn a_found_fix_leaves_its_title_link_and_verdict_and_no_page_text() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    let found = wiki(&h, &dir, &id, &SEARCH);
    assert!(
        String::from_utf8(found.stdout)
            .unwrap()
            .contains("1. OutOfMemoryError (ID: 4588986)")
    );
    let read = wiki(&h, &dir, &id, &["read", "4588986", "--format", "storage"]);
    assert!(
        String::from_utf8(read.stdout)
            .unwrap()
            .contains("MAVEN_OPTS")
    );
    let file = ledger_file(&h, &id);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("MAVEN_OPTS"),
        "a search under way keeps its output, so a chat that lost it can go on"
    );

    let proof =
        "OutOfMemoryError https://cwiki.apache.org/confluence/x/yVFG; the user chose: use it";
    let ended = [
        "step", &id, "1", "--state", "done", "--lookup", "hit", "--proof", proof,
    ];
    ledger(&h, &dir, &ended);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(&format!("lookup: hit\n{proof}")), "{text}");
    no_wiki_text(&kept(&h));
    let last = journal(&h).pop().unwrap();
    assert_eq!(
        (&last["id"], &last["lookup"]),
        (&id.as_str().into(), &"hit".into())
    );
    assert_eq!(last["host"], "claude");

    // The search ended, so the wiki is not read again under it.
    let again = wiki(&h, &dir, &id, &["read", "4588986", "--format", "markdown"]);
    assert_eq!(again.status.code(), Some(3));
    no_wiki_text(&kept(&h));

    // "Use it": the plan now applies the fix, and the new step waits for the person again.
    let plan = r#"{"steps":[
        {"job":"known-fix","tool":"confluence"},
        {"job":"apply the page's fix"},
        {"job":"verify"}]}"#;
    let revised = ok_json(
        roj(&h, &dir)
            .args(["ledger", "revise", &id])
            .write_stdin(plan),
    );
    assert_eq!(revised["steps"][0]["state"], "done", "{revised}");
    let step = ["ledger", "step", &id, "2", "--state", "running"];
    let (code, _) = fails(roj(&h, &dir).args(step));
    assert_eq!(code, 3, "the changed plan has no yes yet");
    ledger(&h, &dir, &["approve", &id, "--rev", "2"]);
    ok_json(roj(&h, &dir).args(step));
}

/// Source: the approved plan, "an unreachable wiki, a missing tool or a no skips the step and
/// the run goes on", "not found (searches tried)", and "stats prints the counts".
#[test]
fn a_miss_or_a_skip_is_counted_and_the_run_goes_on() {
    let (h, dir) = home(LOOKUP);
    let goes_on = |id: &str| {
        ledger(&h, &dir, &["step", id, "2", "--state", "running"]);
    };

    let missed = searching(&h, &dir);
    let none = wiki(
        &h,
        &dir,
        &missed,
        &["search", r#"text ~ "heap maven""#, "--cql", "--limit", "5"],
    );
    assert_eq!(
        String::from_utf8(none.stdout).unwrap(),
        "No results found.\n"
    );
    ledger(
        &h,
        &dir,
        &[
            "step",
            &missed,
            "1",
            "--state",
            "done",
            "--lookup",
            "miss",
            "--proof",
            "searched: heap maven",
        ],
    );
    goes_on(&missed);

    // The wiki does not answer.
    let offline = searching(&h, &dir);
    let out = roj(&h, &dir)
        .env("CONFLUENCE_DOMAIN", "wiki.invalid")
        .args(["run", "--run", &offline, "--step", "1", "confluence"])
        .args(SEARCH)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().contains("ENOTFOUND"));
    ledger(
        &h,
        &dir,
        &[
            "step",
            &offline,
            "1",
            "--state",
            "skipped",
            "--proof",
            "the wiki did not answer",
        ],
    );
    goes_on(&offline);

    // The person said no: the search has no yes, and its tool is never started.
    std::fs::remove_file(h.dir.path().join("mark")).unwrap();
    let refused = new_run(&h, &dir);
    ledger(&h, &dir, &["approve", &refused, "--rev", "1"]);
    ledger(&h, &dir, &["state", &refused, "--to", "running"]);
    ledger(
        &h,
        &dir,
        &[
            "step",
            &refused,
            "1",
            "--state",
            "skipped",
            "--proof",
            "the user said no",
        ],
    );
    goes_on(&refused);
    assert!(!h.dir.path().join("mark").exists());

    let word = |id: &str| {
        let lines = journal(&h);
        let last = lines.iter().rev().find(|l| l["id"] == id).unwrap();
        last["lookup"].as_str().unwrap().to_string()
    };
    assert_eq!(
        [word(&missed), word(&offline), word(&refused)],
        ["miss", "skipped", "skipped"]
    );
    let stats = roj(&h, &dir)
        .env("ROJ_FORMAT", "agent")
        .arg("stats")
        .output()
        .unwrap();
    let stats = String::from_utf8(stats.stdout).unwrap();
    assert!(
        stats.contains("lookup: hit 0 miss 1 skipped 2\n"),
        "{stats}"
    );
}

/// Source: the approved plan, "a missing tool skips the step": a plan may name no tool, since
/// one that is not registered cannot stand in a plan.
#[test]
fn a_search_step_with_no_tool_still_waits_and_is_skipped_and_counted() {
    let h = Home::new();
    append_machine_config(&h, "\n[lookup]\ntool = \"wiki-search\"\n");
    let dir = project(&h, "app");
    let plan = r#"{"steps":[{"job":"known-fix"},{"job":"debug"}]}"#;
    let made = ledger_new(&h, &dir, "bug", NEED, plan);
    let id = made["id"].as_str().unwrap();
    ledger(&h, &dir, &["approve", id, "--rev", "1"]);
    ledger(&h, &dir, &["state", id, "--to", "running"]);
    let start = ["ledger", "step", id, "1", "--state", "running"];
    let (code, _) = fails(roj(&h, &dir).args(start));
    assert_eq!(code, 3, "the step waits for its own yes with no tool named");
    ledger(
        &h,
        &dir,
        &[
            "step",
            id,
            "1",
            "--state",
            "skipped",
            "--proof",
            "tool not registered",
        ],
    );
    ledger(&h, &dir, &["step", id, "2", "--state", "running"]);
    assert_eq!(journal(&h).pop().unwrap()["lookup"], "skipped");
}

/// Source: the approved plan, "no wiki text" rests in a run's file once the search is over: a
/// run stopped, ended, or stopped by a check that failed in the middle of one ends it too.
#[test]
fn a_run_that_ends_while_searching_keeps_no_wiki_text() {
    for end in [
        &[
            "ledger", "state", "ID", "--to", "stopped", "--reason", "enough",
        ][..],
        &["done", "--run", "ID", "--outcome", "partial"],
        &["check", "bad", "--run", "ID", "--step", "2"],
    ] {
        let (h, dir) = home(LOOKUP);
        write(
            &dir,
            "roj.toml",
            "version = 1\n[checks]\nbad = \"git no-such-command\"\n",
        );
        let id = searching(&h, &dir);
        assert!(wiki(&h, &dir, &id, &SEARCH).status.success());
        assert!(kept(&h).contains("PermGen"));
        let end = end.iter().map(|a| if *a == "ID" { id.as_str() } else { a });
        roj(&h, &dir).args(end).output().unwrap();
        let shown = ledger(&h, &dir, &["show", &id]);
        assert_eq!(shown["state"], "stopped", "{shown}");
        no_wiki_text(&kept(&h));
    }
}

/// Source: ADR-0046, "a search that ended says which it was": a plan that hands the search to
/// the project's checks would end it with no verdict, so it is refused.
#[test]
fn a_search_step_lists_no_checks() {
    let (h, dir) = home(LOOKUP);
    write(
        &dir,
        "roj.toml",
        "version = 1\n[checks]\ntest = \"git --html-path\"\n",
    );
    let (_, err) = fails(
        roj(&h, &dir)
            .args(["ledger", "new", "--need", NEED, "--kind", "bug"])
            .write_stdin(r#"{"steps":[{"job":"known-fix","checks":["test"]}]}"#),
    );
    assert_eq!(
        err["error"]["message"],
        "a known-fix step lists no checks: it ends with --lookup hit or miss"
    );
}

/// Source: ADR-0046: the count is only as good as its word, so a search that ended says which
/// it was, a hit names its page, and no other step takes the word.
#[test]
fn a_search_ends_with_a_verdict_and_no_other_step_takes_one() {
    let (h, dir) = home(LOOKUP);
    let id = searching(&h, &dir);
    let long = "x".repeat(5000);
    for (args, said) in [
        (vec!["1", "--state", "done"], "says --lookup hit or miss"),
        (
            vec!["1", "--state", "done", "--lookup", "skipped"],
            "says --lookup hit or miss",
        ),
        (
            vec!["1", "--state", "done", "--lookup", "hit"],
            "a hit names the page",
        ),
        (
            vec!["1", "--state", "skipped", "--lookup", "hit"],
            "does not go with this step state",
        ),
        (
            vec!["1", "--state", "done", "--lookup", "miss", "--proof", &long],
            "at most 4 KiB",
        ),
        (
            vec!["2", "--state", "skipped", "--lookup", "miss"],
            "step 2 is debug",
        ),
    ] {
        let (code, err) = fails(roj(&h, &dir).args(["ledger", "step", &id]).args(&args));
        let message = err["error"]["message"].as_str().unwrap();
        assert!(message.contains(said), "{args:?}: {message}");
        assert_eq!(code, 2, "{args:?}");
    }
    let shown = ledger(&h, &dir, &["show", &id]);
    assert_eq!(
        shown["steps"][0]["state"], "running",
        "a refusal changes nothing"
    );
    assert!(journal(&h).iter().all(|l| l.get("lookup").is_none()));
}

/// Source: the journal's own promise that a line says which playbook and app a run used; a run
/// that began with a search gets both from its first load.
#[test]
fn the_first_load_after_a_search_fills_in_the_playbook_and_the_app() {
    let (h, dir) = home(LOOKUP);
    let id = new_run(&h, &dir);
    ledger(&h, &dir, &["approve", &id, "--rev", "1"]);
    ledger(&h, &dir, &["state", &id, "--to", "running"]);
    ledger(
        &h,
        &dir,
        &[
            "step",
            &id,
            "1",
            "--state",
            "skipped",
            "--proof",
            "the user said no",
        ],
    );
    ok_json(roj(&h, &dir).args([
        "load",
        "pack/systematic-debugging",
        "--run",
        &id,
        "--playbook",
        "bug",
        "--host",
        "copilot",
    ]));
    let last = journal(&h).pop().unwrap();
    assert_eq!(
        (&last["playbook"], &last["host"], &last["lookup"]),
        (&"bug".into(), &"copilot".into(), &"skipped".into())
    );
}
