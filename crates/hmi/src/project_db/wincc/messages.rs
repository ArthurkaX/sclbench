//! Alarms, text lists, their texts and the project languages of a WinCC
//! flexible `.hmi` project database. Every row keeps its reason when a link
//! or a field cannot be read; structural database errors still refuse the file.

use super::{
    Alarm, AlarmBit, AlarmClass, BasicRow, Error, Field, Language, LocalizedText, TagLink,
    TextList, TextListEntry, Warning, check_row_count, guid_at, guid_hex, integer_at,
    optional_table, optional_text_at,
};
use crate::address::{Address, TagAddress};
use crate::mdf::{self, Row, Table, Value};
use std::collections::{BTreeMap, HashMap};

const NO_BIT: i64 = 0x7fff_ffff;

pub(super) type FullTexts = HashMap<(usize, i64), Result<String, String>>;

pub(super) struct Extras {
    pub text_table: Option<Table>,
    pub text_index: HashMap<[u8; 16], usize>,
    pub full_texts: FullTexts,
    pub languages: Vec<Language>,
    pub alarms: Vec<Alarm>,
    pub text_lists: Vec<TextList>,
    pub system_message_count: usize,
    pub analog_alarm_count: usize,
    pub controller_alarm_count: usize,
}

struct ClassRow {
    number: i64,
    name: String,
}

struct RangeRow {
    from: i32,
    to: i32,
    handle: Option<[u8; 16]>,
}

fn load_table(
    db: &mdf::Database<'_>,
    name: &'static str,
    warnings: &mut Vec<Warning>,
) -> Result<Option<Table>, Error> {
    let table = optional_table(db, name)?;
    if let Some(table) = &table {
        check_row_count(table, name, warnings);
    }
    Ok(table)
}

fn active_basic(basics: &HashMap<[u8; 16], BasicRow>, id: &[u8; 16]) -> bool {
    basics.get(id).is_none_or(BasicRow::active)
}

fn count_active_rows(
    table: Option<&Table>,
    name: &'static str,
    basics: &HashMap<[u8; 16], BasicRow>,
) -> Result<usize, Error> {
    let Some(table) = table else {
        return Ok(0);
    };
    let id_column = super::required_column(table, name, "Id")?;
    let mut count = 0;
    for row in table.rows() {
        let id = guid_at(row, id_column, name, "Id")?;
        if active_basic(basics, &id) {
            count += 1;
        }
    }
    Ok(count)
}

fn parse_languages(
    table: Option<&Table>,
    basics: &HashMap<[u8; 16], BasicRow>,
) -> Result<Vec<Language>, Error> {
    let Some(table) = table else {
        return Ok(vec![Language {
            number: 0,
            lcid: None,
            name: "language 0".into(),
        }]);
    };
    let id_column = super::required_column(table, "HmiProjectLanguageTable", "Id")?;
    let number_column = super::required_column(table, "HmiProjectLanguageTable", "LanguageNumber")?;
    let mut found: BTreeMap<i64, Language> = BTreeMap::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiProjectLanguageTable", "Id")?;
        if let Some(basic) = basics.get(&id)
            && !basic.active()
        {
            continue;
        }
        let number = integer_at(
            row,
            number_column,
            "HmiProjectLanguageTable",
            "LanguageNumber",
        )?;
        let recorded = basics.get(&id).map(|basic| basic.name.clone());
        let (lcid, name) = match recorded {
            Some(name) => match crate::lcid_from_name(&name) {
                Some(lcid) => (Some(lcid), name),
                None => (None, format!("language {number}")),
            },
            None => (None, format!("language {number}")),
        };
        let language = Language { number, lcid, name };
        if found.insert(number, language).is_some() {
            return Err(Error::InvalidValue {
                table: "HmiProjectLanguageTable",
                column: "LanguageNumber",
            });
        }
    }
    if found.is_empty() {
        Ok(vec![Language {
            number: 0,
            lcid: None,
            name: "language 0".into(),
        }])
    } else {
        Ok(found.into_values().collect())
    }
}

fn parse_text_index(table: Option<&Table>) -> Result<HashMap<[u8; 16], usize>, Error> {
    let Some(table) = table else {
        return Ok(HashMap::new());
    };
    let id_column = super::required_column(table, "HmiTextTable", "Id")?;
    let mut index = HashMap::new();
    for (position, row) in table.rows().iter().enumerate() {
        let id = guid_at(row, id_column, "HmiTextTable", "Id")?;
        if index.insert(id, position).is_some() {
            return Err(Error::DuplicateId {
                table: "HmiTextTable",
            });
        }
    }
    Ok(index)
}

fn read_varint_len(bytes: &[u8], pos: &mut usize) -> Result<usize, &'static str> {
    let mut len: usize = 0;
    let mut shift = 0u32;
    loop {
        let &b = bytes.get(*pos).ok_or("truncated text length")?;
        *pos += 1;
        len |= usize::from(b & 0x7f)
            .checked_shl(shift)
            .ok_or("text length overflow")?;
        if b & 0x80 == 0 {
            return Ok(len);
        }
        shift += 7;
        if shift >= 28 {
            return Err("unsupported text length");
        }
    }
}

fn read_hashtable_string<'a>(bytes: &'a [u8], pos: &mut usize) -> Result<&'a str, &'static str> {
    if bytes.get(*pos) != Some(&0x0e) {
        return Err("unexpected TextHashtable string tag");
    }
    *pos += 1;
    let len = read_varint_len(bytes, pos)?;
    let end = pos.checked_add(len).ok_or("text length overflow")?;
    let slice = bytes.get(*pos..end).ok_or("truncated TextHashtable text")?;
    *pos = end;
    std::str::from_utf8(slice).map_err(|_| "invalid TextHashtable UTF-8")
}

fn unescape_text_xml(raw: &str) -> String {
    let inner = raw
        .strip_prefix("<text>")
        .and_then(|s| s.strip_suffix("</text>"))
        .unwrap_or(raw);
    if !inner.contains('&') {
        return inner.to_owned();
    }
    inner
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Parse WinCC flexible `HmiTextTable.TextHashtable` (`ByteBlob` `0x11` map of
/// locale -> `<text>...</text>` UTF-8 strings).
fn decode_text_hashtable(bytes: &[u8]) -> Result<BTreeMap<String, String>, &'static str> {
    if bytes.len() < 27 + 9 {
        return Err("truncated TextHashtable header");
    }
    let end = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if end < 27 || end > bytes.len() {
        return Err("invalid TextHashtable end offset");
    }
    if bytes[4..16] != [0; 12] || &bytes[16..23] != b"\x05Start\x11" {
        return Err("unexpected TextHashtable header");
    }
    if !bytes[end..].starts_with(b"\x08TypeInfo") {
        return Err("missing TextHashtable TypeInfo");
    }
    let count = u32::from_le_bytes([bytes[23], bytes[24], bytes[25], bytes[26]]) as usize;
    let body = &bytes[..end];
    let mut pos = 27;
    let mut out = BTreeMap::new();
    for _ in 0..count {
        let key = read_hashtable_string(body, &mut pos)?;
        let value = read_hashtable_string(body, &mut pos)?;
        out.insert(key.to_owned(), unescape_text_xml(value));
    }
    if pos != end {
        return Err("TextHashtable count mismatch");
    }
    Ok(out)
}

fn resolve_full_text(
    db: &mdf::Database<'_>,
    text_table: Option<&Table>,
    languages: &[Language],
) -> FullTexts {
    let mut out = FullTexts::new();
    let Some(table) = text_table else {
        return out;
    };
    let hash_col = table.column("TextHashtable");
    let lobs = db.lobs("HmiTextTable");
    for (row_idx, row) in table.rows().iter().enumerate() {
        for language in languages {
            let col_name = format!("Language{}", language.number);
            let Some(col) = table.column(&col_name) else {
                continue;
            };
            let Some(Value::Text(inline)) = row.get(col) else {
                continue;
            };
            if inline.chars().count() != 100 {
                continue;
            }
            let Some(hcol) = hash_col else {
                out.insert(
                    (row_idx, language.number),
                    Err(format!(
                        "text for {} is cut at 100 characters (TextHashtable column missing)",
                        language.name
                    )),
                );
                continue;
            };
            let resolved = match row.get(hcol) {
                Some(Value::Bytes(bytes)) => decode_text_hashtable(bytes).map_err(String::from),
                Some(Value::LobPointer(ptr)) => lobs
                    .as_ref()
                    .map_err(ToString::to_string)
                    .and_then(|l| l.read(ptr).map_err(|e| e.to_string()))
                    .and_then(|b| decode_text_hashtable(&b).map_err(String::from)),
                _ => Err("missing TextHashtable".to_owned()),
            };
            let result = match resolved {
                Ok(map) => match map.get(&language.name) {
                    Some(full)
                        if full.chars().count() >= 100 && full.starts_with(inline.as_str()) =>
                    {
                        Ok(full.clone())
                    }
                    Some(_) => Err(format!(
                        "text for {} is cut at 100 characters (TextHashtable entry does not match inline prefix)",
                        language.name
                    )),
                    None => Err(format!(
                        "text for {} is cut at 100 characters (no {} entry in TextHashtable)",
                        language.name, language.name
                    )),
                },
                Err(e) => Err(format!(
                    "text for {} is cut at 100 characters ({e})",
                    language.name
                )),
            };
            out.insert((row_idx, language.number), result);
        }
    }
    out
}

fn read_localized(
    table: &Table,
    row_index: usize,
    full_texts: &FullTexts,
    languages: &[Language],
) -> (Vec<LocalizedText>, Vec<String>) {
    let row = &table.rows()[row_index];
    let mut texts = Vec::with_capacity(languages.len());
    let mut problems = Vec::new();
    for language in languages {
        let column_name = format!("Language{}", language.number);
        let text = match table.column(&column_name) {
            None => {
                problems.push(format!(
                    "language {} has no {column_name} column",
                    language.number
                ));
                String::new()
            }
            Some(index) => match row.get(index) {
                Some(Value::Text(text)) => match full_texts.get(&(row_index, language.number)) {
                    Some(Ok(full)) => full.clone(),
                    Some(Err(reason)) => {
                        problems.push(reason.clone());
                        text.clone()
                    }
                    None => text.clone(),
                },
                Some(Value::Null) => String::new(),
                Some(Value::LobPointer(_)) => {
                    problems.push(format!(
                        "text for {} is outside the row (LOB pointer)",
                        language.name
                    ));
                    String::new()
                }
                Some(_) => {
                    problems.push(format!("text for {} is not a text value", language.name));
                    String::new()
                }
                None => {
                    problems.push(format!("text for {} is missing", language.name));
                    String::new()
                }
            },
        };
        texts.push(LocalizedText {
            lcid: language.lcid,
            language: language.name.clone(),
            text,
        });
    }
    (texts, problems)
}

pub(super) struct TextContext<'a> {
    pub table: Option<&'a Table>,
    pub index: &'a HashMap<[u8; 16], usize>,
    pub full_texts: &'a FullTexts,
    pub basics: &'a HashMap<[u8; 16], BasicRow>,
    pub languages: &'a [Language],
}

pub(super) fn texts_by_id(
    id: Option<[u8; 16]>,
    ctx: &TextContext<'_>,
) -> (Vec<LocalizedText>, Vec<String>) {
    let Some(id) = id else {
        return (Vec::new(), vec!["no text row is referenced".into()]);
    };
    let Some(table) = ctx.table else {
        return (
            Vec::new(),
            vec![format!(
                "text row {} is missing (HmiTextTable is absent)",
                guid_hex(&id)
            )],
        );
    };
    let Some(&position) = ctx.index.get(&id) else {
        return (
            Vec::new(),
            vec![format!("text row {} is missing", guid_hex(&id))],
        );
    };
    if ctx.basics.get(&id).is_some_and(|basic| !basic.active()) {
        return (
            Vec::new(),
            vec![format!(
                "text row {} is a deleted or prototype object",
                guid_hex(&id)
            )],
        );
    }
    read_localized(table, position, ctx.full_texts, ctx.languages)
}

fn parse_classes(
    table: Option<&Table>,
    basics: &HashMap<[u8; 16], BasicRow>,
) -> Result<HashMap<[u8; 16], ClassRow>, Error> {
    let Some(table) = table else {
        return Ok(HashMap::new());
    };
    let id_column = super::required_column(table, "HmiMessageClassTable", "Id")?;
    let number_column = super::required_column(table, "HmiMessageClassTable", "ClassNumber")?;
    let mut classes = HashMap::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiMessageClassTable", "Id")?;
        let Some(basic) = basics.get(&id) else {
            continue;
        };
        if !basic.active() {
            continue;
        }
        let number = integer_at(row, number_column, "HmiMessageClassTable", "ClassNumber")?;
        if classes
            .insert(
                id,
                ClassRow {
                    number,
                    name: basic.name.clone(),
                },
            )
            .is_some()
        {
            return Err(Error::DuplicateId {
                table: "HmiMessageClassTable",
            });
        }
    }
    Ok(classes)
}

fn optional_guid_at(
    row: &Row,
    column: usize,
    table: &'static str,
    name: &'static str,
) -> Result<Option<[u8; 16]>, Error> {
    match row.get(column) {
        Some(Value::Null) => Ok(None),
        Some(Value::Guid(id)) => Ok(Some(*id)),
        _ => Err(Error::InvalidValue {
            table,
            column: name,
        }),
    }
}

fn optional_integer_at(
    row: &Row,
    column: usize,
    table: &'static str,
    name: &'static str,
) -> Result<Option<i64>, Error> {
    match row.get(column) {
        Some(Value::Null) => Ok(None),
        Some(Value::Integer(value)) => Ok(Some(*value)),
        _ => Err(Error::InvalidValue {
            table,
            column: name,
        }),
    }
}

fn bit_address(base: &Address, bit: u32) -> Result<Address, String> {
    if base.width_bits != 16 {
        return Err(format!(
            "alarm bits are only read on 16-bit word tags, not a {}-bit address",
            base.width_bits
        ));
    }
    let word = bit / 16;
    let in_word = bit % 16;
    let overflow = || format!("bit {bit} is outside the address range");
    let byte = u32::from(base.byte)
        .checked_add(word.checked_mul(2).ok_or_else(overflow)?)
        .and_then(|byte| byte.checked_add(u32::from(in_word < 8)))
        .ok_or_else(overflow)?;
    let byte = u16::try_from(byte).map_err(|_| overflow())?;
    let bit = u16::try_from(in_word % 8).map_err(|_| overflow())?;
    Ok(Address {
        area: base.area.clone(),
        byte,
        bit,
        width_bits: 1,
        elements: 1,
        sub_type: 0x07,
    })
}

fn bit_number(raw: Option<i64>, role: &str) -> Result<Option<u32>, String> {
    match raw {
        None | Some(NO_BIT) | Some(-1) => Ok(None),
        Some(value) if value < 0 => Err(format!("{role} bit number {value} is negative")),
        Some(value) => u32::try_from(value)
            .map(Some)
            .map_err(|_| format!("{role} bit number {value} is too large")),
    }
}

fn resolve_bit(
    tag_id: Option<[u8; 16]>,
    raw_bit: Option<i64>,
    tags: &HashMap<[u8; 16], TagLink>,
    role: &str,
) -> Field<AlarmBit> {
    let bit = match bit_number(raw_bit, role) {
        Ok(bit) => bit,
        Err(reason) => {
            return Field::NotUnderstood { raw: None, reason };
        }
    };
    let Some(tag_id) = tag_id else {
        return Field::NotUnderstood {
            raw: bit.map(|value| value.to_string()),
            reason: format!("no {role} tag is recorded"),
        };
    };
    let Some(link) = tags.get(&tag_id) else {
        return Field::NotUnderstood {
            raw: None,
            reason: format!("{role} tag {} is missing", guid_hex(&tag_id)),
        };
    };
    let Some(bit) = bit else {
        return Field::NotUnderstood {
            raw: Some(link.name.clone()),
            reason: format!("no {role} bit is recorded"),
        };
    };
    match &link.address {
        Field::Understood(TagAddress::Plc(address)) => match bit_address(address, bit) {
            Ok(address) => Field::Understood(AlarmBit {
                tag: link.name.clone(),
                bit,
                address,
                connection_index: link.connection_index,
            }),
            Err(reason) => Field::NotUnderstood {
                raw: Some(format!("{} bit {bit}", link.name)),
                reason: format!("{role} tag {}: {reason}", link.name),
            },
        },
        Field::Understood(TagAddress::Internal) => Field::NotUnderstood {
            raw: Some(link.name.clone()),
            reason: format!(
                "{role} tag {} is internal and has no PLC bit address",
                link.name
            ),
        },
        Field::NotUnderstood { .. } => Field::NotUnderstood {
            raw: Some(link.name.clone()),
            reason: format!("{role} tag {} has an unread address", link.name),
        },
    }
}

fn resolve_acknowledge(
    tag_id: Option<[u8; 16]>,
    raw_bit: Option<i64>,
    tags: &HashMap<[u8; 16], TagLink>,
) -> Option<Field<AlarmBit>> {
    let absent = tag_id.is_none() && matches!(raw_bit, None | Some(NO_BIT) | Some(-1));
    if absent {
        None
    } else {
        Some(resolve_bit(tag_id, raw_bit, tags, "acknowledge"))
    }
}

fn parse_alarms(
    table: Option<&Table>,
    class_table: Option<&Table>,
    tags: &HashMap<[u8; 16], TagLink>,
    ctx: &TextContext<'_>,
) -> Result<Vec<Alarm>, Error> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    let classes = parse_classes(class_table, ctx.basics)?;
    let id_column = super::required_column(table, "HmiBitMessageTable", "Id")?;
    let number_column = super::required_column(table, "HmiBitMessageTable", "MessageNumber")?;
    let class_column = super::required_column(table, "HmiBitMessageTable", "MessageClassId")?;
    let trigger_bit_column =
        super::required_column(table, "HmiBitMessageTable", "TriggerBitNumber")?;
    let trigger_tag_column = super::required_column(table, "HmiBitMessageTable", "TriggerTagId")?;
    let ack_tag_column =
        super::required_column(table, "HmiBitMessageTable", "AcknowledgementWriteTagId")?;
    let ack_bit_column =
        super::required_column(table, "HmiBitMessageTable", "AcknowledgementWriteBitNumber")?;
    let text_column = super::required_column(table, "HmiBitMessageTable", "DefaultTextId")?;
    let mut alarms = Vec::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiBitMessageTable", "Id")?;
        if !active_basic(ctx.basics, &id) {
            continue;
        }
        let message_number = integer_at(row, number_column, "HmiBitMessageTable", "MessageNumber")?;
        let class_id = optional_guid_at(row, class_column, "HmiBitMessageTable", "MessageClassId")?;
        let class = match class_id {
            None => Field::NotUnderstood {
                raw: None,
                reason: "no message class is recorded".into(),
            },
            Some(class_id) => match classes.get(&class_id) {
                Some(class) => Field::Understood(AlarmClass {
                    number: class.number,
                    name: class.name.clone(),
                }),
                None => Field::NotUnderstood {
                    raw: None,
                    reason: format!("message class {} is missing", guid_hex(&class_id)),
                },
            },
        };
        let trigger_tag = optional_guid_at(
            row,
            trigger_tag_column,
            "HmiBitMessageTable",
            "TriggerTagId",
        )?;
        let trigger_bit = optional_integer_at(
            row,
            trigger_bit_column,
            "HmiBitMessageTable",
            "TriggerBitNumber",
        )?;
        let trigger = resolve_bit(trigger_tag, trigger_bit, tags, "trigger");
        let ack_tag = optional_guid_at(
            row,
            ack_tag_column,
            "HmiBitMessageTable",
            "AcknowledgementWriteTagId",
        )?;
        let ack_bit = optional_integer_at(
            row,
            ack_bit_column,
            "HmiBitMessageTable",
            "AcknowledgementWriteBitNumber",
        )?;
        let acknowledge = resolve_acknowledge(ack_tag, ack_bit, tags);
        let text_id = optional_guid_at(row, text_column, "HmiBitMessageTable", "DefaultTextId")?;
        let (texts, problems) = texts_by_id(text_id, ctx);
        alarms.push(Alarm {
            message_number,
            number: message_number,
            class,
            trigger,
            acknowledge,
            texts,
            problems,
        });
    }
    alarms.sort_by_key(|alarm| alarm.message_number);
    Ok(alarms)
}

fn parse_ranges(
    table: Option<&Table>,
    basics: &HashMap<[u8; 16], BasicRow>,
) -> Result<HashMap<[u8; 16], Vec<RangeRow>>, Error> {
    let Some(table) = table else {
        return Ok(HashMap::new());
    };
    let id_column = super::required_column(table, "HmiTextImageRangeTable", "Id")?;
    let from_column = super::required_column(table, "HmiTextImageRangeTable", "RangeFrom")?;
    let to_column = super::required_column(table, "HmiTextImageRangeTable", "RangeTo")?;
    let handle_column = super::required_column(table, "HmiTextImageRangeTable", "EntryHandleId")?;
    let mut ranges: HashMap<[u8; 16], Vec<RangeRow>> = HashMap::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiTextImageRangeTable", "Id")?;
        let Some(basic) = basics.get(&id) else {
            continue;
        };
        if !basic.active() {
            continue;
        }
        let Some(parent) = basic.parent else {
            continue;
        };
        let from = i32::try_from(integer_at(
            row,
            from_column,
            "HmiTextImageRangeTable",
            "RangeFrom",
        )?)
        .map_err(|_| Error::InvalidValue {
            table: "HmiTextImageRangeTable",
            column: "RangeFrom",
        })?;
        let to = i32::try_from(integer_at(
            row,
            to_column,
            "HmiTextImageRangeTable",
            "RangeTo",
        )?)
        .map_err(|_| Error::InvalidValue {
            table: "HmiTextImageRangeTable",
            column: "RangeTo",
        })?;
        let handle = optional_guid_at(
            row,
            handle_column,
            "HmiTextImageRangeTable",
            "EntryHandleId",
        )?;
        ranges
            .entry(parent)
            .or_default()
            .push(RangeRow { from, to, handle });
    }
    Ok(ranges)
}

fn parse_text_lists(
    table: Option<&Table>,
    range_table: Option<&Table>,
    ctx: &TextContext<'_>,
) -> Result<Vec<TextList>, Error> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    let mut ranges = parse_ranges(range_table, ctx.basics)?;
    let id_column = super::required_column(table, "HmiTextListTable", "Id")?;
    let mut pending = Vec::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiTextListTable", "Id")?;
        let Some(basic) = ctx.basics.get(&id) else {
            continue;
        };
        if !basic.active() {
            continue;
        }
        let list_type = optional_text_at(table, row, "ListType", "HmiTextListTable")?;
        let list_range = optional_text_at(table, row, "ListRange", "HmiTextListTable")?;
        let mut entries = ranges.remove(&id).unwrap_or_default();
        entries.sort_by_key(|range| (range.from, range.to));
        let entries = entries
            .into_iter()
            .map(|range| {
                let (texts, problems) = texts_by_id(range.handle, ctx);
                TextListEntry {
                    min: range.from,
                    max: range.to,
                    texts,
                    reason: if problems.is_empty() {
                        None
                    } else {
                        Some(problems.join("; "))
                    },
                }
            })
            .collect();
        pending.push((
            basic.name.clone(),
            guid_hex(&id),
            TextList {
                index: 0,
                name: basic.name.clone(),
                list_type,
                list_range,
                entries,
                reason: None,
            },
        ));
    }
    pending.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Ok(pending
        .into_iter()
        .enumerate()
        .map(|(index, (_, _, mut list))| {
            list.index = index;
            list
        })
        .collect())
}

pub(super) fn read_extras(
    db: &mdf::Database<'_>,
    basics: &HashMap<[u8; 16], BasicRow>,
    tags: &HashMap<[u8; 16], TagLink>,
    warnings: &mut Vec<Warning>,
) -> Result<Extras, Error> {
    let language_table = load_table(db, "HmiProjectLanguageTable", warnings)?;
    let text_table = load_table(db, "HmiTextTable", warnings)?;
    let list_table = load_table(db, "HmiTextListTable", warnings)?;
    let range_table = load_table(db, "HmiTextImageRangeTable", warnings)?;
    let class_table = load_table(db, "HmiMessageClassTable", warnings)?;
    let message_table = load_table(db, "HmiBitMessageTable", warnings)?;
    let analog_table = load_table(db, "HmiAnalogMessageTable", warnings)?;
    let system_table = load_table(db, "HmiSystemMessageTable", warnings)?;
    let controller_table = load_table(db, "S7HmiAlarmSMsgTable", warnings)?;

    let languages = parse_languages(language_table.as_ref(), basics)?;
    let text_index = parse_text_index(text_table.as_ref())?;
    let full_texts = resolve_full_text(db, text_table.as_ref(), &languages);
    let text_ctx = TextContext {
        table: text_table.as_ref(),
        index: &text_index,
        full_texts: &full_texts,
        basics,
        languages: &languages,
    };
    let alarms = parse_alarms(
        message_table.as_ref(),
        class_table.as_ref(),
        tags,
        &text_ctx,
    )?;
    let text_lists = parse_text_lists(list_table.as_ref(), range_table.as_ref(), &text_ctx)?;
    Ok(Extras {
        text_table,
        text_index,
        full_texts,
        languages,
        alarms,
        text_lists,
        system_message_count: count_active_rows(
            system_table.as_ref(),
            "HmiSystemMessageTable",
            basics,
        )?,
        analog_alarm_count: count_active_rows(
            analog_table.as_ref(),
            "HmiAnalogMessageTable",
            basics,
        )?,
        controller_alarm_count: count_active_rows(
            controller_table.as_ref(),
            "S7HmiAlarmSMsgTable",
            basics,
        )?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut n: usize, out: &mut Vec<u8>) {
        loop {
            let mut b = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                b |= 0x80;
            }
            out.push(b);
            if n == 0 {
                break;
            }
        }
    }

    fn hashtable_blob(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut out = vec![0u8; 16];
        out.extend_from_slice(b"\x05Start\x11");
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (k, v) in entries {
            out.push(0x0e);
            encode_varint(k.len(), &mut out);
            out.extend_from_slice(k.as_bytes());
            out.push(0x0e);
            encode_varint(v.len(), &mut out);
            out.extend_from_slice(v.as_bytes());
        }
        let end = out.len() as u32;
        out[..4].copy_from_slice(&end.to_le_bytes());
        out.extend_from_slice(b"\x08TypeInfo\0\0\0\0");
        out
    }

    #[test]
    fn decodes_text_hashtable_with_varint_lengths_and_entities() {
        let full = "A".repeat(120) + " <tag> & \"q\"";
        let wrapped = format!(
            "<text>{}</text>",
            "A".repeat(120) + " &lt;tag&gt; &amp; &quot;q&quot;"
        );
        let blob = hashtable_blob(&[("de-DE", &wrapped)]);
        let map = decode_text_hashtable(&blob).unwrap();
        assert_eq!(map.get("de-DE").map(String::as_str), Some(full.as_str()));

        // Truncated or mismatched blobs are refused.
        assert!(decode_text_hashtable(&blob[..10]).is_err());
        let mut bad = blob.clone();
        bad[23] = 2;
        assert!(decode_text_hashtable(&bad).is_err());
    }
}
