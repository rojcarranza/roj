//! Whether a request deals with what someone already said in a review of the person's change
//! (ADR-0057), read from its words alone. The agent knows far more wordings and names the kind; this
//! is for a call that names none, so in doubt it says no.

use regex_lite::Regex;
use std::sync::LazyLock;

/// The kind, and the playbook, of such a request.
pub(crate) const KIND: &str = "feedback";

const SAID: &str =
    "(?:comments?|feedback|remarks?|suggestions?|findings?|nits?|threads?|conversations?)";
const CHANGE: &str = "(?:prs?|mrs?|pull requests?|merge requests?)";
const REVIEWER: &str = "(?:reviewers?(?:'s|')?|code ?rabbit(?:'s)?|copilot(?:'s)?)";
/// What may follow "review comments" when they are what is meant, and not "the review comments widget".
const END: &str = r"(?:$|[^\w\s]| (?:on|from|in|by|about|for|of|to|that|which|is|are|was|were|says?|said|need|needs|left|and|or|so|if|please|pls|then|first|before|again|one|i|he|she|they|someone)\b)";

/// The patterns are constants, so one that cannot be read stops the first test that uses it.
fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// The person asks for a review. It wins over every word about comments: "review my PR again, I
/// addressed the comments".
static GIVE: LazyLock<Regex> = LazyLock::new(|| {
    let whose = r"(?:my|our|the|this|that|these|his|her|their|\S+'s|all|last|open|whole|staged|uncommitted|new)";
    pattern(&format!(
        r"\breview (?:{whose} ){{0,3}}?(?:{CHANGE}|changes?|diff|branch|commits?|code|work)\b|\b(?:leave|write|post|give|draft|put|add|as)(?: \S+){{0,3}}? (?:comments?|feedback|review|remarks?)\b"
    ))
});

static RECEIVED: LazyLock<[Regex; 7]> = LazyLock::new(|| {
    [
        // "the review comments", "PR 12 feedback", "Copilot's suggestion"
        format!(r"\b(?:review|{CHANGE}|{REVIEWER}(?: review)?)(?: [#!]?\d+)? {SAID}{END}"),
        // "the comments Anna left on my pull request"
        format!(
            r"\b(?:comments|feedback|remarks|suggestions|findings|nits|threads|conversations) (?:\S+ ){{0,4}}?(?:on|from|in) (?:my|our|this|the) (?:{CHANGE}|(?:code )?review){END}"
        ),
        // "the reviewer asked me to rename it"
        format!(
            r"\b{REVIEWER}(?: (?:has|have|just|also|already))? (?:says?|said|asks?|asked|wants?|wanted|commented|left|requested|suggests?|suggested|flagged|thinks|found)\b"
        ),
        // "Anna reviewed my PR"
        r"\b(?:reviewed|commented on|wrote on|rejected) (?:my|our)\b".into(),
        // "nit from Priya: 'rename tmp'"
        format!(r#"\b(?:{SAID}|{CHANGE}|review(?:er)?)(?: [^\s:]+){{0,5}}: ?["'\u{{201c}}\u{{2018}}]"#),
        // "changes requested", "the review came back"
        format!(
            r"\b(?:changes requested|requested changes|unresolved {SAID}|review (?:\S+ ){{0,3}}?(?:came|got|is) back)\b"
        ),
        // "reply to the reviewer", "is the reviewer right"
        format!(
            r"\b(?:respond|reply|push back|address|handle|is)(?: to| on)? (?:the |this |my )?(?:{CHANGE} |code )?(?:review(?:ers?)?|{SAID})(?:{END}| right\b)"
        ),
    ]
    .map(|text| pattern(&text))
});

pub(crate) fn received(need: &str) -> bool {
    let words: Vec<&str> = need.split_whitespace().collect();
    let need = words.join(" ").to_lowercase().replace('\u{2019}', "'");
    !GIVE.is_match(&need) && RECEIVED.iter().any(|r| r.is_match(&need))
}
