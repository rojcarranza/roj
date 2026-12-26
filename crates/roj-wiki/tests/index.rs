//! Intent: the approved plan: "a search first checks which files changed", and the rule "every
//! search line belongs to a page in the same copy (a page that leaves takes its line)".
//! Layer: the library with a real folder, because both are about files that come, change and go.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::disallowed_methods)]

use roj_wiki::{Index, refresh, search};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

const OOM: &str = include_str!("../../../fixtures/wiki/maven/errors/OutOfMemoryError.md");
const CONNECT: &str = include_str!("../../../fixtures/wiki/maven/errors/ConnectException.md");
const PHASE: &str = include_str!("../../../fixtures/wiki/maven/LifecyclePhaseNotFoundException.md");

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

#[derive(Clone, Copy, Debug)]
enum Step {
    Write(usize, usize),
    Delete(usize),
    Line(usize),
    Refresh,
    KeepAndLoad,
}

const FILES: [&str; 2] = ["a.md", "errors/b.md"];

/// Source: the plan's rule on search lines. Every order of three of these steps on two
/// pages that have a line: write either of two texts, delete, give a line, refresh, keep and
/// load. A refresh and a load follow each order.
#[test]
fn a_search_line_never_outlives_or_leaves_its_page() {
    let mut steps = vec![Step::Refresh, Step::KeepAndLoad];
    for f in 0..FILES.len() {
        steps.extend([
            Step::Write(f, 0),
            Step::Write(f, 1),
            Step::Delete(f),
            Step::Line(f),
        ]);
    }
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("errors")).unwrap();
    let mut orders = 0;
    let mut order = Vec::new();
    every_order(&steps, 3, &mut order, &mut |order| {
        run(
            dir.path(),
            &[order, &[Step::Refresh, Step::KeepAndLoad]].concat(),
        );
        orders += 1;
    });
    assert_eq!(orders, 1_000);
}

fn every_order(steps: &[Step], room: usize, order: &mut Vec<Step>, run: &mut impl FnMut(&[Step])) {
    if room == 0 {
        run(order);
        return;
    }
    for s in steps {
        order.push(*s);
        every_order(steps, room - 1, order, run);
        order.pop();
    }
}

fn run(folder: &Path, order: &[Step]) {
    let texts = [CONNECT, PHASE].map(|t| t.lines().take(4).collect::<Vec<_>>().join("\n"));
    let mut index = index(folder);
    // What stands on disk and what was last read, by file; and the text a line was written for.
    let mut disk: [Option<usize>; 2] = [Some(0), Some(1)];
    for (f, name) in FILES.iter().enumerate() {
        fs::write(folder.join(name), &texts[f]).unwrap();
    }
    refresh(&mut index, folder, false).unwrap();
    let mut read = disk;
    let mut line = read;
    for name in FILES {
        assert!(index.set_line(name, name));
    }
    for step in order {
        match *step {
            Step::Write(f, t) => {
                fs::write(folder.join(FILES[f]), &texts[t]).unwrap();
                disk[f] = Some(t);
            }
            Step::Delete(f) => {
                let _ = fs::remove_file(folder.join(FILES[f]));
                disk[f] = None;
            }
            Step::Line(f) => {
                assert_eq!(
                    index.set_line(FILES[f], FILES[f]),
                    read[f].is_some(),
                    "{order:?}"
                );
                line[f] = read[f];
            }
            Step::Refresh => {
                refresh(&mut index, folder, false).unwrap();
                read = disk;
                for f in 0..2 {
                    line[f] = line[f].filter(|_| disk[f].is_some());
                }
            }
            Step::KeepAndLoad => {
                let kept = Index::from_text(&index.to_text().unwrap(), &folder.to_string_lossy());
                assert_eq!(kept, index, "{order:?}");
                index = kept;
            }
        }
        for f in 0..2 {
            let page = index.page(FILES[f]);
            let own = page.and_then(|p| p.line()).map(|l| l.text.as_str());
            assert_eq!(own, line[f].map(|_| FILES[f]), "{order:?} at {step:?}");
            let old = page.is_some_and(roj_wiki::Page::line_is_old);
            assert_eq!(
                old,
                line[f].is_some() && line[f] != read[f],
                "{order:?} at {step:?}"
            );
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
    let other_format = text.replacen("\"format\":1", "\"format\":0", 1);
    assert_ne!(other_format, text);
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
