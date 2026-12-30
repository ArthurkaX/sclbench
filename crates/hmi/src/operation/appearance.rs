//! Appearance animation types and rows, read from project properties and
//! panel `SYMB` records.

use crate::container::{read_i32, read_u16, read_u32, refs_and_body};

/// The type of an appearance animation's value mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceKind {
    Integer,
    Bit,
    Binary,
}

impl AppearanceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::Bit => "bit",
            Self::Binary => "binary",
        }
    }
}

/// One appearance row with its inclusive range and RGB colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceRow {
    pub from: i64,
    pub to: i64,
    pub foreground: u32,
    pub background: u32,
    pub flashing: bool,
}

impl AppearanceRow {
    pub fn range_label(&self) -> String {
        format!("{}..{}", self.from, self.to)
    }

    pub fn foreground_label(&self) -> String {
        format!("#{:06x}", self.foreground)
    }

    pub fn background_label(&self) -> String {
        format!("#{:06x}", self.background)
    }

    pub fn flashing_label(&self) -> &'static str {
        if self.flashing { "yes" } else { "no" }
    }

    pub fn label(&self) -> String {
        format!(
            "range {}: foreground {}, background {}, flashing {}",
            self.range_label(),
            self.foreground_label(),
            self.background_label(),
            self.flashing_label()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    pub kind: AppearanceKind,
    pub rows: Vec<AppearanceRow>,
}

/// Appearance details on a wrapper, or why they cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppearanceDetail {
    Known(Appearance),
    Unread(String),
}

impl AppearanceDetail {
    pub fn unread_reason(&self) -> Option<&str> {
        match self {
            Self::Known(_) => None,
            Self::Unread(reason) => Some(reason),
        }
    }

    /// Lines for `hmi show`: the animation label with its type, then one line
    /// per row. An unread detail names its reason instead.
    pub fn show_lines(&self, label: &str) -> Vec<String> {
        match self {
            Self::Known(appearance) => {
                let mut lines = vec![format!("{label} ({})", appearance.kind.label())];
                lines.extend(
                    appearance
                        .rows
                        .iter()
                        .map(|row| format!("  {}", row.label())),
                );
                lines
            }
            Self::Unread(reason) => vec![format!("{label}: not read ({reason})")],
        }
    }
}

fn panel_color(bytes: &[u8]) -> Result<u32, String> {
    if bytes.len() < 4 {
        return Err("appearance colour is short".into());
    }
    if bytes[3] != 0 {
        return Err(format!("appearance colour alpha 0x{:02x}", bytes[3]));
    }
    Ok(u32::from(bytes[0]) << 16 | u32::from(bytes[1]) << 8 | u32::from(bytes[2]))
}

pub(crate) fn parse_panel_appearance(record: &[u8]) -> AppearanceDetail {
    let result: Result<Appearance, String> = (|| {
        let (_, body) = refs_and_body(record)
            .ok_or_else(|| "appearance SYMB header past the end".to_owned())?;
        let count = usize::from(
            read_u16(record, body)
                .ok_or_else(|| "appearance SYMB count past the end".to_owned())?,
        );
        let mode = read_u16(record, body + 2)
            .ok_or_else(|| "appearance SYMB mode past the end".to_owned())?;
        let mut at = body + 4;
        let mut ranges: Vec<(i64, i64)> = Vec::with_capacity(count);
        let kind = match mode {
            1 => {
                for _ in 0..count {
                    let from = read_i32(record, at)
                        .ok_or_else(|| "appearance range past the end".to_owned())?;
                    let to = read_i32(record, at + 4)
                        .ok_or_else(|| "appearance range past the end".to_owned())?;
                    ranges.push((i64::from(from), i64::from(to)));
                    at += 8;
                }
                AppearanceKind::Integer
            }
            2 => {
                for _ in 0..count {
                    let value = read_u32(record, at)
                        .ok_or_else(|| "appearance binary value past the end".to_owned())?;
                    let normalized = value
                        .checked_sub(1)
                        .ok_or_else(|| "appearance binary value 0".to_owned())?;
                    ranges.push((i64::from(normalized), i64::from(normalized)));
                    at += 4;
                }
                AppearanceKind::Binary
            }
            4 => {
                if count != 2 {
                    return Err(format!("appearance bit has {count} rows"));
                }
                let mask = read_u32(record, at)
                    .ok_or_else(|| "appearance bit mask past the end".to_owned())?;
                at += 4;
                if mask != 0xffff_fffe {
                    return Err(format!("appearance bit mask 0x{mask:08x}"));
                }
                ranges.push((0, 0));
                ranges.push((1, 1));
                AppearanceKind::Bit
            }
            other => return Err(format!("appearance SYMB mode {other}")),
        };
        if record.get(at..at + 4) != Some(&[0x00, 0x04, 0x09, 0x00]) {
            return Err("appearance SYMB style marker not read".into());
        }
        at += 4;
        // The first style is the default before any configured range.
        at = at
            .checked_add(9)
            .filter(|&end| end <= record.len())
            .ok_or_else(|| "appearance default style past the end".to_owned())?;
        let mut rows = Vec::with_capacity(count);
        for &(from, to) in &ranges {
            let style = record
                .get(at..at + 9)
                .ok_or_else(|| "appearance style past the end".to_owned())?;
            let foreground = panel_color(&style[0..4])?;
            let background = panel_color(&style[4..8])?;
            let flashing = match style[8] {
                0 => false,
                2 => true,
                other => return Err(format!("appearance flashing flags 0x{other:02x}")),
            };
            rows.push(AppearanceRow {
                from,
                to,
                foreground,
                background,
                flashing,
            });
            at += 9;
        }
        if record[at..].iter().any(|&byte| byte != 0) {
            return Err("appearance SYMB has unread trailing bytes".into());
        }
        Ok(Appearance { kind, rows })
    })();
    match result {
        Ok(appearance) => AppearanceDetail::Known(appearance),
        Err(reason) => AppearanceDetail::Unread(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs_record(version: u32, refs: &[(u16, u16, u32)], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(section, index, field3) in refs {
            out.extend_from_slice(&section.to_le_bytes());
            out.extend_from_slice(&index.to_le_bytes());
            out.extend_from_slice(&field3.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn panel_appearance_symb_reads_integer_bit_and_binary_rows() {
        let rgb = |value: u32| [(value >> 16) as u8, (value >> 8) as u8, value as u8, 0];
        let symb = |mode: u16, middle: &[u8], styles: &[(u32, u32, u8)]| {
            let mut body = Vec::new();
            body.extend_from_slice(&(styles.len() as u16).to_le_bytes());
            body.extend_from_slice(&mode.to_le_bytes());
            body.extend_from_slice(middle);
            body.extend_from_slice(&[0x00, 0x04, 0x09, 0x00]);
            body.extend_from_slice(&[0, 0, 0, 0, 0xcc, 0xcc, 0xcc, 0, 0]);
            for &(foreground, background, flashing) in styles {
                body.extend_from_slice(&rgb(foreground));
                body.extend_from_slice(&rgb(background));
                body.push(flashing);
            }
            refs_record(1, &[(1, 0, 0)], &body)
        };
        let mut integer_middle = Vec::new();
        integer_middle.extend_from_slice(&(-10i32).to_le_bytes());
        integer_middle.extend_from_slice(&0i32.to_le_bytes());
        integer_middle.extend_from_slice(&11i32.to_le_bytes());
        integer_middle.extend_from_slice(&20i32.to_le_bytes());
        let integer = symb(
            1,
            &integer_middle,
            &[(0x00112233, 0x00445566, 0), (0x000000, 0x00ff0000, 2)],
        );
        assert_eq!(
            parse_panel_appearance(&integer),
            AppearanceDetail::Known(Appearance {
                kind: AppearanceKind::Integer,
                rows: vec![
                    AppearanceRow {
                        from: -10,
                        to: 0,
                        foreground: 0x00112233,
                        background: 0x00445566,
                        flashing: false,
                    },
                    AppearanceRow {
                        from: 11,
                        to: 20,
                        foreground: 0x000000,
                        background: 0x00ff0000,
                        flashing: true,
                    },
                ],
            })
        );
        let bit = symb(
            4,
            &0xffff_fffeu32.to_le_bytes(),
            &[(0, 0x00cccccc, 0), (0, 0x0000ff00, 0)],
        );
        assert_eq!(
            parse_panel_appearance(&bit),
            AppearanceDetail::Known(Appearance {
                kind: AppearanceKind::Bit,
                rows: vec![
                    AppearanceRow {
                        from: 0,
                        to: 0,
                        foreground: 0,
                        background: 0x00cccccc,
                        flashing: false,
                    },
                    AppearanceRow {
                        from: 1,
                        to: 1,
                        foreground: 0,
                        background: 0x0000ff00,
                        flashing: false,
                    },
                ],
            })
        );
        let binary_middle = [1, 0, 0, 0, 2, 0, 0, 0];
        let binary = symb(2, &binary_middle, &[(0, 0x00cccccc, 0), (0, 0x00cccccc, 0)]);
        assert_eq!(
            parse_panel_appearance(&binary),
            AppearanceDetail::Known(Appearance {
                kind: AppearanceKind::Binary,
                rows: vec![
                    AppearanceRow {
                        from: 0,
                        to: 0,
                        foreground: 0,
                        background: 0x00cccccc,
                        flashing: false,
                    },
                    AppearanceRow {
                        from: 1,
                        to: 1,
                        foreground: 0,
                        background: 0x00cccccc,
                        flashing: false,
                    },
                ],
            })
        );
    }

    #[test]
    fn panel_appearance_unread_bit_mask_and_mode_name_their_reason() {
        let rgb = |value: u32| [(value >> 16) as u8, (value >> 8) as u8, value as u8, 0];
        let symb = |mode: u16, middle: &[u8]| {
            let mut body = Vec::new();
            body.extend_from_slice(&2u16.to_le_bytes());
            body.extend_from_slice(&mode.to_le_bytes());
            body.extend_from_slice(middle);
            body.extend_from_slice(&[0x00, 0x04, 0x09, 0x00]);
            body.extend_from_slice(&[0, 0, 0, 0, 0xcc, 0xcc, 0xcc, 0, 0]);
            for _ in 0..2 {
                body.extend_from_slice(&rgb(0));
                body.extend_from_slice(&rgb(0xcccccc));
                body.push(0);
            }
            refs_record(1, &[(1, 0, 0)], &body)
        };
        assert_eq!(
            parse_panel_appearance(&symb(4, &0xffff_fffcu32.to_le_bytes())),
            AppearanceDetail::Unread("appearance bit mask 0xfffffffc".into())
        );
        assert_eq!(
            parse_panel_appearance(&symb(3, &[])),
            AppearanceDetail::Unread("appearance SYMB mode 3".into())
        );
    }
}
