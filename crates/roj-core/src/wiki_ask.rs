//! Whether a request asks for the person's wikis, and for which of them (issue #221, ADR-0054).
//! It reads words and nothing else: a wiki of the profile is named beside the word "wiki", or
//! right after a word of looking, and any other wording asks for all of them.

use crate::lookup::{self, Lookup};
use crate::wiki::Wiki;
use std::ops::Range;

/// The words for the thing asked for. "Confluence" alone asks for nothing: it is a product too.
const WIKI: [&str; 3] = ["wiki", "wikis", "confluence"];
/// Words that say whose wiki it is.
const WHOSE: [&str; 11] = [
    "the",
    "our",
    "my",
    "your",
    "this",
    "work",
    "company",
    "team",
    "internal",
    "own",
    "confluence",
];
/// Words between looking and the wiki: "look it up in", "search through".
const TOWARDS: [&str; 14] = [
    "in", "on", "at", "into", "from", "through", "with", "to", "up", "it", "this", "first", "also",
    "and",
];
const LOOK: [&str; 20] = [
    "check",
    "checking",
    "look",
    "looking",
    "lookup",
    "search",
    "searching",
    "find",
    "see",
    "read",
    "browse",
    "query",
    "scan",
    "consult",
    "ask",
    "use",
    "using",
    "follow",
    "according",
    "per",
];
/// What a wiki does when a request asks what it holds.
const SAY: [&str; 16] = [
    "say",
    "says",
    "tell",
    "tells",
    "have",
    "has",
    "mention",
    "mentions",
    "describe",
    "describes",
    "explain",
    "explains",
    "recommend",
    "recommends",
    "cover",
    "covers",
];
const NOT: [&str; 7] = ["not", "dont", "never", "without", "no", "skip", "ignore"];
/// Words that make the wiki the thing to change.
const CHANGE: [&str; 21] = [
    "add", "write", "update", "edit", "fix", "change", "create", "delete", "remove", "rename",
    "publish", "post", "put", "upload", "copy", "move", "refresh", "sync", "build", "make", "set",
];
/// Words before a thing, so that "the search" and "a check" are not words of looking.
const ARTICLES: [&str; 7] = ["a", "an", "the", "our", "my", "your", "this"];
/// Words that may follow "the wiki" when it is the wiki that is meant, and not its parser.
const AFTER: [&str; 33] = [
    "the", "i", "we", "how", "what", "why", "where", "when", "which", "who", "whether", "if",
    "for", "about", "on", "to", "and", "or", "then", "before", "first", "again", "please", "too",
    "instead", "by", "with", "of", "as", "page", "pages", "article", "articles",
];

/// What a request asks of the wikis.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The wikis it names; none when it asks for whichever wiki there is.
    pub named: Vec<String>,
    /// The request without the words that only say which wiki: they stand on many pages of that
    /// wiki, or on a page about something else, and would be found there.
    pub need: String,
}

impl Asked {
    /// The live search these words ask for: that of the lookup, in the spaces they name. None
    /// when they name only folders, which have no live wiki behind them.
    pub(crate) fn live(&self, lookup: &Lookup, wikis: &[Wiki]) -> Option<Lookup> {
        let sources: Vec<_> = wikis
            .iter()
            .filter(|w| self.named.contains(&w.name))
            .filter_map(|w| w.copy.as_ref())
            .collect();
        if !self.named.is_empty() && sources.is_empty() {
            return None;
        }
        let mut lookup = lookup.clone();
        let spaces: Vec<String> = sources
            .iter()
            .filter(|s| s.tool == lookup.tool)
            .map(|s| s.space.clone())
            .collect();
        if !spaces.is_empty() {
            lookup.spaces = spaces;
        }
        Some(lookup)
    }
}

/// One word of a request, in small letters and without "'s".
struct Word {
    text: String,
    at: Range<usize>,
    /// The part of the request it stands in, counted from 0: a comma or a full stop ends one.
    clause: usize,
}

/// A run of words that names wikis, with the word "wiki" when it stands there.
struct Mention {
    words: Range<usize>,
    named: Vec<usize>,
}

pub(crate) fn asked(need: &str, wikis: &[Wiki]) -> Option<Asked> {
    let request = Request {
        words: words(need),
        wikis,
    };
    let mentions = request.mentions();
    if mentions.is_empty() {
        return (lookup::asked_for(need) || request.asks_for_any()).then(|| Asked {
            named: Vec::new(),
            need: need.to_string(),
        });
    }
    let named = wikis
        .iter()
        .enumerate()
        .filter(|(i, _)| mentions.iter().any(|m| m.named.contains(i)))
        .map(|(_, w)| w.name.clone())
        .collect();
    let mut rest = need.to_string();
    for m in mentions.iter().rev() {
        let (first, last) = (
            &request.words[m.words.start],
            &request.words[m.words.end - 1],
        );
        rest.replace_range(first.at.start..last.at.end, " ");
    }
    Some(Asked {
        named,
        need: if rest.chars().any(char::is_alphanumeric) {
            rest
        } else {
            need.to_string()
        },
    })
}

fn words(need: &str) -> Vec<Word> {
    const APOSTROPHES: [char; 2] = ['\'', '\u{2019}'];
    let mut out = Vec::new();
    let mut clause = 0;
    let mut from = 0;
    for piece in need.split_whitespace() {
        let start = from + need[from..].find(piece).unwrap_or(0);
        from = start + piece.len();
        let inner = piece.trim_matches(|c: char| !c.is_alphanumeric());
        let at = start + piece.find(inner).unwrap_or(0);
        if !inner.is_empty() {
            let small = inner.to_lowercase();
            let text = APOSTROPHES
                .iter()
                .find_map(|a| small.strip_suffix(&format!("{a}s")))
                .unwrap_or(&small)
                .replace(APOSTROPHES, "");
            let whole = at..at + inner.len();
            // "pst-wiki" says what "pst wiki" says.
            match text.strip_suffix("-wiki").filter(|n| !n.is_empty()) {
                Some(name) if inner.is_ascii() => {
                    let cut = whole.end - "-wiki".len();
                    out.push(Word {
                        text: name.into(),
                        at: at..cut,
                        clause,
                    });
                    out.push(Word {
                        text: "wiki".into(),
                        at: cut + 1..whole.end,
                        clause,
                    });
                }
                _ => out.push(Word {
                    text,
                    at: whole,
                    clause,
                }),
            }
        }
        let after = &piece[(at - start) + inner.len()..];
        if inner.is_empty() || after.contains([',', ';', ':', '.', '!', '?', ')']) {
            clause += 1;
        }
    }
    out
}

fn is(list: &[&str], word: &str) -> bool {
    list.contains(&word)
}

/// The wiki that a person means by `name`: the one called that, else the one called that with
/// "-wiki" at its end, else the copy of the space with that key. Small and capital letters are
/// the same.
pub(crate) fn meant(name: &str, wikis: &[Wiki]) -> Option<usize> {
    let name = name.to_lowercase();
    let same = |other: &str| other.to_lowercase() == name;
    let first = |fits: &dyn Fn(&Wiki) -> bool| wikis.iter().position(fits);
    first(&|w| same(&w.name))
        .or_else(|| first(&|w| same(w.name.trim_end_matches("-wiki"))))
        .or_else(|| first(&|w| w.copy.as_ref().is_some_and(|c| same(&c.space))))
}

struct Request<'a> {
    words: Vec<Word>,
    wikis: &'a [Wiki],
}

impl Request<'_> {
    fn text(&self, i: usize) -> &str {
        &self.words[i].text
    }

    /// The word after `i` in its part of the request.
    fn next(&self, i: usize) -> Option<&str> {
        let next = self.words.get(i + 1)?;
        (next.clause == self.words[i].clause).then_some(&next.text)
    }

    /// The words before `i` in its part of the request, the nearest first.
    fn before(&self, i: usize) -> impl Iterator<Item = (usize, &str)> {
        let clause = self.words[i].clause;
        (0..i)
            .rev()
            .take_while(move |&j| self.words[j].clause == clause)
            .map(|j| (j, self.text(j)))
    }

    fn wiki(&self, i: usize) -> Option<usize> {
        meant(self.text(i), self.wikis)
    }

    /// The names beside the word "wiki" first, so that "in the pst wiki" is taken whole.
    fn mentions(&self) -> Vec<Mention> {
        let mut found: Vec<Mention> = Vec::new();
        for i in (0..self.words.len()).filter(|i| is(&WIKI, self.text(*i))) {
            let taken = found.last().map_or(0, |m| m.words.end);
            if i >= taken {
                found.extend(self.beside(i, taken));
            }
        }
        for i in 0..self.words.len() {
            if !found.iter().any(|m| m.words.contains(&i)) {
                found.extend(self.alone(i));
            }
        }
        found.retain(|m| self.is_to_read(m.words.start));
        found.sort_by_key(|m| m.words.start);
        found
    }

    /// The names beside the word "wiki" at `i`: "the pst and apa wikis", else "wiki apa".
    fn beside(&self, i: usize, taken: usize) -> Option<Mention> {
        let mut named = Vec::new();
        let mut start = i;
        while start > taken {
            // A comma ends a part of the request, but also stands between names.
            if named.is_empty() && self.words[start - 1].clause != self.words[i].clause {
                break;
            }
            let joined = !named.is_empty() && is(&["and", "or"], self.text(start - 1));
            let at = start - 1 - usize::from(joined && start - 1 > taken);
            let Some(wiki) = self.wiki(at) else { break };
            named.push(wiki);
            start = at;
        }
        let end = if named.is_empty() {
            let wiki = self.next(i).and_then(|_| self.wiki(i + 1))?;
            named.push(wiki);
            i + 2
        } else {
            i + 1
        };
        Some(Mention {
            words: start..end,
            named,
        })
    }

    /// A wiki named without the word "wiki". Its name may be an ordinary word, such as `notes`,
    /// so only "look in notes", "find the limit in notes" and "what does pst say" count.
    fn alone(&self, i: usize) -> Option<Mention> {
        let wiki = self.wiki(i)?;
        (self.is_asked_about(i) || self.is_within(i) && self.is_looked_in(i)).then(|| Mention {
            words: i..i + 1,
            named: vec![wiki],
        })
    }

    /// "what does `i` say", "does `i` mention".
    fn is_asked_about(&self, i: usize) -> bool {
        self.next(i).is_some_and(|w| is(&SAY, w))
            && self.before(i).any(|(_, w)| is(&["what", "does"], w))
    }

    /// "in the `i`".
    fn is_within(&self, i: usize) -> bool {
        self.before(i)
            .find(|(_, w)| !is(&WHOSE, w))
            .is_some_and(|(_, w)| is(&["in", "on", "from", "through"], w))
    }

    /// Whether a word of looking leads to `i`: right before it, or with other words between when
    /// it is "in" `i`. "Check" is said of any work, so it counts only right before: "check the
    /// login test in ops" is no request to look in `ops`.
    fn is_looked_in(&self, i: usize) -> bool {
        let within = self.is_within(i);
        let mut near = true;
        for (j, w) in self.before(i) {
            if self.looks(j) && (near || within && !w.starts_with("check")) {
                return true;
            }
            near = near && (is(&WHOSE, w) || is(&TOWARDS, w));
        }
        false
    }

    /// Whether word `i` says to look: "the search" and "a check" do not.
    fn looks(&self, i: usize) -> bool {
        let thing = |w: &str| is(&ARTICLES, w) || is(&CHANGE, w);
        is(&LOOK, self.text(i)) && !self.before(i).next().is_some_and(|(_, w)| thing(w))
    }

    /// Whether what starts at `i` is there to read: no "don't" turns it away, and the request
    /// does not change it, as "update the pst wiki" and "add a page to the pst wiki" do.
    fn is_to_read(&self, i: usize) -> bool {
        let turned_away = |mut before: Box<dyn Iterator<Item = (usize, &str)> + '_>| {
            before.next().is_some_and(|(_, w)| is(&NOT, w))
        };
        let whose = |w: &str| is(&WHOSE, w) || is(&ARTICLES, w);
        let led_to = self
            .before(i)
            .skip_while(move |(_, w)| whose(w) || is(&TOWARDS, w));
        if turned_away(Box::new(led_to)) {
            return false;
        }
        let look = self.before(i).find(|(j, _)| self.looks(*j));
        if look.is_some_and(|(j, _)| turned_away(Box::new(self.before(j)))) {
            return false;
        }
        let mut before = self.before(i).skip_while(|(_, w)| whose(w));
        match before.next() {
            Some((_, w)) if is(&CHANGE, w) => false,
            Some((_, "to" | "into")) => !before
                .take_while(|(_, w)| *w != "according")
                .any(|(_, w)| is(&CHANGE, w)),
            _ => true,
        }
    }

    /// Whether the request asks for a wiki it does not name: "look in our wiki", "what does the
    /// wiki say".
    fn asks_for_any(&self) -> bool {
        (0..self.words.len()).any(|i| {
            if !is(&["wiki", "wikis"], self.text(i)) || !self.is_to_read(i) {
                return false;
            }
            if self.is_asked_about(i) {
                return true;
            }
            // One other word may say which wiki it is, such as "the old wiki".
            let known = |j, w| {
                self.looks(j)
                    || [&WHOSE[..], &TOWARDS, &CHANGE, &ARTICLES]
                        .iter()
                        .any(|list| is(list, w))
            };
            let from = match self.before(i).next() {
                Some((j, w)) if !known(j, w) => j,
                _ => i,
            };
            self.next(i).is_none_or(|w| is(&AFTER, w)) && self.is_looked_in(from)
        })
    }
}

#[cfg(test)]
mod tests {
    //! Intent: issue #221, the wordings that name a wiki, and that ask for any, with the ones of
    //! ADR-0046 that only talk about a wiki. Layer: unit, because it is a pure function of the
    //! words; what is then searched is `named_wiki`'s test.
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::wiki_copy::{OFFER_AFTER, STOP_AFTER, Source};

    /// `apa` and `pst`, each a copy of a space, `ops`, a copy of the space INFRA, and `notes`, a
    /// folder.
    fn wikis() -> Vec<Wiki> {
        let wiki = |name: &str, space: Option<&str>| Wiki {
            name: name.into(),
            folder: String::new(),
            copy: space.map(|space| Source {
                tool: "confluence".into(),
                space: space.into(),
                repo: "https://git.example.com/copy.git".into(),
                offer_after_days: OFFER_AFTER,
                stop_after_days: STOP_AFTER,
            }),
        };
        vec![
            wiki("apa", Some("APA")),
            wiki("pst", Some("PST")),
            wiki("ops", Some("INFRA")),
            wiki("notes", None),
        ]
    }

    #[test]
    fn a_wiki_is_named_beside_the_word_wiki_or_where_the_request_looks() {
        for (need, want) in [
            ("check in pst wiki how to request a test cluster", "pst"),
            ("check in the PST wiki how to request a cluster", "pst"),
            ("what does the apa wiki say about installs", "apa"),
            ("wiki apa: how to install a product", "apa"),
            ("look in pst for the cluster form", "pst"),
            ("check in pst how to request a cluster", "pst"),
            ("find the cluster form in pst", "pst"),
            ("what does pst say about clusters", "pst"),
            ("search the pst-wiki", "pst"),
            ("the infra wiki has the limits", "ops"),
            ("look in our PST Confluence", "pst"),
            ("compare the pst and apa wikis", "apa pst"),
            ("the pst, apa and ops wikis on installs", "apa pst ops"),
            ("fix the login according to the pst wiki", "pst"),
            ("it does not work check in pst wiki why", "pst"),
            ("check the apa wiki, not the pst wiki", "apa"),
        ] {
            let asked = asked(need, &wikis()).unwrap_or_default();
            assert_eq!(asked.named.join(" "), want, "{need}");
        }
    }

    #[test]
    fn a_wiki_called_just_that_comes_before_one_that_only_can_be() {
        let mut wikis = wikis();
        wikis[1].name = "ops-wiki".into();
        wikis.swap(1, 0);
        assert_eq!(meant("Ops", &wikis), Some(2));
        assert_eq!(meant("infra", &wikis), Some(2));
        wikis.remove(2);
        assert_eq!(meant("ops", &wikis), Some(0));
        assert_eq!(meant("infra", &wikis), None);
    }

    #[test]
    fn any_wording_that_asks_for_the_wiki_asks_for_all_of_them() {
        for need in [
            "check the wiki",
            "check in the wiki how to install it",
            "look in our wiki",
            "what does the wiki say about installs",
            "search the wiki for the install steps",
            "look it up in the company wiki, then fix it",
            "find how to install it in the wiki",
            "look in the old wiki",
        ] {
            let asked = asked(need, &wikis()).unwrap();
            assert_eq!(
                asked,
                Asked {
                    named: Vec::new(),
                    need: need.into()
                },
                "{need}"
            );
        }
    }

    #[test]
    fn words_about_a_wiki_or_a_wikis_name_ask_for_nothing() {
        for need in [
            "don't look in the wiki",
            "do not check in the pst wiki",
            "fix the login without the pst wiki",
            "update the pst wiki",
            "add a page about clusters to the pst wiki",
            "add a wiki page about the release",
            "check the login test, then update the wiki",
            "check the links in the wiki parser",
            "fix the search in the wiki",
            "the wiki check fails",
            "find a wiki to use",
            "find who broke the wiki",
            "check the login test in ops",
            "the release notes are wrong",
            "fix the typo in notes",
            "fix the link https://example.com/pst/wiki",
            "",
        ] {
            assert_eq!(asked(need, &wikis()), None, "{need}");
        }
    }

    #[test]
    fn the_words_that_only_say_which_wiki_are_not_searched_for() {
        for (need, want) in [
            (
                "check in pst wiki how to request a cluster",
                "check in how to request a cluster",
            ),
            (
                "L\u{2019}\u{e9}t\u{e9} \u{130}: the pst\u{2019}s wiki, caf\u{e9}",
                "L\u{2019}\u{e9}t\u{e9} \u{130}: the , caf\u{e9}",
            ),
            ("pst wiki", "pst wiki"),
        ] {
            let need = asked(need, &wikis()).unwrap().need;
            assert_eq!(need.split_whitespace().collect::<Vec<_>>().join(" "), want);
        }
    }

    #[test]
    fn a_live_search_looks_in_the_spaces_the_words_name() {
        let lookup = Lookup {
            tool: "confluence".into(),
            kinds: vec!["bug".into()],
            spaces: vec!["DEV".into()],
        };
        for (need, want) in [
            ("check the wiki", Some("DEV")),
            ("check the infra and pst wikis", Some("PST INFRA")),
            ("check the pst and notes wikis", Some("PST")),
            ("check the notes wiki", None),
        ] {
            let live = asked(need, &wikis()).unwrap().live(&lookup, &wikis());
            assert_eq!(live.map(|l| l.spaces.join(" ")).as_deref(), want, "{need}");
        }
    }
}
