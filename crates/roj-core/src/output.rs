//! A command's one typed result, printed as text, JSON or agent lines.

use crate::error::{Error, Kind, Result};
use crate::harmless::{harmless, harmless_json, harmless_lines};
use crate::profile::Chosen;
use crate::view::{self, Line, View};
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The width the text view assumes when a caller names none.
pub const DEFAULT_WIDTH: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
    Agent,
}

/// A command's one typed result. The same fields give the JSON (through `Serialize`) and
/// the lines a person or an agent reads, so a fact is written once.
pub trait Report: Serialize {
    /// Each entry is printed as one line, so a line end inside one is written out as `\n`. Text
    /// that has lines of its own, such as the person's words, goes in as one entry per line.
    fn lines(&self) -> Vec<String>;

    /// What a person at a terminal reads. Until a command has a designed view it shows its
    /// `lines()` and `next` as they are; the agent format never reads this.
    fn view(&self, v: &mut View) {
        v.raw(self.lines());
        if let Some(next) = self.next() {
            v.raw(vec![format!("next: {next}")]);
        }
    }

    /// The command to run next, printed after the lines and added to the JSON as `next`.
    fn next(&self) -> Option<String> {
        None
    }

    /// The exit code of a run that finished but is not a clean success.
    fn exit(&self) -> u8 {
        0
    }
}

/// A result ready to print in any format. `json` is built through `serde_json::Value`,
/// whose object keys keep the order they were inserted in (`preserve_order`, which the MCP
/// config merge needs), so the printed key order follows the fields.
#[derive(Debug)]
pub struct Output {
    json: Value,
    view: View,
    lines: Vec<String>,
    next: Option<String>,
    exit: u8,
}

impl Output {
    pub fn of<R: Report>(report: &R) -> Result<Output> {
        let json = serde_json::to_value(report)
            .map_err(|e| Error::new(Kind::Internal, format!("cannot print the result: {e}")))?;
        let mut v = View::new();
        report.view(&mut v);
        Ok(Output {
            json,
            view: v,
            lines: report.lines(),
            next: report.next(),
            exit: report.exit(),
        })
    }

    /// Adds fields to the JSON only; the lines, `next` and the exit code stay as the command's.
    pub fn amend_json(&mut self, change: impl FnOnce(&mut Value)) {
        change(&mut self.json);
    }

    /// Opens the answer with the profile that a name led to.
    pub fn say_profile(&mut self, chosen: &Chosen) {
        self.lines.insert(0, chosen.line());
        self.view.open_with(chosen.line());
        self.json["profile"] = json!(chosen.profile);
        self.json["profile_from"] = json!(chosen.from);
    }

    pub fn exit_code(&self) -> u8 {
        self.exit
    }

    /// The text view laid out for `width` columns, for the program to draw with colour.
    pub fn text_lines(&self, width: usize) -> Vec<Line> {
        self.view.lines(width)
    }

    pub fn render(&self, format: Format) -> String {
        match format {
            Format::Json => {
                let mut value = self.json.clone();
                if let (Some(next), Some(map)) = (&self.next, value.as_object_mut()) {
                    map.insert("next".into(), json!(next));
                }
                format!("{}\n", harmless_json(&value.to_string()))
            }
            Format::Text => view::plain(&self.text_lines(DEFAULT_WIDTH)),
            Format::Agent => {
                let mut out = String::new();
                for line in &self.lines {
                    out.push_str(&harmless(line));
                    out.push('\n');
                }
                if let Some(next) = &self.next {
                    let _ = writeln!(out, "next: {}", harmless(next));
                }
                out
            }
        }
    }
}

pub fn render_error(err: &Error, format: Format) -> String {
    match format {
        Format::Json => {
            let mut inner = json!({"kind": err.kind.name(), "message": err.message});
            inner["next"] = json!(err.next);
            let value = json!({ "error": inner });
            format!("{}\n", harmless_json(&value.to_string()))
        }
        Format::Text => view::plain(&view::error_lines(
            &err.message,
            err.next.as_deref(),
            DEFAULT_WIDTH,
        )),
        Format::Agent => {
            let mut out = format!(
                "error: {}\nmessage: {}\n",
                err.kind.name(),
                harmless_lines(&err.message)
            );
            if let Some(next) = &err.next {
                let _ = writeln!(out, "next: {}", harmless(next));
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    //! Intent: issue #74, a control character in text from a fetched repository is shown as
    //! harmless text in every format, never sent raw to a terminal; and issue #108, the same
    //! for one that reorders or hides text, whose rule `harmless::tests` owns.
    //! Layer: unit, because every format is built here from one result, so each such character
    //! can be tried in each place text can stand.
    use super::*;
    use crate::harmless::tests::unseen;
    use crate::view::{Cell, Mark, Row};
    use std::collections::HashSet;

    /// A result with `text` in every kind of block a view has, in an agent line and in `next`.
    #[derive(Serialize)]
    struct Everywhere {
        text: String,
    }

    impl Report for Everywhere {
        fn lines(&self) -> Vec<String> {
            vec![format!("  {}  current", self.text)]
        }

        fn next(&self) -> Option<String> {
            Some(format!("roj show {}", self.text))
        }

        fn view(&self, v: &mut View) {
            let t = || self.text.clone();
            v.answer(Mark::Ok, t())
                .title(t())
                .paragraph(t())
                .section(t())
                .section_noted(t(), t())
                .table(vec![
                    Row::new(vec![Cell::name(t()), Cell::prose(t()), Cell::dim(t())])
                        .detail(vec![t()])
                        .whole(t()),
                    Row::new(vec![Cell::name_noted(t(), t()), Cell::prose(t())]),
                ])
                .pairs(vec![("Source", t())])
                .groups(vec![(t(), vec![t()])])
                .context(t())
                .raw(vec![t()])
                .next(t(), Some(&self.text));
        }
    }

    fn controls() -> impl Iterator<Item = char> {
        (0..=0x9f).filter_map(char::from_u32).filter(|c| {
            // Unicode's control characters: U+0000 to U+001F and U+007F to U+009F.
            *c <= '\u{1f}' || *c >= '\u{7f}'
        })
    }

    /// What a terminal would act on. A line end is roj's own and a tab only moves the cursor.
    fn raw(printed: &str) -> Vec<char> {
        printed
            .chars()
            .filter(|c| c.is_control() && !['\n', '\t'].contains(c))
            .collect()
    }

    /// Names the one character that differs: a failure that printed both texts would fill
    /// megabytes.
    fn first_difference(printed: &str, expected: &str) -> Option<(Option<char>, Option<char>)> {
        let to_the_end = |text: &str| text.chars().map(Some).chain([None]).collect::<Vec<_>>();
        to_the_end(printed)
            .into_iter()
            .zip(to_the_end(expected))
            .find(|(printed, expected)| printed != expected)
    }

    #[test]
    fn no_format_prints_a_raw_control_or_unseen_character_wherever_the_text_stands() {
        assert_eq!(controls().count(), 65);
        for c in controls().chain(unseen()) {
            let text = format!("pack/tidy{c}[2Kcode");
            let out = Output::of(&Everywhere { text: text.clone() }).unwrap();
            let err = Error::new(Kind::NotFound, text.clone()).next(text.clone());
            for format in [Format::Text, Format::Agent, Format::Json] {
                for printed in [out.render(format), render_error(&err, format)] {
                    assert_eq!(raw(&printed), [], "{c:?} in {format:?}: {printed:?}");
                    let seen = c.is_control() || !printed.contains(c);
                    assert!(seen, "{c:?} in {format:?}: {printed:?}");
                }
            }
            // One entry is one line, so a name cannot add a `next:` line of its own.
            let agent = out.render(Format::Agent);
            assert_eq!(agent.lines().count(), 2, "{c:?}: {agent:?}");
            // JSON gives a program the text as its author wrote it.
            let json: Value = serde_json::from_str(&out.render(Format::Json)).unwrap();
            assert_eq!(json["text"], text, "{c:?}");
            let json: Value = serde_json::from_str(&render_error(&err, Format::Json)).unwrap();
            assert_eq!(json["error"]["message"], text, "{c:?}");
        }
    }

    /// Source: ADR-0041, agent lines and JSON do not change by a byte: every character that is
    /// seen, and a tab, prints as it is.
    #[test]
    fn every_other_character_prints_as_it_is() {
        let unseen: HashSet<char> = unseen().collect();
        let ordinary: String = (0xa0..=u32::from(char::MAX))
            .chain(0x20..=0x7e)
            .chain([0x09])
            .filter_map(char::from_u32)
            .filter(|c| !unseen.contains(c))
            .collect();
        assert_eq!(
            ordinary.chars().count(),
            0x0011_0000 - 0x800 - 64 - unseen.len()
        );
        let out = Output::of(&Everywhere {
            text: ordinary.clone(),
        })
        .unwrap();
        assert_eq!(
            first_difference(
                &out.render(Format::Agent),
                &format!("  {ordinary}  current\nnext: roj show {ordinary}\n")
            ),
            None
        );
        let as_serde_writes_it = json!({"text": ordinary, "next": format!("roj show {ordinary}")});
        assert_eq!(
            first_difference(
                &out.render(Format::Json),
                &format!("{as_serde_writes_it}\n")
            ),
            None
        );
    }

    /// Source: the errors `roj doctor` and a bad `roj.toml` print today: the parser's message
    /// points at the fault on lines of its own.
    #[test]
    fn an_error_keeps_the_lines_its_message_has() {
        let err = Error::new(
            Kind::Parse,
            "roj.toml: TOML parse error at line 1, column 6\r\n  |\n1 | this is \u{1b}[31m= not toml",
        );
        assert_eq!(
            render_error(&err, Format::Agent),
            "error: parse\nmessage: roj.toml: TOML parse error at line 1, column 6\n  |\n1 | this is \\u{1b}[31m= not toml\n"
        );
        assert_eq!(
            render_error(&err, Format::Text),
            "error: roj.toml: TOML parse error at line 1, column 6\n  |\n1 | this is \\u{1b}[31m= not toml\n"
        );
    }
}
