//! Which registered skills an ask names (ADR-0045). A named skill is the whole plan, so the
//! forms are narrow: an ordinary sentence that only holds a skill's words names nothing.

use crate::jobs::{self, Preference};
use crate::registry::SkillInfo;
use std::collections::BTreeMap;

/// The verbs that, written just before a skill's name, ask for it.
const RUN_VERBS: [&str; 5] = ["run", "use", "call", "execute", "load"];

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Named {
    /// The skills the ask names, in the order it names them.
    pub skills: Vec<String>,
    /// Skills of one name in several sources, where no preference says which.
    pub ask_which: Vec<String>,
}

/// The words of an ask a name was written in. A name inside a longer one that is also
/// named, such as `test` in `run test-driven-development`, was not asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    len: usize,
}

impl Span {
    fn end(self) -> usize {
        self.start + self.len
    }

    fn inside(self, other: Span) -> bool {
        other.len > self.len && other.start <= self.start && self.end() <= other.end()
    }
}

/// An ask cut two ways: `words` cut at spaces and hyphens, with an empty word wherever
/// punctuation ends a clause, which no name matches across, and `tokens`, each as written
/// with `/` and `-`, over the words it was cut into.
struct Ask {
    tokens: Vec<(String, Span)>,
    words: Vec<String>,
}

/// Whether `word`, in lower case, has the form of a Jira ticket's key, such as `proj-1234`.
fn is_ticket(word: &str) -> bool {
    word.split_once('-').is_some_and(|(project, number)| {
        project.len() > 1
            && project.starts_with(|c: char| c.is_ascii_lowercase())
            && project
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
    })
}

impl Ask {
    fn read(need: &str) -> Ask {
        const EDGES: &[char] = &['"', '\'', '`', '(', ')', '[', ']', '“', '”', '‘', '’'];
        const CLAUSE: &[char] = &[',', ';', ':', '.', '!', '?'];
        let mut tokens = Vec::new();
        let mut words: Vec<String> = Vec::new();
        for piece in need.to_lowercase().split_whitespace() {
            let inner = piece.trim_matches(EDGES);
            let token = inner.trim_end_matches(CLAUSE).trim_matches(EDGES);
            if !token.is_empty() {
                let start = words.len();
                words.extend(
                    token
                        .split('-')
                        .filter(|w| !w.is_empty())
                        .map(str::to_string),
                );
                let len = words.len() - start;
                tokens.push((token.to_string(), Span { start, len }));
            }
            if token.len() < inner.len() {
                words.push(String::new());
            }
        }
        while words.last().is_some_and(String::is_empty) {
            words.pop();
        }
        Ask { tokens, words }
    }

    /// Where the ask writes `source/name`.
    fn full(&self, source: &str, name: &str) -> Option<Span> {
        let full = format!("{source}/{name}").to_lowercase();
        self.tokens.iter().find(|(t, _)| *t == full).map(|t| t.1)
    }

    /// Whether `at` starts and ends where words as written do: `test-suite` holds no `test`.
    fn whole(&self, at: Span) -> bool {
        self.tokens.iter().any(|(_, t)| t.start == at.start)
            && self.tokens.iter().any(|(_, t)| t.end() == at.end())
    }

    /// Whether the words from `at` on are `name`, whole.
    fn holds(&self, name: &[&str], at: usize) -> bool {
        let len = name.len();
        self.words
            .get(at..at + len)
            .is_some_and(|words| words == name)
            && self.whole(Span { start: at, len })
    }

    /// The places only a declared short name counts: the first words of the ask, and
    /// `name-PROJ-1234`, the page such a skill keeps for a ticket, also as a `.md` file.
    fn declared(&self, name: &str) -> Vec<Span> {
        let name = name.to_lowercase();
        let words: Vec<&str> = name.split('-').filter(|w| !w.is_empty()).collect();
        let first = self.holds(&words, 0).then_some(Span {
            start: 0,
            len: words.len(),
        });
        let page = |token: &str| {
            token
                .strip_prefix(name.as_str())
                .and_then(|rest| rest.strip_prefix('-'))
                .is_some_and(|rest| is_ticket(rest.strip_suffix(".md").unwrap_or(rest)))
        };
        let pages = self.tokens.iter().filter(|(t, _)| page(t)).map(|t| t.1);
        first.into_iter().chain(pages).collect()
    }

    /// Every place the ask names the skill without its source: `/skill`, a hyphenated name as
    /// written, `the <name> skill`, the name alone, or a verb of running and then the name.
    fn short(&self, skill: &str) -> Vec<Span> {
        let skill = skill.to_lowercase();
        let slash = format!("/{skill}");
        let name: Vec<&str> = skill.split('-').filter(|w| !w.is_empty()).collect();
        let len = name.len();
        let word = |i: usize| self.words.get(i).map(String::as_str);
        let written = self
            .tokens
            .iter()
            .filter(|(t, _)| *t == slash || (skill.contains('-') && *t == skill))
            .map(|t| t.1);
        let alone = (self.words == name).then_some(Span { start: 0, len });
        // `before` is where the verb or `the` stands.
        let asked_for = (0..self.words.len())
            .filter(|&before| {
                let at = before + 1;
                let asked = |len| self.whole(Span { start: before, len });
                self.holds(&name, at)
                    && match word(before) {
                        Some("the") => word(at + len) == Some("skill") && asked(len + 2),
                        Some(verb) => RUN_VERBS.contains(&verb) && asked(len + 1),
                        None => false,
                    }
            })
            .map(|before| Span {
                start: before + 1,
                len,
            });
        written.chain(alone).chain(asked_for).collect()
    }
}

/// A place where the ask names a skill, and the name it uses there.
#[derive(Clone, Copy)]
struct Match<'a> {
    at: Span,
    name: &'a str,
    skill: &'a SkillInfo,
}

impl Match<'_> {
    /// The name is the skill's own, not a short one it declares.
    fn own_name(&self) -> bool {
        self.name == self.skill.skill
    }
}

/// Every name of every skill: its own and the short ones it declares.
fn names(skills: &[SkillInfo]) -> impl Iterator<Item = (&str, &SkillInfo)> {
    skills.iter().flat_map(|s| {
        let short = s.short_names.iter().map(String::as_str);
        std::iter::once(s.skill.as_str())
            .chain(short.filter(|n| !n.eq_ignore_ascii_case(&s.skill)))
            .map(move |n| (n, s))
    })
}

/// The skills `need` names among `skills`, whose names are all different.
pub(crate) fn named(need: &str, skills: &[SkillInfo], prefs: &[Preference]) -> Named {
    let ask = Ask::read(need);
    let declared: Vec<&String> = skills.iter().flat_map(|s| &s.short_names).collect();
    let mut full: Vec<Match> = names(skills)
        .filter_map(|(name, skill)| {
            let at = ask.full(&skill.source, name)?;
            Some(Match { at, name, skill })
        })
        .collect();
    // `source/skill` is a skill's one full name, so a short name never takes it from its skill.
    let own: Vec<usize> = full
        .iter()
        .filter(|m| m.own_name())
        .map(|m| m.at.start)
        .collect();
    full.retain(|m| m.own_name() || !own.contains(&m.at.start));
    let short: Vec<Match> = names(skills)
        .flat_map(|(name, skill)| {
            let mut at = ask.short(name);
            // Counts for every skill of that name, so a name two of them have is still asked about.
            if declared.iter().any(|d| d.eq_ignore_ascii_case(name)) {
                at.extend(ask.declared(name));
            }
            at.into_iter().map(move |at| Match { at, name, skill })
        })
        .collect();
    // A name counts where it is asked for on its own, even if it also sits in a longer one.
    let kept = |m: &Match| !full.iter().chain(&short).any(|o| m.at.inside(o.at));
    // A source written out settles which skill of that name was meant.
    let settled = |m: &Match| {
        let mut here = short.iter().filter(|o| o.at == m.at);
        here.any(|o| full.iter().any(|f| f.skill.name == o.skill.name))
    };
    // Each skill with where the ask first names it and whether the person has to pick it.
    let mut found: BTreeMap<&str, (usize, bool)> = BTreeMap::new();
    let in_full = full.iter().map(|m| (m, !m.own_name(), &full));
    let in_short = short
        .iter()
        .filter(|m| kept(m) && !settled(m))
        .map(|m| (m, true, &short));
    for (m, shared, all) in in_full.chain(in_short) {
        let mut same: Vec<&SkillInfo> = vec![m.skill];
        if shared {
            same.extend(all.iter().filter(|o| o.at == m.at).map(|o| o.skill));
        }
        // One name can match in two forms at one place, as `run verify-code` does.
        same.sort_by(|a, b| a.name.cmp(&b.name));
        same.dedup_by(|a, b| a.name == b.name);
        let pick = preferred(&same, m.name, prefs);
        if pick.as_ref().is_some_and(|p| *p != m.skill.name) {
            continue;
        }
        let of = found.entry(&m.skill.name).or_insert((m.at.start, false));
        of.0 = of.0.min(m.at.start);
        of.1 |= same.len() > 1 && pick.is_none();
    }
    let mut found: Vec<(&str, (usize, bool))> = found.into_iter().collect();
    found.sort_by_key(|(_, (start, _))| *start);
    Named {
        ask_which: found
            .iter()
            .filter(|f| f.1.1)
            .map(|f| f.0.to_string())
            .collect(),
        skills: found.iter().map(|f| f.0.to_string()).collect(),
    }
}

/// Which of several skills the ask calls `name` the preferences pick: the line for the job of
/// that name, else the only one any line names.
fn preferred(same: &[&SkillInfo], name: &str, prefs: &[Preference]) -> Option<String> {
    let is_one = |name: &str| same.iter().any(|s| s.name == name);
    if let Some(p) = jobs::preferred(prefs, name)
        && is_one(&p.line.skill)
    {
        return Some(p.line.skill.clone());
    }
    let mut lines: Vec<&String> = prefs
        .iter()
        .map(|p| &p.line.skill)
        .filter(|s| is_one(s))
        .collect();
    lines.sort();
    lines.dedup();
    match lines.as_slice() {
        [one] => Some((*one).clone()),
        _ => None,
    }
}
