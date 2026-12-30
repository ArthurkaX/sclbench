//! One small common model of a WinCC flexible `.hmi` project database and a
//! panel file (PDATA.FWX in a `.fwx` or in a supported OP277 ProSave `.psb`
//! backup), so `hmi diff` compares one model against one model rather than
//! every pair of formats.

use super::super::extract::{Input, PanelFile};
use sclbench_hmi::wincc::{Database, Field, Warning};
use sclbench_hmi::{
    Action, AlarmText, DataType, InternalType, RecipeDirection, TagAddress, TagType, TextListValue,
};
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
    /// Reader issues of a `.hmi` project, by reason with counts.
    pub screen_issues: BTreeMap<String, usize>,
    pub event_issues: BTreeMap<String, usize>,
    pub limit_issues: BTreeMap<String, usize>,
    /// Event scripts on project screen items that were not read, when known.
    pub item_scripts_not_read: usize,
    pub item_scripts_known: bool,
    /// Project screen and item names whose event script was not read, so
    /// their panel widget events are left to the count instead of compared.
    pub unread_item_event_keys: std::collections::BTreeSet<(String, String)>,
    /// Reader warnings of a `.hmi` project (for example row-count mismatch).
    pub warnings: Vec<Warning>,
    pub global_events: Vec<EventBinding>,
    pub limits: Vec<Limit>,
    pub recipes: Vec<Recipe>,
    pub exclusions: ProjectExclusions,
    pub not_understood: Vec<NotUnderstood>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcludedDevice {
    pub device: i64,
    pub screens: usize,
    pub widgets: usize,
    pub events: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectExclusions {
    pub devices: Vec<ExcludedDevice>,
    pub template_screens: usize,
    pub template_widgets: usize,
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

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq)]
pub struct EventBinding {
    pub key: String,
    pub trigger: String,
    pub actions: Vec<String>,
    /// Actions before text rendering, used to match compiler wrappers across
    /// formats without parsing the rendered text.
    pub raw_actions: Vec<Action>,
    /// Sections whose action record content is not read, one per action
    /// (including actions nested in a list or security wrapper).
    pub unread_sections: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetRect {
    pub x1: i64,
    pub y1: i64,
    pub x2: i64,
    pub y2: i64,
}

impl WidgetRect {
    pub fn label(&self) -> String {
        format!("{},{}..{},{}", self.x1, self.y1, self.x2, self.y2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetTagModel {
    pub name: String,
    pub address: String,
    pub type_text: String,
    pub via: String,
}

impl WidgetTagModel {
    pub fn label(&self) -> String {
        format!(
            "{} ({}, {}, {})",
            self.name, self.address, self.type_text, self.via
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetWrapModel {
    /// appearance, visibility, enable, movement or mode N.
    pub kind: String,
    /// The tag name, or `None` when the tag was not read.
    pub tag: Option<String>,
    /// The short label, for example `visible by Pump_On`.
    pub label: String,
    /// Unknown project animation names stay named but are not compared.
    pub known: bool,
    pub appearance: Option<sclbench_hmi::AppearanceDetail>,
    pub detail: Option<sclbench_hmi::AnimationDetail>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetModel {
    pub kind: String,
    /// Project widget names are shown but never a difference: panels have none.
    pub name: Option<String>,
    pub rect: Option<WidgetRect>,
    /// Project widget layer; panel widgets do not carry one.
    pub layer: Option<i64>,
    pub captions: Vec<LocalizedText>,
    pub tag: Option<WidgetTagModel>,
    pub tag_known: bool,
    pub text_list: Option<Vec<ListEntry>>,
    pub events: Vec<EventBinding>,
    /// Panel event references that could not be read, naming the section.
    pub unread_events: Vec<String>,
    /// Animations bound to this widget: kind, tag and short label.
    pub wraps: Vec<WidgetWrapModel>,
}

#[derive(Debug, Clone)]
pub struct Screen {
    pub number: Option<u32>,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub size_known: bool,
    pub widgets: usize,
    pub widget_details: Vec<WidgetModel>,
    pub events: Vec<EventBinding>,
}

#[derive(Debug, Clone)]
pub struct Limit {
    #[allow(dead_code)]
    pub index: usize,
    pub name: Option<String>,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub value_type: u32,
    pub min: u32,
    pub max: u32,
    pub min_text: String,
    pub max_text: String,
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

fn action_target(tag_name: &Option<String>, address: &Option<TagAddress>) -> String {
    match (tag_name, address) {
        (Some(name), Some(address)) => format!("{name} ({address})"),
        (Some(name), None) => name.clone(),
        (None, Some(address)) => address.to_string(),
        (None, None) => "?".to_owned(),
    }
}

pub(super) fn event_action_text(action: &Action, screen_names: &BTreeMap<u32, String>) -> String {
    match action {
        Action::ActivateScreen { screen_number } => match screen_names.get(screen_number) {
            Some(name) => format!("ActivateScreen({name})"),
            None => format!("ActivateScreen(#{screen_number})"),
        },
        Action::ActivatePreviousScreen => "ActivatePreviousScreen()".to_owned(),
        Action::SetLanguage { value } => format!("SetLanguage({value})"),
        Action::SetDeviceMode { mode } => format!("SetDeviceMode({mode})"),
        Action::SetBit {
            tag_name, address, ..
        } => format!("SetBit({})", action_target(tag_name, address)),
        Action::ResetBit {
            tag_name, address, ..
        } => format!("ResetBit({})", action_target(tag_name, address)),
        Action::InvertBit {
            tag_name, address, ..
        } => format!("InvertBit({})", action_target(tag_name, address)),
        Action::SetBitInTag {
            tag_name,
            address,
            bit,
            ..
        } => format!("SetBitInTag({}, {bit})", action_target(tag_name, address)),
        Action::ResetBitInTag {
            tag_name,
            address,
            bit,
            ..
        } => format!("ResetBitInTag({}, {bit})", action_target(tag_name, address)),
        Action::InvertBitInTag {
            tag_name,
            address,
            bit,
            ..
        } => format!(
            "InvertBitInTag({}, {bit})",
            action_target(tag_name, address)
        ),
        Action::IncreaseValue {
            tag_name,
            address,
            step,
            ..
        } => format!(
            "IncreaseValue({}, {step})",
            action_target(tag_name, address)
        ),
        Action::DecreaseValue {
            tag_name,
            address,
            step,
            ..
        } => format!(
            "DecreaseValue({}, {step})",
            action_target(tag_name, address)
        ),
        Action::SetTagValue {
            tag_name,
            address,
            value,
            ..
        } => format!("SetValue({}, {value})", action_target(tag_name, address)),
        Action::QuitMessage => "AcknowledgeAlarm()".to_owned(),
        Action::ClearMessages => "ClearMessages()".to_owned(),
        Action::MessageWindow { op, .. } => Action::message_window_label(*op),
        Action::UpdateArea { mode, id, .. } => format!("UpdateArea(mode={mode}, id={id})"),
        Action::RecipeTransfer { direction, .. } => match direction {
            RecipeDirection::ToPlc => "RecipeToPlc()".to_owned(),
            RecipeDirection::FromPlc => "RecipeFromPlc()".to_owned(),
        },
        Action::List(items) => items
            .iter()
            .map(|item| event_action_text(item, screen_names))
            .collect::<Vec<_>>()
            .join("; "),
        Action::Protected { level, inner } => format!(
            "Protected(level={level}, {})",
            event_action_text(inner, screen_names)
        ),
        Action::SecuritySkipped { section, .. } => format!("SecuritySkipped({section})"),
        Action::Other { section, .. } => format!("Other({section})"),
    }
}

fn collect_unread_action_sections(action: &Action, out: &mut Vec<String>) {
    match action {
        Action::Other { section, .. } | Action::SecuritySkipped { section, .. } => {
            out.push(section.clone());
        }
        Action::RecipeTransfer { direction, .. } => out.push(
            match direction {
                RecipeDirection::ToPlc => "FUNC_RECIPE_TO_",
                RecipeDirection::FromPlc => "FUNC_RECIPE_FRO",
            }
            .to_owned(),
        ),
        Action::MessageWindow { .. } => out.push("FUNC_MSGWIN".to_owned()),
        Action::UpdateArea { .. } => out.push("FUNC_UPDATEAREA".to_owned()),
        Action::List(items) => {
            for item in items {
                collect_unread_action_sections(item, out);
            }
        }
        Action::Protected { inner, .. } => collect_unread_action_sections(inner, out),
        Action::ActivateScreen { .. }
        | Action::ActivatePreviousScreen
        | Action::SetLanguage { .. }
        | Action::SetDeviceMode { .. }
        | Action::SetBit { .. }
        | Action::ResetBit { .. }
        | Action::InvertBit { .. }
        | Action::SetBitInTag { .. }
        | Action::ResetBitInTag { .. }
        | Action::InvertBitInTag { .. }
        | Action::IncreaseValue { .. }
        | Action::DecreaseValue { .. }
        | Action::SetTagValue { .. }
        | Action::QuitMessage
        | Action::ClearMessages => {}
    }
}

fn event_bindings(
    bindings: &[sclbench_hmi::KeyBinding],
    screen_names: &BTreeMap<u32, String>,
) -> Vec<EventBinding> {
    bindings
        .iter()
        .map(|binding| {
            let mut unread_sections = Vec::new();
            for action in &binding.actions {
                collect_unread_action_sections(action, &mut unread_sections);
            }
            EventBinding {
                key: match binding.key_name.is_empty() {
                    false => binding.key_name.clone(),
                    true => match binding.slot_id {
                        Some(slot) => format!("slot {slot}"),
                        None => format!("VK_{:02X}", binding.vk),
                    },
                },
                trigger: format!("{} (event {})", binding.edge, binding.event),
                actions: binding
                    .actions
                    .iter()
                    .map(|action| event_action_text(action, screen_names))
                    .collect(),
                raw_actions: binding.actions.clone(),
                unread_sections,
            }
        })
        .collect()
}

fn project_event_bindings(
    bindings: &[sclbench_hmi::wincc::KeyEvent],
    screen_names: &BTreeMap<u32, String>,
) -> Vec<EventBinding> {
    bindings
        .iter()
        .map(|binding| {
            let mut unread_sections = Vec::new();
            for action in &binding.actions {
                collect_unread_action_sections(action, &mut unread_sections);
            }
            EventBinding {
                key: binding.key_name.clone(),
                trigger: match binding.edge {
                    sclbench_hmi::KeyEdge::Press => "press (event 1)",
                    sclbench_hmi::KeyEdge::Release => "release (event 3)",
                }
                .to_owned(),
                actions: binding
                    .actions
                    .iter()
                    .map(|action| event_action_text(action, screen_names))
                    .collect(),
                raw_actions: binding.actions.clone(),
                unread_sections,
            }
        })
        .collect()
}

fn widget_event_bindings(
    key: String,
    events: impl Iterator<Item = (String, Vec<Action>)>,
    screen_names: &BTreeMap<u32, String>,
) -> Vec<EventBinding> {
    events
        .map(|(event, raw_actions)| {
            let mut unread_sections = Vec::new();
            for action in &raw_actions {
                collect_unread_action_sections(action, &mut unread_sections);
            }
            unread_sections.sort();
            unread_sections.dedup();
            EventBinding {
                key: key.clone(),
                trigger: event,
                actions: raw_actions
                    .iter()
                    .map(|action| event_action_text(action, screen_names))
                    .collect(),
                raw_actions,
                unread_sections,
            }
        })
        .collect()
}

fn project_widget(
    widget: &sclbench_hmi::wincc::Widget,
    data: &Database,
    item_events: &[sclbench_hmi::wincc::ItemEvent],
    screen_names: &BTreeMap<u32, String>,
) -> WidgetModel {
    let kind = match widget.kind {
        sclbench_hmi::wincc::WidgetKind::TextField => "TextField",
        sclbench_hmi::wincc::WidgetKind::Button => "Button",
        sclbench_hmi::wincc::WidgetKind::IOField => "IOField",
        sclbench_hmi::wincc::WidgetKind::SymbolicIOField => "SymbolicIOField",
    };
    let rect = widget
        .x
        .checked_add(widget.width)
        .zip(widget.y.checked_add(widget.height))
        .map(|(x2, y2)| WidgetRect {
            x1: widget.x,
            y1: widget.y,
            x2,
            y2,
        });
    let tag = widget
        .tag_index
        .and_then(|index| data.tags.get(index))
        .map(|tag| WidgetTagModel {
            name: tag.name.clone(),
            address: field_text(&tag.address),
            type_text: field_text(&tag.data_type),
            via: "direct".to_owned(),
        });
    WidgetModel {
        kind: kind.to_owned(),
        name: Some(widget.name.clone()),
        rect,
        layer: Some(widget.layer),
        captions: widget
            .captions
            .iter()
            .map(|caption| LocalizedText {
                lcid: caption.lcid,
                language: caption.language.clone(),
                text: caption.text.clone(),
            })
            .collect(),
        tag,
        tag_known: widget.tag_known,
        text_list: None,
        events: widget_event_bindings(
            widget.name.clone(),
            item_events
                .iter()
                .filter(|event| event.item_name == widget.name)
                .map(|event| (event.event_name.clone(), event.actions.clone())),
            screen_names,
        ),
        unread_events: Vec::new(),
        wraps: widget
            .animations
            .iter()
            .map(|animation| WidgetWrapModel {
                kind: animation.kind_label(),
                tag: animation.tag.clone(),
                label: animation.label(),
                known: animation.is_known(),
                appearance: animation.appearance.clone(),
                detail: animation.detail.clone(),
            })
            .collect(),
    }
}

fn limit_bound_label(bound: &Option<Field<String>>) -> String {
    match bound {
        None => "-".to_owned(),
        Some(Field::Understood(value)) => value.clone(),
        Some(Field::NotUnderstood { reason, .. }) => {
            if let Some(name) = reason.strip_prefix("tag reference ") {
                format!("tag reference {name}")
            } else {
                format!("unresolved ({reason})")
            }
        }
    }
}

fn limit_bound_u32(bound: &Option<Field<String>>) -> u32 {
    match bound {
        Some(Field::Understood(value)) => value.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn panel_list_entries(entries: &[sclbench_hmi::TextListEntry]) -> Vec<ListEntry> {
    entries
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
        .collect()
}

fn panel_widget(widget: &sclbench_hmi::Widget, data: &sclbench_hmi::Pdata) -> WidgetModel {
    WidgetModel {
        kind: widget.kind.to_string(),
        name: None,
        rect: widget.rect.map(|rect| WidgetRect {
            x1: i64::from(rect.x1),
            y1: i64::from(rect.y1),
            x2: i64::from(rect.x2),
            y2: i64::from(rect.y2),
        }),
        layer: None,
        captions: match widget.captions.is_empty() {
            false => widget
                .captions
                .iter()
                .map(|caption| LocalizedText {
                    lcid: Some(caption.lcid),
                    language: sclbench_hmi::lcid_name(caption.lcid)
                        .unwrap_or("?")
                        .to_owned(),
                    text: caption.text.clone(),
                })
                .collect(),
            true => vec![LocalizedText {
                lcid: None,
                language: "caption".to_owned(),
                text: widget.caption.clone(),
            }],
        },
        tag: widget.tag.as_ref().map(|tag| WidgetTagModel {
            name: tag.name.clone(),
            address: tag.address.to_string(),
            type_text: tag.data_type.to_string(),
            via: match tag.via {
                sclbench_hmi::BindingVia::Direct => "direct",
                sclbench_hmi::BindingVia::Symbol => "symbol",
            }
            .to_owned(),
        }),
        tag_known: true,
        text_list: widget
            .tag
            .as_ref()
            .and_then(|tag| tag.symb_index)
            .and_then(|index| data.text_lists.iter().find(|list| list.index == index))
            .map(|list| panel_list_entries(&list.entries)),
        events: widget_event_bindings(
            widget_event_key(widget),
            widget
                .events
                .iter()
                .map(|event| (event.event.clone(), event.actions.clone())),
            &panel_screen_names(data),
        ),
        unread_events: widget
            .events_not_read
            .iter()
            .map(|event| {
                format!(
                    "{} in {} event 0x{:08x} not read",
                    event.widget_section, event.section, event.field3
                )
            })
            .collect(),
        wraps: widget
            .wraps
            .iter()
            .map(|wrap| WidgetWrapModel {
                kind: wrap.kind_label(),
                tag: wrap.tag.clone(),
                label: wrap.label(),
                known: wrap.is_known(),
                appearance: wrap.appearance.clone(),
                detail: wrap.detail.clone(),
            })
            .collect(),
    }
}

fn widget_event_key(widget: &sclbench_hmi::Widget) -> String {
    if !widget.caption.trim().is_empty() {
        return widget.caption.trim().replace('\n', "\\n");
    }
    widget.rect.map_or_else(
        || format!("{}[{}]", widget.kind, widget.record_index),
        |rect| format!("({},{},{},{})", rect.x1, rect.y1, rect.x2, rect.y2),
    )
}

fn panel_screen_names(data: &sclbench_hmi::Pdata) -> BTreeMap<u32, String> {
    data.screen_numbers
        .iter()
        .filter_map(|(number, index)| {
            data.screens
                .get(*index)
                .map(|screen| (*number, screen.name.clone()))
        })
        .collect()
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
                entries: panel_list_entries(&list.entries),
                understood: true,
            }
        })
        .collect();
    let mut number_by_screen = BTreeMap::new();
    for (&number, &screen_index) in &data.screen_numbers {
        number_by_screen.entry(screen_index).or_insert(number);
    }
    let screen_names: BTreeMap<u32, String> = data
        .screen_numbers
        .iter()
        .filter_map(|(number, index)| {
            data.screens
                .get(*index)
                .map(|screen| (*number, screen.name.clone()))
        })
        .collect();
    let screens = data
        .screens
        .iter()
        .map(|screen| Screen {
            number: number_by_screen.get(&screen.index).copied(),
            name: screen.name.clone(),
            width: screen.width,
            height: screen.height,
            size_known: true,
            widgets: screen.widgets.len(),
            widget_details: screen
                .widgets
                .iter()
                .map(|widget| panel_widget(widget, data))
                .collect(),
            events: data
                .events
                .by_screen
                .iter()
                .find(|events| events.screen_index == screen.index)
                .map(|events| event_bindings(&events.bindings, &screen_names))
                .unwrap_or_default(),
        })
        .collect();
    let global_events = event_bindings(&data.events.global, &screen_names);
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
                min_text: limit.min.to_string(),
                max_text: limit.max.to_string(),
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
        screen_issues: BTreeMap::new(),
        event_issues: BTreeMap::new(),
        limit_issues: BTreeMap::new(),
        item_scripts_not_read: 0,
        item_scripts_known: true,
        unread_item_event_keys: std::collections::BTreeSet::new(),
        warnings: Vec::new(),
        global_events,
        limits,
        recipes,
        exclusions: ProjectExclusions::default(),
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
    let selected_device = data
        .screens
        .iter()
        .filter(|screen| !matches!(screen.kind, sclbench_hmi::wincc::ScreenKind::Template))
        .map(|screen| screen.device)
        .min()
        .or_else(|| data.screens.first().map(|screen| screen.device))
        .or_else(|| data.events.global.iter().map(|events| events.device).min());
    let mut excluded_devices: BTreeMap<i64, ExcludedDevice> = BTreeMap::new();
    let mut template_screens = 0;
    let mut template_widgets = 0;
    for screen in &data.screens {
        if matches!(screen.kind, sclbench_hmi::wincc::ScreenKind::Template) {
            template_screens += 1;
            template_widgets += screen.widgets.len();
            continue;
        }
        if Some(screen.device) == selected_device {
            continue;
        }
        let entry = excluded_devices
            .entry(screen.device)
            .or_insert_with(|| ExcludedDevice {
                device: screen.device,
                screens: 0,
                widgets: 0,
                events: 0,
            });
        entry.screens += 1;
        entry.widgets += screen.widgets.len();
    }
    for events in &data.events.global {
        if Some(events.device) == selected_device {
            continue;
        }
        excluded_devices
            .entry(events.device)
            .or_insert_with(|| ExcludedDevice {
                device: events.device,
                screens: 0,
                widgets: 0,
                events: 0,
            })
            .events += events.bindings.len();
    }
    for events in &data.events.by_screen {
        if Some(events.device) == selected_device {
            continue;
        }
        excluded_devices
            .entry(events.device)
            .or_insert_with(|| ExcludedDevice {
                device: events.device,
                screens: 0,
                widgets: 0,
                events: 0,
            })
            .events += events.bindings.len();
    }
    let exclusions = ProjectExclusions {
        devices: excluded_devices.into_values().collect(),
        template_screens,
        template_widgets,
    };
    let screen_names: BTreeMap<u32, String> = data
        .screens
        .iter()
        .filter_map(|screen| {
            u32::try_from(screen.number)
                .ok()
                .map(|number| (number, screen.name.clone()))
        })
        .collect();
    let screens = data
        .screens
        .iter()
        .filter(|screen| {
            Some(screen.device) == selected_device
                && !matches!(screen.kind, sclbench_hmi::wincc::ScreenKind::Template)
        })
        .map(|screen| {
            let size = screen.size.as_ref().and_then(|size| {
                Some((
                    u16::try_from(size.width).ok()?,
                    u16::try_from(size.height).ok()?,
                ))
            });
            Screen {
                number: if matches!(screen.kind, sclbench_hmi::wincc::ScreenKind::Overview) {
                    None
                } else {
                    u32::try_from(screen.number).ok()
                },
                name: screen.name.clone(),
                width: size.map_or(0, |size| size.0),
                height: size.map_or(0, |size| size.1),
                size_known: size.is_some(),
                widgets: screen.widgets.len(),
                widget_details: screen
                    .widgets
                    .iter()
                    .map(|widget| {
                        let item_events: Vec<_> = data
                            .events
                            .item_events
                            .iter()
                            .filter(|event| {
                                event.device == screen.device
                                    && event.screen_number == screen.number
                                    && event.item_name == widget.name
                            })
                            .cloned()
                            .collect();
                        project_widget(widget, data, &item_events, &screen_names)
                    })
                    .collect(),
                events: data
                    .events
                    .by_screen
                    .iter()
                    .find(|events| {
                        Some(events.device) == selected_device
                            && events.screen_number == screen.number
                    })
                    .map(|events| project_event_bindings(&events.bindings, &screen_names))
                    .unwrap_or_default(),
            }
        })
        .collect();
    let global_events = data
        .events
        .global
        .iter()
        .find(|events| Some(events.device) == selected_device)
        .map(|events| project_event_bindings(&events.bindings, &screen_names))
        .unwrap_or_default();
    let limits = data
        .limits
        .iter()
        .map(|limit| {
            let tag = data.tags.get(limit.tag_index);
            let min_text = limit_bound_label(&limit.low);
            let max_text = limit_bound_label(&limit.high);
            Limit {
                index: limit.tag_index,
                name: None,
                tag: tag.map(|tag| tag.name.clone()),
                address: tag.map(|tag| field_text(&tag.address)),
                value_type: 0,
                min: limit_bound_u32(&limit.low),
                max: limit_bound_u32(&limit.high),
                min_text: min_text.clone(),
                max_text: max_text.clone(),
                range: format!("{min_text}..{max_text}"),
                auth_level: None,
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
        screens,
        screen_issues: data.screen_issues.clone(),
        event_issues: data.event_issues.clone(),
        limit_issues: data.limit_issues.clone(),
        item_scripts_not_read: data.events.item_scripts_not_read.len(),
        item_scripts_known: data.events.item_scripts_known,
        unread_item_event_keys: data
            .events
            .item_scripts_not_read
            .iter()
            .map(|row| (row.screen_name.clone(), row.item_name.clone()))
            .collect(),
        warnings: data.warnings.clone(),
        global_events,
        limits,
        recipes: Vec::new(),
        exclusions,
        not_understood,
    }
}

fn field_text<T: std::fmt::Display>(field: &Field<T>) -> String {
    field
        .display_text()
        .unwrap_or_else(|| "<missing>".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unread_event_actions_walk_lists_and_keep_section_names_only() {
        let action = Action::Protected {
            level: 1,
            inner: Box::new(Action::List(vec![
                Action::Other {
                    section: "FUNC_SETSYSVAR".into(),
                    index: 3,
                },
                Action::MessageWindow { index: 9, op: 2 },
                Action::RecipeTransfer {
                    direction: RecipeDirection::FromPlc,
                    index: 4,
                },
                Action::SecuritySkipped {
                    section: "FUNC_SETPASSWOR".into(),
                    index: 2,
                },
                Action::UpdateArea {
                    index: 5,
                    mode: 1,
                    id: 7,
                },
                Action::ClearMessages,
                Action::ActivatePreviousScreen,
                Action::SetLanguage { value: -1 },
                Action::SetDeviceMode { mode: 2 },
            ])),
        };
        let mut sections = Vec::new();
        collect_unread_action_sections(&action, &mut sections);
        assert_eq!(
            sections,
            vec![
                "FUNC_SETSYSVAR",
                "FUNC_MSGWIN",
                "FUNC_RECIPE_FRO",
                "FUNC_SETPASSWOR",
                "FUNC_UPDATEAREA"
            ]
        );
    }

    fn project_widget(name: &str) -> sclbench_hmi::wincc::Widget {
        sclbench_hmi::wincc::Widget {
            captions: Vec::new(),
            animations: Vec::new(),
            tag_index: None,
            tag_known: true,
            group: None,
            kind: sclbench_hmi::wincc::WidgetKind::Button,
            name: name.into(),
            layer: 0,
            x: 0,
            y: 0,
            width: 20,
            height: 10,
        }
    }

    fn project_screen(
        device: i64,
        number: i64,
        name: &str,
        kind: sclbench_hmi::wincc::ScreenKind,
        widgets: usize,
    ) -> sclbench_hmi::wincc::Screen {
        sclbench_hmi::wincc::Screen {
            size: Some(sclbench_hmi::wincc::Size {
                width: 320,
                height: 240,
            }),
            device,
            device_type: "Panel".into(),
            number,
            name: name.into(),
            kind,
            duplicate_number: false,
            widgets: (0..widgets)
                .map(|index| project_widget(&format!("W{index}")))
                .collect(),
        }
    }

    fn key_event(key: &str) -> sclbench_hmi::wincc::KeyEvent {
        sclbench_hmi::wincc::KeyEvent {
            key_name: key.into(),
            key_code: 1,
            edge: sclbench_hmi::KeyEdge::Press,
            actions: vec![Action::SetBit {
                tag: None,
                tag_name: Some("T".into()),
                address: None,
            }],
        }
    }

    fn multi_device_database() -> Database {
        Database {
            limits: Vec::new(),
            limit_issues: BTreeMap::new(),
            screens: vec![
                project_screen(1, 1, "Main", sclbench_hmi::wincc::ScreenKind::Ordinary, 1),
                project_screen(
                    1,
                    -1,
                    "Template",
                    sclbench_hmi::wincc::ScreenKind::Template,
                    1,
                ),
                project_screen(2, 1, "Second", sclbench_hmi::wincc::ScreenKind::Ordinary, 2),
            ],
            screen_issues: BTreeMap::new(),
            events: sclbench_hmi::wincc::ProjectEvents {
                global: vec![
                    sclbench_hmi::wincc::GlobalKeyEvents {
                        device: 1,
                        bindings: vec![key_event("F1")],
                    },
                    sclbench_hmi::wincc::GlobalKeyEvents {
                        device: 2,
                        bindings: vec![key_event("F2"), key_event("F3")],
                    },
                ],
                by_screen: vec![sclbench_hmi::wincc::ScreenKeyEvents {
                    device: 2,
                    screen_number: 1,
                    screen_name: "Second".into(),
                    bindings: vec![key_event("F4")],
                }],
                lifecycle_not_read: 0,
                item_events: Vec::new(),
                item_scripts_not_read: Vec::new(),
                item_scripts_known: true,
            },
            event_issues: BTreeMap::new(),
            tags: Vec::new(),
            connections: Vec::new(),
            languages: Vec::new(),
            alarms: Vec::new(),
            text_lists: Vec::new(),
            system_message_count: 0,
            analog_alarm_count: 0,
            controller_alarm_count: 0,
            warnings: Vec::new(),
        }
    }

    fn widget_database(x: i64, layer: i64) -> Database {
        let mut data = multi_device_database();
        data.screens.clear();
        data.events.global.clear();
        data.events.by_screen.clear();
        let mut screen = project_screen(1, 1, "Main", sclbench_hmi::wincc::ScreenKind::Ordinary, 1);
        screen.widgets[0].x = x;
        screen.widgets[0].y = 0;
        screen.widgets[0].width = 10;
        screen.widgets[0].height = 10;
        screen.widgets[0].layer = layer;
        data.screens.push(screen);
        data
    }

    #[test]
    fn project_widget_negative_coordinates_and_layers_are_compared_as_numbers() {
        let a = from_database("synthetic", &widget_database(-1, 3));
        assert_eq!(
            a.screens[0].widget_details[0].rect,
            Some(WidgetRect {
                x1: -1,
                y1: 0,
                x2: 9,
                y2: 10,
            })
        );
        assert_eq!(a.screens[0].widget_details[0].layer, Some(3));
        let shifted = from_database("synthetic", &widget_database(-2, 3));
        let report = crate::hmi::diff::compare::compare(&a, &shifted);
        assert!(report.differs, "{report:?}");
        let screens = report.screens.as_ref().unwrap();
        assert_eq!(screens.differs, 1, "{screens:?}");
        let fields = &screens.differ_rows[0].fields;
        assert!(
            fields.iter().any(|field| {
                field.name.contains("position")
                    && field.a == "-1,0..9,10"
                    && field.b == "-2,0..8,10"
            }),
            "{fields:?}"
        );

        let relaid = from_database("synthetic", &widget_database(-1, 4));
        let report = crate::hmi::diff::compare::compare(&a, &relaid);
        assert!(report.differs, "{report:?}");
        let screens = report.screens.as_ref().unwrap();
        assert_eq!(screens.differs, 1, "{screens:?}");
        let fields = &screens.differ_rows[0].fields;
        assert!(
            fields
                .iter()
                .any(|field| { field.name.contains("layer") && field.a == "3" && field.b == "4" }),
            "{fields:?}"
        );
    }

    #[test]
    fn database_warnings_reach_not_compared_by_table_section_or_general_line() {
        let mut a_data = widget_database(-1, 3);
        a_data.warnings = vec![
            Warning {
                table: "HmiScreenItemTable",
                rows_read: 3,
                catalog_rows: 5,
            },
            Warning {
                table: "FutureTable",
                rows_read: 1,
                catalog_rows: 2,
            },
        ];
        let mut b_data = a_data.clone();
        b_data.warnings.clear();
        let a = from_database("synthetic", &a_data);
        let b = from_database("synthetic", &b_data);
        assert_eq!(a.warnings, a_data.warnings);
        let report = crate::hmi::diff::compare::compare(&a, &b);
        assert!(!report.differs, "{report:?}");
        assert_eq!(report.exit_code, 0);
        assert!(report.not_understood.is_empty());
        let screen = report
            .not_compared
            .iter()
            .find(|row| row.sections == vec!["screens"])
            .expect("screen warning row");
        assert_eq!(screen.only_in, Some("A"));
        assert!(
            screen
                .what
                .contains("table HmiScreenItemTable: 3 rows read, catalog rcrows is 5"),
            "{screen:?}"
        );
        let general = report
            .not_compared
            .iter()
            .find(|row| row.sections.is_empty())
            .expect("general warning row");
        assert_eq!(general.only_in, Some("A"));
        assert!(
            general
                .what
                .contains("table FutureTable: 1 rows read, catalog rcrows is 2"),
            "{general:?}"
        );
    }

    #[test]
    fn other_devices_and_template_content_are_named_not_compared_with_counts() {
        let mut data = multi_device_database();
        let model = from_database("synthetic", &data);
        assert_eq!(model.screens.len(), 1);
        assert_eq!(model.screens[0].name, "Main");
        assert_eq!(model.global_events.len(), 1);
        assert_eq!(
            model.exclusions,
            ProjectExclusions {
                devices: vec![ExcludedDevice {
                    device: 2,
                    screens: 1,
                    widgets: 2,
                    events: 3,
                }],
                template_screens: 1,
                template_widgets: 1,
            }
        );
        let mut clean_data = multi_device_database();
        clean_data.screens.clear();
        clean_data.events.global.clear();
        clean_data.events.by_screen.clear();
        let clean = from_database("synthetic", &clean_data);
        let report = crate::hmi::diff::compare::compare(&model, &clean);
        let device = report
            .not_compared
            .iter()
            .find(|row| row.what.contains("device 2: "))
            .expect("device exclusion row");
        assert!(device.what.contains("1 screen"), "{device:?}");
        assert!(device.what.contains("2 widgets"), "{device:?}");
        assert!(
            device.what.contains("3 key and button bindings"),
            "{device:?}"
        );
        assert_eq!(device.only_in, Some("A"));
        assert_eq!(device.sections, vec!["screens", "events"]);
        let template = report
            .not_compared
            .iter()
            .find(|row| row.what.contains("template screen content: "))
            .expect("template exclusion row");
        assert!(
            template.what.contains("1 template screen, 1 widget"),
            "{template:?}"
        );
        assert_eq!(template.sections, vec!["screens"]);

        // The selected device has no global events: another device's global
        // bindings are not used as their fallback.
        data.events.global.retain(|events| events.device == 2);
        let model = from_database("synthetic", &data);
        assert!(model.global_events.is_empty());
        assert_eq!(model.exclusions.devices[0].events, 3);
    }

    #[test]
    fn project_actions_known_only_by_name_keep_their_unread_sections() {
        let bindings = project_event_bindings(
            &[sclbench_hmi::wincc::KeyEvent {
                key_name: "F1".into(),
                key_code: 1,
                edge: sclbench_hmi::KeyEdge::Press,
                actions: vec![Action::Other {
                    section: "FUNC_SETSYSVAR".into(),
                    index: 0,
                }],
            }],
            &BTreeMap::new(),
        );
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].unread_sections, vec!["FUNC_SETSYSVAR"]);
    }

    #[test]
    fn bit_and_counter_action_text_keeps_their_numbers() {
        let names = BTreeMap::new();
        for (action, expected) in [
            (
                Action::SetBitInTag {
                    tag: None,
                    tag_name: Some("Mode_W".into()),
                    address: None,
                    bit: 3,
                },
                "SetBitInTag(Mode_W, 3)",
            ),
            (
                Action::SetBitInTag {
                    tag: None,
                    tag_name: Some("Mode_W".into()),
                    address: None,
                    bit: 5,
                },
                "SetBitInTag(Mode_W, 5)",
            ),
            (
                Action::ResetBitInTag {
                    tag: None,
                    tag_name: Some("Mode_W".into()),
                    address: None,
                    bit: 7,
                },
                "ResetBitInTag(Mode_W, 7)",
            ),
            (
                Action::InvertBitInTag {
                    tag: None,
                    tag_name: Some("Mode_W".into()),
                    address: None,
                    bit: 9,
                },
                "InvertBitInTag(Mode_W, 9)",
            ),
            (
                Action::IncreaseValue {
                    tag: None,
                    tag_name: Some("Level_SP".into()),
                    address: None,
                    step: 2,
                },
                "IncreaseValue(Level_SP, 2)",
            ),
            (
                Action::DecreaseValue {
                    tag: None,
                    tag_name: Some("Level_SP".into()),
                    address: None,
                    step: -1,
                },
                "DecreaseValue(Level_SP, -1)",
            ),
        ] {
            assert_eq!(event_action_text(&action, &names), expected);
        }
    }

    #[test]
    fn message_window_ops_six_and_seven_are_named_others_stay_numbered() {
        let names = BTreeMap::new();
        for (op, expected) in [
            (6, "ShowAlarmWindow()"),
            (7, "HideAlarmWindow()"),
            (2, "MessageWindow(op=2)"),
        ] {
            assert_eq!(
                event_action_text(&Action::MessageWindow { index: 0, op }, &names),
                expected
            );
        }
    }
}
