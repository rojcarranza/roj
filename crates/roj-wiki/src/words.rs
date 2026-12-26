//! Turns text into the words a search compares: stems, without the words every text has.

use regex_lite::Regex;
use rust_stemmers::{Algorithm, Stemmer};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static STOP: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "a an and are as at be but by for from has have if in into is it its of on or that the their \
     then there these this to was were will with i you my we me do does did not no can how what \
     when why which so am im using use get try trying want need any please help"
        .split_whitespace()
        .collect()
});

/// Paths, version numbers and stack frames: they are in almost every error, and say where it
/// happened on one computer, not what a page about it is called.
static NOISE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?:[A-Za-z]:)?(?:[\\/][\w.$-]+){2,}",
        r"\b\d+(?:\.\d+)+\S*",
        r"\bat [\w.$]+\([^)]*\)",
    ]
    .iter()
    .filter_map(|r| Regex::new(r).ok())
    .collect()
});

/// The part of a pasted problem that is compared, in characters.
const NEED: usize = 4000;

/// A need or a search line without what would only add noise.
pub(crate) fn clean(text: &str) -> String {
    let mut text: String = text.chars().take(NEED).collect();
    for noise in NOISE.iter() {
        text = noise.replace_all(&text, " ").into_owned();
    }
    text
}

/// Stems words and remembers them, because a wiki repeats its words thousands of times.
pub(crate) struct Words {
    stemmer: Stemmer,
    seen: HashMap<String, String>,
}

impl Words {
    pub(crate) fn new() -> Words {
        Words {
            stemmer: Stemmer::create(Algorithm::English),
            seen: HashMap::new(),
        }
    }

    /// The stems of a text, in order. A name such as `LoginServlet` counts whole and as its
    /// parts, so a search for either finds it.
    pub(crate) fn of(&mut self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for word in split(text) {
            self.add(word, &mut out);
            let parts = parts(word);
            if parts.len() > 1 {
                for part in parts.into_iter().filter(|p| p.chars().count() > 1) {
                    self.add(part, &mut out);
                }
            }
        }
        out
    }

    fn add(&mut self, word: &str, out: &mut Vec<String>) {
        let lower = word.to_lowercase();
        if STOP.contains(lower.as_str()) {
            return;
        }
        let stemmer = &self.stemmer;
        let stem = self
            .seen
            .entry(lower)
            .or_insert_with_key(|w| stemmer.stem(w).into_owned());
        out.push(stem.clone());
    }
}

/// Words of two or more letters and digits that start with a letter, and numbers of three or
/// more digits, such as an error code.
fn split(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for run in text.split(|c: char| !c.is_alphanumeric()) {
        let letter = run.find(char::is_alphabetic).unwrap_or(run.len());
        let (digits, word) = run.split_at(letter);
        if digits.len() >= 3 {
            out.push(digits);
        }
        if word.chars().nth(1).is_some() {
            out.push(word);
        }
    }
    out
}

/// The parts of a name with capitals inside: `HTTPServer` is `HTTP` and `Server`.
fn parts(word: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let mut starts = vec![0];
    for i in 1..chars.len() {
        let (at, c) = chars[i];
        let before = chars[i - 1].1;
        let next_is_small = chars.get(i + 1).is_some_and(|(_, n)| n.is_lowercase());
        if c.is_uppercase() && (!before.is_uppercase() || next_is_small) {
            starts.push(at);
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, start)| &word[*start..starts.get(i + 1).copied().unwrap_or(word.len())])
        .collect()
}
