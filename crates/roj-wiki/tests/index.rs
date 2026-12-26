//! Intent: the approved plan: "a search first checks which files changed", and what of a page is
//! searched and shown.
//! Layer: the library with a real folder, because an index is filled from files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::disallowed_methods)]

use roj_wiki::{Index, refresh, search};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

const OOM: &str = include_str!("../../../fixtures/wiki/maven/errors/OutOfMemoryError.md");

fn index(folder: &Path) -> Index {
    Index::from_text("", &folder.to_string_lossy())
}

fn finds(index: &Index, need: &str) -> bool {
    !search(std::slice::from_ref(index), need, &[], 5).is_empty()
}

/// Gives the file a time an hour ago, so it counts as one that stopped changing.
fn settle(file: &Path) {
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(hour_ago)
        .unwrap();
}

/// Source: the plan's "a search first checks which files changed". A file saved twice within one
/// tick of a coarse clock keeps its size and time, so a fresh file is read once more.
#[test]
fn a_change_is_found_even_when_the_size_and_time_stay() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    let mut index = index(dir.path());
    fs::write(&file, "# A\n\nthe zebra stops\n").unwrap();
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    refresh(&mut index, dir.path(), false).unwrap();
    assert!(finds(&index, "zebra"));

    fs::write(&file, "# A\n\nthe otter stops\n").unwrap();
    let same = fs::File::options().write(true).open(&file).unwrap();
    same.set_modified(time).unwrap();
    let changes = refresh(&mut index, dir.path(), false).unwrap();
    assert_eq!((changes.changed, changes.added, changes.removed), (1, 0, 0));
    assert!(finds(&index, "otter") && !finds(&index, "zebra"));
}

/// Source: `roj wiki update` reads "every page again"; a search trusts the size and time of a
/// file that has settled, which is what lets it take under a second for 5,000 pages.
#[test]
fn a_settled_file_is_read_again_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    let mut index = index(dir.path());
    fs::write(&file, "# A\n\nthe zebra stops\n").unwrap();
    settle(&file);
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    refresh(&mut index, dir.path(), false).unwrap();

    fs::write(&file, "# A\n\nthe otter stops\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(time)
        .unwrap();
    assert!(
        !refresh(&mut index, dir.path(), false)
            .unwrap()
            .worth_keeping
    );
    assert!(finds(&index, "zebra"));
    assert_eq!(refresh(&mut index, dir.path(), true).unwrap().changed, 1);
    assert!(finds(&index, "otter"));
}

/// Source: the independent review of this change. Front matter is about the page and not what it
/// says, yet its words were searched and it could be the line shown.
#[test]
fn front_matter_is_not_searched_and_not_shown() {
    let dir = tempfile::tempdir().unwrap();
    let page = "---\ntitle: Sign-in\nowner: team zebra\n---\n# Login\n\n## Reset\n\nClear the cache.\n\n## Unlock\n\nCall the desk.\n";
    for (name, before) in [("a.md", ""), ("b.md", "\u{feff}")] {
        fs::write(dir.path().join(name), format!("{before}{page}")).unwrap();
    }
    let mut index = index(dir.path());
    refresh(&mut index, dir.path(), false).unwrap();
    assert!(!finds(&index, "zebra"));
    let wikis = [index];
    for need in ["reset the sign-in", "reset the sign-in, owner: team zebra"] {
        let found = search(&wikis, need, &[], 5);
        assert_eq!(found.len(), 2, "{need}");
        for f in found {
            assert_eq!((f.page.title.as_str(), f.page.sections()), ("Sign-in", 2));
            let text = fs::read_to_string(dir.path().join(&f.page.id)).unwrap();
            let hit = f.hit(&text, need, &[]);
            assert_eq!(hit.heading, "Reset", "{need}");
            assert_eq!(hit.line, "Clear the cache.", "{need}");
        }
    }
}

/// Source: the plan's store "rebuilds from the pages at any time": a damaged index, one of
/// another folder and one of another format are filled again and never searched.
#[test]
fn an_index_that_does_not_fit_is_read_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), OOM).unwrap();
    let mut index = index(dir.path());
    refresh(&mut index, dir.path(), false).unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    let text = index.to_text().unwrap();
    assert_eq!(Index::from_text(&text, &root).pages().count(), 1);
    let (before, after) = text.split_once("\"format\":").unwrap();
    let other_format = format!("{before}\"format\":9{after}");
    for (what, text, root) in [
        ("cut short", &text[..text.len() / 2], root.as_str()),
        ("of another folder", &text, "/elsewhere"),
        ("of another format", &other_format, &root),
    ] {
        assert_eq!(Index::from_text(text, root).pages().count(), 0, "{what}");
    }
}

/// Source: the plan's "Words split at punctuation and at capitals inside a name, whole name kept
/// too; title counts 3x, heading 2x".
#[test]
fn a_page_is_found_by_part_of_a_name_and_first_by_its_title() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        (
            "a.md",
            "# Notes\n\nA servlet can answer 401 after a password reset.\n",
        ),
        (
            "b.md",
            "# Notes\n\n## Servlet\n\nIt can answer 401 after a password reset.\n",
        ),
        (
            "c.md",
            "# LoginServlet\n\nIt can answer 401 after a password reset.\n",
        ),
        ("d.md", "# Lunch\n\nSoup on Mondays.\n"),
    ] {
        fs::write(dir.path().join(name), text).unwrap();
    }
    let mut index = index(dir.path());
    refresh(&mut index, dir.path(), false).unwrap();
    let wikis = [index];
    let ids = |need: &str| -> Vec<&str> {
        let found = search(&wikis, need, &[], 5);
        found.iter().map(|f| f.page.id.as_str()).collect()
    };
    assert_eq!(ids("the servlet"), ["c.md", "b.md", "a.md"]);
    assert_eq!(ids("LoginServlet")[0], "c.md");
}

/// Source: the approved plan, "one fitting line": of a long sentence it shows the words that fit.
/// The sentence is the first cause on the page, which names the heap space at its end.
#[test]
fn a_long_sentence_shows_the_part_that_fits_the_search() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), OOM).unwrap();
    let mut index = index(dir.path());
    refresh(&mut index, dir.path(), false).unwrap();
    let need = "Maven fails with java.lang.OutOfMemoryError: Java heap space";
    let wikis = [index];
    let line = search(&wikis, need, &[], 5)[0].hit(OOM, need, &[]).line;
    assert!(line.contains("\"Java heap space\""), "{line}");
    assert!(
        line.starts_with("...") && line.chars().count() <= 160,
        "{line}"
    );
}
