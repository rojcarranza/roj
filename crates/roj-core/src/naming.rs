//! Which registered skills an ask names (ADR-0045). A named skill is the whole plan, so the
//! forms are narrow: an ordinary sentence that only holds a skill's words names nothing.

use crate::jobs::{self, Preference};
use crate::registry::SkillInfo;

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
#[derive(Debug, Clone, Copy)]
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

    /// Where the ask writes `source/skill`.
    fn full(&self, source: &str, skill: &str) -> Option<Span> {
        let full = format!("{source}/{skill}").to_lowercase();
        self.tokens.iter().find(|(t, _)| *t == full).map(|t| t.1)
    }

    /// Whether `at` starts and ends where words as written do: `test-suite` holds no `test`.
    fn whole(&self, at: Span) -> bool {
        self.tokens.iter().any(|(_, t)| t.start == at.start)
            && self.tokens.iter().any(|(_, t)| t.end() == at.end())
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
                let here = name
                    .iter()
                    .enumerate()
                    .all(|(n, w)| word(at + n) == Some(w))
                    && self.whole(Span { start: at, len });
                let asked = |len| self.whole(Span { start: before, len });
                here && match word(before) {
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

/// The skills `need` names among `skills`, whose names are all different.
pub(crate) fn named(need: &str, skills: &[SkillInfo], prefs: &[Preference]) -> Named {
    let ask = Ask::read(need);
    let full: Vec<(Span, &SkillInfo)> = skills
        .iter()
        .filter_map(|s| ask.full(&s.source, &s.skill).map(|at| (at, s)))
        .collect();
    let written: Vec<(Vec<Span>, &SkillInfo)> =
        skills.iter().map(|s| (ask.short(&s.skill), s)).collect();
    let spans: Vec<Span> = full
        .iter()
        .map(|m| m.0)
        .chain(written.iter().flat_map(|m| m.0.iter().copied()))
        .collect();
    let kept = |at: Span| !spans.iter().any(|&other| at.inside(other));
    // A name counts where it is asked for on its own, even if it also sits in a longer one.
    // A source written out settles which skill of that name was meant.
    let short: Vec<(Span, &SkillInfo)> = written
        .iter()
        .filter(|(_, s)| !full.iter().any(|(_, f)| f.skill == s.skill))
        .filter_map(|(at, s)| {
            let own = at.iter().copied().filter(|&a| kept(a));
            own.min_by_key(|a| a.start).map(|a| (a, *s))
        })
        .collect();
    // (where in the ask, the skill, whether its source was left to be chosen)
    let mut found: Vec<(usize, &SkillInfo, bool)> = full
        .iter()
        .filter(|m| kept(m.0))
        .map(|&(at, s)| (at.start, s, false))
        .collect();
    for &(at, s) in &short {
        let same: Vec<&SkillInfo> = short
            .iter()
            .map(|(_, o)| *o)
            .filter(|o| o.skill == s.skill)
            .collect();
        match preferred(&same, prefs) {
            Some(pick) if pick != s.name => {}
            pick => found.push((at.start, s, same.len() > 1 && pick.is_none())),
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    Named {
        ask_which: found
            .iter()
            .filter(|f| f.2)
            .map(|f| f.1.name.clone())
            .collect(),
        skills: found.iter().map(|f| f.1.name.clone()).collect(),
    }
}

/// Which of several skills of one name the preferences pick: the line for the job of that
/// name, else the only one any line names.
fn preferred(same: &[&SkillInfo], prefs: &[Preference]) -> Option<String> {
    let is_one = |name: &str| same.iter().any(|s| s.name == name);
    if let Some(p) = jobs::preferred(prefs, &same.first()?.skill)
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
