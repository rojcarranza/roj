//! A command's one typed result, printed as text, JSON or agent lines.

use crate::error::{Error, Kind, Result};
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
                format!("{value}\n")
            }
            Format::Text => view::plain(&self.text_lines(DEFAULT_WIDTH)),
            Format::Agent => {
                let mut out = String::new();
                for line in &self.lines {
                    out.push_str(line);
                    out.push('\n');
                }
                if let Some(next) = &self.next {
                    let _ = writeln!(out, "next: {next}");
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
            format!("{}\n", json!({ "error": inner }))
        }
        Format::Text => view::plain(&view::error_lines(
            &err.message,
            err.next.as_deref(),
            DEFAULT_WIDTH,
        )),
        Format::Agent => {
            let mut out = format!("error: {}\nmessage: {}\n", err.kind.name(), err.message);
            if let Some(next) = &err.next {
                let _ = writeln!(out, "next: {next}");
            }
            out
        }
    }
}
