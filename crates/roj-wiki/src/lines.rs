//! Search lines: for each page the words a person types when they need it. An AI writes them,
//! so what it hands in is checked; the pages they describe say what it may write about.

use crate::cut::{cut, front};
use crate::index::Index;
use crate::read::tokens;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// The most of each that a line holds.
const PHRASES: usize = 4;
const WORDS: usize = 8;
/// Of phrases and words together, counted between spaces.
const ALL_WORDS: usize = 45;
/// Without spaces a whole page is one word, so the length has an end of its own.
const CHARACTERS: usize = 600;

/// How much of a page is shown to whoever writes its line, in characters.
const START: usize = 1400;
const HEADINGS: usize = 300;

/// An address, or a host with a path. A class name such as `java.lang.OutOfMemoryError` and a
/// bare `jdbc:hive2://` are words people type.
static LINK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)://[^\s;,]|\bwww\.\w|\bmailto:|\]\(|\b(?:[a-z0-9-]+\.)+[a-z]{2,}(?::\d+)?/[^\s;,]",
    )
    .ok()
});

/// One page's search line. Its JSON is what an AI hands in and what a file of lines holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// The page's id.
    pub page: String,
    /// The [`version`](crate::Page::version) of the page it was written for.
    pub version: String,
    /// What a person would type or see when the page would help them.
    #[serde(default)]
    pub phrases: Vec<String>,
    /// Other words for the same thing.
    #[serde(default)]
    pub words: Vec<String>,
}

impl Line {
    /// The line with its spaces tidied, or why it is refused. A line with no words is fine: it
    /// says that the page helps with no problem, so nobody is asked about it again.
    pub fn checked(mut self) -> Result<Line, String> {
        for part in self.phrases.iter_mut().chain(&mut self.words) {
            *part = part.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        self.phrases.retain(|p| !p.is_empty());
        self.words.retain(|w| !w.is_empty());
        let text = self.text();
        let count = text.split_whitespace().count();
        let too_many = |n: usize, most: usize, what: &str| {
            (n > most).then(|| format!("it has {n} {what}, and at most {most} fit"))
        };
        let wrong = too_many(self.phrases.len(), PHRASES, "phrases")
            .or_else(|| too_many(self.words.len(), WORDS, "other words"))
            .or_else(|| too_many(count, ALL_WORDS, "words in all"))
            .or_else(|| too_many(text.chars().count(), CHARACTERS, "characters"))
            .or_else(|| {
                text.chars()
                    .any(char::is_control)
                    .then(|| "it holds a control character".into())
            })
            .or_else(|| {
                LINK.as_ref()
                    .is_none_or(|link| link.is_match(&text))
                    .then(|| "it holds a link".into())
            });
        match wrong {
            Some(why) => Err(why),
            None => Ok(self),
        }
    }

    /// Its phrases and words as one text.
    pub fn text(&self) -> String {
        let parts: Vec<&str> = self
            .phrases
            .iter()
            .chain(&self.words)
            .map(String::as_str)
            .collect();
        parts.join("; ")
    }
}

/// What a text of kept lines held beside the lines of the index's pages.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Unplaced {
    /// The lines of pages the index does not have.
    pub gone: Vec<Line>,
    /// How many entries are no line at all.
    pub unreadable: usize,
}

impl Index {
    /// Gives each page its line from a kept text, one JSON line each, in place of any it had.
    /// Read the text before a refresh and put it after, so a line is only called gone when its
    /// page is.
    pub fn put_lines(&mut self, text: &str) -> Unplaced {
        for page in self.pages.values_mut() {
            page.line = None;
        }
        let mut unplaced = Unplaced::default();
        for entry in text.lines().filter(|l| !l.trim().is_empty()) {
            let Ok(line) = serde_json::from_str::<Line>(entry) else {
                unplaced.unreadable += 1;
                continue;
            };
            let Some(page) = self.pages.get_mut(&line.page) else {
                unplaced.gone.push(line);
                continue;
            };
            // Two computers that merged their files may leave two lines for a page.
            let current = page.line.as_ref().is_some_and(|l| l.version == page.hash);
            if !current {
                page.line = Some(line);
            }
        }
        unplaced
    }

    /// Gives one page its line, in place of an older one. It must be written for the page as it
    /// is now, so a line never counts as current for words its writer did not see.
    pub fn put_line(&mut self, line: Line) -> Result<(), String> {
        let line = line.checked()?;
        let Some(page) = self.pages.get_mut(&line.page) else {
            return Err("there is no such page".into());
        };
        if page.hash != line.version {
            return Err("the page is not that version now".into());
        }
        page.line = Some(line);
        Ok(())
    }

    /// The lines of the pages as text to keep, by page id. A page that left is not in the
    /// index, so its line is not in the text; `also` are lines to keep for pages the index
    /// lacks for now.
    pub fn lines_text(&self, also: &[Line]) -> Result<String, serde_json::Error> {
        let mut lines: Vec<&Line> = self
            .pages
            .values()
            .filter_map(|p| p.line.as_ref())
            .chain(also)
            .collect();
        lines.sort_by(|a, b| a.page.cmp(&b.page));
        let mut text = String::new();
        for line in lines {
            text.push_str(&serde_json::to_string(line)?);
            text.push('\n');
        }
        Ok(text)
    }
}

/// What the writer of a page's line is shown of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// The page's first 1,400 characters, without its front matter.
    pub text: String,
    /// The headings of its sections, as many as fit in 300 characters.
    pub headings: Vec<String>,
}

/// The start of a page's text, for whoever writes its line.
pub fn opening(page: &str) -> Opening {
    let mut room = HEADINGS;
    let headings = cut(page)
        .into_iter()
        .filter(|s| s.part.is_none_or(|n| n == 1))
        .filter_map(|s| s.headings.last().cloned())
        .take_while(|h| {
            let length = h.chars().count() + 2;
            let fits = length <= room;
            room = room.saturating_sub(length);
            fits
        })
        .collect();
    Opening {
        text: page[front(page)..]
            .trim_start()
            .chars()
            .take(START)
            .collect(),
        headings,
    }
}

impl Opening {
    /// About how many tokens it costs to read.
    pub fn tokens(&self) -> usize {
        tokens(&self.text) + tokens(&self.headings.join("; "))
    }
}
