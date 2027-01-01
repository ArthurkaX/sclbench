//! OB event attributes (`CyclicTime`, `PhaseOffset`, `PriorityNumber`) read from
//! the linked event object in OMSSTORE class `00000003/0`.
//!
//! Each OB metadata object in `00000A32/0` carries a 7-byte `0xA4` link
//! (`[0xA4, tag_hi, tag_lo, id0, id1, id2, id3]`) pointing to its event object
//! in class `00000003/0`. File names inside `00000003/0` vary per card, so
//! resolution is always by the 4-byte object id from the typed link.

use crate::block::{BlockKind, MetadataBlock};
use crate::oms::{AttributeValue, OmsFile, OmsObject};
use std::collections::BTreeMap;

/// OMSSTORE class folder holding OB event objects (shared with tag tables).
pub const OB_EVENT_CLASS_FOLDER: &str = "00000003";

/// `0xA4` link tag from a cyclic interrupt OB (`OB30`–`OB38`, etc.) to its event object.
pub const CYCLIC_INTERRUPT_LINK_TAG: u16 = 0x8F67;

/// `0xA4` link tag for MC-Servo / MC-PostServo (`OB91`, `OB95`).
/// Openness exposes different timing attributes for these, so nothing is written.
pub const MC_LINK_TAG: u16 = 0xBB22;

/// Cycle time in nanoseconds (`VarInt`).
pub const ATTR_CYCLE_NS: u16 = 0x8F60;
/// Phase offset (`VarInt`, assumed nanoseconds).
pub const ATTR_PHASE_NS: u16 = 0x8F61;
/// Execution priority (`Fixed`, `type_code = 0x0A`, 1 byte).
pub const ATTR_PRIORITY: u16 = 0x8F71;

/// Timing and priority values extracted for a single OB.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObAttributes {
    pub cycle_us: Option<u64>,
    pub phase_us: Option<u64>,
    pub priority: Option<u8>,
    pub notes: Vec<String>,
}

impl ObAttributes {
    pub fn has_values(&self) -> bool {
        self.cycle_us.is_some() || self.phase_us.is_some() || self.priority.is_some()
    }

    pub fn format_row(&self, order_name: &str) -> Option<String> {
        if !self.has_values() {
            return None;
        }
        let cycle = self
            .cycle_us
            .map_or_else(|| "-".to_owned(), |v| v.to_string());
        let phase = self
            .phase_us
            .map_or_else(|| "-".to_owned(), |v| v.to_string());
        let prio = self
            .priority
            .map_or_else(|| "-".to_owned(), |v| v.to_string());
        Some(format!("{order_name}\t{cycle}\t{phase}\t{prio}"))
    }
}

/// Parses a `0xA4` link record into `(tag, target_id)`.
pub fn parse_link(link: &[u8; 7]) -> Option<(u16, [u8; 4])> {
    if link[0] != 0xA4 {
        return None;
    }
    let tag = u16::from_be_bytes([link[1], link[2]]);
    let id = [link[3], link[4], link[5], link[6]];
    Some((tag, id))
}

/// Collects event objects carrying cycle, phase, or priority attributes from `00000003/0` files.
/// Unparseable files are skipped cleanly so callers never fail on unrelated class `00000003` data.
pub fn parse_event_objects(files: &[Vec<u8>]) -> BTreeMap<[u8; 4], OmsObject> {
    let mut map = BTreeMap::new();
    for bytes in files {
        let Ok(file) = OmsFile::parse(bytes) else {
            continue;
        };
        for object in file.objects {
            let has_event_attr = object
                .attributes
                .iter()
                .any(|attr| matches!(attr.id, ATTR_CYCLE_NS | ATTR_PHASE_NS | ATTR_PRIORITY));
            if has_event_attr {
                map.insert(object.id, object);
            }
        }
    }
    map
}

fn read_varint(obj: &OmsObject, attr_id: u16) -> Option<u64> {
    match obj.attribute(attr_id).map(|a| &a.value) {
        Some(AttributeValue::VarInt(v)) => Some(*v),
        _ => None,
    }
}

fn read_priority(obj: &OmsObject) -> Option<u8> {
    match obj.attribute(ATTR_PRIORITY).map(|a| &a.value) {
        Some(AttributeValue::Fixed {
            type_code: 0x0A,
            bytes,
        }) if bytes.len() == 1 => Some(bytes[0]),
        _ => None,
    }
}

/// Reads OB attributes by following the OB's typed `0xA4` link into `event_objects`.
/// Returns `None` when the block is not an OB, has no usable event link/object,
/// is an MC-* OB (`0xBB22`), or yields neither values nor notes.
pub fn read_ob_attributes(
    meta: &MetadataBlock,
    event_objects: &BTreeMap<[u8; 4], OmsObject>,
) -> Option<ObAttributes> {
    if meta.kind != BlockKind::Ob {
        return None;
    }
    let parsed_links: Vec<(u16, [u8; 4])> = meta.links.iter().filter_map(parse_link).collect();
    if parsed_links.is_empty() {
        return None;
    }
    if parsed_links.iter().any(|(tag, _)| *tag == MC_LINK_TAG) {
        return None;
    }

    let (tag, event) = parsed_links
        .iter()
        .find(|(tag, id)| *tag == CYCLIC_INTERRUPT_LINK_TAG && event_objects.contains_key(id))
        .or_else(|| {
            parsed_links
                .iter()
                .find(|(_, id)| event_objects.contains_key(id))
        })
        .map(|(tag, id)| (*tag, &event_objects[id]))?;

    let mut out = ObAttributes::default();

    if tag == CYCLIC_INTERRUPT_LINK_TAG {
        if let Some(cycle_ns) = read_varint(event, ATTR_CYCLE_NS)
            && cycle_ns > 0
        {
            if !cycle_ns.is_multiple_of(1000) {
                out.notes.push(format!(
                    "OB{} cycle time {cycle_ns} ns is not divisible by 1000; left out of tia-ob-attributes.txt",
                    meta.number
                ));
            } else {
                out.cycle_us = Some(cycle_ns / 1000);
            }
        }
        if let Some(phase_ns) = read_varint(event, ATTR_PHASE_NS) {
            if !phase_ns.is_multiple_of(1000) {
                out.notes.push(format!(
                    "OB{} phase offset {phase_ns} ns is not divisible by 1000; left out of tia-ob-attributes.txt",
                    meta.number
                ));
            } else {
                out.phase_us = Some(phase_ns / 1000);
                if phase_ns != 0 {
                    out.notes.push(format!(
                        "OB{} phase offset unit is assumed to be nanoseconds (only 0 was seen on real cards); check PhaseOffset in TIA Portal",
                        meta.number
                    ));
                }
            }
        }
    }

    // PriorityNumber is read-only on OB1 and OB80 in TIA Portal Openness.
    if meta.number != 1 && meta.number != 80 {
        out.priority = read_priority(event);
    }

    (out.has_values() || !out.notes.is_empty()).then_some(out)
}

/// Formats `tia-ob-attributes.txt` from `(order_name, attrs)` pairs.
/// Returns `None` when no row has any attribute value to write.
pub fn format_ob_attributes_table(rows: &[(String, ObAttributes)]) -> Option<String> {
    let mut lines = Vec::new();
    for (name, attrs) in rows {
        if let Some(line) = attrs.format_row(name) {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(format!("{}\n", lines.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::Language;
    use crate::oms::Attribute;

    fn ob_meta(number: u32, link_tag: u16, target_id: [u8; 4]) -> MetadataBlock {
        let tag = link_tag.to_be_bytes();
        MetadataBlock {
            id: [0x8A, 0x32, 0x00, number as u8],
            kind: BlockKind::Ob,
            header_flags: 0x28,
            name: format!("OB_{number}"),
            number,
            language: Language::LadClassic,
            attributes: Vec::new(),
            links: vec![[
                0xA4,
                tag[0],
                tag[1],
                target_id[0],
                target_id[1],
                target_id[2],
                target_id[3],
            ]],
            sub_objects: Vec::new(),
        }
    }

    fn event_obj(
        id: [u8; 4],
        cycle_ns: Option<u64>,
        phase_ns: Option<u64>,
        prio: Option<u8>,
    ) -> OmsObject {
        let mut attributes = Vec::new();
        if let Some(v) = cycle_ns {
            attributes.push(Attribute {
                id: ATTR_CYCLE_NS,
                flags: 0,
                value: AttributeValue::VarInt(v),
            });
        }
        if let Some(v) = phase_ns {
            attributes.push(Attribute {
                id: ATTR_PHASE_NS,
                flags: 0,
                value: AttributeValue::VarInt(v),
            });
        }
        if let Some(v) = prio {
            attributes.push(Attribute {
                id: ATTR_PRIORITY,
                flags: 0,
                value: AttributeValue::Fixed {
                    type_code: 0x0A,
                    bytes: vec![v],
                },
            });
        }
        OmsObject {
            id,
            flags: 0x20,
            attributes,
            links: Vec::new(),
            sub_objects: Vec::new(),
        }
    }

    #[test]
    fn cyclic_interrupt_converts_ns_to_us_and_warns_on_nonzero_phase() {
        let id = [0x8C, 0x01, 0x00, 0x1E];
        let mut events = BTreeMap::new();
        events.insert(
            id,
            event_obj(id, Some(25_000_000), Some(5_000_000), Some(15)),
        );

        let attrs = read_ob_attributes(&ob_meta(30, CYCLIC_INTERRUPT_LINK_TAG, id), &events)
            .expect("cyclic OB attributes");
        assert_eq!(attrs.cycle_us, Some(25_000));
        assert_eq!(attrs.phase_us, Some(5_000));
        assert_eq!(attrs.priority, Some(15));
        assert_eq!(attrs.notes.len(), 1);
        assert!(attrs.notes[0].contains("assumed to be nanoseconds"));
        assert_eq!(
            attrs.format_row("Cyc").as_deref(),
            Some("Cyc\t25000\t5000\t15")
        );
    }

    #[test]
    fn non_divisible_cycle_or_phase_is_not_rounded_and_gets_note() {
        let id = [0x8C, 0x01, 0x00, 0x1E];
        let mut events = BTreeMap::new();
        events.insert(id, event_obj(id, Some(25_500), Some(1_250), Some(13)));

        let attrs = read_ob_attributes(&ob_meta(30, CYCLIC_INTERRUPT_LINK_TAG, id), &events)
            .expect("attributes with notes");
        assert_eq!(attrs.cycle_us, None);
        assert_eq!(attrs.phase_us, None);
        assert_eq!(attrs.priority, Some(13));
        assert_eq!(attrs.notes.len(), 2);
        assert!(attrs.notes[0].contains("25500 ns"));
        assert!(attrs.notes[1].contains("1250 ns"));
        assert_eq!(attrs.format_row("Cyc").as_deref(), Some("Cyc\t-\t-\t13"));
    }

    #[test]
    fn mc_ob_and_ob1_ob80_and_missing_links_write_nothing() {
        let id = [0x8C, 0x81, 0x00, 0x5B];
        let mut events = BTreeMap::new();
        events.insert(id, event_obj(id, Some(4_000_000), Some(0), Some(26)));

        assert_eq!(
            read_ob_attributes(&ob_meta(91, MC_LINK_TAG, id), &events),
            None
        );
        assert_eq!(read_ob_attributes(&ob_meta(1, 0x900A, id), &events), None);
        assert_eq!(read_ob_attributes(&ob_meta(80, 0x902A, id), &events), None);
        assert_eq!(
            read_ob_attributes(
                &ob_meta(30, CYCLIC_INTERRUPT_LINK_TAG, [0, 0, 0, 9]),
                &events
            ),
            None
        );
    }

    #[test]
    fn non_cyclic_ob_keeps_priority_only_without_cycle_or_phase() {
        let id = [0x00, 0x00, 0x00, 0x67];
        let mut events = BTreeMap::new();
        events.insert(id, event_obj(id, Some(100_000_000), Some(0), Some(5)));

        let attrs = read_ob_attributes(&ob_meta(82, 0x8F6A, id), &events).expect("OB82 prio");
        assert_eq!(attrs.cycle_us, None);
        assert_eq!(attrs.phase_us, None);
        assert_eq!(attrs.priority, Some(5));
        assert!(attrs.notes.is_empty());
        assert_eq!(attrs.format_row("Diag").as_deref(), Some("Diag\t-\t-\t5"));
    }

    #[test]
    fn format_table_returns_none_when_empty() {
        assert_eq!(format_ob_attributes_table(&[]), None);
        assert_eq!(
            format_ob_attributes_table(&[("Cyc".to_owned(), ObAttributes::default())]),
            None
        );
        let rows = vec![(
            "Cyc".to_owned(),
            ObAttributes {
                cycle_us: Some(100_000),
                phase_us: Some(0),
                priority: Some(13),
                notes: Vec::new(),
            },
        )];
        assert_eq!(
            format_ob_attributes_table(&rows).as_deref(),
            Some("Cyc\t100000\t0\t13\n")
        );
    }
}
