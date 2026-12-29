//! Render tags, alarms, text lists and languages read from a WinCC flexible
//! `.hmi` project database.

use crate::exit::Failure;
use sclbench_hmi::wincc::{
    Alarm, AlarmBit, Database, Field, Language, LocalizedText, Tag, TextList,
};
use serde::Serialize;

const NOT_READ: &str = "screens are not read yet; user administration is never read; Siemens system message texts are counted only";
const NOT_READ_HEADING: &str = "screens";

#[derive(Serialize)]
struct JsonFile<'a> {
    format: &'static str,
    read_only: bool,
    not_read: [&'static str; 1],
    note: &'static str,
    languages: Vec<JsonLanguage<'a>>,
    tag_count: usize,
    not_understood_count: usize,
    alarm_count: usize,
    not_understood_alarm_count: usize,
    text_list_count: usize,
    not_understood_text_list_count: usize,
    text_list_entry_count: usize,
    not_understood_text_list_entry_count: usize,
    system_message_count: usize,
    analog_alarms_not_read: usize,
    controller_alarms_not_read: usize,
    warnings: Vec<JsonWarning>,
    tags: Vec<JsonTag<'a>>,
    alarms: Vec<JsonAlarm<'a>>,
    text_lists: Vec<JsonTextList<'a>>,
}

#[derive(Serialize)]
struct JsonWarning {
    table: &'static str,
    rows_read: usize,
    catalog_rows: u64,
}

#[derive(Serialize)]
struct JsonLanguage<'a> {
    number: i64,
    lcid: Option<u16>,
    name: &'a str,
}

#[derive(Serialize)]
struct JsonLocalizedText<'a> {
    lcid: Option<u16>,
    language: &'a str,
    text: &'a str,
}

#[derive(Serialize)]
struct JsonTag<'a> {
    index: usize,
    name: &'a str,
    address: Option<String>,
    #[serde(rename = "type")]
    type_text: Option<String>,
    length: u32,
    array_count: u32,
    connection: Option<&'a str>,
    comment: &'a str,
    understood: bool,
    reason: Option<String>,
}

#[derive(Serialize)]
struct JsonAlarm<'a> {
    message_number: i64,
    number: i64,
    class_number: Option<i64>,
    class: Option<&'a str>,
    trigger: Option<String>,
    trigger_tag: Option<&'a str>,
    trigger_bit: Option<u32>,
    acknowledge: Option<String>,
    acknowledge_tag: Option<&'a str>,
    acknowledge_bit: Option<u32>,
    texts: Vec<JsonLocalizedText<'a>>,
    understood: bool,
    reason: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum JsonTextListValue {
    Range { min: i32, max: i32 },
}

#[derive(Serialize)]
struct JsonTextListEntry<'a> {
    #[serde(flatten)]
    value: JsonTextListValue,
    texts: Vec<JsonLocalizedText<'a>>,
    understood: bool,
    reason: Option<&'a str>,
}

#[derive(Serialize)]
struct JsonTextList<'a> {
    index: usize,
    name: &'a str,
    list_type: &'a str,
    list_range: &'a str,
    tag: Option<&'a str>,
    address: Option<&'a str>,
    entries: Vec<JsonTextListEntry<'a>>,
    understood: bool,
    reason: Option<&'a str>,
}

pub fn run(data: &Database, json: bool) -> Result<(), Failure> {
    if json {
        outln!("{}", json_document(data)?)
    } else {
        out!("{}", text(data))
    }
}

fn json_document(data: &Database) -> Result<String, Failure> {
    let file = JsonFile {
        format: "WinCC flexible .hmi project database (HmiEs)",
        read_only: true,
        not_read: ["screens"],
        note: NOT_READ,
        languages: data
            .languages
            .iter()
            .map(|language| JsonLanguage {
                number: language.number,
                lcid: language.lcid,
                name: &language.name,
            })
            .collect(),
        tag_count: data.tags.len(),
        not_understood_count: not_understood_count(data),
        alarm_count: data.alarms.len(),
        not_understood_alarm_count: alarm_not_understood_count(data),
        text_list_count: data.text_lists.len(),
        not_understood_text_list_count: text_list_not_understood_count(data),
        text_list_entry_count: text_list_entry_count(data),
        not_understood_text_list_entry_count: text_list_entry_not_understood_count(data),
        system_message_count: data.system_message_count,
        analog_alarms_not_read: data.analog_alarm_count,
        controller_alarms_not_read: data.controller_alarm_count,
        warnings: data
            .warnings
            .iter()
            .map(|warning| JsonWarning {
                table: warning.table,
                rows_read: warning.rows_read,
                catalog_rows: warning.catalog_rows,
            })
            .collect(),
        tags: data.tags.iter().map(json_tag).collect(),
        alarms: data.alarms.iter().map(json_alarm).collect(),
        text_lists: data.text_lists.iter().map(json_text_list).collect(),
    };
    serde_json::to_string_pretty(&file)
        .map_err(|error| Failure::input(format!("cannot write JSON: {error}")))
}

fn not_understood_count(data: &Database) -> usize {
    data.tags.iter().filter(|tag| !tag.understood()).count()
}

fn alarm_not_understood_count(data: &Database) -> usize {
    data.alarms
        .iter()
        .filter(|alarm| !alarm.understood())
        .count()
}

fn text_list_not_understood_count(data: &Database) -> usize {
    data.text_lists
        .iter()
        .filter(|list| !list.understood())
        .count()
}

fn text_list_entry_count(data: &Database) -> usize {
    data.text_lists.iter().map(|list| list.entries.len()).sum()
}

fn text_list_entry_not_understood_count(data: &Database) -> usize {
    data.text_lists
        .iter()
        .flat_map(|list| &list.entries)
        .filter(|entry| !entry.understood())
        .count()
}

fn json_tag(tag: &Tag) -> JsonTag<'_> {
    JsonTag {
        index: tag.index,
        name: &tag.name,
        address: tag.address.display_text(),
        type_text: tag.data_type.display_text(),
        length: tag.length,
        array_count: tag.array_count,
        connection: tag.connection.as_deref(),
        comment: &tag.comment,
        understood: tag.understood(),
        reason: tag.not_understood_reason(),
    }
}

fn json_localized(texts: &[LocalizedText]) -> Vec<JsonLocalizedText<'_>> {
    texts
        .iter()
        .map(|text| JsonLocalizedText {
            lcid: text.lcid,
            language: &text.language,
            text: &text.text,
        })
        .collect()
}

fn understood_bit(field: &Field<AlarmBit>) -> Option<&AlarmBit> {
    match field {
        Field::Understood(bit) => Some(bit),
        Field::NotUnderstood { .. } => None,
    }
}

fn json_alarm(alarm: &Alarm) -> JsonAlarm<'_> {
    let class = match &alarm.class {
        Field::Understood(class) => Some(class),
        Field::NotUnderstood { .. } => None,
    };
    let trigger = understood_bit(&alarm.trigger);
    let acknowledge = alarm.acknowledge.as_ref().and_then(understood_bit);
    JsonAlarm {
        message_number: alarm.message_number,
        number: alarm.number,
        class_number: class.map(|class| class.number),
        class: class.map(|class| class.name.as_str()),
        trigger: trigger.map(|bit| bit.address.to_string()),
        trigger_tag: trigger.map(|bit| bit.tag.as_str()),
        trigger_bit: trigger.map(|bit| bit.bit),
        acknowledge: acknowledge.map(|bit| bit.address.to_string()),
        acknowledge_tag: acknowledge.map(|bit| bit.tag.as_str()),
        acknowledge_bit: acknowledge.map(|bit| bit.bit),
        texts: json_localized(&alarm.texts),
        understood: alarm.understood(),
        reason: alarm.not_understood_reason(),
    }
}

fn json_text_list(list: &TextList) -> JsonTextList<'_> {
    JsonTextList {
        index: list.index,
        name: &list.name,
        list_type: &list.list_type,
        list_range: &list.list_range,
        tag: None,
        address: None,
        entries: list
            .entries
            .iter()
            .map(|entry| JsonTextListEntry {
                value: JsonTextListValue::Range {
                    min: entry.min,
                    max: entry.max,
                },
                texts: json_localized(&entry.texts),
                understood: entry.understood(),
                reason: entry.reason.as_deref(),
            })
            .collect(),
        understood: list.understood(),
        reason: list.reason.as_deref(),
    }
}

fn one_line(text: &str) -> String {
    text.replace('\n', "\\n")
}

fn field_text<T: std::fmt::Display>(field: &Field<T>) -> String {
    field
        .display_text()
        .unwrap_or_else(|| "<missing>".to_string())
}

fn language_label(language: &Language) -> String {
    match language.lcid {
        Some(lcid) => format!("{} (0x{lcid:04x})", language.name),
        None => language.name.clone(),
    }
}

fn text_label(text: &LocalizedText) -> String {
    match text.lcid {
        Some(lcid) => format!("{} (0x{lcid:04x})", text.language),
        None => text.language.clone(),
    }
}

fn bit_text(bit: &AlarmBit) -> String {
    format!("{} bit {} -> {}", bit.tag, bit.bit, bit.address)
}

fn alarm_class_text(alarm: &Alarm) -> String {
    match &alarm.class {
        Field::Understood(class) => format!("{}: {}", class.number, class.name),
        Field::NotUnderstood { .. } => "<not understood>".into(),
    }
}

fn alarm_trigger_text(alarm: &Alarm) -> String {
    match &alarm.trigger {
        Field::Understood(bit) => bit_text(bit),
        Field::NotUnderstood { .. } => "<not understood>".into(),
    }
}

fn alarm_acknowledge_text(alarm: &Alarm) -> String {
    match &alarm.acknowledge {
        None => "none".into(),
        Some(Field::Understood(bit)) => bit_text(bit),
        Some(Field::NotUnderstood { .. }) => "<not understood>".into(),
    }
}

fn text_line(texts: &[LocalizedText]) -> String {
    texts
        .iter()
        .map(|text| format!("{}: \"{}\"", text_label(text), one_line(&text.text)))
        .collect::<Vec<_>>()
        .join(" | ")
}

pub fn text(data: &Database) -> String {
    let mut out = String::new();
    out.push_str("WinCC flexible .hmi project database (read only)\n");
    out.push_str(&format!(
        "Not read yet: {NOT_READ_HEADING}. User administration is never read. Siemens system message texts are counted only.\n"
    ));
    out.push_str(&format!(
        "Siemens system messages: {} (texts not read)\n",
        data.system_message_count
    ));
    out.push_str(&format!(
        "Analog alarms not read: {}; controller alarms not read: {}\n",
        data.analog_alarm_count, data.controller_alarm_count
    ));
    if data.languages.is_empty() {
        out.push_str("Languages: none\n");
    } else {
        let languages: Vec<String> = data.languages.iter().map(language_label).collect();
        out.push_str(&format!("Languages: {}\n", languages.join(", ")));
    }
    for warning in &data.warnings {
        out.push_str(&format!("Warning: {warning}\n"));
    }
    out.push_str(&format!(
        "Tags ({}, {} not understood):\n",
        data.tags.len(),
        not_understood_count(data)
    ));
    for tag in &data.tags {
        let connection = tag.connection.as_deref().unwrap_or("internal");
        out.push_str(&format!(
            "  [{}] {} | {} | {} | length {}, array {} | connection {} | comment: {}",
            tag.index,
            tag.name,
            field_text(&tag.address),
            field_text(&tag.data_type),
            tag.length,
            tag.array_count,
            connection,
            one_line(&tag.comment)
        ));
        if let Some(reason) = tag.not_understood_reason() {
            out.push_str(&format!(" | NOT UNDERSTOOD: {reason}"));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "Text lists ({}, {} not understood, {} entries, {} entries not understood):\n",
        data.text_lists.len(),
        text_list_not_understood_count(data),
        text_list_entry_count(data),
        text_list_entry_not_understood_count(data)
    ));
    for list in &data.text_lists {
        out.push_str(&format!("  [{}] {}", list.index, list.name));
        if let Some(reason) = &list.reason {
            out.push_str(&format!(" | NOT UNDERSTOOD: {reason}"));
        }
        out.push('\n');
        for entry in &list.entries {
            out.push_str(&format!(
                "    range {}..={} | {}",
                entry.min,
                entry.max,
                text_line(&entry.texts)
            ));
            if let Some(reason) = &entry.reason {
                out.push_str(&format!(" | NOT UNDERSTOOD: {reason}"));
            }
            out.push('\n');
        }
    }
    out.push_str(&format!(
        "Alarms ({}, {} not understood):\n",
        data.alarms.len(),
        alarm_not_understood_count(data)
    ));
    for alarm in &data.alarms {
        out.push_str(&format!(
            "  message {}, alarm {} | class {} | trigger {} | acknowledge {}",
            alarm.message_number,
            alarm.number,
            alarm_class_text(alarm),
            alarm_trigger_text(alarm),
            alarm_acknowledge_text(alarm)
        ));
        if let Some(reason) = alarm.not_understood_reason() {
            out.push_str(&format!(" | NOT UNDERSTOOD: {reason}"));
        }
        out.push('\n');
        if !alarm.texts.is_empty() {
            out.push_str(&format!("    {}\n", text_line(&alarm.texts)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_hmi::wincc::{
        Alarm, AlarmBit, AlarmClass, Language, LocalizedText, TextList, TextListEntry, Warning,
    };
    use sclbench_hmi::{Address, Area, DataType, TagAddress, TagType};

    fn tag(index: usize, name: &str, address: Field<TagAddress>, data_type: Field<TagType>) -> Tag {
        Tag {
            index,
            name: name.to_string(),
            address,
            data_type,
            length: 2,
            array_count: 1,
            connection: Some("Line_A".to_string()),
            connection_guid: None,
            connection_index: None,
            comment: "note".to_string(),
        }
    }

    fn localized(lcid: u16, language: &str, text: &str) -> LocalizedText {
        LocalizedText {
            lcid: Some(lcid),
            language: language.to_string(),
            text: text.to_string(),
        }
    }

    fn bit(tag: &str, bit: u32, byte: u16) -> AlarmBit {
        AlarmBit {
            tag: tag.to_string(),
            bit,
            address: Address {
                area: Area::DataBlock(20),
                byte,
                bit: 0,
                width_bits: 1,
                elements: 1,
                sub_type: 0x07,
            },
            connection_index: None,
        }
    }

    fn sample() -> Database {
        Database {
            connections: Vec::new(),
            tags: vec![
                tag(
                    0,
                    "Good",
                    Field::Understood(TagAddress::Internal),
                    Field::Understood(TagType::Internal(sclbench_hmi::InternalType::String)),
                ),
                tag(
                    1,
                    "Bad_Address",
                    Field::NotUnderstood {
                        raw: Some("BOGUS 1".to_string()),
                        reason: "unknown address area or width".to_string(),
                    },
                    Field::Understood(TagType::Plc(DataType::Int)),
                ),
                tag(
                    2,
                    "Missing_Address",
                    Field::NotUnderstood {
                        raw: None,
                        reason: "address row 63 is missing".to_string(),
                    },
                    Field::Understood(TagType::Plc(DataType::Int)),
                ),
            ],
            languages: vec![
                Language {
                    number: 0,
                    lcid: Some(1031),
                    name: "de-DE".into(),
                },
                Language {
                    number: 1,
                    lcid: None,
                    name: "language 1".into(),
                },
            ],
            alarms: vec![
                Alarm {
                    message_number: 7,
                    number: 7,
                    class: Field::Understood(AlarmClass {
                        number: 1,
                        name: "Alarms".into(),
                    }),
                    trigger: Field::Understood(bit("Trigger_Tag", 3, 41)),
                    acknowledge: Some(Field::Understood(bit("Trigger_Tag", 451, 97))),
                    texts: vec![localized(1031, "de-DE", "first")],
                    problems: Vec::new(),
                },
                Alarm {
                    message_number: 8,
                    number: 8,
                    class: Field::NotUnderstood {
                        raw: None,
                        reason: "message class is missing".into(),
                    },
                    trigger: Field::Understood(bit("Trigger_Tag", 0, 41)),
                    acknowledge: None,
                    texts: Vec::new(),
                    problems: vec!["text row 0 is missing".into()],
                },
            ],
            text_lists: vec![TextList {
                index: 0,
                name: "List_A".into(),
                list_type: "TextList".into(),
                list_range: "Decimal".into(),
                entries: vec![
                    TextListEntry {
                        min: 0,
                        max: 0,
                        texts: vec![localized(1031, "de-DE", "off")],
                        reason: None,
                    },
                    TextListEntry {
                        min: 1,
                        max: 1,
                        texts: Vec::new(),
                        reason: Some("text row 1 is missing".into()),
                    },
                ],
                reason: None,
            }],
            system_message_count: 12,
            analog_alarm_count: 2,
            controller_alarm_count: 3,
            warnings: vec![Warning {
                table: "HmiAddressTable",
                rows_read: 4,
                catalog_rows: 99,
            }],
        }
    }

    #[test]
    fn text_counts_and_marks_not_understood_tags_and_warnings() {
        let text = text(&sample());
        assert!(text.contains("Tags (3, 2 not understood):"), "{text}");
        assert!(
            text.contains("Warning: table HmiAddressTable: 4 rows read, catalog rcrows is 99"),
            "{text}"
        );
        assert!(
            text.contains("Bad_Address | BOGUS 1 | Int | length 2, array 1"),
            "{text}"
        );
        assert!(
            text.contains("NOT UNDERSTOOD: address: unknown address area or width"),
            "{text}"
        );
        assert!(
            text.contains("Missing_Address | <missing> | Int | length 2, array 1"),
            "{text}"
        );
        assert!(text.contains("comment: note"), "{text}");
    }

    #[test]
    fn text_shows_languages_alarms_text_lists_and_not_read_notes() {
        let text = text(&sample());
        assert!(text.contains("Not read yet: screens."), "{text}");
        assert!(
            text.contains("Languages: de-DE (0x0407), language 1"),
            "{text}"
        );
        assert!(text.contains("Siemens system messages: 12"), "{text}");
        assert!(
            text.contains("Analog alarms not read: 2; controller alarms not read: 3"),
            "{text}"
        );
        assert!(
            text.contains("Text lists (1, 1 not understood, 2 entries, 1 entries not understood):"),
            "{text}"
        );
        assert!(text.contains("List_A"), "{text}");
        assert!(
            text.contains("range 0..=0 | de-DE (0x0407): \"off\""),
            "{text}"
        );
        assert!(
            text.contains("range 1..=1 |  | NOT UNDERSTOOD: text row 1 is missing"),
            "{text}"
        );
        assert!(text.contains("Alarms (2, 1 not understood):"), "{text}");
        assert!(
            text.contains("message 7, alarm 7 | class 1: Alarms | trigger Trigger_Tag bit 3 -> DB20.DBX41.0 | acknowledge Trigger_Tag bit 451 -> DB20.DBX97.0"),
            "{text}"
        );
        assert!(text.contains("de-DE (0x0407): \"first\""), "{text}");
        assert!(
            text.contains("NOT UNDERSTOOD: class: message class is missing; text row 0 is missing"),
            "{text}"
        );
    }

    #[test]
    fn json_has_counts_raw_text_reason_and_warnings() {
        let Ok(text) = json_document(&sample()) else {
            panic!("cannot render JSON");
        };
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["tag_count"], 3);
        assert_eq!(value["not_understood_count"], 2);
        assert_eq!(value["alarm_count"], 2);
        assert_eq!(value["not_understood_alarm_count"], 1);
        assert_eq!(value["text_list_count"], 1);
        assert_eq!(value["not_understood_text_list_count"], 1);
        assert_eq!(value["text_list_entry_count"], 2);
        assert_eq!(value["not_understood_text_list_entry_count"], 1);
        assert_eq!(value["system_message_count"], 12);
        assert_eq!(value["analog_alarms_not_read"], 2);
        assert_eq!(value["controller_alarms_not_read"], 3);
        assert_eq!(value["warnings"][0]["table"], "HmiAddressTable");
        assert_eq!(value["warnings"][0]["rows_read"], 4);
        assert_eq!(value["warnings"][0]["catalog_rows"], 99);
        assert_eq!(value["not_read"], serde_json::json!(["screens"]));
        assert_eq!(value["languages"][0]["lcid"], 1031);
        assert_eq!(value["languages"][1]["lcid"], serde_json::Value::Null);
        assert_eq!(value["languages"][1]["name"], "language 1");
        assert_eq!(value["alarms"][0]["class_number"], 1);
        assert_eq!(value["alarms"][0]["class"], "Alarms");
        assert_eq!(value["alarms"][0]["trigger"], "DB20.DBX41.0");
        assert_eq!(value["alarms"][0]["trigger_tag"], "Trigger_Tag");
        assert_eq!(value["alarms"][0]["trigger_bit"], 3);
        assert_eq!(value["alarms"][0]["acknowledge"], "DB20.DBX97.0");
        assert_eq!(value["alarms"][0]["understood"], true);
        assert_eq!(value["alarms"][1]["understood"], false);
        assert_eq!(value["text_lists"][0]["name"], "List_A");
        assert_eq!(value["text_lists"][0]["entries"][0]["kind"], "range");
        assert_eq!(value["text_lists"][0]["entries"][0]["min"], 0);
        assert_eq!(
            value["text_lists"][0]["entries"][0]["texts"][0]["lcid"],
            1031
        );
        assert_eq!(value["text_lists"][0]["entries"][1]["understood"], false);
        let bad = &value["tags"][1];
        assert_eq!(bad["name"], "Bad_Address");
        assert_eq!(bad["address"], "BOGUS 1");
        assert_eq!(bad["type"], "Int");
        assert_eq!(bad["understood"], false);
        assert!(
            bad["reason"]
                .as_str()
                .is_some_and(|reason| reason.contains("unknown address area or width"))
        );
        let missing = &value["tags"][2];
        assert!(missing["address"].is_null());
        assert_eq!(missing["type"], "Int");
        assert_eq!(missing["understood"], false);
        assert_eq!(value["tags"][0]["understood"], true);
    }
}
