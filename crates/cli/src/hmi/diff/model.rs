//! One small common model of a WinCC flexible `.hmi` project database and a
//! panel file (PDATA.FWX in a `.fwx` or in a supported OP277 ProSave `.psb`
//! backup), so `hmi diff` compares one model against one model rather than
//! every pair of formats.

use super::super::extract::{Input, PanelFile};
use sclbench_hmi::wincc::{Database, Field};
use sclbench_hmi::{AlarmText, DataType, InternalType, TagAddress, TagType, TextListValue};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKind {
    Project,
    Fwx,
    Psb,
}

impl FormatKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Project => "hmi-project",
            Self::Fwx => "fwx",
            Self::Psb => "psb",
        }
    }

    pub fn is_panel(self) -> bool {
        matches!(self, Self::Fwx | Self::Psb)
    }
}

#[derive(Debug, Clone)]
pub struct Model {
    pub path: String,
    pub format: FormatKind,
    pub format_text: String,
    pub device: Option<String>,
    pub languages: Vec<Language>,
    pub connections: Vec<Connection>,
    pub tags: Vec<Tag>,
    pub alarms: Vec<Alarm>,
    pub text_lists: Vec<TextList>,
    pub screens: Vec<Screen>,
    pub limits: Vec<Limit>,
    pub recipes: Vec<Recipe>,
    pub not_understood: Vec<NotUnderstood>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub lcid: Option<u16>,
    pub name: String,
}

impl Language {
    pub fn label(&self) -> String {
        language_label(self.lcid, &self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionDetails {
    pub device_index: u16,
    pub network_type: u16,
    pub plc_address: u16,
    pub rack: u8,
    pub slot: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub name: String,
    pub details: Option<ConnectionDetails>,
}

#[derive(Debug, Clone)]
pub struct Tag {
    pub name: String,
    pub address: String,
    pub type_text: String,
    pub connection: Option<String>,
    pub internal: bool,
    pub understood: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalizedText {
    pub lcid: Option<u16>,
    pub language: String,
    pub text: String,
}

impl LocalizedText {
    pub fn key(&self) -> String {
        match self.lcid {
            Some(lcid) => format!("lcid:{lcid:04x}"),
            None => format!("name:{}", self.language),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmBitAddress {
    pub address: String,
    pub connection: Option<String>,
}

impl AlarmBitAddress {
    pub fn differs(&self, other: &Self) -> bool {
        if self.address != other.address {
            return true;
        }
        match (&self.connection, &other.connection) {
            (Some(left), Some(right)) => left != right,
            _ => false,
        }
    }

    pub fn label(&self) -> String {
        match &self.connection {
            Some(connection) => format!("{} (connection {connection})", self.address),
            None => self.address.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Alarm {
    pub number: i64,
    pub trigger: Option<AlarmBitAddress>,
    pub acknowledge: Option<AlarmBitAddress>,
    pub texts: Vec<LocalizedText>,
    pub understood: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListValue {
    Range { min: i32, max: i32 },
    Value(u32),
    Boolean(bool),
    Default,
}

impl std::fmt::Display for ListValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Range { min, max } => write!(f, "range {min}..={max}"),
            Self::Value(value) => write!(f, "value {value}"),
            Self::Boolean(value) => write!(f, "boolean {value}"),
            Self::Default => write!(f, "default"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ListEntry {
    pub value: ListValue,
    pub texts: Vec<LocalizedText>,
}

#[derive(Debug, Clone)]
pub struct TextList {
    pub index: usize,
    pub name: Option<String>,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub entries: Vec<ListEntry>,
    pub understood: bool,
}

#[derive(Debug, Clone)]
pub struct Screen {
    pub number: Option<u32>,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub widgets: usize,
}

#[derive(Debug, Clone)]
pub struct Limit {
    pub index: usize,
    pub name: Option<String>,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub value_type: u32,
    pub min: u32,
    pub max: u32,
    pub range: String,
    pub auth_level: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Recipe {
    pub element: String,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub type_text: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NotUnderstood {
    pub kind: &'static str,
    pub number: Option<i64>,
    pub name: Option<String>,
    pub section: Option<String>,
    pub reason: String,
}

pub fn language_label(lcid: Option<u16>, name: &str) -> String {
    match lcid {
        Some(lcid) => {
            let shown = match sclbench_hmi::lcid_name(lcid) {
                Some(known) if name.is_empty() || name == "?" => known.to_owned(),
                _ => name.to_owned(),
            };
            format!("{shown} (0x{lcid:04x})")
        }
        None => name.to_owned(),
    }
}

pub fn from_input(path: &str, input: Input) -> Model {
    match input {
        Input::Database { data, .. } => from_database(path, &data),
        Input::Panel(panel) => from_panel(path, &panel),
    }
}

fn from_panel(path: &str, panel: &PanelFile) -> Model {
    let data = &panel.data;
    let format = match panel.extraction {
        Some(_) => FormatKind::Psb,
        None => FormatKind::Fwx,
    };
    let format_text = match format {
        FormatKind::Psb => format!("ProSave .psb backup (PDATA.FWX, device {})", data.device),
        _ => format!("PDATA.FWX panel (device {})", data.device),
    };
    let mut not_understood = Vec::new();
    for record in &data.skipped {
        not_understood.push(NotUnderstood {
            kind: "record",
            number: Some(record.index as i64),
            name: None,
            section: Some(record.section.clone()),
            reason: record.reason.clone(),
        });
    }
    let languages = data
        .languages
        .iter()
        .map(|&lcid| Language {
            lcid: Some(lcid),
            name: sclbench_hmi::lcid_name(lcid).unwrap_or("?").to_owned(),
        })
        .collect();
    let connections = data
        .connections
        .iter()
        .map(|connection| Connection {
            name: connection.name.clone(),
            details: Some(ConnectionDetails {
                device_index: connection.device_index,
                network_type: connection.network_type,
                plc_address: connection.plc_address,
                rack: connection.rack,
                slot: connection.slot,
            }),
        })
        .collect();
    let tags = data
        .tags
        .iter()
        .map(|tag| {
            let connection = match tag.connection {
                Some(index) => data
                    .connections
                    .get(usize::from(index))
                    .map(|connection| connection.name.clone()),
                None => None,
            };
            let internal = tag.address == TagAddress::Internal;
            let mut reasons = Vec::new();
            if let TagAddress::Plc(address) = &tag.address
                && let sclbench_hmi::Area::Unknown(code) = address.area
            {
                reasons.push(format!("address: unknown area 0x{code:02x}"));
            }
            if !internal {
                match &tag.data_type {
                    TagType::Plc(DataType::Unknown { sub_type, vt_type }) => reasons.push(format!(
                        "type: unknown PLC data type (sub=0x{sub_type:02x}/vt=0x{vt_type:02x})"
                    )),
                    TagType::Internal(InternalType::Unknown(code)) => {
                        reasons.push(format!("type: unknown internal type 0x{code:02x}"));
                    }
                    _ => {}
                }
            }
            if tag.connection.is_some() && connection.is_none() {
                reasons.push(format!(
                    "connection {} is missing",
                    tag.connection.unwrap_or_default()
                ));
            }
            let reason = (!reasons.is_empty()).then(|| reasons.join("; "));
            if let Some(reason) = &reason {
                not_understood.push(NotUnderstood {
                    kind: "tag",
                    number: Some(tag.index as i64),
                    name: Some(tag.name.clone()),
                    section: None,
                    reason: reason.clone(),
                });
            }
            Tag {
                name: tag.name.clone(),
                address: tag.address.to_string(),
                type_text: tag.data_type.to_string(),
                connection,
                internal,
                understood: reason.is_none(),
            }
        })
        .collect();
    let alarms = data
        .alarms
        .iter()
        .map(|alarm| Alarm {
            number: i64::from(alarm.number),
            trigger: alarm.trigger.as_ref().map(|address| AlarmBitAddress {
                address: address.to_string(),
                connection: None,
            }),
            acknowledge: alarm.acknowledge.as_ref().map(|address| AlarmBitAddress {
                address: address.to_string(),
                connection: None,
            }),
            texts: alarm.texts.iter().map(localized_from_panel).collect(),
            understood: true,
        })
        .collect();
    let text_lists = data
        .text_lists
        .iter()
        .map(|list| {
            let tag = list.tag.and_then(|index| data.tags.get(index));
            TextList {
                index: list.index,
                name: None,
                tag: tag.map(|tag| tag.name.clone()),
                address: tag.map(|tag| tag.address.to_string()),
                entries: list
                    .entries
                    .iter()
                    .map(|entry| ListEntry {
                        value: match entry.value {
                            TextListValue::Default => ListValue::Default,
                            TextListValue::Range { min, max } => ListValue::Range { min, max },
                            TextListValue::Value(value) => ListValue::Value(value),
                            TextListValue::Boolean(value) => ListValue::Boolean(value),
                        },
                        texts: entry.texts.iter().map(localized_from_panel).collect(),
                    })
                    .collect(),
                understood: true,
            }
        })
        .collect();
    let mut number_by_screen = BTreeMap::new();
    for (&number, &screen_index) in &data.screen_numbers {
        number_by_screen.entry(screen_index).or_insert(number);
    }
    let screens = data
        .screens
        .iter()
        .map(|screen| Screen {
            number: number_by_screen.get(&screen.index).copied(),
            name: screen.name.clone(),
            width: screen.width,
            height: screen.height,
            widgets: screen.widgets.len(),
        })
        .collect();
    let limits = data
        .limits
        .iter()
        .map(|limit| {
            let tag = limit.tag.and_then(|index| data.tags.get(index));
            Limit {
                index: limit.index,
                name: limit.name.clone(),
                tag: tag.map(|tag| tag.name.clone()),
                address: tag.map(|tag| tag.address.to_string()),
                value_type: limit.value_type,
                min: limit.min,
                max: limit.max,
                range: limit.range_text(),
                auth_level: limit.auth_level,
            }
        })
        .collect();
    let recipes = data
        .recipes
        .iter()
        .map(|recipe| {
            let tag = recipe.tag.and_then(|index| data.tags.get(index));
            Recipe {
                element: recipe.element.clone(),
                tag: tag.map(|tag| tag.name.clone()),
                address: tag.map(|tag| tag.address.to_string()),
                type_text: tag.map(|tag| tag.data_type.to_string()),
            }
        })
        .collect();
    Model {
        path: path.to_owned(),
        format,
        format_text,
        device: Some(data.device.clone()),
        languages,
        connections,
        tags,
        alarms,
        text_lists,
        screens,
        limits,
        recipes,
        not_understood,
    }
}

fn localized_from_panel<T>(text: &T) -> LocalizedText
where
    T: PanelText,
{
    let lcid = text.lcid();
    LocalizedText {
        lcid: Some(lcid),
        language: sclbench_hmi::lcid_name(lcid).unwrap_or("?").to_owned(),
        text: text.text().to_owned(),
    }
}

trait PanelText {
    fn lcid(&self) -> u16;
    fn text(&self) -> &str;
}

impl PanelText for AlarmText {
    fn lcid(&self) -> u16 {
        self.lcid
    }
    fn text(&self) -> &str {
        &self.text
    }
}

impl PanelText for sclbench_hmi::TextListText {
    fn lcid(&self) -> u16 {
        self.lcid
    }
    fn text(&self) -> &str {
        &self.text
    }
}

fn from_database(path: &str, data: &Database) -> Model {
    let mut not_understood = Vec::new();
    let languages = data
        .languages
        .iter()
        .map(|language| Language {
            lcid: language.lcid,
            name: language.name.clone(),
        })
        .collect();
    let connections = data
        .connections
        .iter()
        .map(|connection| Connection {
            name: connection.name.clone(),
            details: None,
        })
        .collect();
    let tags = data
        .tags
        .iter()
        .map(|tag| {
            let understood = tag.understood();
            let reason = tag.not_understood_reason();
            if let Some(reason) = &reason {
                not_understood.push(NotUnderstood {
                    kind: "tag",
                    number: Some(tag.index as i64),
                    name: Some(tag.name.clone()),
                    section: None,
                    reason: reason.clone(),
                });
            }
            Tag {
                name: tag.name.clone(),
                address: field_text(&tag.address),
                type_text: field_text(&tag.data_type),
                connection: tag.connection.clone(),
                internal: matches!(tag.address, Field::Understood(TagAddress::Internal)),
                understood,
            }
        })
        .collect();
    let alarms = data
        .alarms
        .iter()
        .map(|alarm| {
            let understood = alarm.understood();
            let reason = alarm.not_understood_reason();
            if let Some(reason) = &reason {
                not_understood.push(NotUnderstood {
                    kind: "alarm",
                    number: Some(alarm.number),
                    name: None,
                    section: None,
                    reason: reason.clone(),
                });
            }
            let bit_address = |bit: &sclbench_hmi::wincc::AlarmBit| AlarmBitAddress {
                address: bit.address.to_string(),
                connection: bit
                    .connection_index
                    .and_then(|index| data.connections.get(index))
                    .map(|connection| connection.name.clone()),
            };
            let trigger = match &alarm.trigger {
                Field::Understood(bit) => Some(bit_address(bit)),
                Field::NotUnderstood { .. } => None,
            };
            let acknowledge = match &alarm.acknowledge {
                None => None,
                Some(Field::Understood(bit)) => Some(bit_address(bit)),
                Some(Field::NotUnderstood { .. }) => None,
            };
            Alarm {
                number: alarm.number,
                trigger,
                acknowledge,
                texts: alarm
                    .texts
                    .iter()
                    .map(|text| LocalizedText {
                        lcid: text.lcid,
                        language: text.language.clone(),
                        text: text.text.clone(),
                    })
                    .collect(),
                understood,
            }
        })
        .collect();
    let text_lists = data
        .text_lists
        .iter()
        .map(|list| {
            let mut reasons = Vec::new();
            if let Some(reason) = &list.reason {
                reasons.push(reason.clone());
            }
            for entry in &list.entries {
                if let Some(reason) = &entry.reason {
                    reasons.push(format!("range {}..={}: {reason}", entry.min, entry.max));
                }
            }
            let reason = (!reasons.is_empty()).then(|| reasons.join("; "));
            if let Some(reason) = &reason {
                not_understood.push(NotUnderstood {
                    kind: "text list",
                    number: Some(list.index as i64),
                    name: Some(list.name.clone()),
                    section: None,
                    reason: reason.clone(),
                });
            }
            TextList {
                index: list.index,
                name: Some(list.name.clone()),
                tag: None,
                address: None,
                entries: list
                    .entries
                    .iter()
                    .map(|entry| ListEntry {
                        value: ListValue::Range {
                            min: entry.min,
                            max: entry.max,
                        },
                        texts: entry
                            .texts
                            .iter()
                            .map(|text| LocalizedText {
                                lcid: text.lcid,
                                language: text.language.clone(),
                                text: text.text.clone(),
                            })
                            .collect(),
                    })
                    .collect(),
                understood: reason.is_none(),
            }
        })
        .collect();
    Model {
        path: path.to_owned(),
        format: FormatKind::Project,
        format_text: "WinCC flexible .hmi project database (HmiEs)".to_owned(),
        device: None,
        languages,
        connections,
        tags,
        alarms,
        text_lists,
        screens: Vec::new(),
        limits: Vec::new(),
        recipes: Vec::new(),
        not_understood,
    }
}

fn field_text<T: std::fmt::Display>(field: &Field<T>) -> String {
    field
        .display_text()
        .unwrap_or_else(|| "<missing>".to_owned())
}
