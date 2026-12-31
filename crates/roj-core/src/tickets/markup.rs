//! Jira Data Center's text, which Atlassian calls wiki markup, as Markdown. What this file does
//! not know, or cannot tell from plain words, stays as it was typed.

use crate::markdown::{
    Block, Kind, cell, code, code_span, end_paragraph, grid, one_line, quoted, web_link, wrapped,
};
use regex_lite::Regex;
use std::fmt::Write as _;
use std::sync::LazyLock;

/// Marks inside marks deeper than this stay as typed, so a text cannot use up the stack.
const DEEPEST: usize = 8;

/// The patterns are constants, so one that cannot be read stops the first test that uses it.
fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// `{code:java|title=A.java}`, `{noformat}`, `{quote}`, a panel, or a mark with no words of its own.
static MACRO: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"\{(code|noformat|quote|panel|info|note|tip|warning|expand|color|anchor)(?::([^{}\n]*))?\}",
    )
});
static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(r"^h([1-6])\.\s+(.*)$"));
static ITEM: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([*#]+|-)\s+(.*)$"));
static IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^!(https?://[^!\s|]+|[^!\s|][^!|\n]*\.[A-Za-z0-9]{2,5})(?:\|[^!\n]*)?!")
});

pub(super) fn blocks(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<Block> = Vec::new();
    // The blocks before a quotation that is still open.
    let mut before: Option<Vec<Block>> = None;
    let mut words = String::new();
    let mut list = List::default();
    // The list around each quotation or panel that is still open: the block has lists of its own.
    let mut around: Vec<(String, List)> = Vec::new();
    let mut rest = text.as_str();
    while let Some(found) = MACRO.captures(rest) {
        let whole = found.get(0).map_or(0..0, |m| m.range());
        let settings = found.get(2).map_or("", |m| m.as_str());
        let after = &rest[whole.end..];
        words.push_str(&rest[..whole.start]);
        rest = after;
        if text_escaped(&words) {
            words.push_str(&found[0]);
            continue;
        }
        match &found[1] {
            name @ ("code" | "noformat") => {
                let end = format!("{{{name}}}");
                let Some((inside, later)) = after.split_once(&end) else {
                    words.push_str(&found[0]);
                    continue;
                };
                lines(&std::mem::take(&mut words), &mut list, &mut out);
                title(name, settings, &mut out);
                let language = settings
                    .split('|')
                    .find(|s| !s.contains('=') && name == "code");
                out.extend(code(inside, language.unwrap_or_default().trim()));
                rest = later;
            }
            "quote" => {
                lines(&std::mem::take(&mut words), &mut list, &mut out);
                if let Some(earlier) = before.take() {
                    let inside = std::mem::replace(&mut out, earlier);
                    out.extend(quoted(inside));
                } else {
                    before = Some(std::mem::take(&mut out));
                }
                list = around_or_in("quote", list, &mut around);
            }
            "color" | "anchor" => {}
            name => {
                lines(&std::mem::take(&mut words), &mut list, &mut out);
                title(name, settings, &mut out);
                list = around_or_in(name, list, &mut around);
            }
        }
    }
    words.push_str(rest);
    lines(&words, &mut list, &mut out);
    if let Some(mut earlier) = before {
        earlier.append(&mut out);
        return earlier;
    }
    out
}

/// The list to go on with at a mark that opens or closes a block: a new one inside it, and after
/// it the one it stands in, whose count goes on.
fn around_or_in(name: &str, list: List, around: &mut Vec<(String, List)>) -> List {
    if let Some(at) = around.iter().rposition(|(open, _)| open == name) {
        return around.drain(at..).next().map_or(list, |(_, outer)| outer);
    }
    around.push((name.to_string(), list));
    List::default()
}

/// A backslash before a macro makes it plain words.
fn text_escaped(words: &str) -> bool {
    words.ends_with('\\') && !words.ends_with("\\\\")
}

/// The title of a panel or of a code block, `title=...` or the only setting of an `expand`.
fn title(name: &str, settings: &str, out: &mut Vec<Block>) {
    let title = settings
        .split('|')
        .find_map(|s| s.strip_prefix("title="))
        .or((name == "expand").then_some(settings));
    if let Some(title) = title.map(one_line).filter(|t| !t.is_empty()) {
        out.push(Block::paragraph(format!("**{title}**")));
    }
}

/// Text with no macro that holds blocks: headings, lists, tables and paragraphs. A list goes on
/// over every block in it, and only an empty line ends it, as in Jira 10.3's own rendering.
fn lines(text: &str, list: &mut List, out: &mut Vec<Block>) {
    let mut paragraph = String::new();
    let earlier = out.len();
    // What stands before the first line end or after the last is part of a macro's own line, so
    // spaces there are no empty line.
    let text = text.trim_end_matches(|c: char| c != '\n' && c.is_whitespace());
    let text = match text.split_once('\n') {
        Some((first, more)) if first.trim().is_empty() => more,
        _ => text,
    };
    let mut all = text.lines().peekable();
    while let Some(raw) = all.next() {
        let line = raw.trim();
        if line.starts_with('|') && line.len() > 1 {
            end_paragraph(&mut paragraph, out);
            let mut rows = vec![row(line, &mut all)];
            while let Some(next) = all.next_if(|l| l.trim_start().starts_with('|')) {
                rows.push(row(next.trim(), &mut all));
            }
            out.extend(grid(rows));
        } else if let Some(found) = ITEM.captures(line) {
            end_paragraph(&mut paragraph, out);
            out.push(list.item(&found[1], &inline(&found[2], 0)));
        } else if line.is_empty() {
            end_paragraph(&mut paragraph, out);
            *list = List::default();
        } else if let Some(found) = HEADING.captures(line) {
            end_paragraph(&mut paragraph, out);
            let level = found[1].parse().unwrap_or(1);
            let text = one_line(&inline(&found[2], 0));
            out.push(Block::paragraph(format!("{} {text}", "#".repeat(level))));
        } else if let Some(text) = line.strip_prefix("bq. ") {
            end_paragraph(&mut paragraph, out);
            out.extend(quoted(vec![Block::paragraph(inline(text, 0))]));
        } else if line.len() >= 4 && line.chars().all(|c| c == '-') {
            end_paragraph(&mut paragraph, out);
            out.push(Block::paragraph("---".into()));
        } else if let (Some(under), Some(last)) = (list.under(), out[earlier..].last_mut())
            && paragraph.is_empty()
            && last.kind == Kind::Item
        {
            // A line right below an item belongs to it, but not to one inside a closed quotation
            // or panel.
            let _ = write!(last.text, "\n{under}{}", inline(line, 0));
        } else {
            paragraph.push_str(&inline(line, 0));
            paragraph.push('\n');
        }
    }
    end_paragraph(&mut paragraph, out);
}

/// Where a list stands: the kind and the count of each of its levels.
#[derive(Default)]
struct List {
    levels: Vec<(char, usize)>,
}

impl List {
    /// The marks are one letter for each level, `#` for a numbered one: `*#` is a numbered list in
    /// a plain one.
    fn item(&mut self, marks: &str, text: &str) -> Block {
        let marks: Vec<char> = marks.chars().collect();
        let depth = marks.len();
        self.levels.truncate(depth);
        if self.levels.last().is_some_and(|l| l.0 != marks[depth - 1]) && self.levels.len() == depth
        {
            self.levels.pop();
        }
        while self.levels.len() < depth {
            self.levels.push((marks[self.levels.len()], 0));
        }
        self.levels[depth - 1].1 += 1;
        let indent: usize = self.levels[..depth - 1]
            .iter()
            .map(|l| width(l.0, l.1))
            .sum();
        let (kind, n) = self.levels[depth - 1];
        let mark = if kind == '#' {
            format!("{n}. ")
        } else {
            "- ".into()
        };
        Block {
            text: format!("{}{mark}{text}", " ".repeat(indent)),
            kind: Kind::Item,
        }
    }

    /// The indent of a line that goes on with the last item.
    fn under(&self) -> Option<String> {
        let deep: usize = self.levels.iter().map(|l| width(l.0, l.1)).sum();
        (deep > 0).then(|| " ".repeat(deep))
    }
}

fn width(kind: char, n: usize) -> usize {
    if kind == '#' {
        // An item of a level nobody opened counts as the first.
        format!("{}. ", n.max(1)).len()
    } else {
        2
    }
}

/// One table row. A cell with a line end in it goes on until a line that ends in `|`.
fn row<'a>(
    first: &str,
    more: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>,
) -> Vec<String> {
    let mut whole = first.to_string();
    while !whole.trim_end().ends_with('|') {
        let Some(next) = more.next_if(|l| {
            let l = l.trim();
            !l.is_empty() && !l.starts_with('|')
        }) else {
            break;
        };
        whole.push('\n');
        whole.push_str(next.trim());
    }
    let mut cells: Vec<String> = vec![String::new()];
    let mut rest = whole.trim_start_matches('|');
    while let Some(c) = rest.chars().next() {
        let taken = match c {
            // A bar inside a link, code or a picture is not the end of a cell.
            '[' => rest.find(']').filter(|end| !rest[..*end].contains('\n')),
            '{' if rest.starts_with("{{") => rest.find("}}").map(|end| end + 1),
            '!' => IMAGE.find(rest).map(|m| m.end() - 1),
            '\\' if rest.starts_with("\\|") => Some(1),
            _ => None,
        }
        .map_or(c.len_utf8(), |last| last + 1);
        if c == '|' {
            rest = rest.trim_start_matches('|');
            cells.push(String::new());
            continue;
        }
        if let Some(cell) = cells.last_mut() {
            cell.push_str(&rest[..taken]);
        }
        rest = &rest[taken..];
    }
    if cells.last().is_some_and(|c| c.trim().is_empty()) {
        cells.pop();
    }
    cells
        .iter()
        .map(|c| {
            let mut inner = Vec::new();
            let text: Vec<String> = c.trim().lines().map(|l| inline(l, 0)).collect();
            end_paragraph(&mut text.join("\n"), &mut inner);
            cell(&inner)
        })
        .collect()
}

/// One line of words with their marks.
fn inline(text: &str, depth: usize) -> String {
    let mut out = String::new();
    let mut rest = text;
    let mut previous: Option<char> = None;
    // A mark with no end after one place has none after a later one either.
    let mut unended: Vec<char> = Vec::new();
    while let Some(c) = rest.chars().next() {
        let taken = match c {
            '\\' => escaped(rest, &mut out),
            '{' if rest.starts_with("{{") => monospace(rest, &mut out),
            '[' => link(rest, &mut out),
            '!' => IMAGE.captures(rest).map(|found| {
                let _ = write!(out, "[picture: {}]", &found[1]);
                found[0].len()
            }),
            'h' if rest.starts_with("http://") || rest.starts_with("https://") => {
                let end = rest
                    .find(|c: char| c.is_whitespace() || "|]<>\"".contains(c))
                    .unwrap_or(rest.len());
                out.push_str(&rest[..end]);
                Some(end)
            }
            '*' | '_' | '-'
                if depth < DEEPEST
                    && !unended.contains(&c)
                    && !rest[1..].starts_with(|n: char| n.is_whitespace() || n == c)
                    && previous.is_none_or(|p| !p.is_alphanumeric() && p != c) =>
            {
                let end = end_of_mark(rest, c);
                if end.is_none() {
                    unended.push(c);
                }
                end.map(|end| {
                    let mark = match c {
                        '*' => "**",
                        '_' => "*",
                        _ => "~~",
                    };
                    wrapped(&inline(&rest[1..end], depth + 1), mark, &mut out);
                    end + 1
                })
            }
            _ => None,
        };
        let taken = taken.unwrap_or_else(|| {
            out.push(if c == '\u{a0}' { ' ' } else { c });
            c.len_utf8()
        });
        previous = rest[..taken].chars().next_back();
        rest = &rest[taken..];
    }
    out
}

/// Where the mark that `rest` starts with ends: before a character that is no letter and no
/// digit, with words right before it.
fn end_of_mark(rest: &str, mark: char) -> Option<usize> {
    let mut before = mark;
    let mut chars = rest.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        let after = chars.peek().map(|(_, c)| *c);
        let ends = c == mark
            && at > 1
            && !before.is_whitespace()
            && before != '\\'
            && after.is_none_or(|a| !a.is_alphanumeric() && a != mark);
        if ends {
            return Some(at);
        }
        before = c;
    }
    None
}

/// A backslash takes the meaning from the mark after it, and two of them end a line. In a path
/// such as `\\server\share` they are plain words.
fn escaped(rest: &str, out: &mut String) -> Option<usize> {
    let next = rest[1..].chars().next()?;
    if next == '\\' {
        let ends = rest[2..].chars().next().is_none_or(char::is_whitespace);
        out.push_str(if ends { "\n" } else { "\\\\" });
        return Some(2);
    }
    if !"{}[]*_-+^~|!".contains(next) {
        return None;
    }
    out.push(next);
    Some(2)
}

/// `{{code}}`. Jira's editor writes `{{{}code{}}}`, with an empty macro at each end.
fn monospace(rest: &str, out: &mut String) -> Option<usize> {
    let run = rest.find("}}")?;
    let end = run + rest[run..].chars().take_while(|c| *c == '}').count() - 2;
    let inside = rest.get(2..end)?;
    let inside = inside.strip_prefix("{}").unwrap_or(inside);
    let inside = inside.strip_suffix("{}").unwrap_or(inside);
    if inside.trim().is_empty() {
        return None;
    }
    let mut text = String::new();
    let mut left = inside;
    while let Some(c) = left.chars().next() {
        let taken = if c == '\\' && !left.starts_with("\\\\") {
            escaped(left, &mut text)
        } else if left.starts_with("\\\\") {
            text.push_str("\\\\");
            Some(2)
        } else {
            None
        };
        let taken = taken.unwrap_or_else(|| {
            text.push(c);
            c.len_utf8()
        });
        left = &left[taken..];
    }
    code_span(&text, out);
    Some(end + 2)
}

/// `[words|address]`, `[address]`, `[~person]` or `[^file]`. Any other brackets are plain words.
fn link(rest: &str, out: &mut String) -> Option<usize> {
    let end = rest.find(']')?;
    let inside = &rest[1..end];
    if let Some(file) = inside.strip_prefix('^') {
        let _ = write!(out, "[attachment: {file}]");
        return Some(end + 1);
    }
    if let Some(person) = inside.strip_prefix('~') {
        out.push('@');
        out.push_str(person.strip_prefix("accountid:").unwrap_or(person));
        return Some(end + 1);
    }
    let mut parts = inside.split('|');
    let first = parts.next()?;
    let address = parts.next();
    let to = address.unwrap_or(first).trim();
    let known = ["http://", "https://", "mailto:", "ftp://", "file:"]
        .iter()
        .any(|s| to.starts_with(s));
    if !known {
        return None;
    }
    let words = one_line(&inline(first, DEEPEST));
    if address.is_none() || words == to || words.is_empty() {
        out.push_str(to);
    } else {
        web_link(&words, to, out);
    }
    Some(end + 1)
}

#[cfg(test)]
mod tests {
    use super::blocks;
    use crate::markdown::joined;

    /// Source: the goal of the change, the description "as readable Markdown", from Data Center's
    /// wiki markup, for a skill to work from.
    #[test]
    fn a_data_center_description_is_the_markdown_a_person_would_write() {
        let text = include_str!("../../../../fixtures/tickets/markup.txt");
        let wanted = include_str!("../../../../fixtures/tickets/markup.md");
        assert_eq!(joined(&blocks(text)), wanted);
    }

    /// Source: ADR-0056, no word of a ticket is lost: each line is from a public ticket whose
    /// text an earlier reading of the format got wrong or could get wrong.
    #[test]
    fn marks_that_are_words_stay_words_and_code_stays_as_typed() {
        for (typed, wanted) in [
            // HUDI-9455: Jira's own editor writes the empty macros.
            (
                "a test artifact ({{{}test/resources/hfile/from_hbase_writer.hfile{}}}) and",
                "a test artifact (`test/resources/hfile/from_hbase_writer.hfile`) and\n",
            ),
            // SPARK-63511.
            (
                "{noformat}\n[PARSE_SYNTAX_ERROR] Syntax error at or near 'no'\n{noformat}",
                "```\n[PARSE_SYNTAX_ERROR] Syntax error at or near 'no'\n```\n",
            ),
            // FLINK-41363: one mark with no other is a star.
            (
                "h3. Problem\nSELECT * FROM t is not *bold",
                "### Problem\n\nSELECT * FROM t is not *bold\n",
            ),
            // FLINK-24847.
            (
                "* throw?\n** If yes, a flag?\n*** which values?\n* or not",
                "- throw?\n  - If yes, a flag?\n    - which values?\n- or not\n",
            ),
            // FLINK-38174: Jira counts on after code, with no empty line between.
            (
                "# If you have not already, check it out:\n{code}\ncd flink\n{code}\n# Remove files and commit.\n  {code}\nsvn remove flink\n\nsvn commit\n{code} \n# Verify\n\n# Another list",
                "1. If you have not already, check it out:\n\n```\ncd flink\n```\n\n2. Remove files and commit.\n\n```\nsvn remove flink\n\nsvn commit\n```\n\n3. Verify\n1. Another list\n",
            ),
            // The same with a quotation, which has a count of its own.
            (
                "# Read\n{quote}\n# His first\n# His second\n{quote}\n# Answer\n{panel:title=Note}\n# Mine\n{panel}\n# Close",
                "1. Read\n> 1. His first\n> 2. His second\n2. Answer\n\n**Note**\n\n1. Mine\n3. Close\n",
            ),
            // Words below a quotation or a panel are no part of its last item.
            (
                "# Review the draft\n{quote}\n* old rule\n{quote}\nLeave this rule out\n# Send it",
                "1. Review the draft\n> - old rule\n\nLeave this rule out\n\n2. Send it\n",
            ),
            (
                "# Review the draft\n{panel}\n* old rule\n{panel}\nLeave this rule out\n# Send it",
                "1. Review the draft\n- old rule\n\nLeave this rule out\n\n2. Send it\n",
            ),
            // Jira 10.3 counts on after a heading and a table too.
            (
                "# Set it\nh3. Values\n# Run it\n|a|b|\n# Check it",
                "1. Set it\n\n### Values\n\n2. Run it\n\n| a | b |\n| --- | --- |\n\n3. Check it\n",
            ),
            // SPARK-38719: Markdown has no underline.
            (
                "+The test must have a check of:+\n# the entire error message\n# the error class",
                "+The test must have a check of:+\n\n1. the entire error message\n2. the error class\n",
            ),
        ] {
            assert_eq!(joined(&blocks(typed)), wanted, "{typed}");
        }
    }

    /// Source: ADR-0056, the description as Markdown and no word of it lost. The marks are those of
    /// Atlassian's page "Text formatting notation help", in words a ticket would have.
    #[test]
    fn each_mark_of_jiras_notation_becomes_markdown() {
        for (typed, wanted) in [
            (
                "see !screenshot-1.png|thumbnail! and !https://example.com/a.png!",
                "see [picture: screenshot-1.png] and [picture: https://example.com/a.png]\n",
            ),
            (
                "[the docs|https://example.com/docs], [https://example.com] or [mail us|mailto:help@example.com]",
                "[the docs](https://example.com/docs), https://example.com or [mail us](mailto:help@example.com)\n",
            ),
            (
                "[~ana.reyes] and [~accountid:5a01] added [^fix.patch], see arr[0]",
                "@ana.reyes and @5a01 added [attachment: fix.patch], see arr[0]\n",
            ),
            (
                "_new_ and -old- and *_both_*, not a-b-c or 2 * 3",
                "*new* and ~~old~~ and ***both***, not a-b-c or 2 * 3\n",
            ),
            (r"\*plain\* and \{code\}", "*plain* and {code}\n"),
            (
                "first line\\\\ second line at \\\\server\\share",
                "first line\nsecond line at \\\\server\\share\n",
            ),
            (
                r"run {{rm \*.tmp}} in {{C:\\tmp}}",
                "run `rm *.tmp` in `C:\\\\tmp`\n",
            ),
            ("an empty {{ }} mark", "an empty {{ }} mark\n"),
            ("bq. It hangs\n----\nWhy?", "> It hangs\n\n---\n\nWhy?\n"),
            (
                "# Stop it\nand wait\n#* on Linux\n#* on Windows\n- Start it",
                "1. Stop it\n   and wait\n   - on Linux\n   - on Windows\n- Start it\n",
            ),
            (
                "||Name||Value||\n|[a|https://example.com/a]|{{x|y}}|\n|!a.png|width=10!|1 \\| 2|\n|two\nlines|end|",
                "| Name | Value |\n| --- | --- |\n| [a](https://example.com/a) | `x\\|y` |\n| [picture: a.png] | 1 \\| 2 |\n| two<br>lines | end |\n",
            ),
            (
                "{color:red}Stop{color} {quote}and it was never closed",
                "Stop\n\nand it was never closed\n",
            ),
            ("{code}\nnever closed", "{code}\nnever closed\n"),
            (
                "{expand:The log}\nline 1\n{expand}\nend",
                "**The log**\n\nline 1\n\nend\n",
            ),
            (r"\{code} is a mark", "{code} is a mark\n"),
        ] {
            assert_eq!(joined(&blocks(typed)), wanted, "{typed}");
        }
    }
}
