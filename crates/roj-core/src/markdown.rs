//! The Markdown that Roj writes from a text of another form: a wiki page as Confluence stores it,
//! or a ticket's text as Jira does. Code is kept letter for letter and starts at the first column,
//! also inside a list, so a command can be copied as its author wrote it.

use std::fmt::Write as _;

/// One block of Markdown.
pub(crate) struct Block {
    pub text: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Paragraph,
    /// A line of a list; two of them have no blank line between them.
    Item,
    /// A code block, which no list indents.
    Code,
}

impl Block {
    pub(crate) fn paragraph(text: String) -> Block {
        Block {
            text,
            kind: Kind::Paragraph,
        }
    }
}

/// The blocks as one text that ends in a line end, or nothing.
pub(crate) fn joined(blocks: &[Block]) -> String {
    let mut text = String::new();
    let mut last = None;
    for block in blocks {
        text.push_str(match (last, block.kind) {
            (None, _) => "",
            (Some(Kind::Item), Kind::Item) => "\n",
            _ => "\n\n",
        });
        text.push_str(&block.text);
        last = Some(block.kind);
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// Moves the text gathered so far into a block of its own.
pub(crate) fn end_paragraph(line: &mut String, out: &mut Vec<Block>) {
    let text: Vec<String> = std::mem::take(line)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(plain_line)
        .collect();
    if !text.is_empty() {
        out.push(Block {
            text: text.join("\n"),
            kind: Kind::Paragraph,
        });
    }
}

/// A line of text that Markdown would read as a heading, a rule, a fence or HTML, marked as text.
fn plain_line(line: &str) -> String {
    let rule = line.len() > 1 && (line.chars().all(|c| c == '-') || line.chars().all(|c| c == '='));
    let marked = ["#", "```", "~~~", "<"].iter().any(|m| line.starts_with(m));
    if rule || marked {
        format!("\\{line}")
    } else {
        line.to_string()
    }
}

/// The blocks as a quotation. Code stays as it is, so it can still be copied.
pub(crate) fn quoted(blocks: Vec<Block>) -> Vec<Block> {
    blocks
        .into_iter()
        .map(|b| match b.kind {
            Kind::Code => b,
            _ => Block {
                text: format!("> {}", b.text.replace('\n', "\n> ")),
                ..b
            },
        })
        .collect()
}

/// A fenced block. The fence is longer than any run of backticks in the text, so nothing in it
/// ends the block.
pub(crate) fn code(text: &str, language: &str) -> Vec<Block> {
    let text = text.trim_matches(['\n', '\r']);
    if text.trim().is_empty() {
        return Vec::new();
    }
    let fence = "`".repeat((longest_run(text, '`') + 1).max(3));
    let language: String = language
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || "+-#._".contains(*c))
        .collect();
    vec![Block {
        text: format!("{fence}{language}\n{text}\n{fence}"),
        kind: Kind::Code,
    }]
}

fn longest_run(text: &str, of: char) -> usize {
    text.split(|c| c != of).map(str::len).max().unwrap_or(0)
}

/// The blocks of a list's item: the mark before the first, the others below it.
pub(crate) fn item(mark: &str, inner: Vec<Block>) -> Vec<Block> {
    let under = " ".repeat(mark.len());
    let mut out = Vec::new();
    for (i, b) in inner.into_iter().enumerate() {
        let first = i == 0;
        if b.kind == Kind::Code {
            if first {
                out.push(Block {
                    text: mark.trim_end().to_string(),
                    kind: Kind::Item,
                });
            }
            out.push(b);
            continue;
        }
        let text = b.text.replace('\n', &format!("\n{under}"));
        out.push(Block {
            text: format!("{}{text}", if first { mark } else { &under }),
            kind: if first { Kind::Item } else { b.kind },
        });
    }
    out
}

/// A table of cells that `cell` wrote, its first row as the heading.
pub(crate) fn grid(rows: Vec<Vec<String>>) -> Vec<Block> {
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .filter(|row| row.iter().any(|c| !c.is_empty()))
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for (i, mut row) in rows.into_iter().enumerate() {
        row.resize(width, String::new());
        lines.push(format!("| {} |", row.join(" | ")));
        if i == 0 {
            lines.push(format!("|{}", " --- |".repeat(width)));
        }
    }
    vec![Block {
        text: lines.join("\n"),
        kind: Kind::Paragraph,
    }]
}

pub(crate) fn cell(inner: &[Block]) -> String {
    inner
        .iter()
        .map(|b| b.text.replace('\n', "<br>").replace('|', "\\|"))
        .collect::<Vec<_>>()
        .join("<br>")
}

/// Text in a paragraph, where any run of spaces and line ends counts as one space.
pub(crate) fn flowing(text: &str, line: &mut String) {
    for c in text.chars() {
        let c = if c == '\u{a0}' || c.is_control() {
            ' '
        } else {
            c
        };
        let after_space = line.ends_with([' ', '\n']);
        if !(c == ' ' && after_space) {
            line.push(c);
        }
    }
}

/// `text` between two marks, with the spaces at its ends outside them, where Markdown wants them.
pub(crate) fn wrapped(text: &str, mark: &str, line: &mut String) {
    let inside = text.trim();
    if inside.is_empty() {
        return flowing(text, line);
    }
    let start = text.len() - text.trim_start().len();
    flowing(&text[..start], line);
    line.push_str(mark);
    line.push_str(inside);
    line.push_str(mark);
    flowing(&text[start + inside.len()..], line);
}

/// Code within a line. Its marks are longer than any run of backticks in it.
pub(crate) fn code_span(text: &str, line: &mut String) {
    let text = text.replace(['\n', '\r'], " ");
    if text.trim().is_empty() {
        flowing(&text, line);
    } else {
        wrapped(&text, &"`".repeat(longest_run(&text, '`') + 1), line);
    }
}

pub(crate) fn web_link(text: &str, to: &str, line: &mut String) {
    let to = to
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29");
    let _ = write!(line, "[{text}]({to})");
}

pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
