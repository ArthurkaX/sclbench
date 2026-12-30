//! The PDATA.FWX container: the magic, device name, section table and the
//! records of each section. A section header or record whose offsets leave
//! the file is a [`SkippedRecord`], never a panic. SECURITY_UNIT and
//! FUNC_SETPASSWOR are known by name only and skipped before any record is
//! read; SECURITY_MONITO carries only an access level around a target action,
//! never passwords.

use crate::Error;
use crate::record::SkippedRecord;
use crate::strings::read_utf16z;
use std::collections::BTreeMap;

pub const MAGIC: [u8; 4] = [0xef, 0xbe, 0x0c, 0x00];
const TAB_OFF: usize = 0x1c;
const DEVICE_OFF: usize = 0x5c;
const RECORD_TABLE_OFF: usize = 0x34;
/// The password-bearing security sections are never parsed and never shown:
/// only their names are known, so that they can be left out.
const SKIP_SECTIONS: [&str; 2] = ["SECURITY_UNIT", "FUNC_SETPASSWOR"];

#[derive(Debug, Clone)]
pub struct Section<'a> {
    pub name: String,
    pub id: u16,
    /// One entry per record of the section's offset table; `None` is a
    /// record whose offsets left the file (already reported as skipped).
    pub records: Vec<Option<&'a [u8]>>,
}

#[derive(Debug, Clone)]
pub struct Container<'a> {
    pub device_name: String,
    pub(crate) sections: Vec<Section<'a>>,
    id_names: BTreeMap<u16, String>,
    pub skipped: Vec<SkippedRecord>,
}

#[derive(Debug, Clone)]
struct RawSection {
    offset: usize,
    count: u16,
    id: u16,
    name: String,
}

impl<'a> Container<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        Self::read(data, false)
    }

    pub(crate) fn parse_strict(data: &'a [u8]) -> Result<Self, Error> {
        Self::read(data, true)
    }

    fn read(data: &'a [u8], strict: bool) -> Result<Self, Error> {
        if data.len() < 4 {
            return Err(Error::Truncated {
                what: "PDATA.FWX magic",
                needed: 4,
                available: data.len(),
            });
        }
        if data[..4] != MAGIC {
            let found = [data[0], data[1], data[2], data[3]];
            return Err(Error::InvalidMagic { found });
        }
        if data.len() < DEVICE_OFF {
            return Err(Error::Truncated {
                what: "PDATA.FWX header",
                needed: DEVICE_OFF,
                available: data.len(),
            });
        }
        let tbl_off = read_u32(data, TAB_OFF).ok_or(Error::Truncated {
            what: "section table offset",
            needed: TAB_OFF + 4,
            available: data.len(),
        })? as usize;
        if tbl_off > data.len() {
            return Err(Error::BadSectionTable {
                reason: "section table offset past the end of the file",
            });
        }
        if strict && (tbl_off < DEVICE_OFF || !(data.len() - tbl_off).is_multiple_of(4)) {
            return Err(Error::BadSectionTable {
                reason: "section table has invalid bounds",
            });
        }
        let device_name = read_utf16z(data, DEVICE_OFF);
        let mut skipped = Vec::new();
        let mut raw = Vec::new();
        let slots = (data.len() - tbl_off) / 4;
        for slot in 0..slots {
            let Some(offset) = u32_at(data, tbl_off + slot * 4) else {
                break;
            };
            let offset = offset as usize;
            if offset == 0 {
                continue;
            }
            let Some(header) = data.get(offset..offset.saturating_add(0x38)) else {
                skipped.push(SkippedRecord {
                    section: "<section>".into(),
                    index: slot,
                    reason: format!("section header at 0x{offset:x} past the end of the file"),
                });
                continue;
            };
            let count = u16::from_le_bytes([header[0], header[1]]);
            let id = u16::from_le_bytes([header[6], header[7]]);
            let name_len = u16::from_le_bytes([header[8], header[9]]) as usize;
            let Some(name_bytes) = data.get(offset + 10..offset + 10 + name_len * 2) else {
                skipped.push(SkippedRecord {
                    section: "<section>".into(),
                    index: slot,
                    reason: format!("section name at 0x{offset:x} past the end of the file"),
                });
                continue;
            };
            let Some(name) = section_name(name_bytes) else {
                skipped.push(SkippedRecord {
                    section: "<section>".into(),
                    index: slot,
                    reason: format!("invalid section name at 0x{offset:x}"),
                });
                continue;
            };
            raw.push(RawSection {
                offset,
                count,
                id,
                name,
            });
        }
        if strict && raw.is_empty() && skipped.is_empty() {
            return Err(Error::BadSectionTable {
                reason: "no sections found",
            });
        }
        raw.sort_by_key(|s| s.offset);
        let mut sections = Vec::new();
        let mut id_names = BTreeMap::new();
        let mut saw_screen = false;
        for idx in 0..raw.len() {
            let sec = &raw[idx];
            let next = raw.get(idx + 1).map_or(tbl_off, |s| s.offset);
            if strict && (sec.offset < DEVICE_OFF || sec.offset + 0x38 > next) {
                return Err(Error::BadSectionTable {
                    reason: "section header leaves its bounds",
                });
            }
            if SKIP_SECTIONS.contains(&sec.name.as_str()) {
                continue;
            }
            if strict && sec.name == "SCREEN" && std::mem::replace(&mut saw_screen, true) {
                return Err(Error::BadSectionTable {
                    reason: "multiple SCREEN sections",
                });
            }
            id_names.insert(sec.id, sec.name.clone());
            let table_end = sec
                .offset
                .checked_add(RECORD_TABLE_OFF)
                .and_then(|v| v.checked_add(usize::from(sec.count) * 4));
            let Some(table_end) = table_end else {
                skipped.push(SkippedRecord {
                    section: sec.name.clone(),
                    index: 0,
                    reason: "record table size overflows".into(),
                });
                continue;
            };
            if table_end > next || next > data.len() || next < sec.offset {
                skipped.push(SkippedRecord {
                    section: sec.name.clone(),
                    index: 0,
                    reason: format!(
                        "record table ends at 0x{table_end:x}, outside its section ending at 0x{next:x}"
                    ),
                });
                continue;
            }
            let sentinel = next - table_end;
            let mut records = Vec::with_capacity(usize::from(sec.count));
            for j in 0..usize::from(sec.count) {
                let start_off = u32_at(data, sec.offset + RECORD_TABLE_OFF + j * 4)
                    .unwrap_or(u32::MAX) as usize;
                let end_off = if j + 1 < usize::from(sec.count) {
                    u32_at(data, sec.offset + RECORD_TABLE_OFF + (j + 1) * 4).unwrap_or(u32::MAX)
                        as usize
                } else {
                    sentinel
                };
                let start = table_end.checked_add(start_off);
                let end = table_end.checked_add(end_off);
                match (start, end) {
                    (Some(s), Some(e)) if s <= e && e <= next && e <= data.len() => {
                        records.push(Some(&data[s..e]));
                    }
                    _ => {
                        skipped.push(SkippedRecord {
                            section: sec.name.clone(),
                            index: j,
                            reason: format!(
                                "record offsets [{start_off:#x}, {end_off:#x}) leave the section"
                            ),
                        });
                        records.push(None);
                    }
                }
            }
            sections.push(Section {
                name: sec.name.clone(),
                id: sec.id,
                records,
            });
        }
        Ok(Self {
            device_name,
            sections,
            id_names,
            skipped,
        })
    }

    /// The records of the last section of this name, or an empty slice.
    pub fn records(&self, name: &str) -> &[Option<&'a [u8]>] {
        self.sections
            .iter()
            .rev()
            .find(|s| s.name == name)
            .map_or(&[], |s| s.records.as_slice())
    }

    pub fn record(&self, name: &str, index: usize) -> Option<&'a [u8]> {
        self.records(name).get(index).copied().flatten()
    }

    pub fn has_section(&self, name: &str) -> bool {
        self.sections.iter().any(|s| s.name == name)
    }

    /// Visit every present record with its section name.
    pub(crate) fn for_each_record(&self, mut visit: impl FnMut(&str, &[u8])) {
        for section in &self.sections {
            for record in section.records.iter().flatten() {
                visit(&section.name, record);
            }
        }
    }

    pub fn name_of(&self, id: u16) -> Option<&str> {
        self.id_names.get(&id).map(String::as_str)
    }
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    u32_at(data, offset)
}

pub(crate) fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub(crate) fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
    let bytes: [u8; 8] = data.get(offset..offset.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_le_bytes(bytes))
}

pub(crate) fn read_i64(data: &[u8], offset: usize) -> Option<i64> {
    let bytes: [u8; 8] = data.get(offset..offset.checked_add(8)?)?.try_into().ok()?;
    Some(i64::from_le_bytes(bytes))
}

pub(crate) fn align4(value: usize) -> usize {
    (value + 3) & !3
}

/// Header and reference table shared by wrapper records and the records they
/// point through. Returns the references as `(section, index, field3)` and the
/// body offset.
pub(crate) type RefsAndBody = (Vec<(u16, u16, u32)>, usize);

pub(crate) fn refs_and_body(rec: &[u8]) -> Option<RefsAndBody> {
    let header = if read_u16(rec, 0) == Some(3) {
        let name_len = read_u16(rec, 2)?;
        let end = usize::from(name_len).checked_mul(2)?.checked_add(4)?;
        let header = align4(end);
        if header > rec.len() {
            return None;
        }
        header
    } else {
        4
    };
    if header > rec.len() {
        return None;
    }
    let ref_count = read_u16(rec, header)?;
    let ref_flags = read_u16(rec, header + 2)?;
    let refs_end = usize::from(ref_count)
        .checked_mul(8)?
        .checked_add(header)?
        .checked_add(4)?;
    if refs_end > rec.len() {
        return None;
    }
    let mut refs = Vec::with_capacity(usize::from(ref_count));
    for r in 0..usize::from(ref_count) {
        let at = header + 4 + r * 8;
        refs.push((
            read_u16(rec, at)?,
            read_u16(rec, at + 2)?,
            read_u32(rec, at + 4)?,
        ));
    }
    let body = refs_end.checked_add(if ref_flags & 4 != 0 { 4 } else { 0 })?;
    (body <= rec.len()).then_some((refs, body))
}

fn section_name(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 || bytes.len() > 15 * 2 {
        return None;
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        let ch = u16::from_le_bytes(*pair);
        if !(32..127).contains(&ch) {
            return None;
        }
        units.push(ch);
    }
    String::from_utf16(&units).ok()
}
