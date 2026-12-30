//! Intent: the approved plan: "no profile sees another's wiki", and "a profile in the
//! computer's own roj.toml names wikis, and a project's file cannot", for the pages and for
//! their search lines (ADR-0048), also of a copied space (ADR-0049). A bounded check: every way
//! of giving two profiles two wikis in the two files. With no profile set (issue #220, ADR-0050)
//! a name opens the wiki of the one profile that has it, and no answer names another's. A search
//! of one named wiki keeps the profile's other wikis apart (issue #221). Layer: unit, on the commands
//! themselves, because the end-to-end tests run the program once per case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::cheap_child::{Git, ran_cheaply};
use crate::commands::route::{RouteArgs, route};
use crate::commands::wiki::{WikiReadArgs, WikiSearchArgs, wiki_list, wiki_read, wiki_search};
use crate::error::Kind;
use crate::paths::Dirs;
use crate::profile::Named;
use crate::registry::Ctx;
use crate::wiki::WikiPages;
use crate::wiki_copy::marker::Marker;
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

const FILES: [&str; 2] = ["machine", "project"];
const PROFILES: [&str; 2] = ["work", "personal"];
const NAMES: [&str; 2] = ["notes", "ops"];
const NEED: &str = "the login answers 401 after a password reset";

/// The title of the one page behind a table; no two tables lead to the same page.
fn title(file: &str, profile: &str, name: &str) -> String {
    format!("Login of {file} {profile} {name}")
}

/// A word that only the search lines of this profile's pages have.
fn word(profile: &str) -> String {
    format!("flamingo{profile}")
}

fn slots() -> Vec<[&'static str; 3]> {
    let mut all = Vec::new();
    for file in FILES {
        for profile in PROFILES {
            all.extend(NAMES.map(|name| [file, profile, name]));
        }
    }
    all
}

fn ctx(base: &Path, profile: Option<&str>) -> Ctx {
    Ctx {
        dirs: Dirs {
            config: base.join("machine"),
            data: base.join("data"),
        },
        cwd: base.join("project"),
        root_override: Some(base.join("project")),
        profile_override: profile.map(str::to_string),
        folder_names_project: true,
        progress: crate::progress::FetchProgress::default(),
    }
}

fn args(kind: &str, no_terminal: bool) -> RouteArgs {
    RouteArgs {
        need: NEED.into(),
        kind: Some(kind.into()),
        limit: 5,
        host: None,
        refresh: false,
        no_terminal,
        words: Vec::new(),
    }
}

fn lines(profile: &str, page: &str) -> String {
    let line = json!({"page": page, "version": "", "phrases": [], "words": [word(profile)]});
    format!("{line}\n")
}

/// What a wiki's table says of it, once its one page and that page's search line are there.
type Table = fn(base: &Path, slot: [&str; 3]) -> String;

fn folder_of_pages(base: &Path, [file, profile, name]: [&str; 3]) -> String {
    let folder = base.join("pages").join(file).join(profile).join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let text = format!("# {}\n\n{NEED}\n", title(file, profile, name));
    std::fs::write(folder.join("login.md"), text).unwrap();
    let kept = base.join("data/wiki").join(profile);
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(
        kept.join(format!("{name}.lines")),
        lines(profile, "login.md"),
    )
    .unwrap();
    let folder = toml_edit::value(folder.to_string_lossy().into_owned());
    format!("folder = {folder}\n")
}

/// A space and, for the computer's own table, the copy an update would have left of it.
fn copied_space(base: &Path, [file, profile, name]: [&str; 3]) -> String {
    let home = base.join("data/wiki-copies").join(profile).join(name);
    let folder = home.join("copies/c1");
    if file == "machine" {
        std::fs::create_dir_all(folder.join("OPS")).unwrap();
        let marker = Marker::new("OPS", "https://wiki.example.com", 1);
        std::fs::write(folder.join("roj-wiki.toml"), marker.text().unwrap()).unwrap();
        let text = format!("# {}\n\n{NEED}\n", title(file, profile, name));
        std::fs::write(folder.join("OPS/login.md"), text).unwrap();
        let lines = lines(profile, "OPS/login.md");
        std::fs::write(folder.join("search-lines.jsonl"), lines).unwrap();
        std::fs::write(home.join("current"), "c1").unwrap();
    }
    "tool = \"confluence\"\nspace = \"OPS\"\nrepo = \"https://git.example.com/copy.git\"\n".into()
}

#[test]
fn a_profile_finds_lists_and_opens_only_the_wikis_the_computer_gives_it() {
    let test = "commands::wikis_stay_apart::a_profile_finds_lists_and_opens_only_the_wikis_the_computer_gives_it";
    if ran_cheaply(test, Git::Missing) {
        return;
    }
    every_layout(folder_of_pages, "login.md");
}

#[test]
fn a_profile_finds_lists_and_opens_only_the_copies_the_computer_gives_it() {
    let test = "commands::wikis_stay_apart::a_profile_finds_lists_and_opens_only_the_copies_the_computer_gives_it";
    if ran_cheaply(test, Git::Missing) {
        return;
    }
    every_layout(copied_space, "OPS/login.md");
}

/// Every one of the 256 ways to have or leave out a table for two profiles and two names in the
/// computer's file and a project's, seen from both profiles in turn over one data folder.
fn every_layout(table: Table, file_name: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let slots = slots();
    let tables: Vec<String> = slots.iter().map(|slot| table(base, *slot)).collect();
    for dir in FILES {
        std::fs::create_dir_all(base.join(dir)).unwrap();
    }
    for layout in 0..1_u32 << slots.len() {
        let has = |i: usize| layout & (1 << i) != 0;
        for file in FILES {
            let mut text = String::from("version = 1\n");
            for (i, [f, profile, name]) in slots.iter().enumerate() {
                if *f == file && has(i) {
                    let table = &tables[i];
                    write!(text, "[profiles.{profile}.wikis.{name}]\n{table}").unwrap();
                }
            }
            std::fs::write(base.join(file).join("roj.toml"), text).unwrap();
        }
        for profile in PROFILES {
            let ctx = ctx(base, Some(profile));
            let at = format!("layout {layout:#010b}, profile {profile}");
            let own: BTreeSet<String> = (0..slots.len())
                .filter(|i| has(*i) && slots[*i][0] == "machine" && slots[*i][1] == profile)
                .map(|i| title("machine", profile, slots[i][2]))
                .collect();

            let search = WikiSearchArgs {
                need: NEED.into(),
                words: Vec::new(),
                wiki: None,
            };
            let titles = |w: WikiPages| -> BTreeSet<String> {
                w.hits.into_iter().map(|h| h.title).collect()
            };
            let found = wiki_search(&ctx, &search).map(|r| titles(r.found));
            assert_eq!(found.unwrap_or_default(), own, "search, {at}");
            for of in PROFILES {
                let search = WikiSearchArgs {
                    need: word(of),
                    words: Vec::new(),
                    wiki: None,
                };
                let found = wiki_search(&ctx, &search).map(|r| titles(r.found));
                let want = if of == profile {
                    own.clone()
                } else {
                    BTreeSet::new()
                };
                assert_eq!(found.unwrap_or_default(), want, "lines of {of}, {at}");
            }
            let planned = route(&ctx, &args("bug", false)).unwrap().wiki;
            assert_eq!(planned.is_some(), !own.is_empty(), "route, {at}");
            assert_eq!(planned.map(titles).unwrap_or_default(), own, "route, {at}");
            assert_eq!(
                wiki_list(&ctx).unwrap().wikis.len(),
                own.len(),
                "list, {at}"
            );
            for name in NAMES {
                one_wiki_is_kept_apart(&ctx, profile, name, &own, &at);
                let page = format!("{name}:{file_name}");
                let read = wiki_read(&ctx, &WikiReadArgs { page, whole: false }).ok();
                let want = Some(title("machine", profile, name)).filter(|t| own.contains(t));
                assert_eq!(read.map(|r| r.title), want, "read {name}, {at}");
            }
        }
        let machine_has = |profile: &str, name: &str| {
            let slot = ["machine", profile, name];
            (0..slots.len()).any(|i| has(i) && slots[i] == slot)
        };
        for name in NAMES {
            let at = format!("layout {layout:#010b}, {name} with no profile set");
            let owners: Vec<&str> = PROFILES
                .into_iter()
                .filter(|p| machine_has(p, name))
                .collect();
            let mut unset = ctx(base, None);
            let found = unset.find_profile(Named::Wiki(name), "wiki list");
            let page = format!("{name}:{file_name}");
            let read = wiki_read(&unset, &WikiReadArgs { page, whole: false }).ok();
            let titled = read.map(|r| r.title);
            if let [owner] = owners[..] {
                assert_eq!(found.unwrap().unwrap().profile, owner, "{at}");
                assert_eq!(titled, Some(title("machine", owner, name)), "{at}");
                continue;
            }
            let refused = found.expect_err(&at);
            let kind = if owners.is_empty() {
                Kind::NotFound
            } else {
                Kind::Conflict
            };
            assert_eq!((refused.kind, titled), (kind, None), "{at}");
            let said = format!("{} {}", refused.message, refused.next.unwrap());
            let other = NAMES.into_iter().find(|n| *n != name).unwrap();
            assert!(!said.contains(other), "{at}: {said}");
        }
    }
}

/// Source: issue #221 and ADR-0054: a search limited to one wiki gives that wiki's pages and no
/// other's; a request that names one gives its pages first, and the profile's others apart and
/// only when it has none. `own` holds the titles this profile may see.
fn one_wiki_is_kept_apart(ctx: &Ctx, profile: &str, name: &str, own: &BTreeSet<String>, at: &str) {
    let titles =
        |w: &WikiPages| -> BTreeSet<String> { w.hits.iter().map(|h| h.title.clone()).collect() };
    let title = |name: &str| title("machine", profile, name);
    let there = own.contains(&title(name));
    let other = NAMES.into_iter().find(|n| *n != name).unwrap();
    // Words of both pages, of the other wiki's page alone, and of neither.
    for words in [NEED, other, "zebra"] {
        let has = |name: &str| words == NEED || words == name;
        let at = format!("{words} in {name}, {at}");
        let limited = WikiSearchArgs {
            need: words.into(),
            words: Vec::new(),
            wiki: Some(name.into()),
        };
        let found = wiki_search(ctx, &limited).ok().map(|r| r.found);
        assert_eq!(found.is_some(), there, "limited, {at}");
        if let Some(found) = &found {
            let want = [title(name)].into_iter().filter(|_| has(name)).collect();
            assert_eq!(titles(found), want, "limited, {at}");
            assert!(found.elsewhere.is_none(), "limited, {at}");
        }

        let mut asks = args("research", false);
        asks.need = format!("check in the {name} wiki for {words}");
        let Some(routed) = route(ctx, &asks).unwrap().wiki else {
            assert!(own.is_empty(), "named, {at}");
            continue;
        };
        if !there {
            // The profile has no such wiki, so the words ask for the one it has.
            assert!(titles(&routed).is_subset(own), "not there, {at}");
            continue;
        }
        let want: BTreeSet<String> = [title(name)].into_iter().filter(|_| has(name)).collect();
        assert_eq!(titles(&routed), want, "named, {at}");
        let apart = routed.elsewhere.as_deref().map(titles).unwrap_or_default();
        let others = [title(other)].into_iter();
        let shown = others.filter(|t| want.is_empty() && has(other) && own.contains(t));
        assert_eq!(apart, shown.collect(), "apart, {at}");
    }
}

/// Source: the plan's scope, the mode for hosts with no terminal is left out: the skill cannot
/// open a page there, so its plan names none.
#[test]
fn a_host_with_no_terminal_is_given_no_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    for dir in ["machine", "project", "pages"] {
        std::fs::create_dir(base.join(dir)).unwrap();
    }
    std::fs::write(base.join("pages/login.md"), format!("# Login\n\n{NEED}\n")).unwrap();
    let folder = toml_edit::value(base.join("pages").to_string_lossy().into_owned());
    let table = format!("version = 1\n[profiles.work.wikis.notes]\nfolder = {folder}\n");
    std::fs::write(base.join("machine/roj.toml"), table).unwrap();
    let ctx = ctx(base, Some("work"));
    assert!(route(&ctx, &args("bug", false)).unwrap().wiki.is_some());
    assert!(route(&ctx, &args("bug", true)).unwrap().wiki.is_none());
}
