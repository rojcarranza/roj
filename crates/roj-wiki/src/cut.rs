//! Cuts a Markdown page into sections: at its headings, and a long section at paragraph ends.

use std::fmt::Write as _;

/// A section longer than this is cut again at the paragraph end before it, in characters.
const LONG: usize = 1600;

/// A piece of a page. The sections of a page touch: each starts where the one before it ends,
/// the first at 0 and the last ending with the page, so together they are the page's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The headings above and at this section, outermost first, without the page's title.
    pub headings: Vec<String>,
    /// Which piece of a section that was too long this is, from 1; none when it was not cut.
    pub part: Option<usize>,
    /// Where the section starts and ends in the page, in bytes.
    pub start: usize,
    pub end: usize,
}

impl Section {
    /// The section's own text.
    pub fn text<'a>(&self, page: &'a str) -> &'a str {
        &page[self.start..self.end]
    }

    /// The headings as one line, such as `Login > Reset a password (part 2)`; empty for the
    /// text above a page's first heading.
    pub fn heading(&self) -> String {
        let mut line = self.headings.join(" > ");
        if let Some(n) = self.part {
            if !line.is_empty() {
                line.push(' ');
            }
            let _ = write!(line, "(part {n})");
        }
        line
    }
}

/// What a page says about itself: the front matter at its top, and its first heading.
#[derive(Debug, Default)]
pub(crate) struct About {
    pub title: Option<String>,
    pub link: Option<String>,
    pub version: Option<String>,
    pub changed: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Blank,
    Heading(usize),
    /// Any other line. `inside` marks a line that continues a block no cut may split: code, a
    /// comment or the front matter; `indented` one that may be code by its indent.
    Text {
        inside: bool,
        indented: bool,
    },
}

struct Line<'a> {
    start: usize,
    text: &'a str,
    kind: Kind,
}

/// An open block that holds blank lines and lines that look like headings.
enum Open {
    Fence { mark: char, length: usize },
    Until(&'static str),
    FrontMatter,
}

fn lines(page: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let mut open: Option<Open> = None;
    let mut start = 0;
    for raw in page.split_inclusive('\n') {
        let text = raw.trim_end_matches(['\n', '\r']);
        let kind = if let Some(block) = &open {
            if ends(block, text) {
                open = None;
            }
            Kind::Text {
                inside: true,
                indented: false,
            }
        } else {
            open = opens(text, start == 0, page);
            kind_of(text, open.is_some())
        };
        out.push(Line { start, text, kind });
        start += raw.len();
    }
    out
}

fn kind_of(text: &str, opens_block: bool) -> Kind {
    let indent = indent(text);
    if text.trim().is_empty() {
        Kind::Blank
    } else if let (false, true, Some((level, _))) = (opens_block, indent < 4, heading(text)) {
        Kind::Heading(level)
    } else {
        Kind::Text {
            inside: false,
            indented: indent >= 4,
        }
    }
}

/// The columns a line is indented by; a tab reaches the next multiple of four.
fn indent(text: &str) -> usize {
    let mut columns = 0;
    for c in text.chars() {
        match c {
            ' ' => columns += 1,
            '\t' => columns += 4 - columns % 4,
            _ => break,
        }
    }
    columns
}

/// The level and words of a `#` heading.
fn heading(text: &str) -> Option<(usize, String)> {
    let text = text.trim();
    let level = text.chars().take_while(|c| *c == '#').count();
    let rest = &text[level..];
    if !(1..=6).contains(&level) || !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim();
    // A closing run of # is decoration, but the one of "C#" is a word.
    let bare = rest.trim_end_matches('#');
    let words = if bare.is_empty() || bare.ends_with([' ', '\t']) {
        bare
    } else {
        rest
    };
    let words: String = words.chars().filter(|c| !matches!(c, '*' | '`')).collect();
    let words = words.trim();
    (!words.is_empty()).then(|| (level, words.to_string()))
}

fn opens(text: &str, first: bool, page: &str) -> Option<Open> {
    let bare = text.trim_start();
    if first && text.trim_end() == "---" && page.lines().skip(1).any(|l| l.trim_end() == "---") {
        return Some(Open::FrontMatter);
    }
    for mark in ['`', '~'] {
        let length = bare.chars().take_while(|c| *c == mark).count();
        // Backticks later on the line make it code within a sentence, not a fence.
        if length >= 3 && !(mark == '`' && bare[length..].contains('`')) {
            return Some(Open::Fence { mark, length });
        }
    }
    let lower = bare.to_ascii_lowercase();
    if lower.starts_with("<pre") && !lower.contains("</pre>") {
        return Some(Open::Until("</pre>"));
    }
    if lower.starts_with("<!--") && !lower.contains("-->") {
        return Some(Open::Until("-->"));
    }
    None
}

fn ends(open: &Open, text: &str) -> bool {
    match open {
        Open::Fence { mark, length } => {
            let bare = text.trim();
            bare.len() >= *length && bare.chars().all(|c| c == *mark)
        }
        Open::Until(end) => text.to_ascii_lowercase().contains(end),
        Open::FrontMatter => text.trim_end() == "---",
    }
}

/// Cuts a page's text into sections. The page's first heading, when it is a level 1 heading, is
/// its title and is not named among the headings.
pub fn cut(page: &str) -> Vec<Section> {
    let lines = lines(page);
    let title = title_line(&lines);
    let mut out = Vec::new();
    let mut path: Vec<(usize, String)> = Vec::new();
    let mut first = 0;
    for (i, line) in lines.iter().enumerate() {
        let Kind::Heading(level) = line.kind else {
            continue;
        };
        // A heading with nothing under it stays with what follows, so no section is empty.
        let has_text = lines[first..i]
            .iter()
            .any(|l| matches!(l.kind, Kind::Text { .. }));
        if has_text {
            push(&mut out, &lines[first..i], &path, line.start);
            first = i;
        }
        if title == Some(i) {
            continue;
        }
        while path.last().is_some_and(|(l, _)| *l >= level) {
            path.pop();
        }
        if let Some((_, words)) = heading(line.text) {
            path.push((level, words));
        }
    }
    if !page.is_empty() {
        push(&mut out, &lines[first..], &path, page.len());
    }
    out
}

/// Adds one heading's section, in parts when it is long.
fn push(out: &mut Vec<Section>, lines: &[Line<'_>], path: &[(usize, String)], end: usize) {
    let Some(first) = lines.first() else { return };
    let mut starts = vec![first.start];
    // The last place a cut may go: the start of a paragraph that follows a blank line.
    let mut paragraph: Option<usize> = None;
    let mut has_text = false;
    for (i, line) in lines.iter().enumerate() {
        let begins = line.start;
        if let Kind::Text { inside, indented } = line.kind {
            let after_blank = i > 0 && lines[i - 1].kind == Kind::Blank;
            if after_blank && !inside && !indented && has_text {
                paragraph = Some(begins);
            }
            has_text = true;
        }
        let from = starts[starts.len() - 1];
        if begins + line.text.len() - from > LONG
            && let Some(at) = paragraph.take()
        {
            starts.push(at);
        }
    }
    let cut = starts.len() > 1;
    for (i, start) in starts.iter().enumerate() {
        out.push(Section {
            headings: path.iter().map(|(_, h)| h.clone()).collect(),
            part: cut.then_some(i + 1),
            start: *start,
            end: starts.get(i + 1).copied().unwrap_or(end),
        });
    }
}

fn title_line(lines: &[Line<'_>]) -> Option<usize> {
    lines
        .iter()
        .position(|l| matches!(l.kind, Kind::Heading(_)))
        .filter(|i| lines[*i].kind == Kind::Heading(1))
}

/// Reads the front matter's `title`, `link`, `version` and `changed`, and the title heading.
pub(crate) fn about(page: &str) -> About {
    let lines = lines(page);
    let mut about = About::default();
    if matches!(
        opens(lines.first().map_or("", |l| l.text), true, page),
        Some(Open::FrontMatter)
    ) {
        for line in lines[1..].iter().take_while(|l| l.text.trim_end() != "---") {
            let Some((key, value)) = line.text.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_matches(['"', '\'']).trim();
            let slot = match key {
                "title" => &mut about.title,
                "link" => &mut about.link,
                "version" => &mut about.version,
                "changed" => &mut about.changed,
                _ => continue,
            };
            if !value.is_empty() {
                *slot = Some(value.to_string());
            }
        }
    }
    if about.title.is_none() {
        about.title = title_line(&lines)
            .and_then(|i| heading(lines[i].text))
            .map(|(_, words)| words);
    }
    about
}

/// Whether a line of a section is a heading, a fence or blank, so it says nothing by itself.
pub(crate) fn is_markup(line: &str) -> bool {
    let bare = line.trim();
    bare.is_empty()
        || heading(line).is_some()
        || bare.starts_with("```")
        || bare.starts_with("~~~")
        || !bare.chars().any(char::is_alphanumeric)
}
