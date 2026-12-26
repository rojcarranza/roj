//! Which pages of a space may be copied, and which repository Roj may replace. Both decide what
//! can leave the wiki, so they are plain functions, checked over every small case
//! (`wiki_copy/rules.rs`).

use std::collections::{BTreeMap, BTreeSet};

/// What the wiki said about who may read a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// No person or group is named, so everyone who sees the space may read it.
    Open,
    Restricted,
    /// The wiki did not say, or not in full.
    Unknown,
}

/// A page, or a folder above one.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub reading: Reading,
    /// The pages and folders above it, or only the nearest one; none when the wiki did not say.
    pub above: Option<Vec<String>>,
}

/// The places that may be copied: open themselves, and everything above them known and open too.
/// A place the wiki names and did not list is one this person may not see in full, so nothing
/// below it is copied either.
pub(crate) fn open_places(places: &BTreeMap<String, Place>) -> BTreeSet<String> {
    // Leaving out until nothing changes also ends when two places name each other.
    let mut open: BTreeSet<String> = places
        .iter()
        .filter(|(_, p)| p.reading == Reading::Open && p.above.is_some())
        .map(|(id, _)| id.clone())
        .collect();
    loop {
        let shut: Vec<String> = open
            .iter()
            .filter(|id| {
                places[*id]
                    .above
                    .iter()
                    .flatten()
                    .any(|up| !open.contains(up))
            })
            .cloned()
            .collect();
        if shut.is_empty() {
            return open;
        }
        for id in shut {
            open.remove(&id);
        }
    }
}

/// What the branch Roj writes holds now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found {
    /// The repository has no branch and no tag.
    Nothing,
    /// It has other branches or tags, and not the one Roj writes.
    OtherBranches,
    /// The branch is there without Roj's marker, or with one that cannot be read.
    NoMarker,
    Marker {
        space: String,
        site: String,
    },
}

/// Why Roj must not replace what the repository holds; none when it may.
pub(crate) fn refusal(found: &Found, space: &str, site: Option<&str>) -> Option<String> {
    match found {
        Found::OtherBranches | Found::NoMarker => {
            Some("the repository holds something Roj did not make".into())
        }
        Found::Marker { space: theirs, .. } if theirs != space => Some(format!(
            "the repository holds a copy of another space, {theirs}"
        )),
        Found::Marker { site: theirs, .. } if site.is_some_and(|s| s != theirs) => {
            Some("the repository holds a copy of the same space on another wiki".into())
        }
        Found::Nothing | Found::Marker { .. } => None,
    }
}
