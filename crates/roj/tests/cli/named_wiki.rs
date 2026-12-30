//! Intent: issue #221: a request that names a wiki of the profile searches that wiki, whatever
//! its kind; any wording that asks for the wiki does; a named wiki that cannot be searched says
//! so; other wikis' pages come apart, and only when the named one has none.
//! Layer: end to end, because each claim is about what the real program prints; which words ask
//! is `wiki_ask`'s own test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use super::wiki::{add, agent, home, run, wiki_folder};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const ASK: &str = "how to raise the Java heap space";

/// The work profile with three wikis: Maven's pages as `notes`, Hive's as `hive`, and `pst`, a
/// space that was never copied.
fn three_wikis() -> (Home, PathBuf) {
    let (h, dir, _) = home();
    add(&h, &dir, "hive", &wiki_folder(&h, "hive"));
    append_machine_config(
        &h,
        "\n[profiles.work.wikis.pst]\ntool = \"confluence\"\nspace = \"PST\"\nrepo = \"https://git.example.com/pst.git\"\n",
    );
    (h, dir)
}

/// The wikis whose pages a result lists, each once.
fn of(found: &Value) -> Vec<String> {
    let mut names: Vec<String> = found["hits"]
        .as_array()
        .unwrap_or_else(|| panic!("{found}"))
        .iter()
        .map(|h| {
            h["page"]
                .as_str()
                .unwrap()
                .split_once(':')
                .unwrap()
                .0
                .into()
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

fn route(h: &Home, dir: &Path, kind: &str, need: &str) -> Value {
    run(h, dir, &["route", "--kind", kind, need])
}

#[test]
fn a_named_wiki_is_searched_alone_whatever_the_kind() {
    let (h, dir) = three_wikis();
    for kind in ["research", "docs", "feature", "bug"] {
        for words in [
            "check in notes wiki",
            "the notes wiki has it:",
            "look in notes",
        ] {
            let need = format!("{words} {ASK}");
            let wiki = route(&h, &dir, kind, &need)["wiki"].clone();
            assert_eq!(wiki["wikis"], json!(["notes"]), "{kind}: {need}");
            assert_eq!(of(&wiki), ["notes"], "{kind}: {need}");
            assert_eq!(wiki.get("elsewhere"), None, "{kind}: {need}");
        }
    }
}

#[test]
fn a_named_wiki_that_was_not_copied_says_so_and_offers_its_live_search_first() {
    let (h, dir) = three_wikis();
    let need = format!("check in pst wiki {ASK}");
    let text = agent(&h, &dir, &["route", "--kind", "research", &need]);
    let offer = "wiki: none searched\n  offer: pst was not copied yet: roj wiki update pst\n";
    assert!(text.contains(offer), "{text}");
    let others = "other wikis: ";
    let apart = text.find(others).unwrap_or_else(|| panic!("{text}"));
    assert!(apart < text.find("  notes:errors/").unwrap(), "{text}");

    append_machine_config(
        &h,
        "\n[lookup]\ntool = \"confluence\"\nspaces = [\"OPS\"]\n",
    );
    let routed = route(&h, &dir, "research", &need);
    assert_eq!(routed["known_fix"]["spaces"], json!(["PST"]));
    assert_eq!(routed["known_fix"]["n"], 1);
    // The live search of the wiki that was asked for comes before another wiki's pages.
    assert!(
        routed["next"]
            .as_str()
            .unwrap()
            .starts_with("read known-fix.md"),
        "{routed}"
    );
    // A folder of the person's own has no live wiki behind it.
    let folder = route(&h, &dir, "research", &format!("check in notes wiki {ASK}"));
    assert_eq!(folder.get("known_fix"), None);

    let (code, said) = fails(roj_in(&h, &dir, "work").args(["wiki", "search", &need]));
    assert_eq!(
        (code, &said["error"]["next"]),
        (3, &json!("roj wiki update pst"))
    );
}

#[test]
fn a_named_wiki_with_no_page_says_so_and_shows_the_others_apart() {
    let (h, dir) = three_wikis();
    let need = "check the hive wiki for PermGen";
    for args in [
        &["route", "--kind", "research", need][..],
        &["wiki", "search", need],
    ] {
        let result = run(&h, &dir, args);
        let wiki = result.get("wiki").unwrap_or(&result);
        assert_eq!(wiki["wikis"], json!(["hive"]), "{args:?}");
        assert_eq!(wiki["hits"], json!([]), "{args:?}");
        assert_eq!(of(&wiki["elsewhere"]), ["notes"], "{args:?}");
        let text = agent(&h, &dir, args);
        let own = text.find("wiki: hive  pages: ").unwrap();
        assert!(
            own < text.find("other wikis: notes  pages: ").unwrap(),
            "{text}"
        );
    }
}

#[test]
fn a_search_limited_to_one_wiki_shows_no_other() {
    let (h, dir) = three_wikis();
    let search = |wiki: &str, need: &str| run(&h, &dir, &["wiki", "search", "--wiki", wiki, need]);
    assert_eq!(of(&search("notes", ASK)), ["notes"]);
    let (code, said) =
        fails(roj_in(&h, &dir, "work").args(["wiki", "search", ASK, "--wiki", "PST"]));
    assert_eq!(
        (code, &said["error"]["next"]),
        (3, &json!("roj wiki update pst"))
    );
    let none = search("hive", "PermGen");
    assert_eq!((&none["hits"], none.get("elsewhere")), (&json!([]), None));

    let search = ["wiki", "search", ASK, "--wiki"];
    let (code, said) = fails(roj_in(&h, &dir, "work").args(search).arg("gone"));
    assert_eq!((code, &said["error"]["kind"]), (5, &json!("not-found")));
    let (code, said) = fails(roj_in(&h, &dir, "work").args(search).arg("pst"));
    assert_eq!(
        (code, &said["error"]["next"]),
        (3, &json!("roj wiki update pst"))
    );

    // ADR-0050: a command that names a wiki finds the profile that has it.
    let mut unset = roj_probe(&h);
    unset.current_dir(&dir).env_remove("ROJ_PROFILE");
    let found = ok_json(unset.args(search).arg("notes"));
    assert_eq!(found["profile_from"], "wiki notes");
    let mut unset = roj_probe(&h);
    unset.current_dir(&dir).env_remove("ROJ_PROFILE");
    let (code, said) = fails(unset.args(search).arg("PST"));
    assert_eq!(
        (code, &said["error"]["next"]),
        (3, &json!("roj wiki update pst"))
    );
}
