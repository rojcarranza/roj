//! One error type for every command. The kind decides the exit code and the
//! `kind` field of `--format json` errors (tech spec, chapter 6).

use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Usage,
    NotRegistered,
    NotFound,
    Refused,
    Conflict,
    Network,
    Git,
    Io,
    Parse,
    State,
    Internal,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Usage => "usage",
            Kind::NotRegistered => "not-registered",
            Kind::NotFound => "not-found",
            Kind::Refused => "refused",
            Kind::Conflict => "conflict",
            Kind::Network => "network",
            Kind::Git => "git",
            Kind::Io => "io",
            Kind::Parse => "parse",
            Kind::State => "state",
            Kind::Internal => "internal",
        }
    }

    pub fn exit_code(self) -> u8 {
        match self {
            Kind::Usage => 2,
            Kind::Refused | Kind::NotRegistered | Kind::State => 3,
            Kind::Conflict => 4,
            Kind::NotFound => 5,
            Kind::Network | Kind::Git | Kind::Io | Kind::Parse | Kind::Internal => 1,
        }
    }
}

#[derive(Debug)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
    pub next: Option<String>,
    /// `next` is a line to paste, so no view may break it.
    pub paste: bool,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Error {
            kind,
            message: message.into(),
            next: None,
            paste: false,
        }
    }

    /// An io failure named by what it was about, such as a path or a program.
    pub fn io(what: impl fmt::Display, e: &std::io::Error) -> Self {
        Error::new(Kind::Io, format!("{what}: {e}"))
    }

    #[must_use]
    pub fn next(mut self, next: impl Into<String>) -> Self {
        self.next = Some(next.into());
        self
    }

    #[must_use]
    pub fn next_to_paste(self, line: impl Into<String>) -> Self {
        Error {
            paste: true,
            ..self.next(line)
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
