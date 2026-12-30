//! Project layout uses device-local screen numbers. Ownership is by GUID,
//! including when two objects have identical names or rectangles.
use super::*;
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
    pub tag_index: Option<usize>,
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
        tag_index: None,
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

fn bindings(
    db: &mdf::Database<'_>,
    basics: &Basics,
    tags: &HashMap<Id, TagLink>,
    field_ids: &HashSet<Id>,
    warnings: &mut Vec<Warning>,
    issues: &mut Issues,
) -> HashMap<Id, Option<usize>> {
    const DYNAMIC: &str = "HmiDynamicTable";
    let mut result = HashMap::new();
    let Some(t) = load(db, DYNAMIC, warnings, issues) else {
        return result;
    };
    if !columns(&t, &["Id", "DynamicType", "ByteBlob"], issues) {
        return result;
    }
    let blobs = properties::Blobs::new(db, DYNAMIC);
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
                p.process_tag()
                    .and_then(|id| tags.get(&id))
                    .map(|t| t.index)
            }
            Err(e) => {
                issue(issues, format!("tag binding: {e}"));
                None
            }
        };
        if result.insert(parent, tag).is_some() {
            result.insert(parent, None);
            issue(issues, "multiple tag bindings on one item");
        }
    }
    result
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
        let bindings = bindings(db, basics, tags, &field_ids, warnings, issues);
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
                    match w.kind {
                        WidgetKind::TextField | WidgetKind::Button => caption(
                            &mut w,
                            blobs.read(value(&items, row, "ByteBlob")),
                            extras,
                            basics,
                            issues,
                        ),
                        WidgetKind::IOField | WidgetKind::SymbolicIOField => {
                            w.tag_index = bindings.get(&id).copied().flatten();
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
