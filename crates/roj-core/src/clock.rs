//! Times for the journal: RFC 3339 in UTC, parsed back from any offset, and sortable run ids.
//! Written by hand because std has no date type and the journal needs only these few functions.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Seconds since 1970 as `2026-12-11T09:14:02Z`. Always UTC: the offset is `Z`, which
/// RFC 3339 allows, so a line reads the same on every machine.
pub(crate) fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Today's UTC date, `2026-12-14`.
pub(crate) fn today() -> String {
    now().chars().take(10).collect()
}

pub(crate) fn now() -> String {
    rfc3339(now_secs())
}

/// Seconds since 1970 of an RFC 3339 time with any offset, or of a plain `YYYY-MM-DD`
/// taken as midnight UTC. The time may leave out its seconds and its offset. `None` for any
/// other text, and for a date or a time of day that does not exist.
pub(crate) fn parse(text: &str) -> Option<i64> {
    let (date, time) = match text.split_once(['T', 't', ' ']) {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    let mut secs = date_secs(date)?;
    if let Some(time) = time {
        secs += time_secs(time)?;
    }
    Some(secs)
}

/// Midnight UTC of a `YYYY-MM-DD` the calendar has.
pub(crate) fn date_secs(date: &str) -> Option<i64> {
    // The number parser takes signs and any count of digits, which would read `20260-3-02` as
    // the year 20260, so the shape is checked first.
    let shaped = date.len() == 10
        && date.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return None;
    }
    let mut parts = date.splitn(3, '-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // A day past its month's end counts on into the next month, so only a date the calendar has
    // comes back from its day count as it was given.
    let days = days_from_civil(year, month, day);
    (civil_from_days(days) == (year, month, day)).then_some(days * 86_400)
}

/// Seconds into the day of a time that a clock shows, `hh:mm`, `hh:mm:ss` or
/// `hh:mm:ss.fraction`, moved to UTC by the `Z` or the `+hh:mm` after it. One without either is
/// UTC already.
fn time_secs(time: &str) -> Option<i64> {
    let split = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(split);
    let (minute, second) = match clock.split_at_checked(5)? {
        (minute, "") => (minute, "00"),
        (minute, rest) => (minute, rest.strip_prefix(':')?),
    };
    let (second, fraction) = second.split_once('.').unwrap_or((second, "0"));
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let offset = match zone.split_at_checked(1) {
        None | Some(("Z" | "z", "")) => 0,
        Some(("+", offset)) => minute_secs(offset)?,
        Some(("-", offset)) => -minute_secs(offset)?,
        Some(_) => return None,
    };
    // RFC 3339 writes a leap second as second 60.
    Some(minute_secs(minute)? + two_digits(second, 60)? - offset)
}

/// The seconds in `hh:mm`, at most `23:59`.
fn minute_secs(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    Some(two_digits(hours, 23)? * 3600 + two_digits(minutes, 59)? * 60)
}

/// A number written with two digits, at most `most`.
fn two_digits(text: &str, most: i64) -> Option<i64> {
    // The number parser takes a sign, which would read `+7` as 7.
    let shaped = text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit());
    text.parse().ok().filter(|n| shaped && *n <= most)
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// 64 bits that differ between processes and between calls, with no outside crate:
/// `RandomState` is seeded by the operating system.
pub(crate) fn random_u64() -> u64 {
    RandomState::new().build_hasher().finish()
}

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A 26-character id that sorts by creation time: 48 bits of milliseconds, then 80 random
/// bits. Ids made in the same millisecond are told apart by the random part.
pub(crate) fn new_id() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
    id_at(ms)
}

pub(crate) fn id_at(ms: u64) -> String {
    let ms = u128::from(ms);
    let random = (u128::from(random_u64()) << 16) | u128::from(random_u64() & 0xffff);
    let mut bits = (ms << 80) | random;
    let mut out = [b'0'; 26];
    for slot in out.iter_mut().rev() {
        *slot = CROCKFORD[(bits & 31) as usize];
        bits >>= 5;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// When the id was made, in whole seconds since 1970: its first ten characters hold the
/// creation time in milliseconds. `None` for text that is not such an id.
pub(crate) fn id_secs(id: &str) -> Option<i64> {
    if id.len() != 26 {
        return None;
    }
    let mut ms: i64 = 0;
    for c in id.bytes().take(10) {
        let digit = CROCKFORD
            .iter()
            .position(|k| *k == c.to_ascii_uppercase())?;
        ms = ms
            .checked_mul(32)?
            .checked_add(i64::try_from(digit).ok()?)?;
    }
    Some(ms / 1000)
}

#[cfg(test)]
mod tests {
    //! Intent: the journal's `t` field is RFC 3339 and a window such as "60 days" is exact.
    //! Expected values were read from `date -u -d @<secs>` on a Linux computer.
    use super::*;

    #[test]
    fn formats_a_known_instant() {
        assert_eq!(rfc3339(1_796_980_442), "2026-12-11T09:14:02Z");
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn parses_zulu_and_offsets_to_the_same_instant() {
        assert_eq!(parse("2026-12-11T09:14:02Z"), Some(1_796_980_442));
        assert_eq!(parse("2026-12-11T10:14:02+01:00"), Some(1_796_980_442));
        assert_eq!(parse("2026-12-11T04:44:02-04:30"), Some(1_796_980_442));
    }

    #[test]
    fn a_plain_date_is_midnight_utc_and_nonsense_is_none() {
        assert_eq!(parse("2026-12-11"), Some(1_796_947_200));
        assert_eq!(parse("last tuesday"), None);
        assert_eq!(parse("2026-13-01"), None);
    }

    /// Source: issue #111: `roj forget --before 2026-02-31` read the date as March 3. Every
    /// `YYYY-MM-DD` up to month 13 and day 32 is tried over the 400 years after which leap years
    /// repeat. The calendar is the `jiff` crate's, and each of its days starts 86,400 seconds
    /// after the one before.
    #[test]
    fn a_plain_date_is_read_exactly_when_the_calendar_has_it() {
        // `date -u -d 1900-01-01 +%s`
        let mut midnight = -2_208_988_800;
        for year in 1900..2300 {
            for month in 0..=13 {
                for day in 0..=32 {
                    let text = format!("{year}-{month:02}-{day:02}");
                    let expected = jiff::civil::Date::new(year, month, day)
                        .is_ok()
                        .then_some(midnight);
                    assert_eq!(parse(&text), expected, "{text}");
                    if expected.is_some() {
                        midnight += 86_400;
                    }
                }
            }
        }
    }

    /// Source: issue #113: `20260-3-02` was read as the year 20260. Every text of up to 11 of
    /// these four characters is tried, which holds each way to lengthen, shorten, sign or
    /// misplace the dashes of a date written with 0 and 1.
    #[test]
    fn a_date_is_read_only_in_the_shape_yyyy_mm_dd() {
        let mut texts = vec![String::new()];
        for _ in 0..=11 {
            let mut longer = Vec::new();
            for text in &texts {
                let shape = text.replace(['0', '1'], "d");
                let expected = shape == "dddd-dd-dd"
                    && jiff::civil::Date::new(
                        text[0..4].parse().unwrap(),
                        text[5..7].parse().unwrap(),
                        text[8..10].parse().unwrap(),
                    )
                    .is_ok();
                assert_eq!(date_secs(text).is_some(), expected, "{text:?}");
                if text.len() < 11 {
                    longer.extend(['0', '1', '-', '+'].map(|c| format!("{text}{c}")));
                }
            }
            texts = longer;
        }
    }

    /// Source: issue #296: `24:60:61` was read as a time of the next day. Every `hh:mm:ss` and
    /// every offset of two digits each is tried. A day has 24 hours of 60 minutes, and RFC 3339
    /// writes a leap second as second 60.
    #[test]
    fn a_time_of_day_is_read_exactly_when_a_clock_shows_it() {
        // `date -u -d 2026-12-14 +%s`
        let midnight = 1_797_206_400;
        let noon = midnight + 43_200;
        let mut since_midnight = 0;
        for hour in 0..=99 {
            for minute in 0..=99 {
                let shown = hour <= 23 && minute <= 59;
                for second in 0..=99 {
                    let text = format!("2026-12-14T{hour:02}:{minute:02}:{second:02}Z");
                    let expected =
                        (shown && second <= 60).then_some(midnight + since_midnight + second);
                    assert_eq!(parse(&text), expected, "{text}");
                }
                for (sign, moment) in [('+', noon - since_midnight), ('-', noon + since_midnight)] {
                    let text = format!("2026-12-14T12:00:00{sign}{hour:02}:{minute:02}");
                    assert_eq!(parse(&text), shown.then_some(moment), "{text}");
                }
                if shown {
                    since_midnight += 60;
                }
            }
        }
    }

    /// Source: issue #296: a time that a clock shows is read as before, in each form it may have.
    #[test]
    fn a_time_may_leave_out_its_seconds_and_zone_and_may_hold_a_fraction() {
        assert_eq!(parse("2026-12-11 09:14"), Some(1_796_980_440));
        assert_eq!(parse("2026-12-11T10:14+01:00"), Some(1_796_980_440));
        assert_eq!(parse("2026-12-11t09:14:02.999z"), Some(1_796_980_442));
    }

    #[test]
    fn ids_are_26_characters_and_sort_by_time() {
        // The first ten characters are the millisecond count in Crockford base32, worked out
        // by hand from 1_796_980_442_000.
        let a = id_at(1_796_980_442_000);
        assert_eq!(a.len(), 26);
        assert!(a.starts_with("01M9J630WG"), "{a}");
        assert!(id_at(1_796_980_442_001).starts_with("01M9J630WH"));
        assert!(a < id_at(1_796_980_442_001));
    }

    #[test]
    fn an_id_tells_when_it_was_made() {
        assert_eq!(id_secs(&id_at(1_796_980_442_999)), Some(1_796_980_442));
        assert_eq!(id_secs("not an id"), None);
    }
}
