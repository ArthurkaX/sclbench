//! Input limits (`LIMIT`), screen-number lookup (`ADAPTVALUECHANG[0]`), and
//! dynamic attribute links (`ADAPTDYNATTRIBU`).
//!
//! Layout seen alike in four OP277 panels (74 `LIMIT`, 43 `ADAPTVALUECHANG`,
//! 44 `ADAPTDYNATTRIBU` records):
//! - `LIMIT`: 40-byte body with type code (`u32`) at offsets 8 and 24
//!   (`2 = Int`, `19 = DWord`), literal `min` (`u32`) at 16, and literal
//!   `max` (`u32`) at 32.
//! - `ADAPTVALUECHANG[0]`: body maps `screen_number` to `SCREEN` record index.
//! - `ADAPTDYNATTRIBU`: fixed 36 bytes; references `TIMER` and a `SYMB`
//!   colour-list record that resolves to a tag and value ranges.

use crate::container::Container;
use crate::record::SkippedRecord;
use crate::tags::Tag;
use crate::text_lists::Symb;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    pub index: usize,
    pub name: Option<String>,
    pub tag: Option<usize>,
    pub value_type: u32,
    pub min: u32,
    pub max: u32,
    /// Access level from `SECURITY_MONITO`, when present.
    pub auth_level: Option<u32>,
}

/// `value_type` of a limit on an Int: the bounds are signed.
const TYPE_INT: u32 = 2;

impl Limit {
    /// The range as the panel's user reads it: an Int's bounds are signed.
    pub fn range_text(&self) -> String {
        if self.value_type == TYPE_INT {
            format!("{}..{}", self.min as i32, self.max as i32)
        } else {
            format!("{}..{}", self.min, self.max)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicLink {
    pub index: usize,
    pub symb_index: usize,
    pub tag: Option<usize>,
    pub tag_name: Option<String>,
    pub params: [i32; 3],
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let b = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let b = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    read_u32(data, offset).map(|v| v as i32)
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

type RecordParts<'a> = (Option<String>, Vec<(u16, u16)>, &'a [u8]);

fn header_and_refs(rec: &[u8]) -> Option<RecordParts<'_>> {
    if rec.len() < 8 {
        return None;
    }
    let u0 = read_u16(rec, 0)?;
    let u1 = read_u16(rec, 2)?;
    let (name, hdr) = if u0 == 3 {
        let len = usize::from(u1);
        let end = 4usize.checked_add(len.checked_mul(2)?)?;
        let bytes = rec.get(4..end)?;
        let s = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect::<Vec<_>>();
        (
            Some(
                String::from_utf16_lossy(&s)
                    .trim_end_matches('\0')
                    .to_owned(),
            ),
            align4(end),
        )
    } else {
        (None, 4)
    };
    let rc = usize::from(read_u16(rec, hdr)?);
    let rf = read_u16(rec, hdr + 2)?;
    let refs_end = hdr.checked_add(4)?.checked_add(rc.checked_mul(8)?)?;
    if refs_end > rec.len() {
        return None;
    }
    let mut refs = Vec::with_capacity(rc);
    for r in 0..rc {
        let at = hdr + 4 + r * 8;
        refs.push((read_u16(rec, at)?, read_u16(rec, at + 2)?));
    }
    let body_off = refs_end.checked_add(if rf & 4 != 0 { 4 } else { 0 })?;
    if body_off > rec.len() {
        return None;
    }
    Some((name, refs, &rec[body_off..]))
}

/// `LIMIT` records that only `VIEW_DARK` records refer to are the condition
/// of a visibility or enable wrapper, not the bounds of a tag.  A record that
/// any other record refers to as well stays a limit.
fn limits_only_referenced_by_dark(container: &Container<'_>) -> BTreeSet<usize> {
    let mut dark = BTreeSet::new();
    let mut other = BTreeSet::new();
    container.for_each_record(|section, rec| {
        let Some((_, refs, _)) = header_and_refs(rec) else {
            return;
        };
        for &(sid, idx) in &refs {
            if container.name_of(sid) != Some("LIMIT") {
                continue;
            }
            if section == "VIEW_DARK" {
                dark.insert(usize::from(idx));
            } else {
                other.insert(usize::from(idx));
            }
        }
    });
    dark.difference(&other).copied().collect()
}

pub(crate) fn parse_limits(
    container: &Container<'_>,
    by_var: &[Option<usize>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Limit> {
    let mut out = Vec::new();
    for (index, rec) in container.records("LIMIT").iter().enumerate() {
        let Some(rec) = rec else { continue };
        let Some((name, refs, body)) = header_and_refs(rec) else {
            skipped.push(SkippedRecord {
                section: "LIMIT".into(),
                index,
                reason: "limit header past the end of the record".into(),
            });
            continue;
        };
        if body.len() < 36 {
            skipped.push(SkippedRecord {
                section: "LIMIT".into(),
                index,
                reason: "limit body shorter than 36 bytes".into(),
            });
            continue;
        }
        let (Some(value_type), Some(min), Some(max)) =
            (read_u32(body, 8), read_u32(body, 16), read_u32(body, 32))
        else {
            continue;
        };
        let tag = refs.iter().find_map(|&(sid, idx)| {
            if container.name_of(sid) == Some("VAR") {
                by_var.get(usize::from(idx)).copied().flatten()
            } else {
                None
            }
        });
        out.push(Limit {
            index,
            name,
            tag,
            value_type,
            min,
            max,
            auth_level: None,
        });
    }
    let dark_only = limits_only_referenced_by_dark(container);
    out.retain(|limit| !dark_only.contains(&limit.index));
    out
}

/// Parses `ADAPTVALUECHANG[0]` into a `screen_number -> SCREEN index` map.
pub(crate) fn parse_screen_numbers(container: &Container<'_>) -> BTreeMap<u32, usize> {
    let mut map = BTreeMap::new();
    let Some(rec) = container.record("ADAPTVALUECHANG", 0) else {
        return map;
    };
    let Some((_, _, body)) = header_and_refs(rec) else {
        return map;
    };
    let Some(count) = read_u16(body, 2).map(usize::from) else {
        return map;
    };
    if body.len() < 8 + count * 4 {
        return map;
    }
    for i in 0..count {
        let at = 8 + i * 4;
        if let (Some(num), Some(idx)) = (read_u16(body, at), read_u16(body, at + 2)) {
            map.insert(u32::from(num), usize::from(idx));
        }
    }
    map
}

pub(crate) fn parse_dynamic_links(
    container: &Container<'_>,
    tags: &[Tag],
    symbs: &[Option<Symb>],
) -> Vec<DynamicLink> {
    let mut out = Vec::new();
    for (index, rec) in container.records("ADAPTDYNATTRIBU").iter().enumerate() {
        let Some(rec) = rec else { continue };
        let Some((_, refs, body)) = header_and_refs(rec) else {
            continue;
        };
        if body.len() < 12 {
            continue;
        }
        let Some((symb_idx, _)) = refs.iter().find_map(|&(sid, idx)| {
            (container.name_of(sid) == Some("SYMB")).then_some((usize::from(idx), ()))
        }) else {
            continue;
        };
        let (tag, tag_name) = match symbs
            .get(symb_idx)
            .and_then(Option::as_ref)
            .and_then(|s| s.tag)
        {
            Some(ti) => (Some(ti), tags.get(ti).map(|t| t.name.clone())),
            None => (None, None),
        };
        let params = [
            read_i32(body, 0).unwrap_or(0),
            read_i32(body, 4).unwrap_or(0),
            read_i32(body, 8).unwrap_or(0),
        ];
        out.push(DynamicLink {
            index,
            symb_index: symb_idx,
            tag,
            tag_name,
            params,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfile::Builder;

    #[test]
    fn parses_limit_and_screen_number_table() {
        let mut lim = vec![0u8; 8];
        lim.resize(8 + 40, 0);
        lim[8 + 8..8 + 12].copy_from_slice(&2u32.to_le_bytes());
        lim[8 + 16..8 + 20].copy_from_slice(&10u32.to_le_bytes());
        lim[8 + 24..8 + 28].copy_from_slice(&2u32.to_le_bytes());
        lim[8 + 32..8 + 36].copy_from_slice(&999u32.to_le_bytes());

        let mut avc = vec![0u8; 8];
        avc.extend_from_slice(&18u16.to_le_bytes());
        avc.extend_from_slice(&2u16.to_le_bytes());
        avc.extend_from_slice(&2u32.to_le_bytes());
        avc.extend_from_slice(&21u16.to_le_bytes());
        avc.extend_from_slice(&3u16.to_le_bytes());
        avc.extend_from_slice(&45u16.to_le_bytes());
        avc.extend_from_slice(&7u16.to_le_bytes());

        let data = Builder::new()
            .section("LIMIT", 0x11, vec![lim])
            .section("ADAPTVALUECHANG", 0x5f, vec![avc])
            .build();
        let c = Container::parse(&data).unwrap();
        let mut skipped = Vec::new();
        let limits = parse_limits(&c, &[], &mut skipped);
        assert!(skipped.is_empty());
        assert_eq!(limits.len(), 1);
        assert_eq!(
            (limits[0].value_type, limits[0].min, limits[0].max),
            (2, 10, 999)
        );

        assert_eq!(limits[0].range_text(), "10..999");
        let signed = Limit {
            min: (-50i32) as u32,
            ..limits[0].clone()
        };
        assert_eq!(signed.range_text(), "-50..999");

        let map = parse_screen_numbers(&c);
        assert_eq!(map.get(&21), Some(&3));
        assert_eq!(map.get(&45), Some(&7));
    }
}
