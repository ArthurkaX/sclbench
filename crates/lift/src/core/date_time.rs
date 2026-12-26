//! DATE_AND_TIME values. Eight BCD bytes:
//! - the year, 90 to 99 for 1990 to 1999 and 00 to 89 for 2000 to 2089;
//! - month, day, hour, minute, second;
//! - two millisecond digits;
//! - the third millisecond digit and the weekday, 1 for Sunday.
//!
//! A literal is two double words in that order. Oracle lift157 FC 3631:
//! `DT#2021-05-06-07:08:09`, a Thursday, is `DW#16#21050607` and
//! `DW#16#8090005`. Lift159 FC 3636: `DT#1995-12-31-23:59:59.999` is
//! `DW#16#95123123` and `DW#16#59599991`; `DT#2089-02-28-00:00:00.5` is
//! `DW#16#89022800` and `DW#16#5002`; `DT#1990-01-01-00:00:00.04` is
//! `DW#16#90010100` and `DW#16#402`.

use std::fmt;

/// A DATE_AND_TIME whose bytes are the compiler's: every field in range
/// and the weekday the date's. Any other bytes are no literal SCL writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateAndTime {
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    millis: u16,
}

impl DateAndTime {
    pub(crate) fn of(raw: [u8; 8]) -> Option<Self> {
        let [year, month, day, hour, minute, second, millis, last] = raw.map(bcd);
        let year = match year? {
            short @ 90..=99 => 1900 + u16::from(short),
            short => 2000 + u16::from(short),
        };
        let month = month.filter(|month| (1..=12).contains(month))?;
        let value = DateAndTime {
            year,
            month,
            day: day.filter(|&day| day >= 1 && day <= month_days(year, month))?,
            hour: hour.filter(|&hour| hour < 24)?,
            minute: minute.filter(|&minute| minute < 60)?,
            second: second.filter(|&second| second < 60)?,
            millis: u16::from(millis?) * 10 + u16::from(raw[7] >> 4),
        };
        // `last` as two BCD digits checks the third millisecond digit too.
        last?;
        (raw[7] & 0x0F == value.weekday()).then_some(value)
    }

    /// The value of the two double words that store a literal.
    pub(crate) fn of_dwords(high: u32, low: u32) -> Option<Self> {
        let mut raw = [0; 8];
        raw[..4].copy_from_slice(&high.to_be_bytes());
        raw[4..].copy_from_slice(&low.to_be_bytes());
        DateAndTime::of(raw)
    }

    /// 1 for Sunday to 7 for Saturday; 1990-01-01 was a Monday.
    fn weekday(&self) -> u8 {
        let years = (1990..self.year)
            .map(|year| if leap(year) { 366 } else { 365 })
            .sum::<u32>();
        let months = (1..self.month)
            .map(|month| u32::from(month_days(self.year, month)))
            .sum::<u32>();
        let days = years + months + u32::from(self.day) - 1;
        // Lossless: the remainder is below 7.
        ((days + 1) % 7) as u8 + 1
    }
}

impl fmt::Display for DateAndTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "DT#{}-{:02}-{:02}-{:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )?;
        if self.millis != 0 {
            write!(f, ".{:03}", self.millis)?;
        }
        Ok(())
    }
}

/// Two BCD digits.
fn bcd(byte: u8) -> Option<u8> {
    let (high, low) = (byte >> 4, byte & 0x0F);
    (high < 10 && low < 10).then_some(high * 10 + low)
}

/// Every fourth year from 1990 to 2089, 2000 among them.
fn leap(year: u16) -> bool {
    year.is_multiple_of(4)
}

fn month_days(year: u16, month: u8) -> u8 {
    match month {
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The literals of oracle lift157 FC 3631 and lift159 FC 3636 as
    /// their double words, and bytes no literal stores.
    #[test]
    fn literals_read_from_their_double_words() {
        let rows: [(u32, u32, Option<&str>); 8] = [
            (0x2105_0607, 0x0809_0005, Some("DT#2021-05-06-07:08:09")),
            (0x9512_3123, 0x5959_9991, Some("DT#1995-12-31-23:59:59.999")),
            (0x8902_2800, 0x0000_5002, Some("DT#2089-02-28-00:00:00.500")),
            (0x9001_0100, 0x0000_0402, Some("DT#1990-01-01-00:00:00.040")),
            // The weekday of 2021-05-06 is 5, not 4.
            (0x2105_0607, 0x0809_0004, None),
            // 2021 is no leap year.
            (0x2102_2900, 0x0000_0001, None),
            // Not BCD.
            (0x210A_0607, 0x0809_0005, None),
            (0x2105_0624, 0x0809_0005, None),
        ];
        for (high, low, expected) in rows {
            let value = DateAndTime::of_dwords(high, low).map(|value| value.to_string());
            assert_eq!(value.as_deref(), expected, "{high:08X} {low:08X}");
        }
    }
}
