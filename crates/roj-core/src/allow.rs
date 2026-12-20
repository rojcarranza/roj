//! `allow.toml` in the data folder: the script versions the person allowed on this machine
//! (tech spec, the allow list). An allow names one version by its hash, so a changed
//! script has no allow until the person gives one again.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::{Dirs, display};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AllowEntry {
    /// `source/tool`
    pub name: String,
    /// The commit the allowed version was read at, for the person reading the file.
    pub commit: String,
    pub hash: String,
    /// When it was allowed, RFC 3339 in UTC.
    pub allowed: String,
}

/// What the allow list says about a script's current version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Allowed {
    /// This exact version is allowed.
    Allowed,
    /// No version of it was ever allowed.
    NotAllowed,
    /// Another version was allowed; this one was not.
    Changed,
}

impl Allowed {
    pub fn name(self) -> &'static str {
        match self {
            Allowed::Allowed => "allowed",
            Allowed::NotAllowed => "not-allowed",
            Allowed::Changed => "changed",
        }
    }
}

pub(crate) struct AllowList {
    path: PathBuf,
    entries: Vec<AllowEntry>,
}

impl AllowList {
    pub(crate) fn load(dirs: &Dirs) -> Result<AllowList> {
        let path = dirs.data.join("allow.toml");
        let entries = match atomic_file::read_to_string_if_exists(&path)? {
            None => Vec::new(),
            Some(text) => {
                toml::from_str::<File>(&text)
                    .map_err(|e| Error::new(Kind::Parse, format!("{}: {e}", display(&path))))?
                    .scripts
            }
        };
        Ok(AllowList { path, entries })
    }

    pub(crate) fn save(&mut self) -> Result<()> {
        self.entries.sort_by(|a, b| a.name.cmp(&b.name));
        let text = toml::to_string(&File {
            version: 1,
            scripts: self.entries.clone(),
        })
        .map_err(|e| Error::new(Kind::Internal, format!("allow list: {e}")))?;
        atomic_file::write_atomic(&self.path, &text)
    }

    pub(crate) fn check(&self, name: &str, hash: &str) -> Allowed {
        let mut seen = false;
        for e in self.entries.iter().filter(|e| e.name == name) {
            if e.hash == hash {
                return Allowed::Allowed;
            }
            seen = true;
        }
        if seen {
            Allowed::Changed
        } else {
            Allowed::NotAllowed
        }
    }

    /// The entry of the allowed version, when this exact version is allowed.
    pub(crate) fn find(&self, name: &str, hash: &str) -> Option<&AllowEntry> {
        self.entries
            .iter()
            .find(|e| e.name == name && e.hash == hash)
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// The entries of the named scripts, as they are now.
    pub(crate) fn entries_of(&self, names: &[String]) -> Vec<AllowEntry> {
        self.entries
            .iter()
            .filter(|e| names.contains(&e.name))
            .cloned()
            .collect()
    }

    /// Puts the named scripts' entries back as `kept` holds them: any entry they have now
    /// goes, so an allow given since is withdrawn.
    pub(crate) fn restore(&mut self, names: &[String], kept: &[AllowEntry]) {
        self.entries.retain(|e| !names.contains(&e.name));
        self.entries.extend(kept.iter().cloned());
    }

    /// Allows one version, replacing any earlier allow of the same script.
    pub(crate) fn put(&mut self, entry: AllowEntry) {
        self.entries.retain(|e| e.name != entry.name);
        self.entries.push(entry);
    }
}

/// The current time as RFC 3339 in UTC, such as `2026-12-14T12:05:09Z`.
pub(crate) fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    rfc3339_utc(i64::try_from(secs).unwrap_or(0))
}

/// Seconds since 1970 as a civil date and time in UTC, with no time library: the
/// days-to-date steps of Howard Hinnant's `civil_from_days`, which count in 400-year eras
/// that start on 1 March so the leap day falls at the end of a year.
fn rfc3339_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(default, rename = "script")]
    scripts: Vec<AllowEntry>,
}

#[cfg(test)]
mod tests {
    //! Intent: the tech spec's allow list keeps the time each script was allowed, which a
    //! person reads in plain text. Layer: unit, no clock: fixed instants with known dates.
    use super::*;

    #[test]
    fn instants_print_as_their_utc_dates_across_leap_days_and_eras() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        // 2000 is a leap year although divisible by 100, because it is divisible by 400.
        assert_eq!(rfc3339_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339_utc(951_868_800), "2000-03-01T00:00:00Z");
        assert_eq!(rfc3339_utc(1_797_250_987), "2026-12-14T12:23:07Z");
        assert_eq!(rfc3339_utc(-1), "1969-12-31T23:59:59Z");
    }
}
