//! WinCC flexible recipes: RECVAR records, each with its element path and
//! the tag it references (index into the parsed tags).

use crate::record::SkippedRecord;
use crate::strings::read_utf16le;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub index: usize,
    pub element: String,
    pub tag: Option<usize>,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn parse_recipes(
    records: &[Option<&[u8]>],
    by_var: &[Option<usize>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Recipe> {
    let mut recipes = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let Some(rr) = record else { continue };
        let skip = |skipped: &mut Vec<SkippedRecord>, reason: &str| {
            skipped.push(SkippedRecord {
                section: "RECVAR".into(),
                index,
                reason: reason.into(),
            });
        };
        let (Some(ref_count), Some(flags)) = (read_u16(rr, 4), read_u16(rr, 6)) else {
            skip(skipped, "recipe header past the end of the record");
            continue;
        };
        let refs_end = 8usize.saturating_add(usize::from(ref_count) * 8);
        if refs_end > rr.len() {
            skip(skipped, "recipe reference table past the end of the record");
            continue;
        }
        let mut var_index: Option<u16> = None;
        for r in 0..usize::from(ref_count) {
            let at = 8 + r * 8;
            let (Some(sec_id), Some(idx)) = (read_u16(rr, at), read_u16(rr, at + 2)) else {
                break;
            };
            if sec_id == 0x01 {
                var_index = Some(idx);
            }
        }
        let path_at = refs_end + if flags & 4 != 0 { 4 } else { 0 };
        let Some(path_len) = read_u32(rr, path_at) else {
            skip(skipped, "recipe element length past the end of the record");
            continue;
        };
        let start = path_at + 4;
        let Some(path_bytes) = rr.get(start..start.saturating_add(path_len as usize)) else {
            skip(skipped, "recipe element path past the end of the record");
            continue;
        };
        let element = read_utf16le(path_bytes).trim_end_matches('\0').to_owned();
        let tag = var_index
            .and_then(|idx| by_var.get(usize::from(idx)))
            .copied()
            .flatten();
        recipes.push(Recipe {
            index,
            element,
            tag,
        });
    }
    recipes
}
