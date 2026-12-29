//! Opens one page for few tokens: whole up to a size, else one section and the other headings.

use crate::cut::{Section, about, cut};

/// A page up to this size is given whole when only the page is named, in tokens: its reader wants
/// the page, and opening its sections one by one costs a call for each.
const WHOLE: usize = 6000;
/// A page up to this size is given whole even when one of its sections is named, in tokens.
const WHOLE_FOR_SECTION: usize = 1000;
/// The most of one section that is given, in tokens.
const MOST: usize = 2000;
/// The most headings listed beside a section, the nearest ones: a long page's whole list costs
/// more than the section itself.
const HEADINGS: usize = 20;

/// About how many tokens a text costs an AI: one for every four characters.
pub fn tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// What opening a page gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// The page's title heading or front matter title; none when it has neither.
    pub title: Option<String>,
    /// The section's heading; none when the page is given whole.
    pub heading: Option<String>,
    /// The whole page without space at either end, or the one section's text.
    pub text: String,
    /// The text ends before its section does, at this line of the file.
    pub stops_at_line: Option<usize>,
    /// The page's other headings, in the page's order.
    pub others: Vec<Heading>,
    /// How many more there are than the ones listed.
    pub more: usize,
}

/// Another heading of an opened page, to open next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// The place in the page of the first section under it, from 0.
    pub section: usize,
    /// Its own words, without the headings above it; empty for the text above them all.
    pub heading: String,
}

/// Opens a page at a section, or whole when none is named and it is not too long; a longer one
/// opens at its first section. None when the page has no such section.
pub fn read(page: &str, section: Option<usize>) -> Option<Reading> {
    let title = about(page).title;
    let limit = if section.is_some() {
        WHOLE_FOR_SECTION
    } else {
        WHOLE
    };
    if tokens(page) <= limit {
        return Some(Reading {
            title,
            heading: None,
            text: page.trim().to_string(),
            stops_at_line: None,
            others: Vec::new(),
            more: 0,
        });
    }
    let sections = cut(page);
    let at = section.unwrap_or(0);
    let one = sections.get(at)?;
    let (text, stops_at_line) = most(page, one);
    let (others, more) = others(&sections, at);
    Some(Reading {
        title,
        heading: Some(one.heading()),
        text,
        stops_at_line,
        others,
        more,
    })
}

/// The headings nearest to the section at `at`, and how many are left out. The parts of one
/// heading's section are one entry, and the opened section's own heading is not repeated
/// unless it has another part.
fn others(sections: &[Section], at: usize) -> (Vec<Heading>, usize) {
    let mut all: Vec<Heading> = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        let continues = i > 0 && s.part.is_some_and(|n| n > 1);
        if i == at || (continues && i != at + 1) {
            continue;
        }
        let own = s.headings.last().cloned().unwrap_or_default();
        all.push(Heading {
            section: i,
            heading: match s.part.filter(|_| continues) {
                Some(n) => format!("{own} (part {n})").trim_start().to_string(),
                None => own,
            },
        });
    }
    let more = all.len().saturating_sub(HEADINGS);
    let place = all.iter().take_while(|h| h.section < at).count();
    let from = place.saturating_sub(HEADINGS / 2).min(more);
    (all.into_iter().skip(from).take(HEADINGS).collect(), more)
}

/// A section's text up to the most given, ending with a whole line where it can.
fn most(page: &str, section: &Section) -> (String, Option<usize>) {
    let text = section.text(page);
    if tokens(text) <= MOST {
        return (text.trim().to_string(), None);
    }
    let end = text
        .char_indices()
        .nth(MOST * 4)
        .map_or(text.len(), |(i, _)| i);
    let end = text[..end].rfind('\n').map_or(end, |i| i + 1);
    let line = page[..section.start + end].matches('\n').count() + 1;
    (text[..end].trim_end().to_string(), Some(line))
}
