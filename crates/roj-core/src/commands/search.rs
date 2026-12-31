//! `roj search`: registered skills by text, and with `--known` the built-in index and the
//! registered tools (tech spec, `roj search`). It ranks by plain word match and reads no
//! network; routing's ranking arrives with `roj route`.

use crate::error::{Error, Kind, Result};
use crate::index::INDEX;
use crate::manifest::Manifest;
use crate::output::Report;
use crate::registry::{Ctx, skills_in};
use crate::state::State;
use crate::tool;
use crate::view::{Cell, Mark, Row, View, plural};
use serde::Serialize;
use std::fmt::Write as _;

pub struct SearchArgs {
    pub text: String,
    /// Also the built-in index of known collections, and registered tools.
    pub known: bool,
    /// Also registered tools.
    pub tools: bool,
    pub limit: usize,
}

pub fn search(ctx: &Ctx, args: &SearchArgs) -> Result<SearchResult> {
    let terms = words(&args.text);
    if terms.is_empty() {
        return Err(
            Error::new(Kind::Usage, "say what to search for").next("roj search \"test first\"")
        );
    }
    let mut matches: Vec<Match> = Vec::new();
    let mut registered_sources: Vec<String> = Vec::new();
    for scope in ctx.scopes() {
        registered_sources.extend(
            Manifest::load(&scope.manifest)?
                .sources()
                .into_iter()
                .map(|s| s.name),
        );
        for info in skills_in(ctx, &scope)? {
            let score = score(&terms, &info.name, &info.description);
            if score > 0.0 && !matches.iter().any(|m| m.name == info.name) {
                matches.push(Match {
                    name: info.name,
                    kind: "skill".into(),
                    source: Some(info.source),
                    registered: true,
                    state: Some(info.state),
                    score,
                    about: info.description,
                });
            }
        }
    }
    if args.known {
        for k in INDEX {
            let text = format!("{} {}", k.repo, k.about);
            let score = score(&terms, k.name, &text);
            if score > 0.0 {
                matches.push(Match {
                    name: k.name.into(),
                    kind: "collection".into(),
                    source: Some(k.repo.into()),
                    registered: registered_sources.iter().any(|s| s == k.name),
                    state: None,
                    score,
                    about: k.about.into(),
                });
            }
        }
    }
    if args.known || args.tools {
        for t in tool::all_tools(ctx)? {
            let score = score(&terms, &t.name, &t.use_line);
            if score > 0.0 && !matches.iter().any(|m| m.name == t.name) {
                matches.push(Match {
                    name: t.name.clone(),
                    kind: "tool".into(),
                    source: t.source.clone(),
                    registered: true,
                    state: None,
                    score,
                    about: t.use_line.clone(),
                });
            }
        }
    }
    matches.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.name.cmp(&b.name))
    });
    matches.truncate(args.limit.max(1));
    Ok(SearchResult {
        text: args.text.clone(),
        matches,
    })
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub text: String,
    pub matches: Vec<Match>,
}

#[derive(Debug, Serialize)]
pub struct Match {
    pub name: String,
    /// `skill`, `collection` (from the built-in index) or `tool`.
    pub kind: String,
    /// A skill's or tool's source, or a known collection's repository.
    pub source: Option<String>,
    pub registered: bool,
    pub state: Option<State>,
    /// From 0 to 1: the share of the words found, a word in the name counting more.
    pub score: f64,
    pub about: String,
}

impl Report for SearchResult {
    fn view(&self, v: &mut View) {
        if self.matches.is_empty() {
            v.answer(Mark::Nothing, format!("No matches for \"{}\"", self.text));
        } else {
            v.answer(
                Mark::Plain,
                format!(
                    "{} {} for \"{}\"",
                    self.matches.len(),
                    plural(self.matches.len(), "match", "matches"),
                    self.text
                ),
            );
        }
        let notes: Vec<String> = self
            .matches
            .iter()
            .map(|m| {
                let mut notes: Vec<&str> = Vec::new();
                if m.kind != "skill" {
                    notes.push(&m.kind);
                }
                if !m.registered {
                    notes.push("not registered");
                }
                if let Some(s) = m.state.filter(|s| *s != State::Current) {
                    notes.push(s.name());
                }
                notes.join(", ")
            })
            .collect();
        v.table(
            self.matches
                .iter()
                .zip(&notes)
                .map(|(m, note)| {
                    Row::new(vec![
                        Cell::name(m.name.clone()),
                        Cell::dim(note.clone()),
                        Cell::prose(m.about.clone()),
                    ])
                })
                .collect(),
        );
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("matches[{}]:", self.matches.len())];
        for m in &self.matches {
            let mut line = format!(
                "  {}  {}  {}",
                m.name,
                if m.registered {
                    "registered"
                } else {
                    "not registered"
                },
                format_score(m.score)
            );
            if m.kind != "skill" {
                let _ = write!(line, "  {}", m.kind);
            }
            if let Some(s) = m.state.filter(|s| *s != State::Current) {
                let _ = write!(line, "  {}", s.name());
            }
            if !m.about.is_empty() {
                let _ = write!(line, "  {}", m.about);
            }
            lines.push(line);
        }
        lines
    }

    fn next(&self) -> Option<String> {
        Some(match self.matches.first() {
            None => "roj add <source>, or roj search --known".into(),
            Some(m) if !m.registered => format!("roj add {}", m.name),
            Some(m) => format!("roj show {}", m.name),
        })
    }
}

/// Two decimals, so the same match always prints the same way.
fn format_score(score: f64) -> String {
    // A score of four digits is too wide for its column, so it is given in thousands.
    if score >= 1000.0 {
        return format!("{:.2}k", score / 100.0);
    }
    format!("{score:.2}")
}

/// Lowercase words of letters and digits.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Each query word scores 1 when a word of the name starts with it and 0.6 when a word of
/// the text does; the score is the mean over the query's words.
fn score(terms: &[String], name: &str, text: &str) -> f64 {
    let name_words = words(name);
    let text_words = words(text);
    let hit = |ws: &[String], t: &str| ws.iter().any(|w| w.starts_with(t));
    let sum: f64 = terms
        .iter()
        .map(|t| {
            if hit(&name_words, t) {
                1.0
            } else if hit(&text_words, t) {
                0.6
            } else {
                0.0
            }
        })
        .sum();
    #[allow(clippy::cast_precision_loss)] // a handful of query words
    let n = terms.len() as f64;
    (sum / n * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    //! Intent: PRD REG-3, search ranks by text match. Layer: unit, scores worked out by
    //! hand from the rule above.
    use super::{score, words};

    #[test]
    fn a_word_in_the_name_outranks_one_in_the_description() {
        let q = words("test first");
        // "test" starts a name word, "first" a text word: (1 + 0.6) / 2.
        assert!(
            (score(
                &q,
                "superpowers/test-driven-development",
                "write the test first"
            ) - 0.8)
                .abs()
                < f64::EPSILON
        );
        // Both only in the text: (0.6 + 0.6) / 2.
        assert!((score(&q, "addy/tdd", "write the test first") - 0.6).abs() < f64::EPSILON);
        assert!(score(&q, "matt/grill-me", "one question at a time") < f64::EPSILON);
    }
}
