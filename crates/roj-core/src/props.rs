//! Intent: the property layer that dod's standard asks of roj. Each property is a sentence of the
//! code or its documents, named above it, and holds for whatever texts are generated.
//! Source: dod's trial of its layers on roj, where no other test noticed 16 planted faults.

use crate::feedback;
use crate::harmless::harmless;
use crate::merge::{File, Resolve, Tree, merge, result_tree};
use crate::{clock, notes, textdiff, view};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::collections::BTreeSet;
use unicode_width::UnicodeWidthStr;

/// Few different lines, so that two texts often share some.
fn text() -> impl Strategy<Value = String> {
    let line = prop_oneof![Just(String::new()), "[a-d ]{0,3}", "- [a-c]{1,2}"];
    prop::collection::vec(line, 0..8).prop_map(|lines| {
        let ended = lines.iter().flat_map(|line| [line.as_str(), "\n"]);
        ended.collect()
    })
}

fn skill(text: &str) -> Tree {
    let data = text.as_bytes().to_vec();
    Tree::from([("SKILL.md".into(), File { data, exec: false })])
}

/// The lines that decide anything: `merge_lines` says that blank ones never do.
fn lines(text: &str) -> BTreeSet<&str> {
    text.lines().filter(|l| !l.trim().is_empty()).collect()
}

/// `old` after the changes that `diff` names, each at the line it says it starts at.
fn applied(diff: &[String], old: &str) -> Vec<String> {
    let mut left = old.lines().map(str::to_string);
    let mut new = Vec::new();
    let mut at = 1;
    for line in diff {
        if let Some(place) = line.strip_prefix("@@ -") {
            let start: usize = place.split(' ').next().unwrap().parse().unwrap();
            new.extend(left.by_ref().take(start - at));
            at = start;
        } else if let Some(taken) = line.strip_prefix('-') {
            assert_eq!(left.next().as_deref(), Some(taken));
            at += 1;
        } else {
            new.push(line.strip_prefix('+').unwrap().to_string());
        }
    }
    new.extend(left);
    new
}

/// What follows a date: a time with numbers a little past those of a clock, and with something
/// put in, taken out or changed at one place. The longest number overflows when it counts hours.
fn almost_a_time() -> impl Strategy<Value = String> {
    let time = "[Tt ][0-2][0-9]:[0-6][0-9](:[0-6][0-9](\\.[0-9]{0,3})?)?\
                (Z|z|[+-][0-2][0-9]:[0-6][0-9])?";
    let put = prop_oneof![Just(String::new()), "[0-9:.+\\-TZé ]", "[0-9]{14,18}"];
    let place = any::<prop::sample::Index>();
    (time, place, 0..=1_usize, put).prop_map(|(mut time, place, taken, put)| {
        let start = place.index(time.len());
        time.replace_range(start..start + taken, &put);
        time
    })
}

/// Whether `time` is one that may follow a date: the signs of one of the latest times a clock
/// shows, and no number past the one in the same place there.
fn is_a_time(time: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit();
    let time = match time.split_once('.') {
        // One digit stands for a fraction of any length.
        Some((clock, rest)) if rest.starts_with(digit) => {
            format!("{clock}.0{}", rest.trim_start_matches(digit))
        }
        _ => time.to_string(),
    };
    let no_later = |latest: &str| {
        let mut numbers = time.split(|c| !digit(c)).zip(latest.split(|c| !digit(c)));
        time.replace(digit, "0") == latest.replace(digit, "0") && numbers.all(|(n, most)| n <= most)
    };
    ["T", "t", " "].iter().any(|start| {
        ["23:59", "23:59:60", "23:59:60.9"].iter().any(|clock| {
            ["", "Z", "z", "+23:59", "-23:59"]
                .iter()
                .any(|zone| no_later(&format!("{start}{clock}{zone}")))
        })
    })
}

/// The same texts on every run, so that no change is refused for a text that main never saw.
fn config() -> ProptestConfig {
    ProptestConfig {
        rng_seed: RngSeed::Fixed(1),
        ..ProptestConfig::default()
    }
}

/// What a person says around a request: the words that speak of comments someone left, in any mix.
fn talk_of_comments() -> impl Strategy<Value = String> {
    let words = prop::sample::select(vec![
        "the reviewer said it is wrong,",
        "address the review comments",
        "changes requested",
        "and the comments on my PR",
        "Copilot suggested a map",
        "resolve the threads,",
        "nit from Priya: 'rename tmp'",
        "Anna reviewed my PR",
        "reply to the reviewer",
        "please",
        "fix",
        "then",
    ]);
    prop::collection::vec(words, 0..4).prop_map(|words| words.join(" "))
}

/// The ways a person asks for a review of a change.
fn asks_for_a_review() -> impl Strategy<Value = String> {
    let ask = prop::sample::select(vec![
        "review",
        "code review, please review",
        "give me feedback on",
        "leave comments on",
        "write a review of",
    ]);
    let whose = prop::sample::select(vec!["my", "this", "the", "Anna's", "my last", "all the"]);
    let change = prop::sample::select(vec![
        "PR",
        "MR",
        "pull request",
        "merge request",
        "changes",
        "commit",
        "branch",
        "diff",
    ]);
    (ask, whose, change).prop_map(|(ask, whose, change)| format!("{ask} {whose} {change}"))
}

proptest! {
    // One fault at one place of a time is rare: of 256 texts, too few hold each kind.
    #![proptest_config(ProptestConfig { cases: 4_096, ..config() })]

    /// Source: issue #296, for every text after a date and not only for times that exist.
    #[test]
    fn a_text_is_read_exactly_when_it_is_a_time(time in almost_a_time()) {
        let read = clock::parse(&format!("2026-12-14{time}"));
        prop_assert_eq!(read.is_some(), is_a_time(&time), "{:?} was read as {:?}", time, read);
    }
}

proptest! {
    #![proptest_config(config())]

    /// Source: `clock.rs`, "RFC 3339 in UTC, parsed back from any offset", for the years 1 to 9999.
    #[test]
    fn a_time_written_reads_back(secs in -62_135_596_800_i64..253_402_300_800) {
        prop_assert_eq!(clock::parse(&clock::rfc3339(secs)), Some(secs));
    }

    /// Source: `textdiff::diff`, "`-` for a line taken out, `+` for one put in, each group after"
    /// a line "naming where it starts", and `changed_lines`, "those taken out plus those put in".
    #[test]
    fn a_diff_applied_to_the_old_text_gives_the_new(old in text(), new in text()) {
        let diff = textdiff::diff(&old, &new);
        prop_assert_eq!(applied(&diff, &old), new.lines().collect::<Vec<_>>());
        let changed = diff.iter().filter(|l| !l.starts_with("@@ ")).count();
        prop_assert_eq!(textdiff::changed_lines(&old, &new), changed);
    }

    /// Source: `notes::merge_lines`, "the other computer's copy, without the lines this computer
    /// deleted since the commit both share, then the lines this computer added".
    #[test]
    fn merged_notes_keep_what_either_added_and_drop_what_either_deleted(
        base in text(), ours in text(), theirs in text(),
    ) {
        let merged = notes::merge_lines(&base, &ours, &theirs);
        let (base, ours, theirs) = (lines(&base), lines(&ours), lines(&theirs));
        let kept = theirs.iter().filter(|l| !base.contains(*l) || ours.contains(*l));
        let added = ours.iter().filter(|l| !base.contains(*l));
        prop_assert_eq!(lines(&merged), kept.chain(added).copied().collect());
    }

    /// Source: `view::cut`, "shortened to at most `room` columns".
    #[test]
    fn a_cut_text_fits_its_room(text in "\\PC{0,30}", room in 1_usize..20) {
        let cut = view::cut(&text, room);
        prop_assert!(cut.width() <= room, "{cut:?} is {} wide", cut.width());
    }

    /// Source: issue #74 and the tech spec's "Control characters": none reaches a terminal, and a
    /// tab stays.
    #[test]
    fn what_is_printed_holds_no_control_character(
        text in "[\\x00-\\x1f\\x7f-\\x9fa-z ]{0,20}",
    ) {
        let printed = harmless(&text);
        prop_assert!(!printed.chars().any(|c| c.is_control() && c != '\t'), "{printed:?}");
    }

    /// Source: ADR 0007, by which a merge keeps the person's edits: with one side unchanged there
    /// is nothing to weigh.
    #[test]
    fn a_merge_with_one_side_unchanged_takes_the_other(base in text(), edited in text()) {
        let scratch = tempfile::tempdir().unwrap();
        let (base, edited) = (skill(&base), skill(&edited));
        for (mine, theirs) in [(&base, &edited), (&edited, &base)] {
            let plans = merge(&base, mine, theirs, None, scratch.path()).unwrap();
            prop_assert_eq!(&result_tree(&plans), &edited);
        }
    }

    /// Source: `merge.rs`, by which a conflict is reported and never written, and a person who
    /// picks a side has none left.
    #[test]
    fn a_picked_side_leaves_no_conflict(
        base in text(), mine in text(), theirs in text(),
        side in prop::sample::select(vec![Resolve::Mine, Resolve::Theirs]),
    ) {
        let scratch = tempfile::tempdir().unwrap();
        let (base, mine, theirs) = (skill(&base), skill(&mine), skill(&theirs));
        let plans = merge(&base, &mine, &theirs, Some(side), scratch.path()).unwrap();
        prop_assert!(plans[0].result.is_some());
    }

    /// Source: issue #299, "with no kind named, a request to review a change is never taken for
    /// comments received", whatever else the person says of comments around it.
    #[test]
    fn a_request_to_review_stays_one_whatever_it_says_of_comments(
        before in talk_of_comments(), ask in asks_for_a_review(), after in talk_of_comments(),
        break_ in prop::sample::select(vec![" ", ", ", ". ", "\n"]),
    ) {
        let need = format!("{before}{break_}{ask}{break_}{after}");
        prop_assert!(!feedback::received(&need), "{need}");
    }
}
