//! Alarms: the message-to-event table of MSG_NUMHANDLER, the event records
//! of MSG_NUMEVENT (text id and alarm number), the AREAPTR records that map
//! message numbers to bits of a variable's datalink, and the STRINGSTORE
//! texts with their LCIDs. The trigger address takes its area from the
//! datalink (DB, M, I, ...), never a fixed DB.

use crate::address::{Address, Area};
use crate::container::Container;
use crate::record::SkippedRecord;
use crate::strings::{StringStore, read_utf16le};
use crate::tags::{DataLink, Tag};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AreaPointerKind {
    Trigger,
    Acknowledge,
    Led,
    Unknown(u16),
}

impl AreaPointerKind {
    /// Role codes of the reference attributes: 0x4e trigger, 0x4f
    /// acknowledge. LED assignments are identified by a reference to the
    /// section named VAR (the tag, resolved by section name) with attr 0,
    /// not by a code and not by the first body u16; every other code is
    /// `Unknown`.
    pub fn from_code(code: u16) -> Self {
        match code {
            0x004e => Self::Trigger,
            0x004f => Self::Acknowledge,
            other => Self::Unknown(other),
        }
    }
}

impl fmt::Display for AreaPointerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Trigger => write!(f, "Trigger"),
            Self::Acknowledge => write!(f, "Ack"),
            Self::Led => write!(f, "LED"),
            Self::Unknown(code) => write!(f, "Unknown(0x{code:04x})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaPointer {
    pub index: usize,
    pub name: String,
    pub kind: AreaPointerKind,
    /// The tag this pointer belongs to: from the VAR reference to the area
    /// pointer, or from the area pointer's own SEC_ID 0x01 reference (LED
    /// assignment).
    pub tag: Option<usize>,
    pub bits: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmText {
    pub lcid: u16,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alarm {
    /// The message number of MSG_NUMHANDLER.
    pub message_number: u16,
    /// The alarm number of the message's event record.
    pub number: u16,
    pub trigger: Option<Address>,
    pub acknowledge: Option<Address>,
    pub texts: Vec<AlarmText>,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn parse_alarms(
    container: &Container<'_>,
    events: &[Option<&[u8]>],
    handlers: &[Option<&[u8]>],
    area_ptr_records: &[Option<&[u8]>],
    links: &[Option<DataLink>],
    tags: &[Tag],
    by_var: &[Option<usize>],
    strings: Option<&StringStore<'_>>,
    skipped: &mut Vec<SkippedRecord>,
) -> (Vec<Alarm>, Vec<AreaPointer>) {
    let mut area_pointers = Vec::new();
    let mut triggers: BTreeMap<u16, Address> = BTreeMap::new();
    let mut acknowledges: BTreeMap<u16, Address> = BTreeMap::new();
    let mut ap_to_tag: BTreeMap<usize, usize> = BTreeMap::new();
    for (tag_index, tag) in tags.iter().enumerate() {
        for &ap in &tag.area_pointers {
            ap_to_tag.insert(usize::from(ap), tag_index);
        }
    }
    for (ai, record) in area_ptr_records.iter().enumerate() {
        let Some(ar) = record else { continue };
        let Some(parsed) = parse_area_pointer(ai, ar, container, skipped) else {
            continue;
        };
        let (name, kind, refs, body, pair_count) = parsed;
        let tag = ap_to_tag.get(&ai).copied().or_else(|| {
            refs.iter()
                .find(|(sec_id, _, attr)| container.name_of(*sec_id) == Some("VAR") && *attr == 0)
                .and_then(|(_, idx, _)| by_var.get(usize::from(*idx)).copied().flatten())
        });
        if matches!(
            kind,
            AreaPointerKind::Trigger | AreaPointerKind::Acknowledge
        ) {
            let dl = tag
                .and_then(|ti| tags.get(ti))
                .and_then(|t| t.datalink)
                .and_then(|di| links.get(di))
                .and_then(|entry| entry.as_ref());
            if let Some(dl) = dl {
                for pair in 0..usize::from(pair_count) {
                    let at = body + 12 + pair * 4;
                    let (Some(message), Some(bit_index)) = (read_u16(ar, at), read_u16(ar, at + 2))
                    else {
                        break;
                    };
                    let Some(address) = bit_address(&dl.address.area, dl.address.byte, bit_index)
                    else {
                        continue;
                    };
                    match kind {
                        AreaPointerKind::Trigger => {
                            triggers.insert(message, address);
                        }
                        AreaPointerKind::Acknowledge => {
                            acknowledges.insert(message, address);
                        }
                        AreaPointerKind::Led | AreaPointerKind::Unknown(_) => {}
                    }
                }
            }
        }
        area_pointers.push(AreaPointer {
            index: ai,
            name,
            kind,
            tag,
            bits: pair_count,
        });
    }

    let Some(strings) = strings else {
        return (Vec::new(), area_pointers);
    };
    if events.is_empty() || handlers.is_empty() {
        return (Vec::new(), area_pointers);
    }
    let Some(handler_map) = parse_handler(handlers, skipped) else {
        return (Vec::new(), area_pointers);
    };
    let mut alarms = Vec::new();
    for (message_number, event_index) in handler_map {
        let event_index_usize = usize::from(event_index);
        let Some(record) = events.get(event_index_usize) else {
            skipped.push(SkippedRecord {
                section: "MSG_NUMEVENT".into(),
                index: event_index_usize,
                reason: "message event index past the end of the section".into(),
            });
            continue;
        };
        let Some(ev) = record else { continue };
        let Some((text_id, number)) = parse_event(ev) else {
            skipped.push(SkippedRecord {
                section: "MSG_NUMEVENT".into(),
                index: event_index_usize,
                reason: "event record shorter than its header and fields".into(),
            });
            continue;
        };
        let texts = strings
            .languages()
            .iter()
            .zip(strings.read_all(text_id))
            .map(|(&lcid, text)| AlarmText { lcid, text })
            .collect();
        alarms.push(Alarm {
            message_number,
            number,
            trigger: triggers.get(&message_number).cloned(),
            acknowledge: acknowledges.get(&message_number).cloned(),
            texts,
        });
    }
    (alarms, area_pointers)
}

type AreaPointerRef = (u16, u16, u32);

fn parse_area_pointer(
    index: usize,
    ar: &[u8],
    container: &Container<'_>,
    skipped: &mut Vec<SkippedRecord>,
) -> Option<(String, AreaPointerKind, Vec<AreaPointerRef>, usize, u16)> {
    let skip = |skipped: &mut Vec<SkippedRecord>, reason: &str| {
        skipped.push(SkippedRecord {
            section: "AREAPTR".into(),
            index,
            reason: reason.into(),
        });
    };
    let Some(name_len) = read_u16(ar, 2) else {
        skip(
            skipped,
            "area pointer name length past the end of the record",
        );
        return None;
    };
    let Some(name_end) = usize::from(name_len)
        .checked_mul(2)
        .and_then(|bytes| bytes.checked_add(4))
    else {
        skip(skipped, "area pointer name length overflows");
        return None;
    };
    if name_end > ar.len() {
        skip(skipped, "area pointer name past the end of the record");
        return None;
    }
    let name = read_utf16le(&ar[4..name_end]);
    let off = align4(name_end);
    let (Some(ref_count), Some(ref_flags)) = (read_u16(ar, off), read_u16(ar, off + 2)) else {
        skip(
            skipped,
            "area pointer reference header past the end of the record",
        );
        return None;
    };
    let Some(refs_at) = off.checked_add(4) else {
        skip(skipped, "area pointer reference offset overflows");
        return None;
    };
    let Some(refs_end) = usize::from(ref_count)
        .checked_mul(8)
        .and_then(|bytes| refs_at.checked_add(bytes))
    else {
        skip(skipped, "area pointer reference table overflows");
        return None;
    };
    if refs_end > ar.len() {
        skip(
            skipped,
            "area pointer reference table past the end of the record",
        );
        return None;
    }
    let mut refs = Vec::with_capacity(usize::from(ref_count));
    for r in 0..usize::from(ref_count) {
        let at = refs_at + r * 8;
        let (Some(sec_id), Some(idx), Some(attr)) =
            (read_u16(ar, at), read_u16(ar, at + 2), read_u32(ar, at + 4))
        else {
            skip(skipped, "area pointer reference past the end of the record");
            return None;
        };
        refs.push((sec_id, idx, attr));
    }
    let Some(body) = refs_end.checked_add(if ref_flags & 4 != 0 { 4 } else { 0 }) else {
        skip(skipped, "area pointer body offset overflows");
        return None;
    };
    if body > ar.len() {
        skip(skipped, "area pointer body past the end of the record");
        return None;
    }
    let kind = refs
        .iter()
        .find_map(|(sec_id, _, attr)| {
            if container.name_of(*sec_id) == Some("VAR") && *attr == 0 {
                return Some(AreaPointerKind::Led);
            }
            let low = (attr & 0xffff) as u16;
            matches!(low, 0x004e | 0x004f).then(|| AreaPointerKind::from_code(low))
        })
        .unwrap_or_else(|| {
            refs.first()
                .map_or(AreaPointerKind::Unknown(0), |(_, _, attr)| {
                    AreaPointerKind::from_code((attr & 0xffff) as u16)
                })
        });
    let pair_count = if matches!(
        kind,
        AreaPointerKind::Trigger | AreaPointerKind::Acknowledge
    ) {
        let Some(count) = read_u16(ar, body + 4) else {
            skip(
                skipped,
                "area pointer pair count past the end of the record",
            );
            return None;
        };
        let pairs_end = body.checked_add(12).and_then(|start| {
            usize::from(count)
                .checked_mul(4)
                .and_then(|bytes| start.checked_add(bytes))
        });
        if pairs_end.is_none_or(|end| end > ar.len()) {
            skip(skipped, "area pointer bit table past the end of the record");
            return None;
        }
        count
    } else {
        read_u16(ar, body + 4).unwrap_or(0)
    };
    Some((name, kind, refs, body, pair_count))
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

fn parse_handler(
    handlers: &[Option<&[u8]>],
    skipped: &mut Vec<SkippedRecord>,
) -> Option<BTreeMap<u16, u16>> {
    let first = handlers.first()?;
    let nh = first.as_ref()?;
    let parsed = (|| {
        let flags = read_u16(nh, 6)?;
        let pos = 0x2cusize + if flags & 4 != 0 { 4 } else { 0 };
        let count = usize::from(read_u16(nh, pos)?);
        let messages_at = pos + 2;
        let events_at = messages_at + count * 2;
        let end = events_at + count * 2;
        if end > nh.len() {
            return None;
        }
        let mut map = BTreeMap::new();
        for i in 0..count {
            let message = read_u16(nh, messages_at + i * 2)?;
            let event = read_u16(nh, events_at + i * 2)?;
            map.insert(message, event);
        }
        Some(map)
    })();
    if parsed.is_none() {
        skipped.push(SkippedRecord {
            section: "MSG_NUMHANDLER".into(),
            index: 0,
            reason: "handler message table past the end of the record".into(),
        });
    }
    parsed
}

fn parse_event(ev: &[u8]) -> Option<(u32, u16)> {
    let flags = read_u16(ev, 6)?;
    let pos = 8usize + if flags & 4 != 0 { 4 } else { 0 };
    let text_id = read_u32(ev, pos)?;
    let number_class = read_u32(ev, pos + 8)?;
    Some((text_id, (number_class & 0xffff) as u16))
}

/// Bit `bit_index` of the word array starting at `base_byte`: 16-bit words
/// of two bytes, bits 0..7 in the second byte (the word's low byte) and
/// 8..15 in the first (the high byte), as the reference parser has it.
fn bit_address(area: &Area, base_byte: u16, bit_index: u16) -> Option<Address> {
    let word = u32::from(bit_index) / 16;
    let in_word = bit_index % 16;
    let byte = u32::from(base_byte) + word * 2 + if in_word < 8 { 1 } else { 0 };
    let byte = u16::try_from(byte).ok()?;
    Some(Address {
        area: area.clone(),
        byte,
        bit: in_word % 8,
        width_bits: 1,
        elements: 1,
        sub_type: 0x07,
    })
}
