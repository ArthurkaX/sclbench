//! JSON and text rendering of a parsed HMI file. The crate's typed data is
//! turned into flat display strings here, where a reader sees them.

use sclbench_hmi::{
    Action, Alarm, AreaPointer, AreaPointerKind, BindingVia, ConnectionS7, DeviceS7, KeyBinding,
    Pdata, Recipe, Screen, SkippedRecord, SystemAreaPointer, Tag, TextList, TextListValue, Widget,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
struct JsonFile<'a> {
    device: &'a str,
    languages: Vec<JsonLanguage>,
    string_count: u32,
    devices: Vec<JsonDevice>,
    connections: Vec<JsonConnection<'a>>,
    tags: Vec<JsonTag<'a>>,
    text_lists: Vec<JsonTextList<'a>>,
    screens: Vec<JsonScreen<'a>>,
    alarms: Vec<JsonAlarm<'a>>,
    recipes: Vec<JsonRecipe<'a>>,
    area_pointers: Vec<JsonAreaPointer<'a>>,
    led_assignments: Vec<JsonLedAssignment<'a>>,
    system_areas: Vec<JsonSystemArea<'a>>,
    screen_numbers: BTreeMap<u32, usize>,
    limits: Vec<JsonLimit<'a>>,
    dynamic_links: Vec<JsonDynamicLink<'a>>,
    events: JsonEvents<'a>,
    picture_count: usize,
    skipped_extras: Vec<JsonSkipped<'a>>,
    skipped: Vec<JsonSkipped<'a>>,
}

#[derive(Serialize)]
struct JsonLanguage {
    lcid: u16,
    name: Option<&'static str>,
}

#[derive(Serialize)]
struct JsonDevice {
    interface: String,
    hmi_address: Option<u8>,
    bus_profile: Option<u8>,
    highest_station: Option<u8>,
    speed_code: u32,
    baudrate: String,
}

#[derive(Serialize)]
struct JsonConnection<'a> {
    name: &'a str,
    device_index: u16,
    network_type: u16,
    plc_address: u16,
    rack: u8,
    slot: u8,
}

#[derive(Serialize)]
struct JsonTag<'a> {
    index: usize,
    name: &'a str,
    address: String,
    #[serde(rename = "type")]
    type_text: String,
    scaling: Option<JsonScale>,
    cycle_ms: u32,
    connection: Option<u8>,
    datalink: Option<usize>,
    area_pointers: &'a [u16],
    auth_level: Option<u32>,
}

#[derive(Serialize)]
struct JsonScale {
    low: f32,
    high: f32,
}

#[derive(Serialize)]
struct JsonScreen<'a> {
    index: usize,
    name: &'a str,
    width: u16,
    height: u16,
    widgets: Vec<JsonWidget<'a>>,
}

#[derive(Serialize)]
struct JsonWidget<'a> {
    record: usize,
    kind: String,
    rect: Option<JsonRect>,
    caption: &'a str,
    captions: Vec<JsonLocalizedText<'a>>,
    tag: Option<JsonWidgetTag>,
    nearby_label: Option<String>,
}

#[derive(Serialize)]
struct JsonRect {
    x1: u16,
    y1: u16,
    x2: u16,
    y2: u16,
}

#[derive(Serialize)]
struct JsonWidgetTag {
    name: String,
    address: String,
    #[serde(rename = "type")]
    type_text: String,
    via: &'static str,
}

#[derive(Serialize)]
struct JsonAlarm<'a> {
    message_number: u16,
    number: u16,
    trigger: Option<String>,
    acknowledge: Option<String>,
    texts: Vec<JsonAlarmText<'a>>,
}

#[derive(Serialize)]
struct JsonAlarmText<'a> {
    lcid: u16,
    language: String,
    text: &'a str,
}

#[derive(Serialize)]
struct JsonRecipe<'a> {
    index: usize,
    element: &'a str,
    tag: Option<&'a str>,
    address: Option<String>,
    #[serde(rename = "type")]
    type_text: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum JsonTextListValue {
    Default,
    Range { min: i32, max: i32 },
    Value { value: u32 },
    Boolean { value: bool },
}

#[derive(Serialize)]
struct JsonTextListEntry<'a> {
    #[serde(flatten)]
    value: JsonTextListValue,
    texts: Vec<JsonLocalizedText<'a>>,
}

#[derive(Serialize)]
struct JsonLocalizedText<'a> {
    lcid: u16,
    language: String,
    text: &'a str,
}

#[derive(Serialize)]
struct JsonTextList<'a> {
    index: usize,
    tag: Option<&'a str>,
    address: Option<String>,
    entries: Vec<JsonTextListEntry<'a>>,
}

#[derive(Serialize)]
struct JsonAreaPointer<'a> {
    index: usize,
    name: &'a str,
    kind: String,
    variable: Option<&'a str>,
    address: Option<String>,
    bits: u16,
}

#[derive(Serialize)]
struct JsonLedAssignment<'a> {
    index: usize,
    name: &'a str,
    tag: Option<&'a str>,
    address: Option<String>,
}

#[derive(Serialize)]
struct JsonSystemArea<'a> {
    source: &'a str,
    record_index: usize,
    name: Option<&'a str>,
    address: String,
}

#[derive(Serialize)]
struct JsonLimit<'a> {
    index: usize,
    name: Option<&'a str>,
    tag: Option<&'a str>,
    address: Option<String>,
    value_type: u32,
    min: u32,
    max: u32,
    range: String,
    auth_level: Option<u32>,
}

#[derive(Serialize)]
struct JsonDynamicLink<'a> {
    index: usize,
    symb_index: usize,
    tag: Option<&'a str>,
    params: [i32; 3],
}

#[derive(Serialize)]
struct JsonEvents<'a> {
    global: Vec<JsonKeyBinding<'a>>,
    by_screen: Vec<JsonScreenEvents<'a>>,
}

#[derive(Serialize)]
struct JsonKeyBinding<'a> {
    entry: usize,
    key_name: &'a str,
    edge: String,
    actions: Vec<String>,
}

#[derive(Serialize)]
struct JsonScreenEvents<'a> {
    screen_index: usize,
    softkey_index: usize,
    uses_global: bool,
    bindings: Vec<JsonKeyBinding<'a>>,
}

#[derive(Serialize)]
struct JsonSkipped<'a> {
    section: &'a str,
    index: usize,
    reason: &'a str,
}

pub fn language_label(lcid: u16) -> String {
    match sclbench_hmi::lcid_name(lcid) {
        Some(name) => format!("{name} (0x{lcid:04x})"),
        None => format!("0x{lcid:04x}"),
    }
}

fn language_short(lcid: u16) -> String {
    sclbench_hmi::lcid_name(lcid).map_or_else(|| format!("0x{lcid:04x}"), str::to_owned)
}

pub fn json(data: &Pdata) -> Result<String, serde_json::Error> {
    let file = JsonFile {
        device: &data.device,
        languages: data
            .languages
            .iter()
            .map(|&lcid| JsonLanguage {
                lcid,
                name: sclbench_hmi::lcid_name(lcid),
            })
            .collect(),
        string_count: data.string_count,
        devices: data
            .devices
            .iter()
            .map(|device: &DeviceS7| JsonDevice {
                interface: device.interface.clone(),
                hmi_address: device.hmi_address,
                bus_profile: device.bus_profile,
                highest_station: device.highest_station,
                speed_code: device.speed_code,
                baudrate: device.baudrate(),
            })
            .collect(),
        connections: data
            .connections
            .iter()
            .map(|connection: &ConnectionS7| JsonConnection {
                name: &connection.name,
                device_index: connection.device_index,
                network_type: connection.network_type,
                plc_address: connection.plc_address,
                rack: connection.rack,
                slot: connection.slot,
            })
            .collect(),
        tags: data.tags.iter().map(tag_json).collect(),
        text_lists: data
            .text_lists
            .iter()
            .map(|list| text_list_json(data, list))
            .collect(),
        screens: data.screens.iter().map(screen_json).collect(),
        alarms: data.alarms.iter().map(alarm_json).collect(),
        recipes: data
            .recipes
            .iter()
            .map(|recipe| recipe_json(data, recipe))
            .collect(),
        area_pointers: data
            .area_pointers
            .iter()
            .map(|pointer| area_pointer_json(data, pointer))
            .collect(),
        led_assignments: data
            .area_pointers
            .iter()
            .filter(|pointer| pointer.kind == AreaPointerKind::Led)
            .map(|pointer| led_assignment_json(data, pointer))
            .collect(),
        system_areas: data
            .system_areas
            .iter()
            .map(|pointer: &SystemAreaPointer| JsonSystemArea {
                source: &pointer.source,
                record_index: pointer.record_index,
                name: pointer.name.as_deref(),
                address: pointer.address.to_string(),
            })
            .collect(),
        screen_numbers: data.screen_numbers.clone(),
        limits: data
            .limits
            .iter()
            .map(|limit| limit_json(data, limit))
            .collect(),
        dynamic_links: data
            .dynamic_links
            .iter()
            .map(|link| JsonDynamicLink {
                index: link.index,
                symb_index: link.symb_index,
                tag: link.tag_name.as_deref().or_else(|| {
                    link.tag
                        .and_then(|index| data.tags.get(index))
                        .map(|tag| tag.name.as_str())
                }),
                params: link.params,
            })
            .collect(),
        events: events_json(data),
        picture_count: data.pictures.len(),
        skipped_extras: skipped_json(&data.skipped_extras),
        skipped: skipped_json(&data.skipped),
    };
    serde_json::to_string_pretty(&file)
}

fn tag_json(tag: &Tag) -> JsonTag<'_> {
    JsonTag {
        index: tag.index,
        name: &tag.name,
        address: tag.address.to_string(),
        type_text: tag.type_text(),
        scaling: tag.scaling.as_ref().map(|scale| JsonScale {
            low: scale.low,
            high: scale.high,
        }),
        cycle_ms: tag.cycle_ms,
        connection: tag.connection,
        datalink: tag.datalink,
        area_pointers: &tag.area_pointers,
        auth_level: tag.auth_level,
    }
}

fn text_list_json<'a>(data: &'a Pdata, list: &'a TextList) -> JsonTextList<'a> {
    let tag = list.tag.and_then(|index| data.tags.get(index));
    JsonTextList {
        index: list.index,
        tag: tag.map(|t| t.name.as_str()),
        address: tag.map(|t| t.address.to_string()),
        entries: list
            .entries
            .iter()
            .map(|entry| JsonTextListEntry {
                value: match entry.value {
                    TextListValue::Default => JsonTextListValue::Default,
                    TextListValue::Range { min, max } => JsonTextListValue::Range { min, max },
                    TextListValue::Value(value) => JsonTextListValue::Value { value },
                    TextListValue::Boolean(value) => JsonTextListValue::Boolean { value },
                },
                texts: entry
                    .texts
                    .iter()
                    .map(|text| JsonLocalizedText {
                        lcid: text.lcid,
                        language: language_short(text.lcid),
                        text: &text.text,
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn screen_json(screen: &Screen) -> JsonScreen<'_> {
    JsonScreen {
        index: screen.index,
        name: &screen.name,
        width: screen.width,
        height: screen.height,
        widgets: screen
            .widgets
            .iter()
            .map(|widget| widget_json(screen, widget))
            .collect(),
    }
}

fn widget_json<'a>(screen: &'a Screen, widget: &'a Widget) -> JsonWidget<'a> {
    JsonWidget {
        record: widget.record_index,
        kind: widget.kind.to_string(),
        rect: widget.rect.map(|rect| JsonRect {
            x1: rect.x1,
            y1: rect.y1,
            x2: rect.x2,
            y2: rect.y2,
        }),
        caption: &widget.caption,
        captions: widget
            .captions
            .iter()
            .map(|caption| JsonLocalizedText {
                lcid: caption.lcid,
                language: language_short(caption.lcid),
                text: &caption.text,
            })
            .collect(),
        tag: widget.tag.as_ref().map(|tag| JsonWidgetTag {
            name: tag.name.clone(),
            address: tag.address.to_string(),
            type_text: tag.data_type.to_string(),
            via: match tag.via {
                BindingVia::Direct => "direct",
                BindingVia::Symbol => "symb",
            },
        }),
        nearby_label: sclbench_hmi::nearby_label(&screen.widgets, widget),
    }
}

fn alarm_json(alarm: &Alarm) -> JsonAlarm<'_> {
    JsonAlarm {
        message_number: alarm.message_number,
        number: alarm.number,
        trigger: alarm.trigger.as_ref().map(ToString::to_string),
        acknowledge: alarm.acknowledge.as_ref().map(ToString::to_string),
        texts: alarm
            .texts
            .iter()
            .map(|text| JsonAlarmText {
                lcid: text.lcid,
                language: language_short(text.lcid),
                text: &text.text,
            })
            .collect(),
    }
}

fn recipe_json<'a>(data: &'a Pdata, recipe: &'a Recipe) -> JsonRecipe<'a> {
    let tag = recipe.tag.and_then(|index| data.tags.get(index));
    JsonRecipe {
        index: recipe.index,
        element: &recipe.element,
        tag: tag.map(|t| t.name.as_str()),
        address: tag.map(|t| t.address.to_string()),
        type_text: tag.map(Tag::type_text),
    }
}

fn area_pointer_json<'a>(data: &'a Pdata, pointer: &'a AreaPointer) -> JsonAreaPointer<'a> {
    let tag = pointer.tag.and_then(|index| data.tags.get(index));
    JsonAreaPointer {
        index: pointer.index,
        name: &pointer.name,
        kind: pointer.kind.to_string(),
        variable: tag.map(|tag| tag.name.as_str()),
        address: tag.map(|tag| tag.address.to_string()),
        bits: pointer.bits,
    }
}

fn led_assignment_json<'a>(data: &'a Pdata, pointer: &'a AreaPointer) -> JsonLedAssignment<'a> {
    let tag = pointer.tag.and_then(|index| data.tags.get(index));
    JsonLedAssignment {
        index: pointer.index,
        name: &pointer.name,
        tag: tag.map(|tag| tag.name.as_str()),
        address: tag.map(|tag| tag.address.to_string()),
    }
}

fn limit_json<'a>(data: &'a Pdata, limit: &'a sclbench_hmi::Limit) -> JsonLimit<'a> {
    let tag = limit.tag.and_then(|index| data.tags.get(index));
    JsonLimit {
        index: limit.index,
        name: limit.name.as_deref(),
        tag: tag.map(|tag| tag.name.as_str()),
        address: tag.map(|tag| tag.address.to_string()),
        value_type: limit.value_type,
        min: limit.min,
        max: limit.max,
        range: limit.range_text(),
        auth_level: limit.auth_level,
    }
}

fn event_action_text(action: &Action, screen_name: &impl Fn(u32) -> Option<String>) -> String {
    match action {
        Action::ActivateScreen { screen_number } => match screen_name(*screen_number) {
            Some(name) => format!("ActivateScreen({screen_number}: {name})"),
            None => action.summary(),
        },
        Action::List(items) => items
            .iter()
            .map(|item| event_action_text(item, screen_name))
            .collect::<Vec<_>>()
            .join("; "),
        Action::Protected { level, inner } => {
            format!(
                "Protected(level={level}, {})",
                event_action_text(inner, screen_name)
            )
        }
        // SecuritySkipped carries only the section name, never the record.
        other => other.summary(),
    }
}

fn key_binding_json<'a>(
    binding: &'a KeyBinding,
    screen_name: &impl Fn(u32) -> Option<String>,
) -> JsonKeyBinding<'a> {
    JsonKeyBinding {
        entry: binding.entry,
        key_name: &binding.key_name,
        edge: binding.edge.to_string(),
        actions: binding
            .actions
            .iter()
            .map(|action| event_action_text(action, screen_name))
            .collect(),
    }
}

fn events_json(data: &Pdata) -> JsonEvents<'_> {
    let screen_by_index: BTreeMap<usize, &Screen> = data
        .screens
        .iter()
        .map(|screen| (screen.index, screen))
        .collect();
    let screen_name = |number: u32| -> Option<String> {
        let &index = data.screen_numbers.get(&number)?;
        screen_by_index
            .get(&index)
            .map(|screen| screen.name.clone())
    };
    JsonEvents {
        global: data
            .events
            .global
            .iter()
            .map(|binding| key_binding_json(binding, &screen_name))
            .collect(),
        by_screen: data
            .events
            .by_screen
            .iter()
            .map(|screen_events| JsonScreenEvents {
                screen_index: screen_events.screen_index,
                softkey_index: screen_events.softkey_index,
                uses_global: screen_events.uses_global,
                bindings: screen_events
                    .bindings
                    .iter()
                    .map(|binding| key_binding_json(binding, &screen_name))
                    .collect(),
            })
            .collect(),
    }
}

fn skipped_json(records: &[SkippedRecord]) -> Vec<JsonSkipped<'_>> {
    records
        .iter()
        .map(|record| JsonSkipped {
            section: &record.section,
            index: record.index,
            reason: &record.reason,
        })
        .collect()
}

fn one_line(text: &str) -> String {
    text.replace('\n', "\\n")
}

pub fn text(data: &Pdata) -> String {
    let mut out = String::new();
    out.push_str(&format!("Device: {}\n", data.device));
    if data.languages.is_empty() {
        out.push_str("Languages: none\n");
    } else {
        let langs: Vec<String> = data
            .languages
            .iter()
            .map(|&lcid| language_label(lcid))
            .collect();
        out.push_str(&format!(
            "Languages: {} ({} strings)\n",
            langs.join(", "),
            data.string_count
        ));
    }
    out.push_str("Connections:\n");
    if data.devices.is_empty() && data.connections.is_empty() {
        out.push_str("  none\n");
    }
    for (index, device) in data.devices.iter().enumerate() {
        out.push_str(&format!("  device {index}: {device}\n"));
    }
    for (index, connection) in data.connections.iter().enumerate() {
        out.push_str(&format!(
            "  connection {index}: \"{}\", device={}, network type={}, PLC address={}, rack={}, slot={}\n",
            connection.name,
            connection.device_index,
            connection.network_type,
            connection.plc_address,
            connection.rack,
            connection.slot
        ));
    }
    let widget_count: usize = data.screens.iter().map(|s| s.widgets.len()).sum();
    let led_count = data
        .area_pointers
        .iter()
        .filter(|pointer| pointer.kind == AreaPointerKind::Led)
        .count();
    out.push_str(&format!(
        "Counts: {} tags, {} text lists, {} LED assignments, {} screens ({} widgets), {} alarms, {} recipes, {} skipped records\n",
        data.tags.len(),
        data.text_lists.len(),
        led_count,
        data.screens.len(),
        widget_count,
        data.alarms.len(),
        data.recipes.len(),
        data.skipped.len()
    ));
    out.push_str(&format!("Tags ({}):\n", data.tags.len()));
    for tag in &data.tags {
        let connection = tag
            .connection
            .map_or_else(|| "internal".into(), |c| format!("connection {c}"));
        let cycle = if tag.cycle_ms > 0 {
            format!("{} ms", tag.cycle_ms)
        } else {
            "-".into()
        };
        let pointers = if tag.area_pointers.is_empty() {
            String::new()
        } else {
            format!(
                " | area pointers [{}]",
                tag.area_pointers
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        out.push_str(&format!(
            "  [{}] {} | {} | {} | {} | {}{}\n",
            tag.index,
            tag.name,
            tag.address,
            tag.type_text(),
            cycle,
            connection,
            pointers
        ));
    }
    out.push_str(&format!("Text lists ({}):\n", data.text_lists.len()));
    for list in &data.text_lists {
        let tag = list.tag.and_then(|index| data.tags.get(index));
        let target = tag.map_or_else(
            || "? | ?".into(),
            |tag| format!("{} | {}", tag.name, tag.address),
        );
        out.push_str(&format!("  [{}] {}\n", list.index, target));
        for entry in &list.entries {
            let texts = entry
                .texts
                .iter()
                .map(|text| {
                    format!(
                        "{}: \"{}\"",
                        language_label(text.lcid),
                        one_line(&text.text)
                    )
                })
                .collect::<Vec<_>>()
                .join(" | ");
            out.push_str(&format!("    {} | {}\n", entry.value, texts));
        }
    }
    out.push_str(&format!("Screens ({}):\n", data.screens.len()));
    for screen in &data.screens {
        out.push_str(&format!(
            "  [{}] {} {}x{}, {} widgets\n",
            screen.index,
            screen.name,
            screen.width,
            screen.height,
            screen.widgets.len()
        ));
        for widget in &screen.widgets {
            let rect = widget.rect.map_or_else(
                || "-".into(),
                |r| format!("({},{},{},{})", r.x1, r.y1, r.x2, r.y2),
            );
            let tag = widget.tag.as_ref().map_or_else(
                || "-".into(),
                |tag| {
                    format!(
                        "{} ({}) {} via {}",
                        tag.name,
                        tag.address,
                        tag.data_type,
                        match tag.via {
                            BindingVia::Direct => "direct",
                            BindingVia::Symbol => "symb",
                        }
                    )
                },
            );
            let nearby = sclbench_hmi::nearby_label(&screen.widgets, widget)
                .map_or_else(String::new, |label| {
                    format!(" nearby=\"{}\"", one_line(&label))
                });
            out.push_str(&format!(
                "    {} rect={} tag={} caption=\"{}\"{}\n",
                widget.kind,
                rect,
                tag,
                one_line(&widget.caption),
                nearby
            ));
        }
    }
    out.push_str(&format!("Alarms ({}):\n", data.alarms.len()));
    for alarm in &data.alarms {
        let trigger = alarm
            .trigger
            .as_ref()
            .map_or_else(|| "none".into(), ToString::to_string);
        let acknowledge = alarm
            .acknowledge
            .as_ref()
            .map_or_else(|| "none".into(), ToString::to_string);
        out.push_str(&format!(
            "  message {}, alarm {}: trigger {}, acknowledge {}\n",
            alarm.message_number, alarm.number, trigger, acknowledge
        ));
        for text in &alarm.texts {
            out.push_str(&format!(
                "    {}: {}\n",
                language_label(text.lcid),
                one_line(&text.text)
            ));
        }
    }
    out.push_str(&format!("LED assignments ({led_count}):\n"));
    for pointer in data
        .area_pointers
        .iter()
        .filter(|pointer| pointer.kind == AreaPointerKind::Led)
    {
        let tag = pointer.tag.and_then(|index| data.tags.get(index));
        let target = tag.map_or_else(
            || "? | ?".into(),
            |tag| format!("{} | {}", tag.name, tag.address),
        );
        out.push_str(&format!(
            "  [{}] {} | {}\n",
            pointer.index, pointer.name, target
        ));
    }
    out.push_str(&format!("Recipes ({}):\n", data.recipes.len()));
    for recipe in &data.recipes {
        let tag = recipe.tag.and_then(|index| data.tags.get(index));
        match tag {
            Some(tag) => out.push_str(&format!(
                "  [{}] {} | {} | {} | {}\n",
                recipe.index,
                recipe.element,
                tag.name,
                tag.address,
                tag.type_text()
            )),
            None => out.push_str(&format!(
                "  [{}] {} | ? | ? | ?\n",
                recipe.index, recipe.element
            )),
        }
    }
    out.push_str(&format!("Skipped records ({}):\n", data.skipped.len()));
    for record in &data.skipped {
        out.push_str(&format!(
            "  {}[{}]: {}\n",
            record.section, record.index, record.reason
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_hmi::{
        Address, Area, DataType, DynamicLink, KeyEdge, Limit, Picture, ScreenEvents, SkippedRecord,
        TagAddress, TagType,
    };

    fn empty_pdata() -> Pdata {
        Pdata {
            device: "Panel".into(),
            languages: Vec::new(),
            string_count: 0,
            devices: Vec::new(),
            connections: Vec::new(),
            tags: Vec::new(),
            symbs: Vec::new(),
            text_lists: Vec::new(),
            image_lists: Vec::new(),
            area_pointers: Vec::new(),
            alarms: Vec::new(),
            screens: Vec::new(),
            screen_numbers: BTreeMap::new(),
            limits: Vec::new(),
            dynamic_links: Vec::new(),
            events: sclbench_hmi::Events {
                global: Vec::new(),
                by_screen: Vec::new(),
            },
            pictures: Vec::new(),
            recipes: Vec::new(),
            system_areas: Vec::new(),
            skipped: Vec::new(),
            skipped_extras: Vec::new(),
        }
    }

    fn plc_address(byte: u16, width_bits: u16) -> Address {
        Address {
            area: Area::DataBlock(1),
            byte,
            bit: 0,
            width_bits,
            elements: 1,
            sub_type: 0,
        }
    }

    #[test]
    fn json_shows_events_limits_links_screen_numbers_and_extras() {
        let mut data = empty_pdata();
        data.tags.push(Tag {
            index: 0,
            name: "Mode".into(),
            address: TagAddress::Plc(plc_address(0, 16)),
            data_type: TagType::Plc(DataType::Int),
            scaling: None,
            cycle_ms: 0,
            connection: None,
            datalink: None,
            area_pointers: Vec::new(),
            auth_level: Some(2),
        });
        data.screens.push(Screen {
            index: 0,
            name: "Main".into(),
            width: 320,
            height: 240,
            widgets: Vec::new(),
        });
        data.screen_numbers.insert(5, 0);
        data.system_areas.push(SystemAreaPointer {
            source: "PLC_LIFE".into(),
            record_index: 0,
            name: Some("Coordination 1".into()),
            address: plc_address(0, 16),
        });
        data.limits.push(Limit {
            index: 2,
            name: Some("Max".into()),
            tag: Some(0),
            value_type: 2,
            min: 10,
            max: 20,
            auth_level: Some(1),
        });
        data.dynamic_links.push(DynamicLink {
            index: 1,
            symb_index: 2,
            tag: Some(0),
            tag_name: Some("Mode".into()),
            params: [1, 2, 3],
        });
        data.events.global.push(KeyBinding {
            entry: 1,
            key_name: "F1".into(),
            vk: 0x70,
            modifier: 0,
            event: 0,
            edge: KeyEdge::Press,
            slot_id: None,
            actions: vec![
                Action::ActivateScreen { screen_number: 5 },
                Action::Protected {
                    level: 2,
                    inner: Box::new(Action::ActivateScreen { screen_number: 5 }),
                },
                Action::SecuritySkipped {
                    section: "FUNC_SETPASSWOR".into(),
                    index: 9,
                },
            ],
        });
        data.events.by_screen.push(ScreenEvents {
            screen_index: 0,
            softkey_index: 1,
            uses_global: false,
            bindings: Vec::new(),
        });
        data.pictures.push(Picture {
            index: 0,
            prefix: 0,
            width: 1,
            height: 1,
            bpp: 1,
            compression: 0,
            colors_used: 0,
            dib: Vec::new(),
        });
        data.skipped_extras.push(SkippedRecord {
            section: "FUNC_LINSCALE".into(),
            index: 0,
            reason: "bad".into(),
        });
        let value: serde_json::Value = serde_json::from_str(&json(&data).unwrap()).unwrap();
        assert_eq!(value["screen_numbers"]["5"], 0);
        assert_eq!(value["picture_count"], 1);
        assert_eq!(value["limits"][0]["tag"], "Mode");
        assert_eq!(value["limits"][0]["range"], "10..20");
        assert_eq!(value["limits"][0]["name"], "Max");
        assert_eq!(value["limits"][0]["auth_level"], 1);
        assert_eq!(value["tags"][0]["auth_level"], 2);
        assert_eq!(value["system_areas"][0]["source"], "PLC_LIFE");
        assert_eq!(value["system_areas"][0]["record_index"], 0);
        assert_eq!(value["system_areas"][0]["name"], "Coordination 1");
        assert_eq!(value["system_areas"][0]["address"], "DB1.DBW0");
        assert_eq!(value["dynamic_links"][0]["symb_index"], 2);
        assert_eq!(value["dynamic_links"][0]["tag"], "Mode");
        assert_eq!(
            value["dynamic_links"][0]["params"],
            serde_json::json!([1, 2, 3])
        );
        assert_eq!(value["events"]["global"][0]["key_name"], "F1");
        assert_eq!(value["events"]["global"][0]["edge"], "press");
        assert_eq!(
            value["events"]["global"][0]["actions"][0],
            "ActivateScreen(5: Main)"
        );
        assert_eq!(
            value["events"]["global"][0]["actions"][1],
            "Protected(level=2, ActivateScreen(5: Main))"
        );
        assert_eq!(
            value["events"]["global"][0]["actions"][2],
            "SecuritySkipped(FUNC_SETPASSWOR)"
        );
        assert_eq!(value["events"]["by_screen"][0]["screen_index"], 0);
        assert_eq!(value["events"]["by_screen"][0]["uses_global"], false);
        assert_eq!(value["skipped_extras"][0]["section"], "FUNC_LINSCALE");
        assert!(!json(&data).unwrap().contains("\"index\":9"));
    }
}
