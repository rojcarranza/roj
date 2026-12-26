#![doc = include_str!("../README.md")]
#![warn(missing_docs)]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod cut;
mod folder;
mod index;
mod lines;
mod read;
mod search;
mod words;

pub use cut::{Section, cut};
pub use folder::{Changes, FolderError, Skipped, refresh};
pub use index::{Index, Page, version_of};
pub use lines::{Line, Opening, Unplaced, opening};
pub use read::{Heading, Reading, read, tokens};
pub use search::{Found, Hit, search};
