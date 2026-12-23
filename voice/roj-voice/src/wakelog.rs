//! The wake log: one line per wake with the time and the threshold it cleared, never audio or words.
//! sherpa-onnx's spotter reports no per-wake score, only that the configured threshold was met.
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// `2026-12-19T13:05:09Z` from seconds since the Unix epoch (civil-from-days).
pub fn iso_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn line(secs: u64, threshold: f32) -> String {
    format!("{} threshold={threshold:.2}", iso_utc(secs))
}

pub fn append(path: &Path, threshold: f32) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(f, "{}", line(now, threshold))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: the wake log records time and threshold only, as the spotter gives no score (docs/voice.md).
    #[test]
    fn line_has_only_a_utc_time_and_the_threshold() {
        // 2026-12-19T13:05:09Z
        assert_eq!(
            line(1_797_685_509, 0.3),
            "2026-12-19T13:05:09Z threshold=0.30"
        );
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
    }
}
