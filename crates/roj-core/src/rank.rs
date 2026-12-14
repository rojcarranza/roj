//! Plain text ranking for `roj route`: BM25 over a few words per item, offline, no model
//! (ADR-0013). The same text and the same need always give the same order.

use bm25::{DefaultTokenizer, Document, Language, SearchEngineBuilder, Tokenizer};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub(crate) struct Ranked {
    /// The item's place in the list given to `rank`.
    pub index: usize,
    pub score: f32,
    /// The share of the need's distinct words that the item's text has, from 0 to 1.
    pub share: f64,
}

/// Ranks `texts` against `need`, best first. Items sharing no word with the need are left
/// out, so an unrelated need ranks nothing. Equal scores keep the order of `texts`.
pub(crate) fn rank(texts: &[String], need: &str) -> Vec<Ranked> {
    if texts.is_empty() {
        return Vec::new();
    }
    let engine = SearchEngineBuilder::<usize>::with_documents(
        Language::English,
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| Document::new(i, t.as_str())),
    )
    .build();
    let tokenizer = DefaultTokenizer::new(Language::English);
    let wanted: BTreeSet<String> = tokenizer.tokenize(need).into_iter().collect();
    let mut out: Vec<Ranked> = engine
        .search(need, None)
        .into_iter()
        .filter(|r| r.score > 0.0)
        .map(|r| {
            let has: BTreeSet<String> = tokenizer
                .tokenize(&texts[r.document.id])
                .into_iter()
                .collect();
            let hit = wanted.iter().filter(|w| has.contains(*w)).count();
            Ranked {
                index: r.document.id,
                score: r.score,
                share: if wanted.is_empty() {
                    0.0
                } else {
                    to_f64(hit) / to_f64(wanted.len())
                },
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.index.cmp(&b.index))
    });
    out
}

fn to_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// A name such as `superpowers/test-driven-development` as words a tokenizer reads.
pub(crate) fn words_of_name(name: &str) -> String {
    name.replace(['/', '-', '_'], " ")
}

#[cfg(test)]
mod tests {
    //! Intent: ADR-0013 and PRD RTE-1: a plain, offline text match whose unrelated needs rank nothing.
    use super::*;

    fn texts() -> Vec<String> {
        vec![
            "systematic debugging Use when a bug, a test failure or unexpected behaviour appears"
                .into(),
            "test driven development Write the failing test first, then the code".into(),
            "brainstorming Explore an idea before building".into(),
        ]
    }

    #[test]
    fn a_bug_need_ranks_the_debugging_text_first() {
        let ranked = rank(&texts(), "a bug appears");
        assert_eq!(ranked[0].index, 0);
    }

    #[test]
    fn stemming_matches_debug_with_debugging() {
        let ranked = rank(&texts(), "debug");
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].index, 0);
    }

    #[test]
    fn words_that_appear_nowhere_rank_nothing() {
        assert!(rank(&texts(), "bake a sourdough loaf").is_empty());
    }
}
