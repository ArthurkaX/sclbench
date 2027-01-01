//! Motion technology object parameter extraction from card XML (`BlockInterface`
//! `Values` part) resolved through the card's own `TO_Struct_*` UDT definitions.
//!
//! Only `TO_PositioningAxis` 4.0 and `TO_SynchronousAxis` 4.0 are supported.
//! Telegram address pointers are skipped silently (hardware bindings). Drive and
//! encoder parameters are recorded as notes instead of rows.

use crate::tech_objects::TechObject;
use std::collections::BTreeMap;

/// One validated parameter row for `tia-tech-parameters.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechParamRow {
    pub object: String,
    pub name: String,
    pub param_type: String,
    pub value: String,
}

/// Rows to write to `tia-tech-parameters.txt` and notes for `tia-notes.txt`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TechParamResult {
    pub rows: Vec<TechParamRow>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
struct ToMemberDef {
    name: String,
    rid: u32,
}

#[derive(Debug, Clone)]
struct ToStructDef {
    members: BTreeMap<u32, ToMemberDef>,
}

/// Index of `TO_Struct_*` UDT member tables loaded from the card's `BlockInterface` XML.
#[derive(Debug, Default, Clone)]
pub struct ToStructIndex {
    by_rid: BTreeMap<u32, ToStructDef>,
    by_name: BTreeMap<String, u32>,
}

impl ToStructIndex {
    /// Collects all `TO_Struct_*` `DataTypeSource` definitions from `BlockInterface` XML documents.
    pub fn from_xml_docs<'a>(docs: impl IntoIterator<Item = &'a [u8]>) -> Self {
        let mut index = Self::default();
        for bytes in docs {
            index.add_xml_doc(bytes);
        }
        index
    }

    fn add_xml_doc(&mut self, bytes: &[u8]) {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let Ok(doc) = roxmltree::Document::parse(text) else {
            return;
        };
        let Some(part) = doc.descendants().find(|n| {
            n.is_element()
                && n.tag_name().name() == "Part"
                && n.attribute("Kind") == Some("DataTypeSource")
        }) else {
            return;
        };
        let Some(ve) = part.attribute("VersionElement") else {
            return;
        };
        let name = ve
            .split('/')
            .next()
            .unwrap_or("")
            .strip_prefix("_BIVE:")
            .unwrap_or("")
            .trim();
        if !name.starts_with("TO_Struct_") {
            return;
        }
        let Some(block_rid) = part.attribute("BlockRID").and_then(parse_hex_u32) else {
            return;
        };
        let Some(root) = part
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "Root")
        else {
            return;
        };
        let mut members = BTreeMap::new();
        for m in root
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "Member")
        {
            let (Some(id), Some(mname), Some(rid)) = (
                m.attribute("ID").and_then(|s| s.parse::<u32>().ok()),
                m.attribute("Name").map(str::trim).filter(|s| !s.is_empty()),
                m.attribute("RID").and_then(parse_hex_u32),
            ) else {
                continue;
            };
            members.insert(
                id,
                ToMemberDef {
                    name: mname.to_owned(),
                    rid,
                },
            );
        }
        self.by_name.insert(name.to_owned(), block_rid);
        self.by_rid.insert(block_rid, ToStructDef { members });
    }

    pub fn is_empty(&self) -> bool {
        self.by_rid.is_empty()
    }
}

fn parse_hex_u32(s: &str) -> Option<u32> {
    let hex = s
        .trim()
        .strip_prefix("0x")
        .or_else(|| s.trim().strip_prefix("0X"))?;
    u32::from_str_radix(hex, 16).ok()
}

fn primitive_type_name(rid: u32) -> Option<&'static str> {
    match rid {
        0x0200_0001 => Some("Bool"),
        0x0200_0007 => Some("UInt"),
        0x0200_0030 => Some("LReal"),
        0x0200_0036 => Some("UDInt"),
        _ => None,
    }
}

fn to_axis_root(id: u32) -> Option<(&'static str, &'static str)> {
    match id {
        54 => Some(("Actor", "TO_Struct_Actor")),
        56 => Some(("LoadGear", "TO_Struct_LoadGear")),
        57 => Some(("DynamicLimits", "TO_Struct_DynamicLimits")),
        58 => Some(("DynamicDefaults", "TO_Struct_DynamicDefaults")),
        71 => Some(("VirtualAxis", "TO_Struct_VirtualAxis")),
        _ => None,
    }
}

fn to_pos_axis_root(id: u32) -> Option<(&'static str, &'static str)> {
    match id {
        56 => Some(("Clamping", "TO_Struct_Clamping")),
        57 => Some(("Sensor", "TO_Struct_Sensor")),
        60 => Some(("Mechanics", "TO_Struct_Mechanics")),
        61 => Some(("Modulo", "TO_Struct_Modulo")),
        64 => Some(("Homing", "TO_Struct_Homing")),
        65 => Some(("PositionControl", "TO_Struct_PositionControl")),
        67 => Some(("FollowingError", "TO_Struct_FollowingError")),
        68 => Some(("PositioningMonitoring", "TO_Struct_PositioningMonitoring")),
        69 => Some(("StandstillSignal", "TO_Struct_StandstillSignal")),
        _ => None,
    }
}

fn split_segment(seg: &str) -> Option<(u32, &str)> {
    if let Some(bracket) = seg.find('[') {
        let id = seg[..bracket].parse::<u32>().ok()?;
        let suffix = &seg[bracket..];
        if !suffix.ends_with(']') {
            return None;
        }
        Some((id, suffix))
    } else {
        Some((seg.parse::<u32>().ok()?, ""))
    }
}

fn is_telegram_address_path(param: &str) -> bool {
    param.starts_with("Actor.Interface.AddressIn.")
        || param.starts_with("Actor.Interface.AddressOut.")
        || (param.starts_with("Sensor[")
            && (param.contains("].Interface.AddressIn.")
                || param.contains("].Interface.AddressOut.")))
}

fn is_drive_or_encoder_param(param: &str) -> bool {
    if param == "Actor.DataAdaption" || param.starts_with("Actor.DriveParameter.") {
        return true;
    }
    if let Some(rest) = param.strip_prefix("Sensor[")
        && let Some((_, tail)) = rest.split_once("].")
    {
        return tail == "Type" || tail == "MountingMode" || tail.starts_with("Parameter.");
    }
    false
}

fn is_supported_axis(obj: &TechObject) -> bool {
    let ver_ok = obj.version == "4.0" || obj.version == "4.0.0";
    ver_ok && (obj.obj_type == "TO_PositioningAxis" || obj.obj_type == "TO_SynchronousAxis")
}

fn resolve_value_path(
    obj: &TechObject,
    raw_path: &str,
    index: &ToStructIndex,
) -> Result<(String, Option<u32>), String> {
    let segs: Vec<&str> = raw_path.split(':').collect();
    let mut pos = 0usize;
    if obj.obj_type == "TO_SynchronousAxis" {
        let Some((49, "")) = segs.first().copied().and_then(split_segment) else {
            return Err(format!("unknown parameter root {raw_path}"));
        };
        pos = 1;
    }
    let Some((first_id, first_idx)) = segs.get(pos).copied().and_then(split_segment) else {
        return Err(format!("unknown parameter root {raw_path}"));
    };
    let (root_name, udt_name) = if first_id == 49 && first_idx.is_empty() {
        pos += 1;
        let Some((axis_id, axis_idx)) = segs.get(pos).copied().and_then(split_segment) else {
            return Err(format!("unknown parameter root {raw_path}"));
        };
        let Some((name, udt)) = to_axis_root(axis_id) else {
            return Err(format!("unknown parameter root {raw_path}"));
        };
        (format!("{name}{axis_idx}"), udt)
    } else {
        let Some((name, udt)) = to_pos_axis_root(first_id) else {
            return Err(format!("unknown parameter root {raw_path}"));
        };
        (format!("{name}{first_idx}"), udt)
    };
    pos += 1;

    let mut cur_rid = *index
        .by_name
        .get(udt_name)
        .ok_or_else(|| format!("missing struct {udt_name} for {raw_path}"))?;
    let mut out = vec![root_name];
    let mut leaf_rid = None;

    for seg in &segs[pos..] {
        let Some((id, idx)) = split_segment(seg) else {
            return Err(format!("bad path segment {seg} in {raw_path}"));
        };
        let Some(def) = index.by_rid.get(&cur_rid) else {
            let partial = format!("{}.?{id}{idx}", out.join("."));
            if is_telegram_address_path(&partial) {
                return Ok((partial, None));
            }
            return Err(format!("unknown struct member {raw_path}"));
        };
        let Some(member) = def.members.get(&id) else {
            // Telegram AddressIn/Out sub-members are internal structs not on the card.
            let partial = format!("{}.?{id}{idx}", out.join("."));
            if is_telegram_address_path(&partial) {
                return Ok((partial, None));
            }
            return Err(format!("unknown member {id} in {raw_path}"));
        };
        out.push(format!("{}{idx}", member.name));
        cur_rid = member.rid;
        leaf_rid = Some(member.rid);
    }
    Ok((out.join("."), leaf_rid))
}

/// Extracts Openness parameter rows and user notes from a technology object's `BlockInterface` XML.
pub fn extract_tech_parameters(
    obj: &TechObject,
    block_interface: Option<&[u8]>,
    index: &ToStructIndex,
) -> TechParamResult {
    let mut result = TechParamResult::default();
    if !is_supported_axis(obj) {
        result.notes.push(format!(
            "{}: {} {} parameters not mapped",
            obj.name, obj.obj_type, obj.version
        ));
        return result;
    }
    let Some(bytes) = block_interface else {
        return result;
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return result;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(doc) = roxmltree::Document::parse(text) else {
        return result;
    };
    let Some(values) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "Values")
    else {
        return result;
    };

    for node in values
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "V")
    {
        let (Some(raw_path), Some(value)) = (node.attribute("p"), node.attribute("v")) else {
            continue;
        };
        let (param, leaf_rid) = match resolve_value_path(obj, raw_path, index) {
            Ok(pair) => pair,
            Err(why) => {
                result.notes.push(format!("{}: {why} = {value}", obj.name));
                continue;
            }
        };
        if is_telegram_address_path(&param) {
            continue;
        }
        if is_drive_or_encoder_param(&param) {
            result.notes.push(format!(
                "{}: {param} = {value}: set it after the drive is connected",
                obj.name
            ));
            continue;
        }
        let Some(rid) = leaf_rid else {
            result
                .notes
                .push(format!("{}: unknown type for {param} = {value}", obj.name));
            continue;
        };
        let Some(param_type) = primitive_type_name(rid) else {
            result.notes.push(format!(
                "{}: unknown RID {rid:#010x} for {param} = {value}",
                obj.name
            ));
            continue;
        };
        result.rows.push(TechParamRow {
            object: obj.name.clone(),
            name: param,
            param_type: param_type.to_owned(),
            value: value.to_owned(),
        });
    }
    result
}

/// Formats `tia-tech-parameters.txt` (`OBJECT_NAME<TAB>PARAMETER<TAB>TYPE<TAB>VALUE`).
/// Returns `None` when there are no rows.
pub fn format_tech_parameters_table(rows: &[TechParamRow]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let mut out = String::new();
    for r in rows {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            r.object, r.name, r.param_type, r.value
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_udts() -> ToStructIndex {
        let load_gear = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806D0" VersionElement="_BIVE:TO_Struct_LoadGear/4.0.0/aaa"><Payload><Root><Member ID="51" Name="Numerator" RID="0x02000036" /><Member ID="52" Name="Denominator" RID="0x02000036" /></Root></Payload></Part></BlockInterface>"#;
        let actor_iface = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806A1" VersionElement="_BIVE:TO_Struct_ActorInterface/4.0.0/bbb"><Payload><Root><Member ID="51" Name="AddressIn" RID="0x02080700" /></Root></Payload></Part></BlockInterface>"#;
        let actor_drv = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806A2" VersionElement="_BIVE:TO_Struct_ActorDriveParameter/4.0.0/ccc"><Payload><Root><Member ID="51" Name="ReferenceSpeed" RID="0x02000030" /></Root></Payload></Part></BlockInterface>"#;
        let actor = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806A0" VersionElement="_BIVE:TO_Struct_Actor/4.0.0/ddd"><Payload><Root><Member ID="53" Name="DataAdaption" RID="0x02000007" /><Member ID="55" Name="Interface" RID="0x020806A1" /><Member ID="56" Name="DriveParameter" RID="0x020806A2" /></Root></Payload></Part></BlockInterface>"#;
        let sensor_homing = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806AB" VersionElement="_BIVE:TO_Struct_SensorPassiveHoming/4.0.0/eee"><Payload><Root><Member ID="53" Name="Direction" RID="0x02000007" /></Root></Payload></Part></BlockInterface>"#;
        let sensor = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806A7" VersionElement="_BIVE:TO_Struct_Sensor/4.0.0/fff"><Payload><Root><Member ID="52" Name="Type" RID="0x02000007" /><Member ID="60" Name="PassiveHoming" RID="0x020806AB" /></Root></Payload></Part></BlockInterface>"#;
        let modulo = br#"<BlockInterface><Part Kind="DataTypeSource" BlockRID="0x020806B0" VersionElement="_BIVE:TO_Struct_Modulo/4.0.0/ggg"><Payload><Root><Member ID="51" Name="Enable" RID="0x02000001" /><Member ID="52" Name="Length" RID="0x02000030" /><Member ID="99" Name="Weird" RID="0x0200FFFF" /></Root></Payload></Part></BlockInterface>"#;
        ToStructIndex::from_xml_docs([
            load_gear.as_slice(),
            actor_iface.as_slice(),
            actor_drv.as_slice(),
            actor.as_slice(),
            sensor_homing.as_slice(),
            sensor.as_slice(),
            modulo.as_slice(),
        ])
    }

    #[test]
    fn resolves_positioning_and_synchronous_axis_and_separates_hw_notes() {
        let index = synthetic_udts();
        let pos = TechObject {
            name: "AxisA".to_owned(),
            obj_type: "TO_PositioningAxis".to_owned(),
            version: "4.0".to_owned(),
            number: 10,
        };
        let xml = br#"<BlockInterface><Part Kind="Values"><Payload><Values>
            <V p="49:56:51" v="123" />
            <V p="49:54:53" v="1" />
            <V p="49:54:55:51:54" v="128" />
            <V p="49:54:56:51" v="1600.0" />
            <V p="57[1]:52" v="1" />
            <V p="57[1]:60:53" v="2" />
            <V p="61:51" v="true" />
            <V p="61:52" v="180.0" />
            <V p="61:99" v="42" />
            <V p="88:51" v="9" />
        </Values></Payload></Part></BlockInterface>"#;

        let res = extract_tech_parameters(&pos, Some(xml), &index);
        assert_eq!(res.rows.len(), 4);
        assert_eq!(
            format_tech_parameters_table(&res.rows).as_deref(),
            Some(
                "AxisA\tLoadGear.Numerator\tUDInt\t123\n\
                 AxisA\tSensor[1].PassiveHoming.Direction\tUInt\t2\n\
                 AxisA\tModulo.Enable\tBool\ttrue\n\
                 AxisA\tModulo.Length\tLReal\t180.0\n"
            )
        );
        // Telegram pointer silently skipped; 3 HW notes + 1 unknown RID + 1 unknown root.
        assert_eq!(res.notes.len(), 5);
        assert!(
            res.notes
                .iter()
                .any(|n| n.contains("Actor.DataAdaption = 1: set it after the drive is connected"))
        );
        assert!(
            res.notes
                .iter()
                .any(|n| n.contains("Actor.DriveParameter.ReferenceSpeed = 1600.0"))
        );
        assert!(res.notes.iter().any(|n| n.contains("Sensor[1].Type = 1")));
        assert!(
            res.notes
                .iter()
                .any(|n| n.contains("unknown RID 0x0200ffff"))
        );
        assert!(
            res.notes
                .iter()
                .any(|n| n.contains("unknown parameter root 88:51"))
        );

        let sync = TechObject {
            name: "AxisB".to_owned(),
            obj_type: "TO_SynchronousAxis".to_owned(),
            version: "4.0".to_owned(),
            number: 11,
        };
        let sync_xml = br#"<BlockInterface><Part Kind="Values"><Payload><Values>
            <V p="49:49:56:51" v="321" />
        </Values></Payload></Part></BlockInterface>"#;
        let sync_res = extract_tech_parameters(&sync, Some(sync_xml), &index);
        assert_eq!(sync_res.rows.len(), 1);
        assert_eq!(sync_res.rows[0].name, "LoadGear.Numerator");
        assert_eq!(sync_res.rows[0].value, "321");
    }

    #[test]
    fn unsupported_type_or_version_emits_note_and_no_rows() {
        let index = synthetic_udts();
        let obj = TechObject {
            name: "AxisC".to_owned(),
            obj_type: "TO_SpeedAxis".to_owned(),
            version: "5.0".to_owned(),
            number: 12,
        };
        let res = extract_tech_parameters(&obj, None, &index);
        assert!(res.rows.is_empty());
        assert_eq!(res.notes.len(), 1);
        assert!(res.notes[0].contains("not mapped"));
    }
}
