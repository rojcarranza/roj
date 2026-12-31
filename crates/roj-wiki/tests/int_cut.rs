//! Intent: the approved plan: "Cut at headings, long sections at paragraph ends, never inside a
//! code block", and "a page's sections put back together give the page's text".
//! Layer: the library, because both are functions of a page's text.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use roj_wiki::{cut, read};

/// The most characters a section has while there is a paragraph end to cut it at.
const LONG: usize = 1600;

/// What a line of the pages below is. The page is built from these, so what is code is known
/// here without reading Markdown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum L {
    Title,
    Heading,
    Text,
    Blank,
    Ticks,
    Waves,
    Pre,
    PreEnd,
    Indented,
}

const ALL: [L; 9] = [
    L::Title,
    L::Heading,
    L::Text,
    L::Blank,
    L::Ticks,
    L::Waves,
    L::Pre,
    L::PreEnd,
    L::Indented,
];

fn line(kind: L) -> String {
    // Two lines of text are longer than a section may be, so a page of five lines can need cuts.
    let words = "the cache is stale ".repeat(48);
    match kind {
        L::Title => "# Login\n".into(),
        L::Heading => "## Reset\n".into(),
        L::Text => format!("{words}\n"),
        L::Blank => "\n".into(),
        L::Ticks => "```\n".into(),
        L::Waves => "~~~\n".into(),
        L::Pre => "<pre>\n".into(),
        L::PreEnd => "</pre>\n".into(),
        L::Indented => format!("    {words}\n"),
    }
}

/// Which lines continue a code block: every line after the one that opens it, up to and with
/// the one that closes it, or to the end when none does.
fn inside_code(page: &[L]) -> Vec<bool> {
    let mut inside = vec![false; page.len()];
    let mut i = 0;
    while i < page.len() {
        let close = match page[i] {
            L::Ticks => L::Ticks,
            L::Waves => L::Waves,
            L::Pre => L::PreEnd,
            _ => {
                i += 1;
                continue;
            }
        };
        let end = (i + 1..page.len()).find(|j| page[*j] == close);
        let end = end.unwrap_or(page.len() - 1);
        inside[i + 1..=end].fill(true);
        i = end + 1;
    }
    inside
}

fn check(page: &[L], texts: &[String; 9]) {
    let line_of = |k: L| texts[ALL.iter().position(|a| *a == k).unwrap()].as_str();
    let text: String = page.iter().map(|k| line_of(*k)).collect();
    let sections = cut(&text);
    let joined: String = sections.iter().map(|s| s.text(&text)).collect();
    assert_eq!(joined, text, "{page:?}: the sections are not the page");

    let mut starts = Vec::new();
    let mut at = 0;
    for kind in page {
        starts.push(at);
        at += line_of(*kind).len();
    }
    let inside = inside_code(page);
    let is_heading = |i: usize| matches!(page[i], L::Title | L::Heading) && !inside[i];
    for s in &sections[1..] {
        let i = starts.binary_search(&s.start).expect("a cut within a line");
        assert!(!inside[i], "{page:?}: cut inside a code block at line {i}");
        assert!(
            is_heading(i) || (page[i - 1] == L::Blank && page[i] != L::Indented),
            "{page:?}: cut at line {i}, no heading and no paragraph end"
        );
    }
    for i in 0..page.len() {
        // The text since the last heading, or since the page began.
        let above = (0..i).rev().take_while(|j| !is_heading(*j));
        let has_text = above.clone().any(|j| page[j] != L::Blank);
        let starts_here = sections.iter().any(|s| s.start == starts[i]);
        if is_heading(i) && has_text {
            assert!(starts_here, "{page:?}: no cut at the heading on line {i}");
        }
        let ends_paragraph = i > 0 && page[i - 1] == L::Blank && page[i] != L::Blank;
        if ends_paragraph && !inside[i] && page[i] != L::Indented && !is_heading(i) && has_text {
            let own = sections
                .iter()
                .find(|s| s.start < starts[i] && starts[i] < s.end);
            assert!(
                own.is_none_or(|s| s.end - s.start <= LONG + 1),
                "{page:?}: a long section was not cut at the paragraph on line {i}"
            );
        }
    }
}

/// Every page of up to five lines of nine kinds: headings, text, blank lines, two kinds of code
/// fence, a `<pre>` block and indented code. Text lines are long, so pages also need cuts
/// between headings.
#[test]
fn every_short_page_is_cut_whole_and_never_inside_code() {
    let texts = ALL.map(line);
    let mut pages = 0_u32;
    let mut page = Vec::new();
    all_pages(&mut page, 5, &mut |p| {
        check(p, &texts);
        pages += 1;
    });
    // 9 + 9^2 + ... + 9^5.
    assert_eq!(pages, 66_429);
}

fn all_pages(page: &mut Vec<L>, room: usize, check: &mut impl FnMut(&[L])) {
    for kind in ALL {
        page.push(kind);
        check(page);
        if room > 1 {
            all_pages(page, room - 1, check);
        }
        page.pop();
    }
}

/// Source: the independent review of this change. Front matter followed by a heading was a section
/// of its own, and a byte order mark, which some Windows editors write, hid the front matter or
/// the title. Every page of up to four lines is cut at the same places with either in front.
#[test]
fn front_matter_and_a_byte_order_mark_move_no_cut() {
    let texts = ALL.map(line);
    // Long enough that a section would be cut for it, if it counted.
    let tags = "sign-in, ".repeat(100);
    let front = &format!("---\ntitle: Login\ntags: {tags}\n\n# not a heading\n---\n");
    let mut page = Vec::new();
    all_pages(&mut page, 4, &mut |p| {
        let text: String = p
            .iter()
            .map(|k| texts[ALL.iter().position(|a| a == k).unwrap()].as_str())
            .collect();
        for before in ["\u{feff}", front, &format!("\u{feff}{front}")] {
            let mut moved = cut(&text);
            for s in &mut moved {
                s.start += before.len();
                s.end += before.len();
            }
            // What stands in front belongs to the first section.
            moved[0].start = 0;
            assert_eq!(cut(&format!("{before}{text}")), moved, "{before:?} {p:?}");
        }
    });
}

/// Source: the documents' "a section over 1,600 characters is cut where a paragraph ends". An
/// accented letter is one character and two bytes.
#[test]
fn a_section_is_long_by_its_characters_and_not_its_bytes() {
    let page = |each: usize| format!("# Login\n\n{0}\n\n{0}\n", "é".repeat(each));
    assert_eq!(cut(&page(790)).len(), 1);
    assert_eq!(cut(&page(810)).len(), 2);
}

const DOCKER: &str = include_str!("../../../fixtures/wiki/hive/Setting-Up-Hive-with-Docker.md");

/// Source: the approved plan, "a section carries the page title and headings above it". The
/// headings were read off the page; its fences sit in list items too.
#[test]
fn a_section_of_a_real_page_names_the_headings_above_it() {
    let headings: Vec<String> = cut(DOCKER).iter().map(roj_wiki::Section::heading).collect();
    assert_eq!(
        headings,
        [
            "Introduction",
            "Introduction > STEP 1: Pull the image",
            "Introduction > STEP 2: Export the Hive version",
            "Introduction > STEP 3: Launch the HiveServer2 with an embedded Metastore.",
            "Introduction > STEP 4: Connect to beeline",
            "Advanced Setup > Run services > - Metastore (part 1)",
            "Advanced Setup > Run services > - Metastore (part 2)",
            "Advanced Setup > Run services > - HiveServer2",
            "Advanced Setup > Run services > - HiveServer2, Metastore",
            "Advanced Setup > Usage",
        ]
    );
}

/// Source: the approved plan, "prints a page of up to about 1,000 tokens whole, else its
/// matching section (at most 2,000)", at about four characters a token.
#[test]
fn a_page_is_given_whole_up_to_its_limit_and_a_section_up_to_two_thousand() {
    let words = |n: usize| "word ".repeat(n / 5);
    let whole = read(&format!("# Login\n\n{}", words(3990)), Some(7)).unwrap();
    assert_eq!(whole.heading, None);
    assert!(whole.text.starts_with("# Login"));

    // Source: ADR-0051, "a page opened without a section number comes whole up to about 6,000
    // tokens"; four characters a token.
    let filler = |tokens: usize| format!("{}\n", words(95)).repeat(tokens * 4 / 96);
    let middle = format!("# Login\n\nabout\n\n## Reset\n\n{}", filler(5900));
    assert_eq!(read(&middle, None).unwrap().text, middle.trim());
    let named = read(&middle, Some(1)).unwrap();
    assert_eq!(named.heading.as_deref(), Some("Reset"));
    let over = format!("# Login\n\nabout\n\n## Reset\n\n{}", filler(6100));
    let first = read(&over, None).unwrap();
    assert_eq!(first.text, "# Login\n\nabout");
    assert_eq!(first.others[0].heading, "Reset");

    let long = format!(
        "# Login\n\nabout\n\n## Reset\n\n{}last line\n",
        format!("{}\n", words(95)).repeat(100)
    );
    let one = read(&long, Some(1)).unwrap();
    assert_eq!(one.heading.as_deref(), Some("Reset"));
    let given = one.text.chars().count();
    assert!((7900..=8000).contains(&given), "{given} characters");
    assert!(!one.text.contains("last line"));
    // The line the text goes on at is the first one not given.
    let next = one.stops_at_line.unwrap();
    let shown: usize = one.text.lines().count();
    assert_eq!(next, 4 + shown + 1);
    assert_eq!(read(&long, Some(2)), None);
}
