//! A command's one typed result, printed as text, JSON or agent lines.

use crate::error::Error;
use serde_json::{Value, json};
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
    Agent,
}

/// What a command returns. `json` is the whole fact set; `lines` is what a person
/// or an agent reads. Both carry the same facts.
#[derive(Debug)]
pub struct Output {
    pub json: Value,
    pub lines: Vec<String>,
    pub next: Option<String>,
    pub exit: u8,
}

impl Output {
    pub fn new(json: Value, lines: Vec<String>) -> Self {
        Output {
            json,
            lines,
            next: None,
            exit: 0,
        }
    }

    #[must_use]
    pub fn next(mut self, next: impl Into<String>) -> Self {
        self.next = Some(next.into());
        self
    }

    #[must_use]
    pub fn exit(mut self, code: u8) -> Self {
        self.exit = code;
        self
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
            Format::Text | Format::Agent => {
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
        Format::Text | Format::Agent => {
            let mut out = format!("error: {}\nmessage: {}\n", err.kind.name(), err.message);
            if let Some(next) = &err.next {
                let _ = writeln!(out, "next: {next}");
            }
            out
        }
    }
}
