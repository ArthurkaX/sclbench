//! Datalinks, linear scales, tags (VAR records) and the SYMB indirection
//! table. A VAR may reference several area pointers (alarm trigger and
//! acknowledge) through section 0x32; every one is kept, in record order and
//! whichever order the trigger and acknowledge come in.

use crate::address::{Address, Area, DataType, InternalType, TagAddress, TagType};
use crate::record::SkippedRecord;
use crate::strings::read_utf16le;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct LinearScale {
    pub low: f32,
    pub high: f32,
}

impl fmt::Display for LinearScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "linscale({}, {})", self.low, self.high)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLink {
    pub address: Address,
    pub data_type: DataType,
    pub cycle_ms: u32,
    pub connection: u8,
}

pub(crate) struct ScaleRecord {
    pub sec_id: u16,
    pub dl_index: u16,
    pub scale: LinearScale,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    /// The record's index in the VAR section.
    pub index: usize,
    pub name: String,
    pub address: TagAddress,
    pub data_type: TagType,
    pub scaling: Option<LinearScale>,
    pub cycle_ms: u32,
    pub connection: Option<u8>,
    /// Effective datalink index (a record of DATALINK_READWR); `None` for
    /// an internal HMI tag or a reference that did not resolve.
    pub datalink: Option<usize>,
    /// Every AREAPTR index this variable references, in reference order.
    pub area_pointers: Vec<u16>,
    /// Access level from `SECURITY_MONITO`, when present.
    pub auth_level: Option<u32>,
}

impl Tag {
    /// Type text as the reference parser prints it, with the scale suffix
    /// when the tag has one.
    pub fn type_text(&self) -> String {
        let mut text = self.data_type.to_string();
        if let Some(scale) = &self.scaling {
            text.push_str(&format!(" [{scale}]"));
        }
        text
    }
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_f32(data: &[u8], offset: usize) -> Option<f32> {
    read_u32(data, offset).map(f32::from_bits)
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

pub(crate) fn parse_scales(
    records: &[Option<&[u8]>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Option<ScaleRecord>> {
    let mut scales = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let Some(ls) = record else {
            scales.push(None);
            continue;
        };
        let parsed = (|| {
            let sec_id = read_u16(ls, 8)?;
            let dl_index = read_u16(ls, 10)?;
            let low = read_f32(ls, 28)?;
            let high = read_f32(ls, 44)?;
            Some(ScaleRecord {
                sec_id,
                dl_index,
                scale: LinearScale { low, high },
            })
        })();
        if parsed.is_none() {
            skipped.push(SkippedRecord {
                section: "FUNC_LINSCALE".into(),
                index,
                reason: "linear scale record shorter than 48 bytes".into(),
            });
        }
        scales.push(parsed);
    }
    scales
}

pub(crate) fn parse_datalink(dr: &[u8]) -> Option<DataLink> {
    let cycle_ms = read_u32(dr, 16)?;
    let connection = *dr.get(23)?;
    let mem_area = read_u16(dr, 28)?;
    let sub_type = *dr.get(30)?;
    let db_number = read_u16(dr, 31)?;
    let byte_off = read_u16(dr, 33)?;
    let bit_off = read_u16(dr, 35)?;
    let vt_type = read_u16(dr, 38)?;
    let bit_len = read_u16(dr, 40)?;
    let elem_cnt = read_u16(dr, 42)?;
    let address = Address {
        area: Area::from_code(mem_area, db_number),
        byte: byte_off,
        bit: bit_off,
        width_bits: bit_len,
        elements: elem_cnt,
        sub_type,
    };
    Some(DataLink {
        address,
        data_type: DataType::from_fields(sub_type, vt_type, bit_len),
        cycle_ms,
        connection,
    })
}

pub(crate) fn parse_datalinks(
    records: &[Option<&[u8]>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Option<DataLink>> {
    let mut links = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let Some(dr) = record else {
            links.push(None);
            continue;
        };
        let parsed = parse_datalink(dr);
        if parsed.is_none() {
            skipped.push(SkippedRecord {
                section: "DATALINK_READWR".into(),
                index,
                reason: "datalink record shorter than 44 bytes".into(),
            });
        }
        links.push(parsed);
    }
    links
}

/// Parses the VAR section; returns the tags and, for each VAR record index,
/// the tag's position in the returned list (`None` when the record was
/// skipped), so references by VAR index keep pointing at the same tag.
pub(crate) fn parse_tags(
    records: &[Option<&[u8]>],
    links: &[Option<DataLink>],
    scales: &[Option<ScaleRecord>],
    skipped: &mut Vec<SkippedRecord>,
) -> (Vec<Tag>, Vec<Option<usize>>) {
    let mut tags = Vec::new();
    let mut by_var = vec![None; records.len()];
    for (var_index, record) in records.iter().enumerate() {
        let Some(vr) = record else { continue };
        let Some(name_len) = read_u16(vr, 2) else {
            skipped.push(SkippedRecord {
                section: "VAR".into(),
                index: var_index,
                reason: "name length past the end of the record".into(),
            });
            continue;
        };
        let name_end = match 4usize.checked_add(usize::from(name_len) * 2) {
            Some(end) => end,
            None => {
                skipped.push(SkippedRecord {
                    section: "VAR".into(),
                    index: var_index,
                    reason: "name length overflows".into(),
                });
                continue;
            }
        };
        let Some(name_bytes) = vr.get(4..name_end) else {
            skipped.push(SkippedRecord {
                section: "VAR".into(),
                index: var_index,
                reason: "variable name past the end of the record".into(),
            });
            continue;
        };
        let name = read_utf16le(name_bytes);
        let m = align4(name_end);
        let Some(ref_count) = read_u16(vr, m) else {
            skipped.push(SkippedRecord {
                section: "VAR".into(),
                index: var_index,
                reason: "reference count past the end of the record".into(),
            });
            continue;
        };
        let refs_end = m
            .checked_add(4)
            .and_then(|v| v.checked_add(usize::from(ref_count) * 8));
        if refs_end.is_none_or(|end| end > vr.len()) {
            skipped.push(SkippedRecord {
                section: "VAR".into(),
                index: var_index,
                reason: "reference table past the end of the record".into(),
            });
            continue;
        }
        let mut dl_index: Option<u16> = None;
        let mut linscale: Option<LinearScale> = None;
        let mut area_pointers = Vec::new();
        for r in 0..usize::from(ref_count) {
            let at = m + 4 + r * 8;
            let (Some(sec_id), Some(idx)) = (read_u16(vr, at), read_u16(vr, at + 2)) else {
                break;
            };
            match sec_id {
                0x35 => dl_index = Some(idx),
                0x32 => area_pointers.push(idx),
                0x0f => {
                    if let Some(Some(ls)) = scales.get(usize::from(idx)) {
                        if ls.sec_id == 0x35 {
                            dl_index = Some(ls.dl_index);
                        }
                        linscale = Some(ls.scale.clone());
                    }
                }
                _ => {}
            }
        }
        let link = dl_index
            .and_then(|i| links.get(usize::from(i)))
            .and_then(|entry| entry.as_ref());
        let tag = if let Some(dl) = link {
            Tag {
                index: var_index,
                name,
                address: TagAddress::Plc(dl.address.clone()),
                data_type: TagType::Plc(dl.data_type.clone()),
                scaling: linscale,
                cycle_ms: dl.cycle_ms,
                connection: Some(dl.connection),
                datalink: dl_index.map(usize::from),
                area_pointers,
                auth_level: None,
            }
        } else {
            let vt = if vr.len() >= m + 16 && vr.len() >= 12 {
                read_u16(vr, vr.len() - 12).unwrap_or(0)
            } else {
                0
            };
            Tag {
                index: var_index,
                name,
                address: TagAddress::Internal,
                data_type: TagType::Internal(InternalType::from_vt(vt)),
                scaling: None,
                cycle_ms: 0,
                connection: None,
                datalink: None,
                area_pointers,
                auth_level: None,
            }
        };
        by_var[var_index] = Some(tags.len());
        tags.push(tag);
    }
    (tags, by_var)
}
