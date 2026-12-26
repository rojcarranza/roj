//! The files a copy is made of: Roj's marker, one line a page, and the pages.

use super::confluence::Listed;
use super::storage::masked;
use crate::clock;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// Goes up when a page's text is written another way, so every page is read again.
const FORMAT: u32 = 1;
const MADE_BY: &str = "roj wiki update";
/// How much of a title a file's name keeps, for Windows' limit on a path.
const NAME: usize = 60;

/// `roj-wiki.toml`: by it Roj knows a repository as its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Marker {
    made_by: String,
    pub format: u32,
    pub space: String,
    pub site: String,
    /// When the wiki was read, RFC 3339.
    pub updated: String,
    pub pages: usize,
}

impl Marker {
    pub(crate) fn new(space: &str, site: &str, pages: usize) -> Marker {
        Marker {
            made_by: MADE_BY.into(),
            format: FORMAT,
            space: space.into(),
            site: site.into(),
            updated: clock::now(),
            pages,
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Marker> {
        toml::from_str::<Marker>(text)
            .ok()
            .filter(|m| m.made_by == MADE_BY && clock::parse(&m.updated).is_some())
    }

    pub(crate) fn text(&self) -> Result<String, String> {
        let body = toml::to_string(self).map_err(|e| e.to_string())?;
        Ok(format!(
            "# Roj replaces everything in this branch each time it copies the space.\n{body}"
        ))
    }

    /// Whether the pages were written the way this Roj writes them.
    pub(crate) fn same_format(&self) -> bool {
        self.format == FORMAT
    }

    pub(crate) fn newer_format(&self) -> bool {
        self.format > FORMAT
    }

    pub(crate) fn seconds(&self) -> i64 {
        clock::parse(&self.updated).unwrap_or_default()
    }
}

/// A line of `pages.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PageLine {
    pub id: String,
    pub title: String,
    pub link: String,
    pub version: u64,
    pub changed: String,
    pub labels: Vec<String>,
}

impl PageLine {
    pub(crate) fn new(site: &str, page: &Listed) -> PageLine {
        let clean = |text: &str| -> String {
            let seen: String = text
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            masked(&seen.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        // An address made of the title says what the title says, a masked e-mail address too.
        let link = format!("{site}{}", page.path);
        let plain = page.path.starts_with('/') && masked(&link) == link;
        PageLine {
            id: page.id.clone(),
            title: Some(clean(&page.title))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| page.id.clone()),
            link: if plain && !link.contains(char::is_whitespace) {
                link
            } else {
                format!("{site}/pages/viewpage.action?pageId={}", page.id)
            },
            version: page.version,
            changed: page.changed.clone(),
            labels: page.labels.iter().map(|l| clean(l)).collect(),
        }
    }

    /// The page's file: a folder for the space, the page's number, and its title in letters every
    /// computer can write.
    pub(crate) fn file(&self, space: &str) -> String {
        let mut name = String::new();
        for c in self.title.chars() {
            if c.is_ascii_alphanumeric() {
                name.push(c.to_ascii_lowercase());
            } else if !name.is_empty() && !name.ends_with('-') {
                name.push('-');
            }
            if name.len() >= NAME {
                break;
            }
        }
        let name = name.trim_end_matches('-');
        if name.is_empty() {
            format!("{space}/{}.md", self.id)
        } else {
            format!("{space}/{}-{name}.md", self.id)
        }
    }

    /// What the page's file starts with. `roj-wiki` reads the first three lines.
    pub(crate) fn front(&self) -> String {
        let mut text = format!("---\ntitle: {}\nlink: {}\n", self.title, self.link);
        if !self.changed.is_empty() {
            let _ = writeln!(text, "changed: {}", self.changed);
        }
        if !self.labels.is_empty() {
            let _ = writeln!(text, "labels: {}", self.labels.join(", "));
        }
        text.push_str("---\n\n");
        text
    }
}

/// The page's own text in a file that `front` starts; none when it does not.
pub(crate) fn body(file: &str) -> Option<&str> {
    let rest = file.strip_prefix("---\n")?;
    let end = rest.find("\n---\n")?;
    Some(
        rest[end + 5..]
            .strip_prefix('\n')
            .unwrap_or(&rest[end + 5..]),
    )
}
