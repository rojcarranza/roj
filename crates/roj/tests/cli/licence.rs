//! Intent: a bug found running `roj starter`: anthropics/skills has no licence file at its
//! root, but skill-creator ships its own Apache LICENSE.txt, and Roj showed and recorded
//! "licence: none". The licence a skill ships under is the licence file nearest its folder
//! (PRD piece 15, "a skill's own licence file in the trust summary"; architecture chapter 13
//! names skill-creator Apache-2.0). Layer: end to end, because the facts are what `roj add`
//! and `roj update` print and what `roj show` reads back from the store.
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The opening lines of the Apache 2.0 text, as skill-creator's LICENSE.txt starts.
const APACHE: &str = "\n                                 Apache License\n                           Version 2.0, January 2004\n                        http://www.apache.org/licenses/\n";

fn shown_licence(h: &Home, skill: &str) -> Value {
    json(
        &h.roj()
            .args(["show", skill])
            .assert()
            .success()
            .get_output()
            .stdout,
    )["licence"]
        .clone()
}

/// Fixture: shaped like anthropics/skills at the starter pack's commit: no licence file at the
/// root, and a skill folder holding its own LICENSE.txt beside its SKILL.md.
fn no_root_licence(base: &Path, own: Option<&str>) -> PathBuf {
    let c = collection(base, "skills", &[("skill-creator", "Create new skills.")]);
    git(&c, &["rm", "-q", "LICENSE"]);
    if let Some(text) = own {
        write(&c, "skills/skill-creator/LICENSE.txt", text);
    }
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "licence per skill"]);
    c
}

/// Source: the bug: a skill with its own licence file and no scripts needs no yes, and the
/// summary and the recorded licence both name the skill's own licence.
#[test]
fn a_skills_own_licence_file_counts_where_the_root_has_none() {
    let h = Home::new();
    let c = no_root_licence(h.dir.path(), Some(APACHE));
    let out = json(
        &h.roj()
            .args(["add", &path_arg(&c)])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(out["licence"], "Apache-2.0");
    assert_eq!(shown_licence(&h, "skills/skill-creator"), "Apache-2.0");
}

/// Source: the goal's "the licence a skill actually ships under": github/awesome-copilot has
/// an MIT root, and some of its skills ship Apache-2.0 in their own folders.
#[test]
fn a_skills_own_licence_file_wins_over_the_roots() {
    let h = Home::new();
    let c = collection(
        h.dir.path(),
        "pack",
        &[("scout-issue", "Scout an issue."), ("tdd", "Tests first.")],
    );
    write(&c, "skills/scout-issue/LICENSE", APACHE);
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "own licence"]);
    let out = json(
        &h.roj()
            .args(["add", &path_arg(&c)])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert_eq!(out["licence"], "Apache-2.0, MIT");
    assert_eq!(shown_licence(&h, "pack/scout-issue"), "Apache-2.0");
    assert_eq!(shown_licence(&h, "pack/tdd"), "MIT");
}

/// Source: the goal's recorded licence: an update writes the licence again, from the skill's
/// own file at the new commit.
#[test]
fn an_update_records_the_skills_own_licence() {
    let h = Home::new();
    let c = no_root_licence(h.dir.path(), None);
    h.roj()
        .args(["add", &path_arg(&c), "--yes"])
        .assert()
        .success();
    assert_eq!(shown_licence(&h, "skills/skill-creator"), "none");
    write(&c, "skills/skill-creator/LICENSE.txt", APACHE);
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-qm", "add a licence"]);
    let out = json(
        &h.roj()
            .args(["update", "skills"])
            .assert()
            .success()
            .get_output()
            .stdout,
    );
    assert!(
        out["trust"]
            .as_str()
            .unwrap()
            .starts_with("licence: Apache-2.0  "),
        "{out}"
    );
    assert_eq!(shown_licence(&h, "skills/skill-creator"), "Apache-2.0");
}
