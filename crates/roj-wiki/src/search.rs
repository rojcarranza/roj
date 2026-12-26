//! Ranks sections against a need and a few search lines (BM25), and adds the ranks up.

use crate::cut::{Section, cut, is_markup};
use crate::index::{Index, Page};
use crate::words::{Words, clean};
use std::collections::{BTreeSet, HashMap};

/// BM25's usual constants: how soon a repeated word stops adding, and how much length counts.
const K1: f64 = 1.2;
const B: f64 = 0.75;

/// Added to a rank before it is turned over, so one list's first place does not beat a page
/// that every list has near its top.
const SMOOTH: f64 = 10.0;

/// The longest line printed for a hit, in characters.
const LINE: usize = 160;

/// One section, the best of its page.
#[derive(Debug, Clone, Copy)]
pub struct Found<'a> {
    /// The place of its wiki in the list searched.
    pub wiki: usize,
    /// The page that fits, as the index keeps it: without its text.
    pub page: &'a Page,
    /// The section's place in its page, from 0.
    pub section: usize,
}

/// What a person sees of a hit, read from the page's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// The section's headings as one line, as [`Section::heading`](crate::Section::heading) gives them.
    pub heading: String,
    /// The one line that shares most with the search.
    pub line: String,
}

/// Finds the pages that fit best, at most `limit`, each by its best section. The need and each
/// line rank the pages on their own, once by their sections and once by their search lines where
/// any page has one. A page's places are added up as 1 / (10 + place): a line of the wrong words
/// costs little, and no list has to be weighed against another.
pub fn search<'a>(
    wikis: &'a [Index],
    need: &str,
    lines: &[String],
    limit: usize,
) -> Vec<Found<'a>> {
    let mut words = Words::new();
    let queries: Vec<BTreeSet<String>> = std::iter::once(need)
        .chain(lines.iter().map(String::as_str))
        .map(|q| words.of(&clean(q)).into_iter().collect())
        .collect();
    let pages: Vec<(usize, &Page)> = wikis
        .iter()
        .enumerate()
        .flat_map(|(w, index)| index.pages.values().map(move |p| (w, p)))
        .collect();
    let scores = [
        score(&pages, &queries),
        score_lines(&pages, &queries, &mut words),
    ];

    let mut places = vec![0.0; pages.len()];
    let mut best = vec![Vec::new(); pages.len()];
    for (by_line, of_query) in scores[0]
        .iter()
        .map(|s| (false, s))
        .chain(scores[1].iter().map(|s| (true, s)))
    {
        let mut order: Vec<(usize, f64)> = of_query
            .iter()
            .enumerate()
            .map(|(p, sections)| (p, sections.iter().copied().fold(0.0, f64::max)))
            .filter(|(_, top)| *top > 0.0)
            .collect();
        // A stable sort, so equal pages keep the order of their names.
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (place, (p, top)) in order.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let place = (place + 1) as f64;
            places[*p] += 1.0 / (SMOOTH + place);
            if by_line {
                // It says which page, and nothing of where in the page.
                continue;
            }
            let sums: &mut Vec<f64> = &mut best[*p];
            sums.resize(of_query[*p].len(), 0.0);
            for (sum, own) in sums.iter_mut().zip(&of_query[*p]) {
                *sum += own / top;
            }
        }
    }
    let mut order: Vec<usize> = (0..pages.len()).filter(|p| places[*p] > 0.0).collect();
    order.sort_by(|a, b| places[*b].total_cmp(&places[*a]));
    order
        .into_iter()
        .take(limit)
        .map(|p| Found {
            wiki: pages[p].0,
            page: pages[p].1,
            section: first_best(&best[p]),
        })
        .collect()
}

fn first_best(sums: &[f64]) -> usize {
    let mut at = 0;
    for (i, sum) in sums.iter().enumerate() {
        if *sum > sums[at] {
            at = i;
        }
    }
    at
}

/// A word's counts, as page, section and count.
type Counts = Vec<(usize, usize, f64)>;
/// One query's scores, by page and section.
type Scores = Vec<Vec<f64>>;

/// Every section's BM25 score, by query, page and section.
fn score(pages: &[(usize, &Page)], queries: &[BTreeSet<String>]) -> Vec<Scores> {
    let mut found: HashMap<&str, Counts> = queries
        .iter()
        .flatten()
        .map(|w| (w.as_str(), Vec::new()))
        .collect();
    for (p, (_, page)) in pages.iter().enumerate() {
        for entry in page.words.split(';') {
            let Some((word, places)) = entry.split_once(' ') else {
                continue;
            };
            let Some(counts) = found.get_mut(word) else {
                continue;
            };
            for place in places.split(' ') {
                if let Some((s, n)) = place.split_once(':')
                    && let (Ok(s), Ok(n)) = (s.parse::<usize>(), n.parse::<f64>())
                    && s < page.lengths.len()
                {
                    counts.push((p, s, n));
                }
            }
        }
    }
    let lengths: Vec<&[u32]> = pages.iter().map(|(_, p)| p.lengths.as_slice()).collect();
    bm25(&lengths, &found, queries)
}

/// Every page's BM25 score by its title and search line, each page as one section. A page with no
/// line counts by its title; none counts when no page has a line, so the text alone decides.
fn score_lines(
    pages: &[(usize, &Page)],
    queries: &[BTreeSet<String>],
    words: &mut Words,
) -> Vec<Scores> {
    if pages.iter().all(|(_, p)| p.line.is_none()) {
        return Vec::new();
    }
    let mut found: HashMap<&str, Counts> = queries
        .iter()
        .flatten()
        .map(|w| (w.as_str(), Vec::new()))
        .collect();
    let mut lengths = Vec::new();
    for (p, (_, page)) in pages.iter().enumerate() {
        let mut own = words.of(&page.title);
        own.extend(page.line.iter().flat_map(|l| words.of(&l.text())));
        lengths.push([size(own.len())]);
        let mut counts: HashMap<&str, f64> = HashMap::new();
        for word in &own {
            *counts.entry(word).or_default() += 1.0;
        }
        for (word, n) in counts {
            if let Some(counts) = found.get_mut(word) {
                counts.push((p, 0, n));
            }
        }
    }
    let lengths: Vec<&[u32]> = lengths.iter().map(<[u32; 1]>::as_slice).collect();
    bm25(&lengths, &found, queries)
}

/// The BM25 score of every section, from the sections' lengths and the words' counts.
fn bm25(
    lengths: &[&[u32]],
    found: &HashMap<&str, Counts>,
    queries: &[BTreeSet<String>],
) -> Vec<Scores> {
    let sections: u32 = lengths.iter().map(|p| size(p.len())).sum();
    let sections = f64::from(sections);
    let all: f64 = lengths
        .iter()
        .flat_map(|p| p.iter().map(|n| f64::from(*n)))
        .sum();
    let average = all / sections.max(1.0);

    let blank: Scores = lengths.iter().map(|p| vec![0.0; p.len()]).collect();
    queries
        .iter()
        .map(|query| {
            let mut scores = blank.clone();
            for counts in query.iter().filter_map(|w| found.get(w.as_str())) {
                let holding = f64::from(size(counts.len()));
                let rare = (1.0 + (sections - holding + 0.5) / (holding + 0.5)).ln();
                for (p, s, n) in counts {
                    let length = f64::from(lengths[*p][*s]) / average;
                    scores[*p][*s] += rare * n * (K1 + 1.0) / (n + K1 * (1.0 - B + B * length));
                }
            }
            scores
        })
        .collect()
}

fn size(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Found<'_> {
    /// Reads the hit's heading and fitting line from the page's text. The page may have changed
    /// since it was searched, so a section it no longer has reads as its last.
    pub fn hit(&self, text: &str, need: &str, lines: &[String]) -> Hit {
        let sections = cut(text);
        let Some(section) = sections.get(self.section).or(sections.last()) else {
            return Hit {
                heading: String::new(),
                line: String::new(),
            };
        };
        Hit {
            heading: section.heading(),
            line: fitting_line(section, text, need, lines),
        }
    }
}

/// The sentence of the section with the most words of the search; the first when none has any.
fn fitting_line(section: &Section, text: &str, need: &str, lines: &[String]) -> String {
    let mut words = Words::new();
    let wanted: BTreeSet<String> = std::iter::once(need)
        .chain(lines.iter().map(String::as_str))
        .flat_map(|q| words.of(&clean(q)))
        .collect();
    let mut best = ("", 0);
    for sentence in section
        .words(text)
        .lines()
        .filter(|l| !is_markup(l))
        .flat_map(|l| l.split_inclusive(". "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let own: BTreeSet<String> = words.of(sentence).into_iter().collect();
        let shared = own.intersection(&wanted).count();
        if best.0.is_empty() || shared > best.1 {
            best = (sentence, shared);
        }
    }
    shorten(best.0, &wanted, &mut words)
}

/// A line that is too long keeps the run of whole words that shares most with the search, so the
/// words that made it fit are seen.
fn shorten(line: &str, wanted: &BTreeSet<String>, words: &mut Words) -> String {
    if line.chars().count() <= LINE {
        return line.to_string();
    }
    // Room for the dots at both ends.
    let room = LINE - 6;
    let parts: Vec<(&str, usize, Vec<String>)> = line
        .split_whitespace()
        .map(|w| {
            let mut own = words.of(w);
            own.retain(|w| wanted.contains(w));
            (w, w.chars().count() + 1, own)
        })
        .collect();
    let mut best = (0, 0, 0);
    let (mut end, mut length) = (0, 0);
    for start in 0..parts.len() {
        while end < parts.len() && length + parts[end].1 <= room + 1 {
            length += parts[end].1;
            end += 1;
        }
        let shared: BTreeSet<&String> = parts[start..end].iter().flat_map(|p| &p.2).collect();
        if end > start && (shared.len() > best.2 || best.1 == 0) {
            best = (start, end, shared.len());
        }
        if end > start {
            length -= parts[start].1;
        } else {
            end += 1;
        }
    }
    let (start, end, _) = best;
    if end == 0 {
        // Every word is longer than a line, such as an encoded picture.
        let cut: String = line.chars().take(room).collect();
        return cut + "...";
    }
    let shown: Vec<&str> = parts[start..end].iter().map(|p| p.0).collect();
    format!(
        "{}{}{}",
        if start > 0 { "..." } else { "" },
        shown.join(" "),
        if end < parts.len() { "..." } else { "" }
    )
}
