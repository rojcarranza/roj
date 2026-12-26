//! What a search needs of a wiki, kept as text: one line about the wiki, then one a page. It
//! holds each page's words and no page's text, and rebuilds from the pages at any time.

use crate::cut::{about, cut, is_markup};
use crate::words::Words;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Raised whenever the shape below changes, or words are split another way: an index of another
/// format is read as an empty one and filled again.
const FORMAT: u32 = 1;

/// How much more a word counts in the title and in a heading than in the text.
const TITLE: u32 = 3;
const HEADING: u32 = 2;

#[derive(Debug, Serialize, Deserialize)]
struct Header {
    format: u32,
    root: String,
}

/// One wiki's pages, ready to search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Index {
    pub(crate) root: String,
    /// By id, so the same pages always give the same file and the same order of equals.
    pub(crate) pages: BTreeMap<String, Page>,
}

/// One page, without its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The file under the wiki's folder, with forward slashes, such as `ops/login.md`.
    pub id: String,
    pub title: String,
    /// Where people read the page, from `link:` in its front matter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// `version:` in its front matter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// `changed:` in its front matter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
    /// When the file last changed, in seconds since 1970.
    pub modified: u64,
    /// The file's size and time when it was read; none when it could change again within the
    /// same tick of the clock, so the next refresh reads it once more.
    pub(crate) stamp: Option<(u64, u64)>,
    /// A hash of the page's text, to tell whether a search line was written for this text.
    pub(crate) hash: String,
    /// The number of words in each section, a title and a heading counted by their weight.
    pub(crate) lengths: Vec<u32>,
    /// Every word with its sections and counts: `login 0:4 2:1;servlet 1:2`. One text, because
    /// a search reads every page's words, and a list of small values takes five times as long.
    pub(crate) words: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) line: Option<SearchLine>,
}

/// Words that would find a page and do not stand on it, such as a symptom, written by someone
/// who read the page. It lives inside its page's record, so it goes when the page goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchLine {
    pub text: String,
    hash: String,
}

impl Index {
    /// Reads a kept index of the folder `root`. Text that is damaged, of another format or of
    /// another folder gives an empty index, which a refresh fills.
    pub fn from_text(text: &str, root: &str) -> Index {
        parse(text, root).unwrap_or_else(|| Index {
            root: root.to_string(),
            pages: BTreeMap::new(),
        })
    }

    /// The index as text to keep, which [`Index::from_text`] reads back.
    pub fn to_text(&self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string(&Header {
            format: FORMAT,
            root: self.root.clone(),
        })?;
        for page in self.pages.values() {
            text.push('\n');
            text.push_str(&serde_json::to_string(page)?);
        }
        text.push('\n');
        Ok(text)
    }

    /// Every page, by id.
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        self.pages.values()
    }

    pub fn page(&self, id: &str) -> Option<&Page> {
        self.pages.get(id)
    }

    /// Keeps a search line for a page as it stands. False when the wiki has no such page.
    pub fn set_line(&mut self, id: &str, text: &str) -> bool {
        let Some(page) = self.pages.get_mut(id) else {
            return false;
        };
        page.line = Some(SearchLine {
            text: text.to_string(),
            hash: page.hash.clone(),
        });
        true
    }
}

impl Page {
    /// The page's search line.
    pub fn line(&self) -> Option<&SearchLine> {
        self.line.as_ref()
    }

    /// The page has a search line, written for a text it no longer has.
    pub fn line_is_old(&self) -> bool {
        self.line.as_ref().is_some_and(|l| l.hash != self.hash)
    }

    pub fn sections(&self) -> usize {
        self.lengths.len()
    }
}

fn parse(text: &str, root: &str) -> Option<Index> {
    let mut lines = text.lines();
    let header: Header = serde_json::from_str(lines.next()?).ok()?;
    if header.format != FORMAT || header.root != root {
        return None;
    }
    let mut pages = BTreeMap::new();
    for line in lines {
        let page: Page = serde_json::from_str(line).ok()?;
        pages.insert(page.id.clone(), page);
    }
    Some(Index {
        root: header.root,
        pages,
    })
}

/// Reads one page's text into its record.
pub(crate) fn page_of(
    id: &str,
    text: &str,
    modified: u64,
    stamp: Option<(u64, u64)>,
    words: &mut Words,
) -> Page {
    let about = about(text);
    let title = about.title.unwrap_or_else(|| {
        let name = id.rsplit('/').next().unwrap_or(id);
        name.rsplit_once('.').map_or(name, |(stem, _)| stem).into()
    });
    let title_words = words.of(&title);
    let mut lengths = Vec::new();
    let mut counts: BTreeMap<String, BTreeMap<usize, u32>> = BTreeMap::new();
    for (n, section) in cut(text).iter().enumerate() {
        let own: String = section
            .text(text)
            .lines()
            .filter(|l| !is_named(l, section.headings.as_slice(), &title))
            .flat_map(|l| [l, "\n"])
            .collect();
        let mut length = 0;
        for (weight, found) in [
            (1, words.of(&own)),
            (TITLE, title_words.clone()),
            (HEADING, words.of(&section.headings.join(" "))),
        ] {
            for word in found {
                *counts.entry(word).or_default().entry(n).or_default() += weight;
                length += weight;
            }
        }
        lengths.push(length);
    }
    Page {
        id: id.to_string(),
        title,
        link: about.link,
        version: about.version,
        changed: about.changed,
        modified,
        stamp,
        hash: hash(text),
        lengths,
        words: counts
            .iter()
            .map(|(word, places)| {
                let places: Vec<String> = places.iter().map(|(n, c)| format!("{n}:{c}")).collect();
                format!("{word} {}", places.join(" "))
            })
            .collect::<Vec<_>>()
            .join(";"),
        line: None,
    }
}

/// A heading line whose words already count as the title or a heading.
fn is_named(line: &str, headings: &[String], title: &str) -> bool {
    let bare = line.trim_start();
    if !bare.starts_with('#') || !is_markup(line) {
        return false;
    }
    let words = bare.trim_start_matches('#').trim();
    let words: String = words.chars().filter(|c| !matches!(c, '*' | '`')).collect();
    words == title || headings.contains(&words)
}

/// FNV-1a: it tells two texts apart and stays the same from one build to the next, which the
/// standard library's hasher does not promise. It guards against nothing on purpose.
fn hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}
