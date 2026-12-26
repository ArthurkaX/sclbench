//! Text lists (SYMB): typed entries (range, value or boolean, plus an
//! optional default) whose texts come from the STRINGSTORE in every
//! language. A SYMB payload kind other than 1 is kept as `Unknown(kind)`
//! without inventing text. The tag is the SEC_ID 0x01 reference of the
//! SYMB record, which is also what widgets reach through SEC_ID 0x34.

use crate::record::SkippedRecord;
use crate::strings::StringStore;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextListValue {
    Default,
    Range { min: i32, max: i32 },
    Value(u32),
    Boolean(bool),
}

impl fmt::Display for TextListValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => write!(f, "default"),
            Self::Range { min, max } => write!(f, "range {min}..={max}"),
            Self::Value(value) => write!(f, "value {value}"),
            Self::Boolean(value) => write!(f, "boolean {value}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextListText {
    pub lcid: u16,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextListEntry {
    pub value: TextListValue,
    pub texts: Vec<TextListText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextList {
    /// The record's index in the SYMB section.
    pub index: usize,
    pub tag: Option<usize>,
    pub entries: Vec<TextListEntry>,
}

/// One entry of an image/picture list (SYMB payload kind 2): a value range
/// mapped to a PICTURE record (`section_id` 0x0086).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageListEntry {
    pub value: TextListValue,
    pub picture_index: u16,
    pub section_id: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageList {
    /// The record's index in the SYMB section.
    pub index: usize,
    pub tag: Option<usize>,
    pub entries: Vec<ImageListEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbPayload {
    TextList(Vec<TextListEntry>),
    ImageList(Vec<ImageListEntry>),
    Unknown(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symb {
    /// The record's index in the SYMB section.
    pub index: usize,
    pub tag: Option<usize>,
    pub payload: SymbPayload,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    read_u32(data, offset).map(|value| value as i32)
}

pub(crate) fn parse_symbs(
    records: &[Option<&[u8]>],
    by_var: &[Option<usize>],
    strings: Option<&StringStore<'_>>,
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Option<Symb>> {
    let mut symbs = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let Some(sr) = record else {
            symbs.push(None);
            continue;
        };
        let Some(symb) = parse_symb(index, sr, by_var, strings, skipped) else {
            symbs.push(None);
            continue;
        };
        symbs.push(Some(symb));
    }
    symbs
}

fn entry_value(
    sr: &[u8],
    list_type: u16,
    values_at: usize,
    entry: usize,
    explicit_count: usize,
) -> Result<TextListValue, &'static str> {
    if entry >= explicit_count {
        return Ok(TextListValue::Default);
    }
    match list_type {
        1 => {
            let at = values_at + entry * 8;
            let (Some(min), Some(max)) = (read_i32(sr, at), read_i32(sr, at + 4)) else {
                return Err("range value past the end of the record");
            };
            Ok(TextListValue::Range { min, max })
        }
        2 => {
            let at = values_at + entry * 4;
            let Some(value) = read_u32(sr, at) else {
                return Err("value past the end of the record");
            };
            Ok(TextListValue::Value(value))
        }
        4 => Ok(TextListValue::Boolean(entry == 1)),
        _ => Err("unknown text list type"),
    }
}

fn parse_symb(
    index: usize,
    sr: &[u8],
    by_var: &[Option<usize>],
    strings: Option<&StringStore<'_>>,
    skipped: &mut Vec<SkippedRecord>,
) -> Option<Symb> {
    let skip = |skipped: &mut Vec<SkippedRecord>, reason: &str| {
        skipped.push(SkippedRecord {
            section: "SYMB".into(),
            index,
            reason: reason.into(),
        });
    };
    let (Some(ref_count), Some(ref_flags)) = (read_u16(sr, 4), read_u16(sr, 6)) else {
        skip(skipped, "reference header past the end of the record");
        return None;
    };
    let Some(refs_end) = 8usize.checked_add(usize::from(ref_count) * 8) else {
        skip(skipped, "reference table overflows");
        return None;
    };
    if refs_end > sr.len() {
        skip(skipped, "reference table past the end of the record");
        return None;
    }
    let mut tag = None;
    for r in 0..usize::from(ref_count) {
        let at = 8 + r * 8;
        let (Some(sec_id), Some(idx)) = (read_u16(sr, at), read_u16(sr, at + 2)) else {
            break;
        };
        if sec_id == 0x01
            && let Some(Some(found)) = by_var.get(usize::from(idx))
        {
            tag = Some(*found);
        }
    }
    let Some(body) = refs_end.checked_add(if ref_flags & 4 != 0 { 4 } else { 0 }) else {
        skip(skipped, "body offset overflows");
        return None;
    };
    if body > sr.len() {
        skip(skipped, "body offset past the end of the record");
        return None;
    }
    let (Some(count), Some(raw_type)) = (read_u16(sr, body), read_u16(sr, body + 2)) else {
        skip(skipped, "text list header past the end of the record");
        return None;
    };
    let has_default = raw_type & 0x8000 != 0;
    let list_type = raw_type & 0x7fff;
    let value_bytes = match list_type {
        1 => usize::from(count).checked_mul(8),
        2 => usize::from(count).checked_mul(4),
        4 => Some(0),
        _ => {
            skip(skipped, "unknown text list type");
            return None;
        }
    };
    let Some(values_at) = body.checked_add(4) else {
        skip(skipped, "value table offset overflows");
        return None;
    };
    let Some(payload_at) = value_bytes.and_then(|bytes| values_at.checked_add(bytes)) else {
        skip(skipped, "value table overflows");
        return None;
    };
    let Some(kind_at) = payload_at.checked_add(1) else {
        skip(skipped, "payload offset overflows");
        return None;
    };
    let Some(payload_kind) = sr.get(kind_at).copied() else {
        skip(skipped, "payload kind past the end of the record");
        return None;
    };
    let payload = match payload_kind {
        1 => {
            let entries = count as usize + usize::from(has_default);
            let Some(texts_at) = payload_at.checked_add(8) else {
                skip(skipped, "text table offset overflows");
                return None;
            };
            let Some(texts_end) = entries.checked_mul(4).and_then(|n| texts_at.checked_add(n))
            else {
                skip(skipped, "text table overflows");
                return None;
            };
            if texts_end > sr.len() {
                skip(skipped, "text table past the end of the record");
                return None;
            }
            let mut parsed = Vec::with_capacity(entries);
            for entry in 0..entries {
                let value = match entry_value(sr, list_type, values_at, entry, usize::from(count)) {
                    Ok(value) => value,
                    Err(reason) => {
                        skip(skipped, reason);
                        return None;
                    }
                };
                let Some(id) = read_u32(sr, texts_at + entry * 4) else {
                    skip(skipped, "text id past the end of the record");
                    return None;
                };
                let texts = match strings {
                    Some(store) => store
                        .languages()
                        .iter()
                        .enumerate()
                        .map(|(lang, &lcid)| TextListText {
                            lcid,
                            text: store.read(id, lang),
                        })
                        .collect(),
                    None => Vec::new(),
                };
                parsed.push(TextListEntry { value, texts });
            }
            SymbPayload::TextList(parsed)
        }
        2 => {
            // Image list: 4-byte header at payload_at (no default, kind 2,
            // 04 00), then count * (u16 picture_index, u16 section_id).
            let entries = usize::from(count);
            let Some(entries_at) = payload_at.checked_add(4) else {
                skip(skipped, "image list offset overflows");
                return None;
            };
            let Some(entries_end) = entries
                .checked_mul(4)
                .and_then(|n| entries_at.checked_add(n))
            else {
                skip(skipped, "image list overflows");
                return None;
            };
            if entries_end > sr.len() {
                skip(skipped, "image list past the end of the record");
                return None;
            }
            let mut parsed = Vec::with_capacity(entries);
            let mut all_pictures = true;
            for entry in 0..entries {
                let value = match entry_value(sr, list_type, values_at, entry, usize::from(count)) {
                    Ok(value) => value,
                    Err(reason) => {
                        skip(skipped, reason);
                        return None;
                    }
                };
                let at = entries_at + entry * 4;
                let (Some(picture_index), Some(section_id)) =
                    (read_u16(sr, at), read_u16(sr, at + 2))
                else {
                    skip(skipped, "image entry past the end of the record");
                    return None;
                };
                if section_id != 0x0086 {
                    all_pictures = false;
                }
                parsed.push(ImageListEntry {
                    value,
                    picture_index,
                    section_id,
                });
            }
            if all_pictures {
                SymbPayload::ImageList(parsed)
            } else {
                SymbPayload::Unknown(payload_kind)
            }
        }
        other => SymbPayload::Unknown(other),
    };
    Some(Symb {
        index,
        tag,
        payload,
    })
}

pub fn text_lists(symbs: &[Option<Symb>]) -> Vec<TextList> {
    symbs
        .iter()
        .flatten()
        .filter_map(|symb| match &symb.payload {
            SymbPayload::TextList(entries) => Some(TextList {
                index: symb.index,
                tag: symb.tag,
                entries: entries.clone(),
            }),
            SymbPayload::ImageList(_) | SymbPayload::Unknown(_) => None,
        })
        .collect()
}

pub fn image_lists(symbs: &[Option<Symb>]) -> Vec<ImageList> {
    symbs
        .iter()
        .flatten()
        .filter_map(|symb| match &symb.payload {
            SymbPayload::ImageList(entries) => Some(ImageList {
                index: symb.index,
                tag: symb.tag,
                entries: entries.clone(),
            }),
            SymbPayload::TextList(_) | SymbPayload::Unknown(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfile::{Builder, var};

    fn image_symb(tag_var: Option<u16>, ranges: &[(i32, i32)], pictures: &[(u16, u16)]) -> Vec<u8> {
        let mut out = vec![0u8; 8];
        out[0..2].copy_from_slice(&1u16.to_le_bytes());
        if let Some(idx) = tag_var {
            out[4..6].copy_from_slice(&1u16.to_le_bytes());
            out.resize(16, 0);
            out[8..10].copy_from_slice(&0x01u16.to_le_bytes());
            out[10..12].copy_from_slice(&idx.to_le_bytes());
        }
        out.extend_from_slice(&(ranges.len() as u16).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        for (min, max) in ranges {
            out.extend_from_slice(&min.to_le_bytes());
            out.extend_from_slice(&max.to_le_bytes());
        }
        out.extend_from_slice(&[0, 2, 4, 0]);
        for (picture, section) in pictures {
            out.extend_from_slice(&picture.to_le_bytes());
            out.extend_from_slice(&section.to_le_bytes());
        }
        out
    }

    #[test]
    fn kind_two_payload_is_an_image_list() {
        let file = Builder::new()
            .section("VAR", 1, vec![var("Sel", &[(0x35, 0)], 0)])
            .section(
                "SYMB",
                9,
                vec![image_symb(
                    Some(0),
                    &[(0, 0), (1, 1)],
                    &[(19, 0x0086), (22, 0x0086)],
                )],
            )
            .build();
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.text_lists.is_empty());
        assert_eq!(data.symbs.len(), 1);
        match &data.symbs[0].payload {
            SymbPayload::ImageList(entries) => {
                assert_eq!(entries.len(), 2);
                assert_eq!(
                    entries[0],
                    ImageListEntry {
                        value: TextListValue::Range { min: 0, max: 0 },
                        picture_index: 19,
                        section_id: 0x0086,
                    }
                );
                assert_eq!(
                    entries[1],
                    ImageListEntry {
                        value: TextListValue::Range { min: 1, max: 1 },
                        picture_index: 22,
                        section_id: 0x0086,
                    }
                );
            }
            other => panic!("unexpected payload: {other:?}"),
        }
        assert_eq!(data.image_lists.len(), 1);
        assert_eq!(data.image_lists[0].index, 0);
        assert_eq!(data.image_lists[0].tag, Some(0));
        assert_eq!(data.image_lists[0].entries.len(), 2);
        assert!(data.skipped.is_empty());
    }
}
