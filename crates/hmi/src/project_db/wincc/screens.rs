//! Project layout uses device-local screen numbers. Ownership is by GUID,
//! including when two objects have identical names or rectangles.
use super::*;
use crate::{
    AnimationDetail, Appearance, AppearanceDetail, AppearanceKind, AppearanceRow, EnableDetail,
    MovementDetail, Visibility, VisibilityDetail, WidgetWrap, WidgetWrapKind,
};
use std::collections::{BTreeMap, HashSet};

type Id = [u8; 16];
type Basics = HashMap<Id, BasicRow>;
pub(super) type Issues = BTreeMap<String, usize>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenKind {
    Ordinary,
    Overview,
    Template,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub size: Option<Size>,
    pub device: i64,
    pub device_type: String,
    pub number: i64,
    pub name: String,
    pub kind: ScreenKind,
    pub duplicate_number: bool,
    pub widgets: Vec<Widget>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WidgetKind {
    TextField,
    Button,
    IOField,
    SymbolicIOField,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widget {
    pub captions: Vec<LocalizedText>,
    pub animations: Vec<crate::WidgetWrap>,
    pub tag_index: Option<usize>,
    pub tag_known: bool,
    pub group: Option<String>,
    pub kind: WidgetKind,
    pub name: String,
    pub layer: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

const SCREENS: &str = "HmiScreenTable";
const ITEMS: &str = "HmiScreenItemTable";

pub(super) fn issue(issues: &mut Issues, reason: impl Into<String>) {
    *issues.entry(reason.into()).or_default() += 1;
}

pub(super) fn columns(table: &Table, names: &[&str], issues: &mut Issues) -> bool {
    let mut valid = true;
    for name in names {
        if table.column(name).is_none() {
            issue(
                issues,
                format!(
                    "missing {}.{name} ({} rows)",
                    table.name(),
                    table.rows().len()
                ),
            );
            valid = false;
        }
    }
    valid
}

pub(super) fn load(
    db: &mdf::Database<'_>,
    name: &'static str,
    warnings: &mut Vec<Warning>,
    issues: &mut Issues,
) -> Option<Table> {
    match optional_table(db, name) {
        Ok(Some(table)) => {
            check_row_count(&table, name, warnings);
            Some(table)
        }
        Ok(None) => {
            issue(issues, format!("missing table {name}"));
            None
        }
        Err(e) => {
            issue(issues, format!("{name}: {e}"));
            None
        }
    }
}

pub(super) fn value<'a>(table: &Table, row: &'a Row, key: &str) -> Option<&'a Value> {
    row.get(table.column(key)?)
}

fn screen(table: &Table, row: &Row, basic: &BasicRow) -> Result<Screen, &'static str> {
    let device_type = match value(table, row, "ScreenDeviceType") {
        Some(Value::Text(t)) if t == "AnyDevice" => return Err("unscoped AnyDevice screen"),
        Some(Value::Text(t)) if !t.is_empty() => t.clone(),
        _ => return Err("invalid screen device type"),
    };
    let device = basic.device.ok_or("missing screen device number")?;
    let number = value(table, row, "Number")
        .and_then(Value::as_i64)
        .ok_or("invalid screen number")?;
    // The template and the internal dummy both have -1 on the observed devices.
    let kind = match number {
        1.. => ScreenKind::Ordinary,
        0 => ScreenKind::Overview,
        -1 if basic.name == "Template" => ScreenKind::Template,
        _ => return Err("unsupported internal screen number"),
    };
    Ok(Screen {
        size: None,
        device,
        device_type,
        number,
        kind,
        name: basic.name.clone(),
        duplicate_number: false,
        widgets: Vec::new(),
    })
}

fn widget(table: &Table, row: &Row, basic: &BasicRow) -> Result<Widget, String> {
    let kind = match value(table, row, "HmiSubType") {
        Some(Value::Text(t)) => match t.as_str() {
            "TextField" => WidgetKind::TextField,
            "Button" => WidgetKind::Button,
            "IOField" => WidgetKind::IOField,
            "SymbolicIOField" => WidgetKind::SymbolicIOField,
            _ => return Err(format!("unsupported screen item {t:?}")),
        },
        _ => return Err("missing screen item type".into()),
    };
    let integer = |k| {
        value(table, row, k)
            .and_then(Value::as_i64)
            .ok_or_else(|| format!("invalid screen item {k}"))
    };
    let width = integer("SizeX")?;
    let height = integer("SizeY")?;
    if width < 0 || height < 0 {
        return Err("negative screen item size".into());
    }
    Ok(Widget {
        captions: Vec::new(),
        animations: Vec::new(),
        tag_index: None,
        tag_known: true,
        group: None,
        kind,
        name: basic.name.clone(),
        layer: integer("Layer")?,
        x: integer("LocationX")?,
        y: integer("LocationY")?,
        width,
        height,
    })
}

// Never attach children to an arbitrary row when an object ID is repeated.
fn objects<'a>(
    table: &'a Table,
    basics: &'a Basics,
    issues: &mut Issues,
) -> Vec<(Id, &'a Row, &'a BasicRow)> {
    let mut seen = HashSet::new();
    let mut repeated = HashSet::new();
    let mut rows = Vec::new();
    for row in table.rows() {
        let Some(id) = value(table, row, "Id").and_then(Value::as_guid) else {
            issue(issues, format!("invalid {}.Id", table.name()));
            continue;
        };
        if !seen.insert(id) {
            repeated.insert(id);
            issue(issues, format!("duplicate {}.Id", table.name()));
            continue;
        }
        match basics.get(&id) {
            Some(b) if b.active() => rows.push((id, row, b)),
            None => issue(issues, format!("missing basic object for {}", table.name())),
            _ => {}
        }
    }
    rows.retain(|r| !repeated.contains(&r.0));
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldBinding {
    Known(Option<usize>),
    Unknown,
}

const DYNAMIC: &str = "HmiDynamicTable";

fn bindings(
    db: &mdf::Database<'_>,
    basics: &Basics,
    tags: &HashMap<Id, TagLink>,
    field_ids: &HashSet<Id>,
    warnings: &mut Vec<Warning>,
    issues: &mut Issues,
) -> (HashMap<Id, FieldBinding>, bool) {
    let mut result = HashMap::new();
    let Some(t) = load(db, DYNAMIC, warnings, issues) else {
        return (result, false);
    };
    if !columns(&t, &["Id", "DynamicType", "ByteBlob"], issues) {
        return (result, false);
    }
    let blobs = properties::Blobs::new(db, DYNAMIC_ANIMATION_TABLE);
    for (_, r, basic) in objects(&t, basics, issues) {
        if value(&t, r, "DynamicType").and_then(Value::as_i64) != Some(4) {
            continue;
        }
        let Some(parent) = basic.parent else {
            issue(issues, "missing dynamic parent");
            continue;
        };
        if !field_ids.contains(&parent) {
            continue;
        }
        let tag = match blobs.read(value(&t, r, "ByteBlob")) {
            Ok(p) => {
                if !p.is_process_value() {
                    continue;
                }
                match p.process_tag() {
                    Some(id) => match tags.get(&id) {
                        Some(tag) => FieldBinding::Known(Some(tag.index)),
                        None => FieldBinding::Unknown,
                    },
                    None => FieldBinding::Known(None),
                }
            }
            Err(e) => {
                issue(issues, format!("tag binding: {e}"));
                FieldBinding::Unknown
            }
        };
        if result.insert(parent, tag).is_some() {
            result.insert(parent, FieldBinding::Unknown);
            issue(issues, "multiple tag bindings on one item");
        }
    }
    (result, true)
}

fn caption(
    w: &mut Widget,
    props: Result<properties::Properties, String>,
    extras: &messages::Extras,
    basics: &Basics,
    issues: &mut Issues,
) {
    let p = match props {
        Ok(p) => p,
        Err(e) => {
            issue(issues, format!("widget caption: {e}"));
            return;
        }
    };
    // Runtime displays TextOff for an idle button. TextOn is a separate state.
    let id = if w.kind == WidgetKind::Button {
        p.text_off
    } else {
        p.text
    };
    let ctx = messages::TextContext {
        table: extras.text_table.as_ref(),
        index: &extras.text_index,
        full_texts: &extras.full_texts,
        basics,
        languages: &extras.languages,
    };
    let (captions, problems) = messages::texts_by_id(id, &ctx);
    w.captions = captions;
    for reason in problems {
        issue(issues, format!("widget caption: {reason}"))
    }
}

fn collect_screens(
    db: &mdf::Database<'_>,
    table: &Table,
    basics: &Basics,
    issues: &mut Issues,
    owners: &mut HashMap<Id, usize>,
) -> Vec<Screen> {
    let blobs = properties::Blobs::new(db, SCREENS);
    let mut result: Vec<Screen> = Vec::new();
    let mut numbers: HashMap<_, usize> = HashMap::new();
    for (id, row, basic) in objects(table, basics, issues) {
        match screen(table, row, basic) {
            Ok(mut s) => {
                match blobs
                    .read(value(table, row, "ByteBlob"))
                    .and_then(|p| p.size.ok_or("missing Size".into()))
                {
                    Ok(size) => s.size = Some(size),
                    Err(e) => issue(issues, format!("screen size: {e}")),
                }
                if let Some(first) = numbers.insert((s.device, s.number), result.len()) {
                    s.duplicate_number = true;
                    result[first].duplicate_number = true;
                    issue(
                        issues,
                        format!(
                            "duplicate screen number {} on device {}",
                            s.number, s.device
                        ),
                    );
                }
                owners.insert(id, result.len());
                result.push(s);
            }
            Err(reason) => issue(issues, reason),
        }
    }
    result
}

pub(super) fn read(
    extras: &messages::Extras,
    tags: &HashMap<Id, TagLink>,
    db: &mdf::Database<'_>,
    basic_table: &Table,
    basics: &Basics,
    warnings: &mut Vec<Warning>,
    issues: &mut Issues,
) -> Vec<Screen> {
    let Some(table) = load(db, SCREENS, warnings, issues) else {
        return Vec::new();
    };
    let items = load(db, ITEMS, warnings, issues);
    columns(&table, &["ByteBlob"], issues);
    if let Some(items) = &items {
        columns(items, &["ByteBlob"], issues);
    }
    let valid = columns(&table, &["Id", "Number", "ScreenDeviceType"], issues);
    if !columns(
        basic_table,
        &[
            "DeviceNumber",
            "ParentId",
            "Deleted",
            "Destroyed",
            "Prototype",
        ],
        issues,
    ) || !valid
    {
        return Vec::new();
    }
    let mut owners = HashMap::new();
    let mut result = collect_screens(db, &table, basics, issues, &mut owners);
    if let Some(items) = items
        && columns(
            &items,
            &[
                "Id",
                "HmiSubType",
                "Layer",
                "LocationX",
                "LocationY",
                "SizeX",
                "SizeY",
            ],
            issues,
        )
    {
        let rows = objects(&items, basics, issues);
        let ids: HashSet<_> = rows.iter().map(|r| r.0).collect();
        // Direct Group items on a supported screen allow one level of nested
        // widgets, whose coordinates in WinCC flexible are already absolute.
        let mut group_owners: HashMap<Id, (usize, String)> = HashMap::new();
        for &(id, row, basic) in &rows {
            if matches!(value(&items, row, "HmiSubType"), Some(Value::Text(t)) if t == "Group")
                && let Some(parent) = basic.parent
                && let Some(&index) = owners.get(&parent)
                && basic.device == Some(result[index].device)
            {
                group_owners.insert(id, (index, basic.name.clone()));
            }
        }
        let field_ids: HashSet<_> = rows
            .iter()
            .filter(|(_, row, _)| {
                matches!(
                    value(&items, row, "HmiSubType"),
                    Some(Value::Text(t)) if matches!(t.as_str(), "IOField" | "SymbolicIOField")
                )
            })
            .map(|(id, _, _)| *id)
            .collect();
        let blobs = properties::Blobs::new(db, ITEMS);
        let (bindings, bindings_known) = bindings(db, basics, tags, &field_ids, warnings, issues);
        let mut animations = read_animations(db, basics, tags, warnings, issues);
        for (id, row, basic) in rows {
            if group_owners.contains_key(&id) {
                continue;
            }
            let Some(parent) = basic.parent else {
                issue(issues, "missing item parent");
                continue;
            };
            let (index, group_name) = if let Some(&index) = owners.get(&parent) {
                (index, None)
            } else if let Some((index, name)) = group_owners.get(&parent) {
                (*index, Some(name.clone()))
            } else if ids.contains(&parent) {
                issue(issues, "nested screen item");
                continue;
            } else {
                issue(issues, "item without a supported screen");
                continue;
            };
            let s = &mut result[index];
            if basic.device != Some(s.device) {
                issue(issues, "item device missing or differs from screen");
                continue;
            }
            match widget(&items, row, basic) {
                Ok(mut w) => {
                    w.group = group_name;
                    w.animations = animations.remove(&id).unwrap_or_default();
                    match w.kind {
                        WidgetKind::TextField | WidgetKind::Button => caption(
                            &mut w,
                            blobs.read(value(&items, row, "ByteBlob")),
                            extras,
                            basics,
                            issues,
                        ),
                        WidgetKind::IOField | WidgetKind::SymbolicIOField => {
                            let binding = bindings
                                .get(&id)
                                .copied()
                                .unwrap_or(FieldBinding::Known(None));
                            w.tag_index = match binding {
                                FieldBinding::Known(index) => index,
                                FieldBinding::Unknown => None,
                            };
                            w.tag_known = bindings_known && binding != FieldBinding::Unknown;
                            if w.tag_index.is_none() {
                                issue(issues, "field without a resolved ProcessValue tag")
                            }
                        }
                    }
                    s.widgets.push(w)
                }
                Err(reason) => issue(issues, reason),
            }
        }
    }
    result.sort_by_key(|s| (s.device, s.number));
    result
}

// Project animations (`HmiDynamicTable.DynamicType = 1`): their kind, tag,
// enabled state, and the type and rows of appearance animations.
const DYNAMIC_ANIMATION_TABLE: &str = "HmiDynamicTable";

fn read_animations(
    db: &mdf::Database<'_>,
    basics: &Basics,
    tags: &HashMap<Id, TagLink>,
    warnings: &mut Vec<Warning>,
    issues: &mut Issues,
) -> HashMap<Id, Vec<WidgetWrap>> {
    let mut result: HashMap<Id, Vec<WidgetWrap>> = HashMap::new();
    let Some(table) = load(db, DYNAMIC_ANIMATION_TABLE, warnings, issues) else {
        return result;
    };
    if !columns(&table, &["Id", "DynamicType", "ByteBlob"], issues) {
        return result;
    }
    let blobs = properties::Blobs::new(db, DYNAMIC_ANIMATION_TABLE);
    for (_, row, basic) in objects(&table, basics, issues) {
        if value(&table, row, "DynamicType").and_then(Value::as_i64) != Some(1) {
            continue;
        }
        let Some(parent) = basic.parent else {
            issue(issues, "missing animation parent");
            continue;
        };
        let props = match blobs.read(value(&table, row, "ByteBlob")) {
            Ok(props) => props,
            Err(reason) => {
                issue(issues, format!("animation: {reason}"));
                continue;
            }
        };
        if !props.enabled() {
            // A switched-off animation is not there on the panel either.
            continue;
        }
        let full = props.subtype.as_deref().unwrap_or("");
        let name = full.rsplit('.').next().unwrap_or(full);
        let (tag, tag_index) = match props.trigger {
            Some(id) => match tags.get(&id) {
                Some(link) => (Some(link.name.clone()), Some(link.index)),
                None => (None, None),
            },
            None => (None, None),
        };
        let (kind, detail) = match name {
            "Appearance" => (WidgetWrapKind::Appearance, None),
            "Visibility" => {
                let detail = project_visibility(&props);
                let visible = match &detail {
                    VisibilityDetail::Known(visibility) => Some(visibility.visible),
                    _ => match &props.visibility_state {
                        Some(Ok(0)) => Some(false),
                        Some(Ok(1)) => Some(true),
                        _ => None,
                    },
                };
                (
                    WidgetWrapKind::Visibility { visible },
                    Some(AnimationDetail::Visibility(detail)),
                )
            }
            "ControlEnable" => (
                WidgetWrapKind::Enable,
                Some(AnimationDetail::Enable(project_enable(&props))),
            ),
            "MovementVertical" | "MovementHorizontal" | "MovementDiagonal" | "DirectMovementX"
            | "DirectMovementY" => {
                let detail = project_movement(&props, name);
                (
                    WidgetWrapKind::Movement,
                    Some(AnimationDetail::Movement(detail)),
                )
            }
            other => (
                WidgetWrapKind::Unknown(if other.is_empty() {
                    "?".into()
                } else {
                    other.to_owned()
                }),
                None,
            ),
        };
        let appearance = if matches!(kind, WidgetWrapKind::Appearance) {
            Some(project_appearance(&props))
        } else {
            None
        };
        result.entry(parent).or_default().push(WidgetWrap {
            kind,
            tag,
            tag_index,
            appearance,
            detail,
        });
    }
    result
}

fn project_appearance(props: &properties::Properties) -> AppearanceDetail {
    let kind = match props.appearance_type.as_deref() {
        Some("Integer") => AppearanceKind::Integer,
        Some("Bit") => AppearanceKind::Bit,
        Some("Binary") => AppearanceKind::Binary,
        Some(other) => return AppearanceDetail::Unread(format!("appearance type {other}")),
        None => return AppearanceDetail::Unread("appearance type missing".into()),
    };
    if kind == AppearanceKind::Bit && props.appearance_bit_position != Some(0) {
        let reason = match props.appearance_bit_position {
            Some(position) => format!("bit position {position}"),
            None => "bit position missing".into(),
        };
        return AppearanceDetail::Unread(reason);
    }
    let descriptions = match &props.appearance_descriptions {
        Some(Ok(rows)) => rows,
        Some(Err(reason)) => {
            return AppearanceDetail::Unread(format!("appearance description: {reason}"));
        }
        None => return AppearanceDetail::Unread("appearance rows missing".into()),
    };
    let mut rows = Vec::with_capacity(descriptions.len());
    for description in descriptions {
        let flashing = match description.flashing {
            0 => false,
            2 => true,
            other => return AppearanceDetail::Unread(format!("appearance flashing {other}")),
        };
        rows.push(AppearanceRow {
            from: i64::from(description.range_from),
            to: i64::from(description.range_to),
            foreground: description.foreground,
            background: description.background,
            flashing,
        });
    }
    AppearanceDetail::Known(Appearance { kind, rows })
}

fn project_value(
    value: &Option<std::result::Result<i64, String>>,
    what: &str,
) -> Result<i64, String> {
    match value {
        Some(Ok(value)) => Ok(*value),
        Some(Err(reason)) => Err(format!("{what}: {reason}")),
        None => Err(format!("{what} missing")),
    }
}

fn project_range(
    props: &properties::Properties,
    what: &str,
    require_integer_type: bool,
) -> Result<(i64, i64), String> {
    if require_integer_type {
        match props.detail_data_type.as_deref() {
            Some("Integer") => {}
            Some(other) => return Err(format!("{what} data type {other}")),
            None => return Err(format!("{what} data type missing")),
        }
    }
    let from = project_value(&props.start_value, &format!("{what} start"))?;
    let to = project_value(&props.end_value, &format!("{what} end"))?;
    Ok((from, to))
}

fn project_visibility(props: &properties::Properties) -> VisibilityDetail {
    let visible = match &props.visibility_state {
        Some(Ok(0)) => false,
        Some(Ok(1)) => true,
        Some(Ok(other)) => return VisibilityDetail::Unread(format!("visibility state {other}")),
        Some(Err(reason)) => {
            return VisibilityDetail::Unread(format!("visibility state: {reason}"));
        }
        None => return VisibilityDetail::Unread("visibility state missing".into()),
    };
    let (from, to) = match project_range(props, "visibility", true) {
        Ok(range) => range,
        Err(reason) => return VisibilityDetail::Unread(reason),
    };
    VisibilityDetail::Known(Visibility { visible, from, to })
}

fn project_enable(props: &properties::Properties) -> EnableDetail {
    let enabled = match &props.control_enable_state {
        Some(Ok(0)) => false,
        Some(Ok(1)) => true,
        Some(Ok(other)) => return EnableDetail::Unread(format!("enable state {other}")),
        Some(Err(reason)) => {
            return EnableDetail::Unread(format!("enable state: {reason}"));
        }
        None => return EnableDetail::Unread("enable state missing".into()),
    };
    let (from, to) = match project_range(props, "enable", true) {
        Ok(range) => range,
        Err(reason) => return EnableDetail::Unread(reason),
    };
    EnableDetail::Known { enabled, from, to }
}

fn project_movement(props: &properties::Properties, name: &str) -> MovementDetail {
    if name != "MovementVertical" {
        return MovementDetail::Unproven(format!("movement kind {name} not proven"));
    }
    match &props.movement_type {
        Some(Ok(2)) => {}
        Some(Ok(other)) => {
            return MovementDetail::Unproven(format!("movement kind {other} not proven"));
        }
        Some(Err(reason)) => {
            return MovementDetail::Unread(format!("movement type: {reason}"));
        }
        None => return MovementDetail::Unread("movement type missing".into()),
    }
    let (from, to) = match project_range(props, "movement", false) {
        Ok(range) => range,
        Err(reason) => return MovementDetail::Unread(reason),
    };
    let dx = match project_value(&props.x_position_difference, "movement dx") {
        Ok(value) => value,
        Err(reason) => return MovementDetail::Unread(reason),
    };
    let dy = match project_value(&props.y_position_difference, "movement dy") {
        Ok(value) => value,
        Err(reason) => return MovementDetail::Unread(reason),
    };
    MovementDetail::Known { from, to, dx, dy }
}
