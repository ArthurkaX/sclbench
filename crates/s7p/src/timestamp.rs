//! STEP 7 6-byte block and subblock timestamps (4-byte ms since midnight +
//! 2-byte days since 1984-01-01, big-endian).

use serde::Serialize;
use std::fmt;

const MS_PER_DAY: u32 = 86_400_000;
/// Days from 1970-01-01 to 1984-01-01 (14 years, 3 leap years: 1972, 1976, 1980).
const UNIX_DAYS_1984: i64 = 5113;

/// Decoded STEP 7 timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Timestamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millis: u16,
}

impl Timestamp {
    /// Decodes a 6-byte big-endian STEP 7 timestamp; returns `None` for
    /// unset (`[0; 6]`), wrong length, or out-of-range milliseconds.
    pub fn decode(raw: &[u8]) -> Option<Self> {
        if raw.len() != 6 || raw == [0; 6] {
            return None;
        }
        let ms = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
        if ms >= MS_PER_DAY {
            return None;
        }
        let days = u16::from_be_bytes([raw[4], raw[5]]);
        let (year, month, day) = civil_from_days(i64::from(days) + UNIX_DAYS_1984);
        let total_secs = ms / 1000;
        let millis = (ms % 1000) as u16;
        let hour = (total_secs / 3600) as u8;
        let minute = ((total_secs % 3600) / 60) as u8;
        let second = (total_secs % 60) as u8;
        Some(Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            millis,
        })
    }

    /// The calendar time `ms` milliseconds after 1970-01-01 00:00 of the
    /// same clock (no zone is applied), or `None` before 1984 or past the
    /// 16-bit day count STEP 7 stores.
    pub fn from_unix_ms(ms: i64) -> Option<Self> {
        let days = ms.div_euclid(i64::from(MS_PER_DAY)) - UNIX_DAYS_1984;
        let in_day = ms.rem_euclid(i64::from(MS_PER_DAY)) as u32;
        let days = u16::try_from(days).ok()?;
        let mut raw = [0u8; 6];
        raw[..4].copy_from_slice(&in_day.to_be_bytes());
        raw[4..].copy_from_slice(&days.to_be_bytes());
        // 1984-01-01 00:00:00.000 is the all-zero "unset" value: a millisecond on
        if raw == [0; 6] {
            raw[3] = 1;
        }
        Self::decode(&raw)
    }

    /// Calendar date as `YYYY-MM-DD`.
    pub fn date(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// A Windows `FILETIME`: 100 ns ticks since 1601-01-01 UTC, as STEP 7
/// keeps a source's creation time (`S7CONTAI.DBF` `CRDATE1` low and
/// `CRDATE2` high word, each a signed decimal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct FileTime(pub u64);

/// Milliseconds from 1601-01-01 to 1970-01-01.
const FILETIME_UNIX_MS: i64 = 11_644_473_600_000;

impl FileTime {
    /// The two words as the table stores them; `None` for both zero (unset).
    pub fn from_words(low: i32, high: i32) -> Option<Self> {
        let ticks = (u64::from(high as u32) << 32) | u64::from(low as u32);
        (ticks != 0).then_some(Self(ticks))
    }

    /// Milliseconds since 1970-01-01 UTC.
    pub fn unix_ms(self) -> i64 {
        (self.0 / 10_000) as i64 - FILETIME_UNIX_MS
    }
}

/// Howard Hinnant's `civil_from_days` algorithm from Unix epoch days.
fn civil_from_days(unix_days: i64) -> (u16, u8, u8) {
    let z = unix_days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as u16, m as u8, d as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_ts(days: u16, ms: u32) -> [u8; 6] {
        let m = ms.to_be_bytes();
        let d = days.to_be_bytes();
        [m[0], m[1], m[2], m[3], d[0], d[1]]
    }

    #[test]
    fn decode_table() {
        let cases: &[(&[u8], Option<&str>)] = &[
            (&[0; 6], None),
            (&[], None),
            (&[0; 5], None),
            (&[0; 7], None),
            (&raw_ts(0, MS_PER_DAY), None),
            (&raw_ts(0, 1), Some("1984-01-01 00:00:00")),
            (&raw_ts(59, 0), Some("1984-02-29 00:00:00")),
            (&raw_ts(60, 0), Some("1984-03-01 00:00:00")),
            (&raw_ts(5844, 0), Some("2000-01-01 00:00:00")),
            (&raw_ts(14891, 37_230_000), Some("2024-10-08 10:20:30")),
            (&raw_ts(13087, 0), Some("2019-10-31 00:00:00")),
        ];
        for &(bytes, want) in cases {
            let got = Timestamp::decode(bytes).map(|t| t.to_string());
            assert_eq!(got.as_deref(), want, "bytes={bytes:02x?}");
        }
    }

    #[test]
    fn unix_milliseconds_give_the_same_calendar_time() {
        let cases: &[(i64, Option<&str>)] = &[
            (0, None),
            (UNIX_DAYS_1984 * 86_400_000 - 1, None),
            (UNIX_DAYS_1984 * 86_400_000, Some("1984-01-01 00:00:00")),
            (1_728_382_830_000, Some("2024-10-08 10:20:30")),
            ((UNIX_DAYS_1984 + 65_536) * 86_400_000, None),
        ];
        for &(ms, want) in cases {
            let got = Timestamp::from_unix_ms(ms).map(|t| t.to_string());
            assert_eq!(got.as_deref(), want, "ms={ms}");
        }
    }

    /// `CRDATE1`/`CRDATE2` rows as a source table holds them.
    #[test]
    fn filetime_words_read_as_utc_milliseconds() {
        let cases: &[(i32, i32, Option<i64>)] = &[
            (0, 0, None),
            // 2024-10-08 10:20:30 UTC
            (-1_284_723_968, 31_136_107, Some(1_728_382_830_000)),
        ];
        for &(low, high, want) in cases {
            let got = FileTime::from_words(low, high).map(FileTime::unix_ms);
            assert_eq!(got, want, "words {low} {high}");
        }
    }
}
