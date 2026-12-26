//! Intent: issue #149: after `roj starter`, `roj add ponytail` registered nothing, though the
//! documents say it brings the collection's other skills. Layer: end to end, because each fact
//! is about what a second command makes of the files the first one wrote.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Fixture: three of ponytail's skills, with the first sentence of the description each has at
/// the starter pack's commit.
const SKILLS: [(&str, &str); 3] = [
    (
        "ponytail-audit",
        "Quality audit of a whole repo: bugs, security holes, what breaks under real load, risky code without tests, slow paths, and what to delete, merge or split.",
    ),
    (
        "ponytail-debt",
        "List every `shortcut:` comment (and older `ponytail:` ones) as a debt ledger.",
    ),
    (
        "ponytail-review",
        "Quality review of a change: is the logic right, is it safe, does it hold under real load, is risky code tested, is it fast enough, and is every line needed.",
    ),
];

fn ponytail(h: &Home) -> PathBuf {
    collection(h.dir.path(), "ponytail", &SKILLS)
}

/// `roj add <repo>` with `more`, accepting scripts.
fn add(h: &Home, repo: &Path, more: &[&str]) -> Value {
    ok_json(h.roj().args(["add", &path_arg(repo), "--yes"]).args(more))
}

fn registered(h: &Home) -> Vec<String> {
    ok_json(h.roj().arg("list"))["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect()
}

/// Source: the issue, and the tech spec's `roj add`: an add that names no skill registers the
/// whole collection, asks about its scripts as a first add does, and keeps the commit held.
#[test]
fn a_plain_add_brings_the_rest_of_a_collection_registered_in_part() {
    let h = Home::new();
    let c = ponytail(&h);
    write(&c, "skills/ponytail-debt/scripts/scan.sh", "echo scan\n");
    write(
        &c,
        "tools/pr-checks.toml",
        "use = \"read a pull request's checks\"\nrun = [\"sh\", \"tools/pr-checks.sh\"]\n",
    );
    write(&c, "tools/pr-checks.sh", "echo checks\n");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "scripts"]);
    let held = head(&c);
    add(&h, &c, &["--skill", "ponytail-review"]);
    let review = h.work_copy("ponytail", "ponytail-review").join("SKILL.md");
    let edited = std::fs::read_to_string(&review).unwrap() + "\nMy own rule.\n";
    std::fs::write(&review, &edited).unwrap();
    write(
        &c,
        "skills/ponytail-gain/SKILL.md",
        &skill_md(
            "ponytail-gain",
            "Show ponytail's measured savings (code, cost, speed) from the benchmark.",
        ),
    );
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "a skill added later"]);

    let before = snapshot(&h.config());
    let (code, refused) = fails(h.roj().args(["add", &path_arg(&c)]));
    assert_eq!(
        (code, &refused["error"]["kind"]),
        (3, &json!("refused")),
        "{refused}"
    );
    assert_eq!(snapshot(&h.config()), before, "a refused add wrote a file");

    let added = add(&h, &c, &[]);
    assert_eq!(
        added["skills"],
        json!(["ponytail/ponytail-audit", "ponytail/ponytail-debt"])
    );
    assert_eq!(added["commit"], json!(held));
    assert_eq!(added["widened"], true, "{added}");
    assert_eq!(added["tools"][0]["name"], "ponytail/pr-checks", "{added}");
    assert_eq!(std::fs::read_to_string(&review).unwrap(), edited);

    // The whole collection follows upstream: the skill added later arrives.
    ok_json(h.roj().args(["update", "--yes"]));
    assert!(registered(&h).contains(&"ponytail/ponytail-gain".to_string()));
}

/// Makes a plain add in a new home for each way to hold `kept` of the three skills, given as
/// bits, and checks that it brings exactly the others and follows nothing.
fn brings_the_others(cases: std::ops::Range<u8>, hold: impl Fn(&Home, &Path, &[&str], &[&str])) {
    let upstream = Home::new();
    let c = ponytail(&upstream);
    for kept in cases {
        let bits = SKILLS.iter().enumerate();
        let (mine, others): (Vec<_>, Vec<_>) = bits.partition(|(i, _)| kept >> i & 1 == 1);
        let mine: Vec<&str> = mine.iter().map(|(_, s)| s.0).collect();
        let others: Vec<&str> = others.iter().map(|(_, s)| s.0).collect();
        let h = Home::new();
        hold(&h, &c, &mine, &others);

        let added = add(&h, &c, &[]);
        let brought: Vec<String> = others.iter().map(|n| format!("ponytail/{n}")).collect();
        assert_eq!(added["skills"], json!(brought), "{mine:?}");
        assert_eq!(added["widened"], true, "{mine:?}");
        assert_eq!(
            registered(&h),
            SKILLS.map(|(n, _)| format!("ponytail/{n}")),
            "{mine:?}"
        );
        let doctor = ok_json(h.roj().arg("doctor"));
        assert_eq!(doctor.get("followed"), None, "{mine:?}: {doctor}");
        assert_eq!(doctor["warnings"], json!([]), "{mine:?}: {doctor}");
    }
}

/// Source: the issue's rule, a plain add leaves the whole collection registered whatever part was
/// before: every choice of one to three of three skills, each named.
#[test]
fn a_plain_add_brings_what_is_missing_whichever_skills_were_named_before() {
    brings_the_others(1..8, |h, c, mine, _| {
        let named: Vec<&str> = mine.iter().flat_map(|n| ["--skill", n]).collect();
        add(h, c, &named);
    });
}

/// Source: the same rule after a removal, and ADR-0045, following accepts scripts without a yes:
/// a source whose follow a removal ended is whole again but not followed unasked. Every choice of
/// one or two skills left of three.
#[test]
fn a_plain_add_after_a_removal_brings_the_skills_back_and_does_not_follow_again() {
    brings_the_others(1..7, |h, c, _, others| {
        add(h, c, &["--follow"]);
        let gone = others.iter().map(|n| format!("ponytail/{n}"));
        ok_json(h.roj().arg("remove").args(gone));
    });
}

/// Source: ADR-0045, `--no-follow` ends following; it is no ask for the rest of the collection.
#[test]
fn ending_a_follow_registers_no_other_skill() {
    let h = Home::new();
    let c = ponytail(&h);
    add(&h, &c, &["--skill", "ponytail-review"]);
    let ended = add(&h, &c, &["--no-follow"]);
    assert_eq!(ended["registered"], 0, "{ended}");
    assert_eq!(registered(&h), ["ponytail/ponytail-review"]);
}

/// Source: the review's finding that "nothing changed" must be true: with every skill already
/// named one by one, a plain add still changes the source's line.
#[test]
fn an_add_that_only_makes_the_line_whole_says_so() {
    let h = Home::new();
    let c = ponytail(&h);
    let named: Vec<&str> = SKILLS.iter().flat_map(|(n, _)| ["--skill", n]).collect();
    add(&h, &c, &named);
    let out = h
        .roj()
        .env("ROJ_FORMAT", "text")
        .args(["add", &path_arg(&c)])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.lines()
            .next()
            .unwrap()
            .ends_with("; now registered whole"),
        "{text}"
    );
}
