//! System area pointers from `PLC_LIFE`, `PLC_JOB` and 48-byte `DATALINK`
//! records. `PLC_LIFE` names the coordination pointer and refers to
//! `DATALINK[i]`; `PLC_JOB` refers to an already parsed `DATALINK_READWR[i]`;
//! any other valid 48-byte `DATALINK` record with a DB address is kept. No
//! type names are invented: only the record's own name and its address.

use crate::address::{Address, Area};
use crate::container::Container;
use crate::tags::{DataLink, parse_datalink};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemAreaPointer {
    pub source: String,
    pub record_index: usize,
    pub name: Option<String>,
    pub address: Address,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

struct RecordRefs {
    name: Option<String>,
    refs: Vec<(u16, u16)>,
}

/// The record's name (when `u0 == 3`) and its reference table.
fn name_and_refs(rec: &[u8]) -> Option<RecordRefs> {
    if rec.len() < 8 {
        return None;
    }
    let u0 = read_u16(rec, 0)?;
    let u1 = read_u16(rec, 2)?;
    let (name, hdr) = if u0 == 3 {
        let end = 4usize.checked_add(usize::from(u1).checked_mul(2)?)?;
        let bytes = rec.get(4..end)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        let name = String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_owned();
        (Some(name), align4(end))
    } else {
        (None, 4)
    };
    let count = usize::from(read_u16(rec, hdr)?);
    let refs_end = hdr.checked_add(4)?.checked_add(count.checked_mul(8)?)?;
    if refs_end > rec.len() {
        return None;
    }
    let mut refs = Vec::with_capacity(count);
    for i in 0..count {
        let at = hdr + 4 + i * 8;
        refs.push((read_u16(rec, at)?, read_u16(rec, at + 2)?));
    }
    Some(RecordRefs { name, refs })
}

fn is_section(container: &Container<'_>, sid: u16, name: &str, id: u16) -> bool {
    container.name_of(sid) == Some(name) || sid == id
}

fn db_address(link: &DataLink) -> Option<Address> {
    match &link.address.area {
        Area::DataBlock(db) if *db > 0 && link.address.elements >= 1 => Some(link.address.clone()),
        _ => None,
    }
}

pub(crate) fn parse_system_areas(
    container: &Container<'_>,
    links: &[Option<DataLink>],
) -> Vec<SystemAreaPointer> {
    let mut out = Vec::new();
    let mut referenced_datalinks = Vec::new();
    for (index, rec) in container.records("PLC_LIFE").iter().enumerate() {
        let Some(rec) = rec else { continue };
        let Some(record) = name_and_refs(rec) else {
            continue;
        };
        for &(sid, target) in &record.refs {
            if !is_section(container, sid, "DATALINK", 0x0009) {
                continue;
            }
            let target_index = usize::from(target);
            let Some(target_rec) = container.record("DATALINK", target_index) else {
                continue;
            };
            if target_rec.len() != 48 {
                continue;
            }
            let Some(link) = parse_datalink(target_rec) else {
                continue;
            };
            let Some(address) = db_address(&link) else {
                continue;
            };
            referenced_datalinks.push(target_index);
            out.push(SystemAreaPointer {
                source: "PLC_LIFE".into(),
                record_index: index,
                name: record.name.clone(),
                address,
            });
        }
    }
    for (index, rec) in container.records("PLC_JOB").iter().enumerate() {
        let Some(rec) = rec else { continue };
        let Some(record) = name_and_refs(rec) else {
            continue;
        };
        for &(sid, target) in &record.refs {
            if !is_section(container, sid, "DATALINK_READWR", 0x35) {
                continue;
            }
            let Some(Some(link)) = links.get(usize::from(target)) else {
                continue;
            };
            out.push(SystemAreaPointer {
                source: "PLC_JOB".into(),
                record_index: index,
                name: None,
                address: link.address.clone(),
            });
        }
    }
    for (index, rec) in container.records("DATALINK").iter().enumerate() {
        if referenced_datalinks.contains(&index) {
            continue;
        }
        let Some(rec) = rec else { continue };
        if rec.len() != 48 {
            continue;
        }
        let Some(link) = parse_datalink(rec) else {
            continue;
        };
        let Some(address) = db_address(&link) else {
            continue;
        };
        out.push(SystemAreaPointer {
            source: "DATALINK".into(),
            record_index: index,
            name: None,
            address,
        });
    }
    out
}
