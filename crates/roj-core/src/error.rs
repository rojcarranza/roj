//! One error type for every command. The kind decides the exit code and the
//! `kind` field of `--format json` errors (tech spec, chapter 6).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

    pub fn exit_code(self) -> i32 {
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
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Error {
            kind,
            message: message.into(),
            next: None,
        }
    }

    pub fn next(mut self, next: impl Into<String>) -> Self {
        self.next = Some(next.into());
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::new(Kind::Io, e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
