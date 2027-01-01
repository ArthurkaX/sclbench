//! Read S7-1500 / PLCSIM Advanced PLC tag tables from OMSSTORE class
//! `00000003` without touching the disk.
//!
//! Attribute `0x9370` in class `00000003` is a tag-table `<IdentContainer>`
//! (different from a block's `BlockInterface` document under the same id).
//! Attribute `0x9372` in class `00000003` is a `<CommentDictionary>` holding
//! `<TagLineComments>` keyed by `RefID == Ident/@LID` (different from a
//! block's `InterfaceLineComments` document under the same id).

use crate::xml::decode_xml_name;
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Attribute id of a tag table's `<IdentContainer>` in class `00000003`.
pub const TAG_TABLE_ATTR: u16 = 0x9370;
/// Attribute id of a tag table's `<TagLineComments>` dictionary in class `00000003`.
pub const TAG_COMMENTS_ATTR: u16 = 0x9372;
/// OMSSTORE class folder holding PLC tag tables.
pub const TAG_CLASS_FOLDER: &str = "00000003";

/// Address area of a PLC tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TagArea {
    Input,
    Output,
    Memory,
    Timer,
    Counter,
    Unknown,
}

impl TagArea {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Input => "I",
            Self::Output => "Q",
            Self::Memory => "M",
            Self::Timer => "T",
            Self::Counter => "C",
            Self::Unknown => "?",
        }
    }
}

/// One PLC tag row parsed from class `00000003`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRow {
    pub name: String,
    pub area: TagArea,
    pub byte: Option<u32>,
    pub bit: Option<u8>,
    /// Formatted IEC address (`%I0.2`, `%QW4`, `%MD10`, `%T5`, `%M24.0`) or `??...??` if malformed.
    pub address: String,
    /// Data type from `<SimpleType>` element text when present (e.g. `Bool`, `Int`, `LReal`, `Timer`).
    pub data_type: Option<String>,
    /// Width from `<SimpleAccess/@Width>` (`BOOL`, `BYTE`, `WORD`, `DWORD`, `TIMER`).
    pub width: String,
    /// All comment entries `(language, text)` in document order.
    pub comments: Vec<(String, String)>,
    /// True when the row has an unparseable/out-of-range address, range, or width.
    pub malformed: bool,
}

impl TagRow {
    /// Effective type name: `<SimpleType>` text when present, else `width`.
    pub fn effective_type(&self) -> &str {
        self.data_type.as_deref().unwrap_or(&self.width)
    }
}

/// Counts and names of anomalies encountered while parsing tag tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagIssues {
    pub malformed_rows: usize,
    pub missing_types: usize,
    pub comments_without_ref_id: usize,
    pub orphan_comments: Vec<String>,
    pub duplicate_lids: Vec<String>,
    pub duplicate_names: Vec<String>,
    pub multi_language_tags: usize,
}

/// Parsed PLC tag table plus anomaly report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagTable {
    pub rows: Vec<TagRow>,
    pub issues: TagIssues,
    /// User constants in the tag tables; `tia-tags.txt` has no row form for them.
    pub user_constants: usize,
}

/// Why a tag-table XML document could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagError {
    pub document: &'static str,
    pub message: String,
}

impl fmt::Display for TagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.document, self.message)
    }
}

impl std::error::Error for TagError {}

struct ParsedAddress {
    area: TagArea,
    byte: Option<u32>,
    bit: Option<u8>,
    address: String,
    width: String,
    malformed: bool,
}

fn parse_xml<'a>(document: &'static str, bytes: &'a [u8]) -> Result<Document<'a>, TagError> {
    let text = std::str::from_utf8(bytes).map_err(|e| TagError {
        document,
        message: e.to_string(),
    })?;
    Document::parse(text).map_err(|e| TagError {
        document,
        message: e.to_string(),
    })
}

fn format_address(access: Option<Node<'_, '_>>) -> ParsedAddress {
    let Some(acc) = access else {
        return ParsedAddress {
            area: TagArea::Unknown,
            byte: None,
            bit: None,
            address: "??no_SimpleAccess??".to_owned(),
            width: "??".to_owned(),
            malformed: true,
        };
    };
    let range = acc.attribute("Range").unwrap_or("");
    let area = match range {
        "Input" => TagArea::Input,
        "Output" => TagArea::Output,
        "Memory" => TagArea::Memory,
        "Timer" => TagArea::Timer,
        "Counter" => TagArea::Counter,
        _ => {
            return ParsedAddress {
                area: TagArea::Unknown,
                byte: None,
                bit: None,
                address: format!("??range:{range}??"),
                width: acc.attribute("Width").unwrap_or("??").to_owned(),
                malformed: true,
            };
        }
    };

    // In TIA XML an absent ByteNumber or BitNumber means 0.
    let byte = match acc.attribute("ByteNumber") {
        None | Some("") => 0u32,
        Some(raw) => match raw.parse::<u32>() {
            Ok(n) => n,
            Err(_) => {
                return ParsedAddress {
                    area,
                    byte: None,
                    bit: None,
                    address: format!("??byte:{range}:{raw}??"),
                    width: acc.attribute("Width").unwrap_or("??").to_owned(),
                    malformed: true,
                };
            }
        },
    };

    let raw_width = acc.attribute("Width").unwrap_or("");
    match area {
        TagArea::Timer => ParsedAddress {
            area,
            byte: Some(byte),
            bit: None,
            address: format!("%T{byte}"),
            width: "TIMER".to_owned(),
            malformed: false,
        },
        TagArea::Counter => ParsedAddress {
            area,
            byte: Some(byte),
            bit: None,
            address: format!("%C{byte}"),
            width: "COUNTER".to_owned(),
            malformed: false,
        },
        TagArea::Input | TagArea::Output | TagArea::Memory => {
            let pfx = area.as_str();
            match raw_width {
                "Bit" => {
                    // In TIA XML an absent BitNumber means 0.
                    let bit = match acc.attribute("BitNumber") {
                        None | Some("") => 0u8,
                        Some(raw) => match raw.parse::<u8>() {
                            Ok(b) if b <= 7 => b,
                            _ => {
                                return ParsedAddress {
                                    area,
                                    byte: Some(byte),
                                    bit: None,
                                    address: format!("??bit:{pfx}{byte}.{raw}??"),
                                    width: "BOOL".to_owned(),
                                    malformed: true,
                                };
                            }
                        },
                    };
                    ParsedAddress {
                        area,
                        byte: Some(byte),
                        bit: Some(bit),
                        address: format!("%{pfx}{byte}.{bit}"),
                        width: "BOOL".to_owned(),
                        malformed: false,
                    }
                }
                "Byte" => ParsedAddress {
                    area,
                    byte: Some(byte),
                    bit: None,
                    address: format!("%{pfx}B{byte}"),
                    width: "BYTE".to_owned(),
                    malformed: false,
                },
                "Word" => ParsedAddress {
                    area,
                    byte: Some(byte),
                    bit: None,
                    address: format!("%{pfx}W{byte}"),
                    width: "WORD".to_owned(),
                    malformed: false,
                },
                "DWord" => ParsedAddress {
                    area,
                    byte: Some(byte),
                    bit: None,
                    address: format!("%{pfx}D{byte}"),
                    width: "DWORD".to_owned(),
                    malformed: false,
                },
                _ => ParsedAddress {
                    area,
                    byte: Some(byte),
                    bit: None,
                    address: format!("??width:{pfx}{byte}:{raw_width}??"),
                    width: format!("??{raw_width}??"),
                    malformed: true,
                },
            }
        }
        TagArea::Unknown => ParsedAddress {
            area,
            byte: Some(byte),
            bit: None,
            address: format!("??range:{range}??"),
            width: "??".to_owned(),
            malformed: true,
        },
    }
}

/// Whether an `Ident` node is a user constant rather than a tag: TIA puts
/// them in the same container and marks them by scope, attribute or a
/// constant/value child instead of a tag address.
fn is_user_constant(node: Node<'_, '_>) -> bool {
    let scope = node.attribute("Scope").unwrap_or("");
    if scope.to_ascii_lowercase().contains("constant") {
        return true;
    }
    for name in ["IsConstant", "Constant"] {
        if node
            .attribute(name)
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
        {
            return true;
        }
    }
    node.children().any(|c| {
        c.is_element()
            && (c
                .tag_name()
                .name()
                .to_ascii_lowercase()
                .contains("constant")
                || (c.tag_name().name() == "Value"
                    && !node
                        .descendants()
                        .any(|d| d.is_element() && d.tag_name().name() == "SimpleAccess")))
    })
}

/// Parse one tag-table object's XML documents (`0x9370` tag containers and
/// `0x9372` tag-line comment dictionaries) and append rows/issues into `table`.
pub fn parse_tag_object(
    table_docs: &[&[u8]],
    comment_docs: &[&[u8]],
    table: &mut TagTable,
    seen_names: &mut BTreeSet<String>,
) -> Result<(), TagError> {
    let mut comments_by_ref: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for bytes in comment_docs {
        if bytes.is_empty() {
            continue;
        }
        let doc = parse_xml("TagLineComments", bytes)?;
        for node in doc.root_element().descendants() {
            if !node.is_element() || node.tag_name().name() != "Comment" {
                continue;
            }
            let Some(ref_id) = node.attribute("RefID").filter(|s| !s.is_empty()) else {
                table.issues.comments_without_ref_id += 1;
                continue;
            };
            let mut entries = Vec::new();
            for de in node.children() {
                if de.is_element()
                    && de.tag_name().name() == "DictEntry"
                    && let Some(text) = de.text().filter(|t| !t.is_empty())
                {
                    let lang = de.attribute("Language").unwrap_or("").to_owned();
                    entries.push((lang, text.to_owned()));
                }
            }
            if !entries.is_empty() {
                comments_by_ref
                    .entry(ref_id.to_owned())
                    .or_default()
                    .extend(entries);
            }
        }
    }

    let mut seen_lids = BTreeSet::new();
    for bytes in table_docs {
        if bytes.is_empty() {
            continue;
        }
        let doc = parse_xml("TagTable", bytes)?;
        for node in doc.root_element().descendants() {
            if !node.is_element() || node.tag_name().name() != "Ident" {
                continue;
            }
            let lid = node.attribute("LID").unwrap_or("");
            let name = decode_xml_name(node.attribute("Name").unwrap_or(""));
            if is_user_constant(node) {
                table.user_constants += 1;
                continue;
            }
            if !lid.is_empty() && !seen_lids.insert(lid.to_owned()) {
                table.issues.duplicate_lids.push(format!("{lid} ({name})"));
            }
            if !seen_names.insert(name.clone()) {
                table.issues.duplicate_names.push(name.clone());
            }
            let data_type = node
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "SimpleType")
                .and_then(|c| c.text())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            if data_type.is_none() {
                table.issues.missing_types += 1;
            }
            let access = node
                .descendants()
                .find(|c| c.is_element() && c.tag_name().name() == "SimpleAccess");
            let parsed = format_address(access);
            if parsed.malformed {
                table.issues.malformed_rows += 1;
            }
            let comments = comments_by_ref.remove(lid).unwrap_or_default();
            let distinct_langs: BTreeSet<&str> = comments
                .iter()
                .map(|(lang, _)| lang.as_str())
                .filter(|lang| !lang.is_empty())
                .collect();
            if distinct_langs.len() > 1 {
                table.issues.multi_language_tags += 1;
            }
            table.rows.push(TagRow {
                name,
                area: parsed.area,
                byte: parsed.byte,
                bit: parsed.bit,
                address: parsed.address,
                data_type,
                width: parsed.width,
                comments,
                malformed: parsed.malformed,
            });
        }
    }

    for orphan_ref in comments_by_ref.into_keys() {
        table.issues.orphan_comments.push(orphan_ref);
    }
    Ok(())
}

/// Sort tag rows by area, byte, bit, then name.
pub fn sort_tag_rows(table: &mut TagTable) {
    table.rows.sort_by(|a, b| {
        (
            a.area,
            a.byte.unwrap_or(u32::MAX),
            a.bit.unwrap_or(u8::MAX),
            &a.name,
        )
            .cmp(&(
                b.area,
                b.byte.unwrap_or(u32::MAX),
                b.bit.unwrap_or(u8::MAX),
                &b.name,
            ))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_tags_types_defaults_and_anomalies() {
        let tags_xml = br#"<IdentContainer>
          <Ident LID="1" Name="Start_x0020_Btn" Scope="Global"><SimpleType>Bool</SimpleType><Access>
            <SimpleAccess Range="Input" ByteNumber="0" BitNumber="2" Width="Bit" />
          </Access></Ident>
          <Ident LID="2" Name="DefaultZero" Scope="Global"><SimpleType /><Access>
            <SimpleAccess Range="Memory" Width="Bit" />
          </Access></Ident>
          <Ident LID="3" Name="BadBit" Scope="Global"><SimpleType>Bool</SimpleType><Access>
            <SimpleAccess Range="Output" ByteNumber="1" BitNumber="9" Width="Bit" />
          </Access></Ident>
          <Ident LID="4" Name="CycleTmr" Scope="Global"><SimpleType>Timer</SimpleType><Access>
            <SimpleAccess Range="Timer" ByteNumber="5" />
          </Access></Ident>
          <Ident LID="5" Name="LongVal" Scope="Global"><SimpleType>LReal</SimpleType><Access>
            <SimpleAccess Range="Memory" ByteNumber="24" BitNumber="0" Width="Bit" />
          </Access></Ident>
          <Ident LID="2" Name="DupLidName" Scope="Global"><SimpleType>Int</SimpleType><Access>
            <SimpleAccess Range="Memory" ByteNumber="4" Width="Word" />
          </Access></Ident>
        </IdentContainer>"#;
        let cmts_xml = br#"<CommentDictionary><TagLineComments>
          <Comment RefID="1">
            <DictEntry Language="en-US">Start button</DictEntry>
            <DictEntry Language="de-DE">Starttaster</DictEntry>
          </Comment>
          <Comment RefID="4">
            <DictEntry Language="en-US">First</DictEntry>
            <DictEntry Language="en-US">Second same lang</DictEntry>
          </Comment>
          <Comment>
            <DictEntry Language="en-US">Missing RefID</DictEntry>
          </Comment>
          <Comment RefID="99">
            <DictEntry Language="en-US">Orphan</DictEntry>
          </Comment>
        </TagLineComments></CommentDictionary>"#;

        let mut table = TagTable::default();
        let mut seen = BTreeSet::new();
        parse_tag_object(&[tags_xml], &[cmts_xml], &mut table, &mut seen).unwrap();
        sort_tag_rows(&mut table);

        assert_eq!(table.rows.len(), 6);
        assert_eq!(table.issues.malformed_rows, 1);
        assert_eq!(table.issues.missing_types, 1);
        assert_eq!(table.issues.comments_without_ref_id, 1);
        assert_eq!(table.issues.orphan_comments, vec!["99"]);
        assert_eq!(table.issues.duplicate_lids.len(), 1);
        // Only LID=1 has two DISTINCT languages; LID=4 has two en-US entries.
        assert_eq!(table.issues.multi_language_tags, 1);

        let lreal = table.rows.iter().find(|r| r.name == "LongVal").unwrap();
        assert_eq!(lreal.address, "%M24.0");
        assert_eq!(lreal.effective_type(), "LReal");

        let zero = table.rows.iter().find(|r| r.name == "DefaultZero").unwrap();
        assert_eq!(zero.address, "%M0.0");
        assert_eq!(zero.data_type, None);
        assert_eq!(zero.effective_type(), "BOOL");

        let tmr = table.rows.iter().find(|r| r.name == "CycleTmr").unwrap();
        assert_eq!(tmr.address, "%T5");
        assert_eq!(tmr.effective_type(), "Timer");
        assert_eq!(tmr.width, "TIMER");
    }

    #[test]
    fn damaged_xml_returns_error_without_panic() {
        let mut table = TagTable::default();
        let mut seen = BTreeSet::new();
        assert!(
            parse_tag_object(&[b"<IdentContainer><broken"], &[], &mut table, &mut seen).is_err()
        );
    }
}
