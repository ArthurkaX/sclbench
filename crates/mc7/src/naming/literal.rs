use crate::datatype::DataType;

pub(crate) fn format_real(value: f32) -> String {
    if value.is_nan() {
        return "NAN".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-INF".to_string()
        } else {
            "INF".to_string()
        };
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.000000e+00".to_string()
        } else {
            "0.000000e+00".to_string()
        };
    }
    scientific(value, 6)
}

/// `value` in STEP 7's form with `decimals` digits after the point; finite
/// and not zero.
fn scientific(value: f32, decimals: i32) -> String {
    let exponent = value.abs().log10().floor() as i32;
    let scaled = f64::from(value.abs()) * 10f64.powi(decimals - exponent);
    let rounded = (scaled + 0.5).floor();
    let mut mantissa = rounded / 10f64.powi(decimals);
    let mut exponent = exponent;
    if mantissa >= 10.0 {
        mantissa /= 10.0;
        exponent += 1;
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let width = decimals as usize;
    format!("{sign}{mantissa:.width$}e{exponent:+03}")
}

/// Whether a DB source can write `value` at all: STEP 7 takes a REAL
/// literal only for 1.175495e-38 <= |x| <= 3.402823e+38 (and 0.0), the
/// stored bits the nearest single (oracle lden1205b/c, AWL DB sources:
/// `1.175495e-038` -> 00 80 00 05 and `3.402823e+038` -> 7F 7F FF FD
/// compile; `1.175494e-038`, `1.17549435e-038`, `3.40282347e+038`,
/// `4.484155e-044` and `DW#16#00000020` give no block; S7-SCL rejects
/// `4.484155e-44` as "REAL constant"). Every denormal and the singles at
/// either end of the normal range (00 80 00 00..04, 7F 7F FF FE..FF) are
/// out of reach, and their DB is copied (the mega upload's DB230 holds
/// 00 00 00 20 at run time).
///
/// The bound applies to the literal as written, so the reachable singles
/// are the nearest to either bound and those between; the f32 literals
/// below are those singles. Nine digits of any of them but the top one stay
/// inside the bounds; seven already give the top one back.
pub(crate) fn writable_real(value: f32) -> bool {
    value == 0.0 || (1.175495e-38_f32..=3.402823e+38_f32).contains(&value.abs())
}

/// Whether `text` parses back to the same single as `value`.
fn reads_back(value: f32, text: &str) -> bool {
    text.parse::<f32>()
        .is_ok_and(|v| v.to_bits() == value.to_bits())
}

/// The REAL literal a source this build writes uses: STEP 7's seven
/// significant digits when they read back as the same bits, else the
/// shortest text (8, then 9 significant digits) that does; `None` when no
/// literal STEP 7 accepts gives the bits ([`writable_real`]).
///
/// STEP 7 compiles its own seven-digit text of `40 4A 62 C2`
/// (`3.162278e+00`) to `40 4A 62 C3` (upload rebuilt in the mega import,
/// DB1, DB13, DB314 off by the last mantissa bit); nine significant digits
/// always read back as the same single. The listing keeps STEP 7's text;
/// this is for DB values and code constants of a source a build writes.
pub fn source_real(value: f32) -> Option<String> {
    if !writable_real(value) {
        return None;
    }
    let seven = format_real(value);
    if reads_back(value, &seven) {
        return Some(seven);
    }
    (7..=8)
        .map(|decimals| scientific(value, decimals))
        .find(|text| reads_back(value, text))
}

pub(crate) fn bcd(value: u8) -> u8 {
    (value >> 4) * 10 + (value & 0x0f)
}

/// DATE as STEP 7 prints it, days since 1990-01-01: `D#2000-1-1`.
pub fn format_date(days_since_1990: u16) -> String {
    let mut days = u32::from(days_since_1990);
    let mut year = 1990u32;
    loop {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let year_days = if leap { 366 } else { 365 };
        if days < year_days {
            break;
        }
        days -= year_days;
        year += 1;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 1;
    for month_length in month_days {
        if days < month_length {
            break;
        }
        days -= month_length;
        month += 1;
    }
    format!("D#{year}-{month}-{}", days + 1)
}

/// TIME as STEP 7 prints it: split into D/H/M/S/MS, zero fields left out
/// (catalog cat_const1: `T#1M5S`, `T#24D20H31M23S647MS`, `T#-1MS`, `T#0MS`).
pub(crate) fn format_time(millis: i32) -> String {
    let sign = if millis < 0 { "-" } else { "" };
    format!("T#{sign}{}", duration_units(millis.unsigned_abs()))
}

/// A duration in STEP 7's units: `1M40S`, `9S990MS`, `0MS` for zero.
pub fn duration_units(millis: u32) -> String {
    const UNITS: [(u32, &str); 5] = [
        (86_400_000, "D"),
        (3_600_000, "H"),
        (60_000, "M"),
        (1_000, "S"),
        (1, "MS"),
    ];
    let mut rest = millis;
    let mut text = String::new();
    for (unit, name) in UNITS {
        if rest >= unit {
            text.push_str(&format!("{}{name}", rest / unit));
            rest %= unit;
        }
    }
    if text.is_empty() {
        text.push_str("0MS");
    }
    text
}

/// S5TIME: bits 13..12 the time base (10 ms, 100 ms, 1 s, 10 s), bits
/// 11..0 three BCD digits (families.md 3).
pub(crate) fn s5time_millis(word: u16) -> u32 {
    let base = match (word >> 12) & 0x03 {
        0 => 10,
        1 => 100,
        2 => 1_000,
        _ => 10_000,
    };
    let value = ((word >> 8) & 0x0f) * 100 + ((word >> 4) & 0x0f) * 10 + (word & 0x0f);
    u32::from(value) * base
}

/// An `L` REAL constant uses the same representation as a DB REAL.
pub(crate) fn real_constant(value: f32) -> String {
    format_real(value)
}

/// TIME_OF_DAY is milliseconds since midnight; STEP 7 prints the fields
/// without leading zeros and always three millisecond digits (oracle dbval2:
/// 0 → `TOD#0:0:0.000`, 45296789 → `TOD#12:34:56.789`).
pub fn format_tod(millis: u32) -> String {
    let seconds = millis / 1000;
    format!(
        "TOD#{}:{}:{}.{:03}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        millis % 1000
    )
}

/// DATE_AND_TIME is eight BCD bytes: year, month, day, hour, minute,
/// second, two millisecond digits, then the third millisecond digit in the
/// high nibble of the weekday byte. STEP 7 keeps two year digits and three
/// millisecond digits and drops the other leading zeros (oracle dbval2:
/// `DT#00-6-15-8:5:9.050`).
pub(crate) fn format_date_and_time(raw: &[u8; 8]) -> String {
    if raw.iter().all(|b| *b == 0) {
        // STEP 7 refuses the all-zero `DT#00-0-0-0:0:0.000`; year 90 is the
        // accepted literal of a DB whose stored value is all zeros.
        return "DT#90-1-1-0:0:0.000".to_owned();
    }
    let millis = u16::from(bcd(raw[6])) * 10 + u16::from(raw[7] >> 4);
    format!(
        "DT#{:02}-{}-{}-{}:{}:{}.{millis:03}",
        bcd(raw[0]),
        bcd(raw[1]),
        bcd(raw[2]),
        bcd(raw[3]),
        bcd(raw[4]),
        bcd(raw[5])
    )
}

/// One character of a CHAR or STRING literal as STEP 7 prints it: `$`
/// escapes, control characters as `$hh` except the named ones, the upper
/// half in the Windows-1251 code page the sources are written in, 0xFF as
/// `$FF` (oracle dbval1/dbval3).
pub(crate) fn step7_char(byte: u8) -> std::borrow::Cow<'static, str> {
    use std::borrow::Cow;
    match byte {
        b'\'' => Cow::Borrowed("$'"),
        b'$' => Cow::Borrowed("$$"),
        0x09 => Cow::Borrowed("$T"),
        0x0a => Cow::Borrowed("$L"),
        0x0c => Cow::Borrowed("$P"),
        0x0d => Cow::Borrowed("$R"),
        0x20..=0x7f => Cow::Owned(char::from(byte).to_string()),
        0x80..=0xfe => {
            let bytes = [byte];
            let (decoded, _, _) = encoding_rs::WINDOWS_1251.decode(&bytes);
            Cow::Owned(decoded.into_owned())
        }
        _ => Cow::Owned(format!("${byte:02X}")),
    }
}

/// The literal STEP 7 prints for a DB value of `ty`; `None` when it prints
/// no line at all (an ANY that points nowhere).
pub(crate) fn db_literal(ty: DataType, raw: &[u8]) -> Option<String> {
    let word = |at: usize| u16::from_be_bytes([raw[at], raw[at + 1]]);
    let dword = || u32::from_be_bytes(raw[..4].try_into().unwrap_or([0; 4]));
    Some(match ty {
        DataType::Byte => format!("B#16#{:X}", raw[0]),
        DataType::Char => format!("'{}'", step7_char(raw[0])),
        DataType::Word => format!("W#16#{:X}", word(0)),
        DataType::Int => (word(0) as i16).to_string(),
        DataType::DWord => format!("DW#16#{:X}", dword()),
        DataType::DInt => format!("L#{}", dword() as i32),
        DataType::Real => format_real(f32::from_bits(dword())),
        DataType::Date => format_date(word(0)),
        DataType::S5Time => format_s5time(word(0)),
        DataType::Time => format_time(dword() as i32),
        DataType::TimeOfDay => format_tod(dword()),
        DataType::DateAndTime => format_date_and_time(raw[..8].try_into().ok()?),
        DataType::Any => format_any(raw[..10].try_into().ok()?)?,
        DataType::Pointer => format_pointer(raw[..6].try_into().ok()?)?,
        // a block or timer parameter's number with its area, as STEP 7 prints
        // it (oracle dbp302 DB303: `IN2 := DB 1; IN3 := T 0; IN4 := C 0;`); a
        // DB source with `W#16#1` there compiles to no block (megaimp13 DB302)
        DataType::BlockDb => format!("DB {}", word(0)),
        // `W#16#8A` for a BLOCK_FB input: "Type conflict" and no DB (import of
        // a rebuilt upload)
        DataType::BlockFb => format!("FB {}", word(0)),
        DataType::BlockFc => format!("FC {}", word(0)),
        DataType::Timer => format!("T {}", word(0)),
        DataType::Counter => format!("C {}", word(0)),
        _ => format!(
            "W#16#{:X}",
            raw.iter().fold(0u64, |v, b| (v << 8) | u64::from(*b))
        ),
    })
}

fn format_s5time(word: u16) -> String {
    format!("S5T#{}", duration_units(s5time_millis(word)))
}

/// ANY: syntax id, data type, repetition count, DB number, area pointer.
/// Data type 0 (NIL) is an unassigned parameter, which STEP 7 leaves out of
/// the DB source (oracle dbval1: neither IN nor IN_OUT ANY of a fresh
/// instance is printed). Type names and areas: oracle dbval3, one instance
/// DB per pointer; types and areas it did not show print no line.
fn format_any(raw: &[u8; 10]) -> Option<String> {
    let ty = match DataType::from_code(raw[1]) {
        ty @ (DataType::Bool
        | DataType::Byte
        | DataType::Char
        | DataType::Word
        | DataType::Int
        | DataType::DWord
        | DataType::DInt
        | DataType::Real
        | DataType::Date
        | DataType::TimeOfDay
        | DataType::Time
        | DataType::S5Time
        | DataType::DateAndTime) => ty.ssb_name(),
        _ => return None,
    };
    let count = u16::from_be_bytes([raw[2], raw[3]]);
    let db = u16::from_be_bytes([raw[4], raw[5]]);
    let place = area_place(db, raw[6..].try_into().ok()?)?;
    Some(format!("P#{place} {ty} {count}"))
}

/// POINTER: DB number, area pointer. A pointer never written is all zeros
/// and STEP 7 prints it `P#P 0.0` (oracle cat_call_fbany, DB 140).
fn format_pointer(raw: &[u8; 6]) -> Option<String> {
    if raw == &[0; 6] {
        return Some("P#P 0.0".into());
    }
    let db = u16::from_be_bytes([raw[0], raw[1]]);
    Some(format!("P#{}", area_place(db, raw[2..].try_into().ok()?)?))
}

/// The place an area pointer (area byte, 19-bit bit address) names, as a
/// DB value's ANY or POINTER shows it.
fn area_place(db: u16, pointer: &[u8; 4]) -> Option<String> {
    let address = u32::from_be_bytes([0, pointer[1], pointer[2], pointer[3]]);
    let (byte, bit) = (address >> 3, address & 7);
    Some(match pointer[0] {
        0x80 => format!("P {byte}.{bit}"),
        0x81 => format!("I {byte}.{bit}"),
        0x82 => format!("Q {byte}.{bit}"),
        0x83 => format!("M {byte}.{bit}"),
        0x84 if db == 0 => format!("DBX {byte}.{bit}"),
        0x84 => format!("DB{db}.DBX {byte}.{bit}"),
        0x85 => format!("DIX {byte}.{bit}"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle dbval1..dbval3: one synthetic DB per value, compared with the
    /// source STEP 7 generated back.
    #[test]
    fn renders_db_literals_as_step7_prints_them() {
        use DataType::*;
        let cases: &[(DataType, &[u8], Option<&str>)] = &[
            (TimeOfDay, &[0, 0, 0, 0], Some("TOD#0:0:0.000")),
            (
                TimeOfDay,
                &[0x02, 0xb3, 0x2c, 0x95],
                Some("TOD#12:34:56.789"),
            ),
            (
                TimeOfDay,
                &[0x05, 0x26, 0x5b, 0xff],
                Some("TOD#23:59:59.999"),
            ),
            (
                DateAndTime,
                &[0x90, 1, 1, 0, 0, 0, 0, 0x02],
                Some("DT#90-1-1-0:0:0.000"),
            ),
            (
                DateAndTime,
                &[0, 0, 0, 0, 0, 0, 0, 0],
                Some("DT#90-1-1-0:0:0.000"),
            ),
            (
                DateAndTime,
                &[0x00, 6, 0x15, 8, 5, 9, 0x05, 0x04],
                Some("DT#00-6-15-8:5:9.050"),
            ),
            (
                DateAndTime,
                &[0x99, 0x12, 0x31, 0x23, 0x59, 0x59, 0x99, 0x95],
                Some("DT#99-12-31-23:59:59.999"),
            ),
            (Char, &[0x00], Some("'$00'")),
            (Char, b"$", Some("'$$'")),
            (Char, b"'", Some("'$''")),
            (Char, b"a", Some("'a'")),
            (Char, &[0x09], Some("'$T'")),
            (Char, &[0x0a], Some("'$L'")),
            (Char, &[0x0c], Some("'$P'")),
            (Char, &[0x0d], Some("'$R'")),
            (Char, &[0x1f], Some("'$1F'")),
            (Char, &[0x7f], Some("'\x7f'")),
            (Char, &[0x80], Some("'\u{402}'")),
            (Char, &[0xff], Some("'$FF'")),
            (Any, &[0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0], None),
            (
                Any,
                &[0x10, 0x04, 0, 3, 0, 0, 0x83, 0, 0, 0x50],
                Some("P#M 10.0 WORD 3"),
            ),
            (
                Any,
                &[0x10, 0x01, 0, 5, 0, 0, 0x83, 0, 0, 0x0b],
                Some("P#M 1.3 BOOL 5"),
            ),
            (
                Any,
                &[0x10, 0x03, 0, 6, 0, 9, 0x84, 0, 0, 0],
                Some("P#DB9.DBX 0.0 CHAR 6"),
            ),
            (
                Any,
                &[0x10, 0x02, 0, 2, 0, 0, 0x84, 0, 0, 0x20],
                Some("P#DBX 4.0 BYTE 2"),
            ),
            (
                Any,
                &[0x10, 0x02, 0, 2, 0, 0, 0x80, 0, 0, 0],
                Some("P#P 0.0 BYTE 2"),
            ),
            (
                Any,
                &[0x10, 0x02, 0, 1, 0, 0, 0x85, 0, 0, 0],
                Some("P#DIX 0.0 BYTE 1"),
            ),
            (
                Any,
                &[0x10, 0x0a, 0, 1, 0, 0, 0x83, 0, 0, 0],
                Some("P#M 0.0 TIME_OF_DAY 1"),
            ),
            (
                Any,
                &[0x10, 0x0e, 0, 1, 0, 0, 0x83, 0, 0, 0],
                Some("P#M 0.0 DATE_AND_TIME 1"),
            ),
            // oracle dbp302, DB303: an FB200 instance, STEP 7's generated source
            (BlockDb, &[0, 1], Some("DB 1")),
            (BlockFb, &[0, 0x8a], Some("FB 138")),
            (BlockFc, &[0, 7], Some("FC 7")),
            (Timer, &[0, 0], Some("T 0")),
            (Counter, &[0, 0], Some("C 0")),
            // Areas and types no oracle run has shown print nothing.
            (Any, &[0x10, 0x02, 0, 1, 0, 0, 0x86, 0, 0, 0], None),
            (Any, &[0x10, 0x13, 0, 1, 0, 0, 0x83, 0, 0, 0], None),
        ];
        for (ty, raw, expected) in cases {
            assert_eq!(
                db_literal(*ty, raw).as_deref(),
                *expected,
                "{ty:?} {raw:02x?}"
            );
        }
    }

    #[test]
    fn renders_synthetic_db_date_and_s5time_values() {
        assert_eq!(
            db_literal(DataType::Date, &[0x31, 0x00]).as_deref(),
            Some("D#2024-5-6")
        );
        assert_eq!(
            db_literal(DataType::S5Time, &[0x02, 0x00]).as_deref(),
            Some("S5T#2S")
        );
    }

    /// A source literal for a REAL constant: STEP 7's seven digits when
    /// they round back, else the shortest 8 or 9 digits that do; values no
    /// STEP 7 REAL literal reaches have none (the block or DB is copied).
    #[test]
    fn source_real_rounds_special_singles_and_has_none_for_unwritable() {
        let cases = [
            (0x4013_5d8d_u32, Some("2.302585e+00")),
            (0x4013_5d8e, Some("2.3025851e+00")),
            (0x4013_5d8f, Some("2.3025854e+00")),
            (0x3dcc_cccd, Some("1.000000e-01")),
            (0x3f80_0000, Some("1.000000e+00")),
            (0x8000_0000, Some("-0.000000e+00")),
            (0x0000_0000, Some("0.000000e+00")),
            (0x7f7f_fffd, Some("3.402823e+38")),
            (0x0080_0005, Some("1.175495e-38")),
            (0x7f7f_ffff, None),
            (0x0080_0000, None),
            (0x0000_0001, None),
            (0x7f80_0000, None),
            (0xff80_0000, None),
            (0x7fc0_0000, None),
        ];
        for (bits, expected) in cases {
            let value = f32::from_bits(bits);
            let text = source_real(value);
            assert_eq!(text.as_deref(), expected, "{bits:08x}");
            if let Some(text) = text {
                assert_eq!(
                    text.parse::<f32>().expect("parses").to_bits(),
                    bits,
                    "{bits:08x} {text}"
                );
            }
        }
    }

    /// Every writable spread bit pattern gets a text that parses back to
    /// the same bits; no unwritable one gets a text.
    #[test]
    fn source_real_round_trips_spread_bit_patterns() {
        let mut state = 0x1234_5678_9abc_def0_u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as u32
        };
        let mut checked = 0usize;
        let mut unwritable = 0usize;
        for _ in 0..300_000 {
            let bits = next();
            let value = f32::from_bits(bits);
            match source_real(value) {
                Some(text) => {
                    assert_eq!(
                        text.parse::<f32>().expect("parses").to_bits(),
                        bits,
                        "{bits:08x} {text}"
                    );
                    checked += 1;
                }
                None => {
                    assert!(!writable_real(value), "{bits:08x}");
                    unwritable += 1;
                }
            }
        }
        // Every exponent with its lowest and highest mantissas, both signs.
        for exponent in 0..=255_u32 {
            for mantissa in [0, 1, 2, 3, 4, 5, 0x3f_ffff, 0x7f_fffd, 0x7f_fffe, 0x7f_ffff] {
                for sign in [0, 0x8000_0000] {
                    let bits = sign | (exponent << 23) | mantissa;
                    let value = f32::from_bits(bits);
                    match source_real(value) {
                        Some(text) => {
                            assert_eq!(
                                text.parse::<f32>().expect("parses").to_bits(),
                                bits,
                                "{bits:08x} {text}"
                            );
                            checked += 1;
                        }
                        None => {
                            assert!(!writable_real(value), "{bits:08x}");
                            unwritable += 1;
                        }
                    }
                }
            }
        }
        assert!(checked > 200_000, "checked {checked}");
        assert!(unwritable > 1_000, "unwritable {unwritable}");
    }
}
