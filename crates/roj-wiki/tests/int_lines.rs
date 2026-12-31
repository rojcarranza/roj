//! Intent: the approved plan's part 2: a page has one search line, "the words a person types when
//! they need it"; it is checked, "ranked as one more source", and "a page that leaves takes its
//! line along".
//! Layer: the library, for what a line is and how it is ranked; the pages and their lines are
//! the plan's stored ones for a public wiki.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::disallowed_methods)]

use roj_wiki::{Index, Line, opening, refresh, search};
use std::fs;
use std::path::Path;

const OOM: &str = include_str!("../../../fixtures/wiki/maven/errors/OutOfMemoryError.md");
const PHASE: &str = include_str!("../../../fixtures/wiki/maven/LifecyclePhaseNotFoundException.md");
const CONNECT: &str = include_str!("../../../fixtures/wiki/maven/errors/ConnectException.md");
const DOCKER: &str = include_str!("../../../fixtures/wiki/hive/Setting-Up-Hive-with-Docker.md");

fn line(page: &str, phrases: &[&str], words: &[&str]) -> Line {
    let list = |all: &[&str]| all.iter().map(ToString::to_string).collect();
    Line {
        page: page.into(),
        version: String::new(),
        phrases: list(phrases),
        words: list(words),
    }
}

fn phase_line() -> Line {
    line(
        "phase.md",
        &["mvn command not understood"],
        &["typo in command", "invalid goal"],
    )
}

fn wiki(dir: &Path, pages: &[(&str, &str)]) -> Index {
    for (name, text) in pages {
        fs::write(dir.join(name), text).unwrap();
    }
    let mut index = Index::from_text("", &dir.to_string_lossy());
    refresh(&mut index, dir, false).unwrap();
    index
}

fn version(index: &Index, id: &str) -> String {
    let page = index.pages().find(|p| p.id == id).unwrap();
    page.version().to_string()
}

fn put(index: &mut Index, line: Line) {
    let version = version(index, &line.page);
    index.put_line(Line { version, ..line }).unwrap();
}

fn ids(index: &Index, need: &str) -> Vec<String> {
    let found = search(std::slice::from_ref(index), need, &[], 5);
    found.iter().map(|f| f.page.id.clone()).collect()
}

/// Source: the goal, "so /roj finds the page more often" and "a page without a line is still
/// found by its text".
#[test]
fn a_line_finds_its_page_by_words_the_page_lacks_and_the_others_stay_found() {
    let dir = tempfile::tempdir().unwrap();
    let pages = [("oom.md", OOM), ("phase.md", PHASE), ("net.md", CONNECT)];
    let mut index = wiki(dir.path(), &pages);
    let need = "network trouble";
    assert_eq!(ids(&index, need), Vec::<String>::new());
    let net = line(
        "net.md",
        &["mvn site:run fails on Java 7", "Connection refused"],
        &["IPv6", "network", "socket"],
    );
    put(&mut index, net);
    assert_eq!(ids(&index, need), ["net.md"]);
    assert!(ids(&index, "Java heap space").contains(&"oom.md".to_string()));
}

/// Source: the goal, "refuses a link", and the plan's stored lines, one of which names
/// `jdbc:hive2://`: the beginnings of addresses and the names of classes and files are what
/// people type.
#[test]
fn a_link_is_refused_and_words_that_only_look_like_one_are_not() {
    for link in [
        "see https://wiki.example.com/pages/42",
        "HTTP://10.0.0.7:8080",
        "www.example.com",
        "wiki.example.com/pages/42",
        "wiki.example.com:8443/login",
        "mailto:desk@example.com",
        "[login](../ops/login.md)",
        "ftp://files",
    ] {
        for given in [line("a.md", &[link], &[]), line("a.md", &[], &[link])] {
            assert_eq!(given.checked().unwrap_err(), "it holds a link", "{link}");
        }
    }
    for words in [
        "java.lang.OutOfMemoryError: Java heap space",
        "jdbc:hive2:// connection url",
        "maven-metadata.xml",
        "mvn foo:goal not recognized",
        "TCP/IP and/or I/O",
        "/etc/hosts",
    ] {
        let given = line("a.md", &[words], &[]);
        assert_eq!(given.clone().checked(), Ok(given), "{words}");
    }
}

/// Source: the goal, "up to four phrases and eight other words, at most 45 words a page". A
/// bounded check of every number of phrases and other words around those limits, with one to
/// ten words in each part.
#[test]
fn a_line_has_at_most_four_phrases_eight_words_and_45_words_in_all() {
    for phrases in 0..=6 {
        for words in 0..=10 {
            for each in 1..=10 {
                let part = vec!["word"; each].join(" ");
                let given = line(
                    "a.md",
                    &vec![part.as_str(); phrases],
                    &vec![part.as_str(); words],
                );
                let fits = phrases <= 4 && words <= 8 && (phrases + words) * each <= 45;
                let at = format!("{phrases} phrases, {words} words, {each} in each");
                assert_eq!(given.checked().is_ok(), fits, "{at}");
            }
        }
    }
    // Without spaces a whole page would count as one word.
    assert!(line("a.md", &[&"x".repeat(5000)], &[]).checked().is_err());
}

/// Source: ADR-0048, "a line that is kept is read back as it was written". A bounded check: every
/// text of up to four of the characters that could end a JSON string, a line of the file or a
/// phrase, as a phrase and as another word.
#[test]
fn every_kept_line_is_read_back_as_it_was_saved() {
    const AWKWARD: [char; 9] = ['a', ' ', '"', '\\', '\n', '\u{2028}', '\u{0}', ':', '/'];
    let dir = tempfile::tempdir().unwrap();
    let mut index = wiki(dir.path(), &[("a.md", OOM), ("b.md", PHASE)]);
    let version = version(&index, "a.md");
    put(&mut index, line("b.md", &["invalid goal"], &[]));
    let mut texts = vec![String::new()];
    let mut from = 0;
    for _ in 0..4 {
        let longest = texts.len();
        for n in from..longest {
            texts.extend(AWKWARD.map(|c| format!("{}{c}", texts[n])));
        }
        from = longest;
    }
    assert_eq!(texts.len(), 1 + 9 + 81 + 729 + 6561);
    let (mut kept, mut refused) = (0, 0);
    for text in &texts {
        for (phrases, words) in [(&[text.as_str()][..], &[][..]), (&["b"], &[text.as_str()])] {
            let before = index.lines_text(&[]).unwrap();
            let given = Line {
                version: version.clone(),
                ..line("a.md", phrases, words)
            };
            if index.put_line(given).is_err() {
                refused += 1;
                assert_eq!(index.lines_text(&[]).unwrap(), before, "{text:?}");
                continue;
            }
            kept += 1;
            let saved = index.lines_text(&[]).unwrap();
            assert_eq!(saved.lines().count(), 2, "{text:?}");
            let line_of = |index: &Index| index.pages().next().unwrap().line().cloned().unwrap();
            let written = line_of(&index);
            // Spaces are tidied; nothing else of the words changes.
            let given: Vec<&str> = text.split_whitespace().collect();
            let last = written.phrases.iter().chain(&written.words).next_back();
            let last = last.map(String::as_str).filter(|_| !given.is_empty());
            assert_eq!(last.unwrap_or_default(), given.join(" "), "{text:?}");
            assert_eq!(index.put_lines(&saved).unreadable, 0, "{text:?}");
            assert_eq!(line_of(&index), written, "{text:?}");
            assert_eq!(index.lines_text(&[]).unwrap(), saved, "{text:?}");
        }
    }
    assert!(kept > 5000 && refused > 5000, "{kept} kept, {refused} not");
}

/// Source: the goal, "stores them with page id and version", and a repository two computers
/// write to: a merge can leave two lines for a page, and the one for the page as it is counts,
/// whichever comes first.
#[test]
fn a_page_with_two_lines_keeps_the_one_written_for_it_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let mut index = wiki(dir.path(), &[("phase.md", PHASE)]);
    put(&mut index, phase_line());
    let new = index.lines_text(&[]).unwrap();
    let old = serde_json::to_string(&line("phase.md", &["an older line"], &[])).unwrap() + "\n";
    for text in [format!("{new}{old}"), format!("{old}{new}")] {
        index.put_lines(&text);
        assert_eq!(index.lines_text(&[]).unwrap(), new);
        assert!(!index.pages().next().unwrap().needs_line());
    }
    index.put_lines(&old);
    assert!(index.pages().next().unwrap().needs_line());
}

/// Source: the goal, `next` shows "title, first 1,400 characters and headings"; front matter is
/// about the page and is not shown.
#[test]
fn the_opening_is_the_first_1400_characters_and_the_headings() {
    let page = format!("---\ntitle: Hive in Docker\n---\n{DOCKER}");
    let shown = opening(&page);
    assert_eq!(shown.text.chars().count(), 1400);
    assert!(DOCKER.trim_start().starts_with(&shown.text));
    assert_eq!(shown.headings[0], "Introduction");
    assert!(
        shown
            .headings
            .iter()
            .any(|h| h == "STEP 4: Connect to beeline")
    );
}
