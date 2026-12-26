//! Intent: the approved plan: "no profile sees another's wiki", and "a profile in the
//! computer's own roj.toml names wikis, and a project's file cannot", for the pages and for
//! their search lines (ADR-0048). A bounded check: every way of giving two profiles two wikis,
//! one of them a copy, in the two files. Layer: unit, on the commands
//! themselves, because the end-to-end tests run the program once per case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::commands::route::{RouteArgs, route};
use crate::commands::wiki::{WikiReadArgs, WikiSearchArgs, wiki_list, wiki_read, wiki_search};
use crate::paths::Dirs;
use crate::registry::Ctx;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

const FILES: [&str; 2] = ["machine", "project"];
const PROFILES: [&str; 2] = ["work", "personal"];
const NAMES: [&str; 2] = ["notes", "ops"];
/// A copy of a Confluence space keeps its search lines in its folder, an own one in Roj's.
const COPY: &str = "ops";
const NEED: &str = "the login answers 401 after a password reset";

/// The title of the one page behind a table; no two tables lead to the same page.
fn title(file: &str, profile: &str, name: &str) -> String {
    format!("Login of {file} {profile} {name}")
}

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

fn ctx(base: &Path, profile: &str) -> Ctx {
    Ctx {
        dirs: Dirs {
            config: base.join("machine"),
            data: base.join("data"),
        },
        cwd: base.join("project"),
        root_override: Some(base.join("project")),
        profile_override: Some(profile.into()),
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

/// Every one of the 256 ways to have or leave out a table for two profiles and two names in the
/// computer's file and a project's, seen from both profiles in turn over one data folder.
#[test]
fn a_profile_finds_lists_and_opens_only_the_wikis_the_computer_gives_it() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let slots = slots();
    for [file, profile, name] in &slots {
        let folder = base.join("pages").join(file).join(profile).join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let text = format!("# {}\n\n{NEED}\n", title(file, profile, name));
        std::fs::write(folder.join("login.md"), text).unwrap();
        // The search line of each profile's page has a word that no page has.
        let line = serde_json::json!({"page": "login.md", "version": "", "phrases": [], "words": [word(profile)]});
        let lines = if *name == COPY {
            folder.join("search-lines.jsonl")
        } else {
            let kept = base.join("data/wiki").join(profile);
            std::fs::create_dir_all(&kept).unwrap();
            kept.join(format!("{name}.lines"))
        };
        std::fs::write(lines, format!("{line}\n")).unwrap();
    }
    for dir in FILES {
        std::fs::create_dir_all(base.join(dir)).unwrap();
    }
    for layout in 0..1_u32 << slots.len() {
        let has = |i: usize| layout & (1 << i) != 0;
        for file in FILES {
            let mut text = String::from("version = 1\n");
            for (i, [f, profile, name]) in slots.iter().enumerate() {
                if *f == file && has(i) {
                    let folder = base.join("pages").join(f).join(profile).join(name);
                    let folder = toml_edit::value(folder.to_string_lossy().into_owned());
                    write!(
                        text,
                        "[profiles.{profile}.wikis.{name}]\nfolder = {folder}\n{}",
                        if *name == COPY {
                            "space = \"OPS\"\n"
                        } else {
                            ""
                        }
                    )
                    .unwrap();
                }
            }
            std::fs::write(base.join(file).join("roj.toml"), text).unwrap();
        }
        for profile in PROFILES {
            let ctx = ctx(base, profile);
            let at = format!("layout {layout:#010b}, profile {profile}");
            let own: BTreeSet<String> = (0..slots.len())
                .filter(|i| has(*i) && slots[*i][0] == "machine" && slots[*i][1] == profile)
                .map(|i| title("machine", profile, slots[i][2]))
                .collect();

            let search = WikiSearchArgs {
                need: NEED.into(),
                words: Vec::new(),
            };
            let titles = |w: crate::wiki::WikiPages| -> BTreeSet<String> {
                w.hits.into_iter().map(|h| h.title).collect()
            };
            let found = wiki_search(&ctx, &search).map(|r| titles(r.found));
            assert_eq!(found.unwrap_or_default(), own, "search, {at}");
            for of in PROFILES {
                let search = WikiSearchArgs {
                    need: word(of),
                    words: Vec::new(),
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
                let page = format!("{name}:login.md");
                let read = wiki_read(&ctx, &WikiReadArgs { page }).ok();
                let want = Some(title("machine", profile, name)).filter(|t| own.contains(t));
                assert_eq!(read.map(|r| r.title), want, "read {name}, {at}");
            }
        }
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
    let ctx = ctx(base, "work");
    assert!(route(&ctx, &args("bug", false)).unwrap().wiki.is_some());
    assert!(route(&ctx, &args("bug", true)).unwrap().wiki.is_none());
}
