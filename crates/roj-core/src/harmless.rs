//! Text as roj prints it. A name or a description comes from a repository somebody else wrote,
//! and a terminal acts on a control character in it: it can retitle the window, hide or rewrite
//! text, or write the clipboard. So each one is written out, such as `\u{1b}` for an escape.

use std::fmt::Write as _;

/// `text` on one line, its control characters written out. A tab stays: it only moves the
/// cursor along, and it is the indentation of a script a person reads before an allow.
pub fn harmless(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && c != '\t' {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// The same for text that has lines of its own, such as an error that quotes a file: its line
/// ends stay, a Windows one as a plain one.
pub fn harmless_lines(text: &str) -> String {
    text.split('\n')
        .map(|line| harmless(line.strip_suffix('\r').unwrap_or(line)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `json` with the control characters JSON allows raw, U+007F to U+009F, written `\u009b`.
/// They sit only inside its strings, so what reads it gets the same text back.
pub(crate) fn harmless_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_control() {
            let _ = write!(out, "\\u{:04x}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}
