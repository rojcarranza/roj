//! What a search needs of a wiki, kept as text: one line about the wiki, then one a page. It
//! holds each page's words and no page's text, and rebuilds from the pages at any time.

use crate::cut::{about, cut, is_markup};
use crate::lines::Line;
use crate::words::Words;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Raised whenever the shape below changes, or words are split another way: an index of another
/// format is read as an empty one and filled again.
const FORMAT: u32 = 2;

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
    /// From `title:` in the front matter, else the first heading when it is level 1, else the
    /// file's name.
    pub title: String,
    /// Where people read the page, from `link:` in its front matter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// `changed:` in its front matter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
    /// When the file last changed, in seconds since 1970.
    pub modified: u64,
    /// The file's size and time when it was read; none when it could change again within the
    /// same tick of the clock, so the next refresh reads it once more.
    pub(crate) stamp: Option<(u64, u64)>,
    /// A hash of the page's text, to tell whether its text changed. Line ends do not count, so
    /// Git's own on another computer leave the page the version its search line was written for.
    pub(crate) hash: String,
    /// The number of words in each section, a title and a heading counted by their weight.
    pub(crate) lengths: Vec<u32>,
    /// Every word with its sections and counts: `login 0:4 2:1;servlet 1:2`. One text, because
    /// a search reads every page's words, and a list of small values takes five times as long.
    pub(crate) words: String,
    /// The words a person types when they need the page. They are kept apart from the index,
    /// which is made again at any time: an AI was paid to write them.
    #[serde(skip)]
    pub(crate) line: Option<Line>,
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

    /// The page of the file at `id`, a path under the wiki's folder such as `ops/login.md`.
    pub fn page(&self, id: &str) -> Option<&Page> {
        self.pages.get(id)
    }
}

impl Page {
    /// How many sections the page was cut into; [`read`](crate::read) takes one by its place.
    pub fn sections(&self) -> usize {
        self.lengths.len()
    }

    /// Changes whenever the page's text does.
    pub fn version(&self) -> &str {
        &self.hash
    }

    /// Its search line, which may be older than the page.
    pub fn line(&self) -> Option<&Line> {
        self.line.as_ref()
    }

    /// The page has no search line, or one written for an older version of it.
    pub fn needs_line(&self) -> bool {
        self.line.as_ref().is_none_or(|l| l.version != self.hash)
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
            .words(text)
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
        changed: about.changed,
        modified,
        stamp,
        hash: version_of(text),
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

/// The [`version`](crate::Page::version) a page with this text has, for a text no index holds.
// FNV-1a: it tells two texts apart and stays the same from one build to the next, which the
// standard library's hasher does not promise. It guards against nothing on purpose.
pub fn version_of(text: &str) -> String {
    let hash = text
        .split("\r\n")
        .flat_map(|part| [part, "\n"])
        .flat_map(str::bytes)
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}
