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

pub(super) struct Extras {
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

fn read_localized(
    table: &Table,
    row: &Row,
    languages: &[Language],
) -> (Vec<LocalizedText>, Vec<String>) {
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
                Some(Value::Text(text)) => text.clone(),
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

fn texts_by_id(
    id: Option<[u8; 16]>,
    text_table: Option<&Table>,
    text_index: &HashMap<[u8; 16], usize>,
    basics: &HashMap<[u8; 16], BasicRow>,
    languages: &[Language],
) -> (Vec<LocalizedText>, Vec<String>) {
    let Some(id) = id else {
        return (Vec::new(), vec!["no text row is referenced".into()]);
    };
    let Some(table) = text_table else {
        return (
            Vec::new(),
            vec![format!(
                "text row {} is missing (HmiTextTable is absent)",
                guid_hex(&id)
            )],
        );
    };
    let Some(&position) = text_index.get(&id) else {
        return (
            Vec::new(),
            vec![format!("text row {} is missing", guid_hex(&id))],
        );
    };
    if basics.get(&id).is_some_and(|basic| !basic.active()) {
        return (
            Vec::new(),
            vec![format!(
                "text row {} is a deleted or prototype object",
                guid_hex(&id)
            )],
        );
    }
    read_localized(table, &table.rows()[position], languages)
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
    text_table: Option<&Table>,
    basics: &HashMap<[u8; 16], BasicRow>,
    tags: &HashMap<[u8; 16], TagLink>,
    languages: &[Language],
    text_index: &HashMap<[u8; 16], usize>,
) -> Result<Vec<Alarm>, Error> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    let classes = parse_classes(class_table, basics)?;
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
        if !active_basic(basics, &id) {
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
        let (texts, problems) = texts_by_id(text_id, text_table, text_index, basics, languages);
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
    text_table: Option<&Table>,
    basics: &HashMap<[u8; 16], BasicRow>,
    languages: &[Language],
    text_index: &HashMap<[u8; 16], usize>,
) -> Result<Vec<TextList>, Error> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    let mut ranges = parse_ranges(range_table, basics)?;
    let id_column = super::required_column(table, "HmiTextListTable", "Id")?;
    let mut pending = Vec::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiTextListTable", "Id")?;
        let Some(basic) = basics.get(&id) else {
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
                let (texts, problems) =
                    texts_by_id(range.handle, text_table, text_index, basics, languages);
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
    let alarms = parse_alarms(
        message_table.as_ref(),
        class_table.as_ref(),
        text_table.as_ref(),
        basics,
        tags,
        &languages,
        &text_index,
    )?;
    let text_lists = parse_text_lists(
        list_table.as_ref(),
        range_table.as_ref(),
        text_table.as_ref(),
        basics,
        &languages,
        &text_index,
    )?;
    Ok(Extras {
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
