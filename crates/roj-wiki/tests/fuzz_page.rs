//! Intent: a wiki is whatever Markdown files a person points at, and no file stops a search. The
//! fuzz layer that dod's standard asks of a project that reads outside input.
//! Source: the README of this library, for each promise below.

use roj_wiki::{Index, cut, read, refresh, search};
use std::path::Path;

const WIKI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/wiki/maven");

/// What decides where a page is cut. Text of any other bytes hardly ever holds two of these.
const PIECES: [&str; 16] = [
    "\n", "\r\n", "\n\n", "# ", "\n## ", "\n### ", "```", "~~~~", "---\n", "title: ", "<!--",
    "-->", "<pre>", "</pre>", "    ", "\u{feff}",
];

/// Source: "The sections put back together are the page's text, byte for byte."
#[test]
fn any_page_is_cut_into_sections_that_give_it_back() {
    bolero::check!().for_each(|bytes: &[u8]| {
        let mut page = String::new();
        for byte in bytes {
            match (PIECES.get(usize::from(byte % 20)), byte % 20) {
                (Some(piece), _) => page.push_str(piece),
                // Four of these are more than a section holds before it is cut at a paragraph.
                (None, 16) => page.push_str(&"word ".repeat(90)),
                (None, _) => page.push(char::from(*byte)),
            }
        }
        let sections = cut(&page);
        let joined: String = sections.iter().map(|s| s.text(&page)).collect();
        assert_eq!(joined, page);
        for (n, _) in sections.iter().enumerate() {
            assert!(read(&page, Some(n)).is_some());
        }
    });
}

/// Source: "The index is text that you keep where you like", and it is filled again from the files
/// when it is damaged. Each four bytes write one letter of a kept index over another, so that much
/// of the damage still reads as an index.
#[test]
fn a_damaged_index_is_read_searched_and_kept() {
    let mut index = Index::from_text("", WIKI);
    refresh(&mut index, Path::new(WIKI), false).unwrap();
    let kept = index.to_text().unwrap();
    // Without this, a text that never reads as an index would pass below as an empty one.
    assert_eq!(Index::from_text(&kept, WIKI), index);
    let whole: Vec<char> = kept.chars().collect();
    bolero::check!().for_each(|bytes: &[u8]| {
        let mut damaged = whole.clone();
        for [a, b, c, d] in bytes.as_chunks::<4>().0 {
            let to = usize::from(u16::from_be_bytes([*a, *b]));
            let from = usize::from(u16::from_be_bytes([*c, *d]));
            damaged[to % whole.len()] = whole[from % whole.len()];
        }
        let index = Index::from_text(&damaged.iter().collect::<String>(), WIKI);
        let kept = index.to_text().unwrap();
        assert_eq!(Index::from_text(&kept, WIKI), index);
        search(&[index], "a build runs out of memory", &[], 5);
    });
}
