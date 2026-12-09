//! The standard names of an OB's start information.
//!
//! STEP 7 declares the first 20 bytes of an OB's local data per OB
//! (`OB82_MDL_ADDR` at byte 6, ...). An uploaded OB carries them as
//! anonymous `TEMP0..TEMPn`, laid out as the record has it (the bits of
//! `OB82` may be one DWORD). The table is evidence for the reader of the
//! code, never a name: the layer's names are the user's and the agents'.

use sclbench_mc7::LocalSlot;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("ob_start.txt");

/// A standard start-information variable, in bits from the start of L.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Standard {
    name: String,
    ty: String,
    start: u32,
    end: u32,
}

/// What the standard calls the bytes of one `TEMPn`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StartInfo {
    /// The positional name, `TEMP3`.
    pub var: String,
    /// The standard names inside it: one, or the first and last when the
    /// uploaded TEMP merges several (a DWORD over eight BOOLs).
    pub standard: String,
    /// The standard's type when exactly one name matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
}

fn tables() -> &'static BTreeMap<u32, Vec<Standard>> {
    static TABLES: OnceLock<BTreeMap<u32, Vec<Standard>>> = OnceLock::new();
    TABLES.get_or_init(|| parse(TABLE))
}

fn parse(text: &str) -> BTreeMap<u32, Vec<Standard>> {
    let mut tables: BTreeMap<u32, Vec<Standard>> = BTreeMap::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut parts = line.splitn(3, ' ');
        let (Some(ob), Some(name), Some(ty)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Some(number) = ob.strip_prefix("OB").and_then(|n| n.parse().ok()) else {
            continue;
        };
        let rows = tables.entry(number).or_default();
        let start = rows.last().map_or(0, |last| next_start(last, ty));
        rows.push(Standard {
            name: name.to_owned(),
            ty: ty.to_owned(),
            start,
            end: start + bits(ty),
        });
    }
    tables
}

/// Size of a start-information type in bits; `ARRAY [0..31] OF BOOL` has
/// one bit per element.
fn bits(ty: &str) -> u32 {
    match ty {
        "BOOL" => 1,
        "BYTE" => 8,
        "WORD" | "INT" => 16,
        "DWORD" | "TIME" => 32,
        "DATE_AND_TIME" => 64,
        array => array
            .strip_prefix("ARRAY [0..")
            .and_then(|rest| rest.split_once(']'))
            .and_then(|(top, _)| top.parse::<u32>().ok())
            .map_or(8, |top| top + 1),
    }
}

/// STEP 7's alignment: BOOLs pack into a byte, anything else starts on
/// a byte and a word-sized one on an even byte.
fn next_start(last: &Standard, ty: &str) -> u32 {
    if ty == "BOOL" && last.ty == "BOOL" {
        return last.end;
    }
    let byte = last.end.div_ceil(8);
    let byte = match bits(ty) > 8 {
        true => byte.next_multiple_of(2),
        false => byte,
    };
    byte * 8
}

/// The standard names over each of the OB's TEMPs `slots`; none for an
/// OB the table lacks. A TEMP no standard variable lies in is left out.
pub fn start_info(ob: u32, slots: &[LocalSlot]) -> Vec<StartInfo> {
    let Some(table) = tables().get(&ob) else {
        return Vec::new();
    };
    slots
        .iter()
        .filter_map(|slot| {
            let start = u32::from(slot.byte) * 8 + u32::from(slot.bit.unwrap_or(0));
            let end = match slot.bit {
                Some(_) => start + 1,
                None => u32::from(slot.end) * 8,
            };
            let inside: Vec<&Standard> = table
                .iter()
                .filter(|s| s.start >= start && s.end <= end)
                .collect();
            let (first, last) = (inside.first()?, inside.last()?);
            let single = inside.len() == 1;
            Some(StartInfo {
                var: slot.name.clone(),
                standard: match single {
                    true => first.name.clone(),
                    false => format!("{}..{}", first.name, last.name),
                },
                ty: single.then(|| first.ty.clone()),
            })
        })
        .collect()
}

/// `declarations` of an OB with each `TEMPn : type;` line ending in the
/// standard name as a comment.
pub fn annotate(declarations: &str, info: &[StartInfo]) -> String {
    let mut out = Vec::new();
    for line in declarations.lines() {
        let var = line.trim_start().split(' ').next().unwrap_or("");
        match info.iter().find(|i| i.var == var && line.contains(" : ")) {
            Some(i) => out.push(format!("{line}  // standard: {}", i.standard)),
            None => out.push(line.to_owned()),
        }
    }
    let mut text = out.join("\n");
    if declarations.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::DataType;

    fn slot(name: &str, ty: DataType, byte: u16, end: u16) -> LocalSlot {
        LocalSlot {
            name: name.to_owned(),
            ty,
            byte,
            bit: None,
            end,
        }
    }

    /// Every OB's date and time starts at byte 12, the 20 bytes of start
    /// information: the table's own check of the alignment.
    #[test]
    fn every_ob_ends_with_its_date_at_byte_12() {
        assert!(tables().len() > 30);
        for (ob, rows) in tables() {
            let last = rows.last().unwrap();
            assert_eq!(
                (last.ty.as_str(), last.start, last.end),
                ("DATE_AND_TIME", 96, 160),
                "OB{ob}"
            );
        }
    }

    #[test]
    fn ob82_mdl_addr_lies_at_byte_6() {
        let table = &tables()[&82];
        let mdl = table.iter().find(|s| s.name == "OB82_MDL_ADDR").unwrap();
        assert_eq!((mdl.start, mdl.end), (48, 64));
    }

    /// An upload's OB82 with the flag bytes as one DWORD (TEMP7 at 8..12).
    #[test]
    fn a_temp_takes_the_standard_name_at_its_place() {
        let slots = [
            slot("TEMP0", DataType::Byte, 0, 1),
            slot("TEMP3", DataType::Byte, 3, 4),
            slot("TEMP6", DataType::Word, 6, 8),
            slot("TEMP7", DataType::DWord, 8, 12),
            slot("TEMP8", DataType::DateAndTime, 12, 20),
        ];
        let info = start_info(82, &slots);
        let shown: Vec<(&str, &str, Option<&str>)> = info
            .iter()
            .map(|i| (i.var.as_str(), i.standard.as_str(), i.ty.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("TEMP0", "OB82_EV_CLASS", Some("BYTE")),
                ("TEMP3", "OB82_OB_NUMBR", Some("BYTE")),
                ("TEMP6", "OB82_MDL_ADDR", Some("WORD")),
                ("TEMP7", "OB82_MDL_DEFECT..OB82_RESERVED_3", None),
                ("TEMP8", "OB82_DATE_TIME", Some("DATE_AND_TIME")),
            ]
        );
    }

    #[test]
    fn an_ob_without_evidence_gets_nothing() {
        assert!(start_info(999, &[slot("TEMP0", DataType::Byte, 0, 1)]).is_empty());
    }

    #[test]
    fn a_temp_past_the_start_information_is_left_out() {
        assert!(start_info(1, &[slot("TEMP9", DataType::Int, 20, 22)]).is_empty());
    }

    #[test]
    fn the_declaration_lines_carry_the_standard_name() {
        let info = start_info(1, &[slot("TEMP0", DataType::Byte, 0, 1)]);
        let text = annotate(
            "VAR_TEMP\n   TEMP0 : BYTE;\n   TEMP1 : BYTE;\nEND_VAR\n",
            &info,
        );
        assert_eq!(
            text,
            "VAR_TEMP\n   TEMP0 : BYTE;  // standard: OB1_EV_CLASS\n   TEMP1 : BYTE;\nEND_VAR\n"
        );
    }
}
