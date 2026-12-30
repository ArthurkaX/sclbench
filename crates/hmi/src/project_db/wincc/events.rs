//! Key events of screens and the global template (`DynamicType = 2`
//! event scripts). The scripts are read through typed table references and
//! the bounded property envelope; blobs are never searched for tokens.

use super::screens::{Issues, columns, issue, value};
use super::{BasicRow, TagLink};
use crate::project_db::mdf::{self, Row, Table, Value};
use crate::{Action, KeyEdge, TagAddress};
use std::collections::{BTreeMap, HashMap, HashSet};

type Id = [u8; 16];

const DYNAMIC: &str = "HmiDynamicTable";
const SCREEN: &str = "HmiScreenTable";
const ITEM: &str = "HmiScreenItemTable";
const FUNCTION_LIST: &str = "HmiFunctionListTable";
const FUNCTION_ENTRY: &str = "HmiFunctionListEntryTable";
const PARAMETER: &str = "HmiParameterInstanceTable";
const SYSTEM_FUNCTION: &str = "HmiSystemFunctionTable";

#[derive(Debug, Clone, PartialEq)]
pub struct KeyEvent {
    pub key_name: String,
    pub key_code: u32,
    pub edge: KeyEdge,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenKeyEvents {
    pub device: i64,
    pub screen_number: i64,
    pub screen_name: String,
    pub bindings: Vec<KeyEvent>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlobalKeyEvents {
    pub device: i64,
    pub bindings: Vec<KeyEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemScriptNotRead {
    pub device: i64,
    pub screen_number: i64,
    pub screen_name: String,
    pub item_name: String,
    pub event_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemEvent {
    pub device: i64,
    pub screen_number: i64,
    pub screen_name: String,
    pub item_name: String,
    pub event_name: String,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectEvents {
    pub global: Vec<GlobalKeyEvents>,
    pub by_screen: Vec<ScreenKeyEvents>,
    /// Event scripts on screens that are lifecycle events (GenerateScreen,
    /// ClearScreen) rather than key events.
    pub lifecycle_not_read: usize,
    /// Read event scripts on screen items (buttons and fields), one binding
    /// each; a SetBitWhileKeyPressed press adds its release binding too.
    pub item_events: Vec<ItemEvent>,
    /// Event scripts on screen items that were not read, one row each.
    pub item_scripts_not_read: Vec<ItemScriptNotRead>,
    /// Whether the event tables were readable enough to know the item script
    /// count; false means the count is unknown.
    pub item_scripts_known: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum NativeValue {
    Signed(i32),
    Unsigned(u32),
    Float(f64),
}

impl NativeValue {
    fn is_zero(self) -> bool {
        match self {
            Self::Signed(value) => value == 0,
            Self::Unsigned(value) => value == 0,
            Self::Float(value) => value == 0.0,
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Self::Signed(value) => f64::from(value),
            Self::Unsigned(value) => f64::from(value),
            Self::Float(value) => value,
        }
    }

    fn as_i32(self) -> Option<i32> {
        match self {
            Self::Signed(value) => Some(value),
            Self::Unsigned(value) => i32::try_from(value).ok(),
            Self::Float(_) => None,
        }
    }

    fn as_u32(self) -> Option<u32> {
        match self {
            Self::Signed(value) => u32::try_from(value).ok(),
            Self::Unsigned(value) => Some(value),
            Self::Float(_) => None,
        }
    }
}

#[derive(Default)]
struct BlobFields {
    parent_properties: Option<String>,
    key_code: Option<i32>,
    native_value: Option<NativeValue>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (head, tail) = self.0.split_at_checked(n).ok_or("truncated property")?;
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        self.take(N)?
            .try_into()
            .map_err(|_| "short property".into())
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn string(&mut self) -> Result<&'a str, String> {
        let n = self.byte()?;
        if n >= 128 {
            return Err("unsupported string length".into());
        }
        std::str::from_utf8(self.take(n.into())?).map_err(|_| "invalid property text".into())
    }

    fn expect(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.take(bytes.len())? != bytes {
            return Err("unexpected property format".into());
        }
        Ok(())
    }

    fn skip_property(&mut self, code: u8) -> Result<(), String> {
        let n = match code {
            0 => 0,
            // 0x18 is a class name (ComponentInfo) that some databases store as text.
            14 | 0x18 => {
                self.string()?;
                return Ok(());
            }
            0xfe => {
                let n = self.word()? as usize;
                self.take(n)?;
                return Ok(());
            }
            12 => 1,
            5 | 9 | 0x15 => 4,
            0xff => 5,
            0x14 | 0x1a => 8,
            0x13 => 20,
            _ => return Err(format!("unsupported property type 0x{code:02x}")),
        };
        self.take(n)?;
        Ok(())
    }
}

fn decode_blob(bytes: &[u8]) -> Result<BlobFields, String> {
    let mut stream = Reader(bytes);
    let end = stream.word()? as usize;
    stream.expect(&[0; 12])?;
    stream.expect(b"\x05Start\x05")?;
    let count = stream.word()?;
    let body_len = end.checked_sub(27).ok_or("invalid property end")?;
    let mut props = Reader(stream.take(body_len)?);
    stream.expect(b"\x08TypeInfo")?;
    if stream.0.iter().any(|byte| *byte != 0) {
        return Err("trailing bytes after property type info".into());
    }
    let mut names = HashSet::new();
    let mut fields = BlobFields::default();
    for _ in 0..count {
        props.expect(&[14])?;
        let name = props.string()?;
        if !names.insert(name) {
            return Err("duplicate property".into());
        }
        let code = props.byte()?;
        match (name, code) {
            ("ParentProperties", 0x12) => {
                props.expect(&[1, 0, 0, 0, 14])?;
                fields.parent_properties = Some(props.string()?.to_owned());
            }
            ("KeyCode", 0x05) => {
                fields.key_code = Some(i32::from_le_bytes(props.array()?));
            }
            ("NativeValue", 0x05) => {
                fields.native_value = Some(NativeValue::Signed(i32::from_le_bytes(props.array()?)));
            }
            ("NativeValue", 0x09) => {
                fields.native_value =
                    Some(NativeValue::Unsigned(u32::from_le_bytes(props.array()?)));
            }
            ("NativeValue", 0x0a) => {
                fields.native_value = Some(NativeValue::Float(f64::from_le_bytes(props.array()?)));
            }
            (_, other) => props.skip_property(other)?,
        }
    }
    if !props.0.is_empty() {
        return Err("property count mismatch".into());
    }
    Ok(fields)
}

struct Blobs<'a> {
    lobs: Result<mdf::Lobs<'a>, mdf::Error>,
}

impl<'a> Blobs<'a> {
    fn new(db: &mdf::Database<'a>, table: &str) -> Self {
        Self {
            lobs: db.lobs(table),
        }
    }

    fn bytes(&self, v: Option<&Value>) -> Result<Vec<u8>, String> {
        match v {
            Some(Value::Bytes(bytes)) => Ok(bytes.clone()),
            Some(Value::LobPointer(pointer)) => self
                .lobs
                .as_ref()
                .map_err(ToString::to_string)?
                .read(pointer)
                .map(|bytes| bytes.to_vec())
                .map_err(|error| error.to_string()),
            _ => Err("missing ByteBlob".into()),
        }
    }
}

fn key_name(code: i32) -> Option<String> {
    let code = u32::try_from(code).ok()?;
    let name = match code {
        165 => "ENTER",
        177 => "ACK",
        178 => "ESC",
        200 => "F1",
        201 => "F3",
        202 => "F5",
        203 => "F7",
        210 => "F2",
        211 => "F4",
        212 => "F6",
        213 => "F8",
        220 => "F9",
        221 => "F10",
        222 => "F11",
        223 => "F12",
        224 => "F13",
        225 => "F14",
        300..=309 => return Some(format!("K{}", code - 299)),
        _ => return None,
    };
    Some(name.into())
}

fn active_rows_checked<'a>(
    table: &'a Table,
    basics: &'a HashMap<Id, BasicRow>,
    issues: &mut Issues,
) -> (Vec<(Id, &'a Row, &'a BasicRow)>, bool) {
    let mut seen = HashSet::new();
    let mut repeated = HashSet::new();
    let mut rows = Vec::new();
    let mut refused = false;
    for row in table.rows() {
        let Some(id) = value(table, row, "Id").and_then(Value::as_guid) else {
            refused = true;
            issue(issues, format!("invalid {}.Id", table.name()));
            continue;
        };
        if !seen.insert(id) {
            refused = true;
            repeated.insert(id);
            issue(issues, format!("duplicate {}.Id", table.name()));
            continue;
        }
        match basics.get(&id) {
            Some(basic) if basic.active() => rows.push((id, row, basic)),
            None => {
                refused = true;
                issue(issues, format!("missing basic object for {}", table.name()));
            }
            _ => {}
        }
    }
    rows.retain(|row| !repeated.contains(&row.0));
    (rows, refused)
}

fn active_rows<'a>(
    table: &'a Table,
    basics: &'a HashMap<Id, BasicRow>,
    issues: &mut Issues,
) -> Vec<(Id, &'a Row, &'a BasicRow)> {
    active_rows_checked(table, basics, issues).0
}

fn event_table(db: &mdf::Database<'_>, name: &'static str, issues: &mut Issues) -> Option<Table> {
    match super::optional_table(db, name) {
        Ok(Some(table)) => Some(table),
        Ok(None) => {
            issue(issues, format!("missing table {name}"));
            None
        }
        Err(error) => {
            issue(issues, format!("{name}: {error}"));
            None
        }
    }
}

struct ScreenRef {
    device: i64,
    number: i64,
    name: String,
    global: bool,
}

struct Softkey {
    key: String,
    code: u32,
}

fn screen_map(
    db: &mdf::Database<'_>,
    basics: &HashMap<Id, BasicRow>,
    issues: &mut Issues,
) -> (HashMap<Id, ScreenRef>, HashSet<Id>, bool) {
    let mut refs = HashMap::new();
    let mut all = HashSet::new();
    let Some(table) = event_table(db, SCREEN, issues) else {
        return (refs, all, false);
    };
    if !columns(&table, &["Id", "Number", "ScreenDeviceType"], issues) {
        return (refs, all, false);
    }
    let (rows, refused) = active_rows_checked(&table, basics, issues);
    for (id, row, basic) in rows {
        all.insert(id);
        let device_type = match value(&table, row, "ScreenDeviceType") {
            Some(Value::Text(text)) if !text.is_empty() => text,
            _ => continue,
        };
        if device_type == "AnyDevice" {
            continue;
        }
        let Some(device) = basic.device else {
            continue;
        };
        let Some(number) = value(&table, row, "Number").and_then(Value::as_i64) else {
            continue;
        };
        let global = number == -1 && basic.name == "Template";
        if number == -1 && !global {
            continue;
        }
        refs.insert(
            id,
            ScreenRef {
                device,
                number,
                name: basic.name.clone(),
                global,
            },
        );
    }
    (refs, all, !refused)
}

fn item_map(
    db: &mdf::Database<'_>,
    basics: &HashMap<Id, BasicRow>,
    screens: &HashMap<Id, ScreenRef>,
    issues: &mut Issues,
) -> (HashMap<Id, Softkey>, HashSet<Id>, HashSet<Id>, bool) {
    let mut softkeys = HashMap::new();
    let mut all = HashSet::new();
    let mut softkey_items = HashSet::new();
    let Some(table) = event_table(db, ITEM, issues) else {
        return (softkeys, all, softkey_items, false);
    };
    if !columns(&table, &["Id", "HmiSubType", "ByteBlob"], issues) {
        return (softkeys, all, softkey_items, false);
    }
    let blobs = Blobs::new(db, ITEM);
    let (rows, refused) = active_rows_checked(&table, basics, issues);
    for (id, row, basic) in rows {
        all.insert(id);
        if !matches!(
            value(&table, row, "HmiSubType"),
            Some(Value::Text(kind)) if kind.ends_with("Softkey")
        ) {
            continue;
        }
        softkey_items.insert(id);
        let Some(parent) = basic.parent else {
            issue(
                issues,
                format!("softkey {} has no screen parent", basic.name),
            );
            continue;
        };
        if !screens.contains_key(&parent) {
            issue(
                issues,
                format!("softkey {} has an unsupported screen", basic.name),
            );
            continue;
        }
        let fields = match blobs
            .bytes(value(&table, row, "ByteBlob"))
            .and_then(|bytes| decode_blob(&bytes))
        {
            Ok(fields) => fields,
            Err(error) => {
                issue(issues, format!("softkey {}: {error}", basic.name));
                continue;
            }
        };
        let Some(code) = fields.key_code else {
            issue(issues, format!("softkey {}: missing KeyCode", basic.name));
            continue;
        };
        let Some(key) = key_name(code) else {
            issue(
                issues,
                format!("softkey {}: unknown KeyCode {code}", basic.name),
            );
            continue;
        };
        if let Some(expected) = basic.name.strip_prefix("Softkey_")
            && expected != key
        {
            issue(
                issues,
                format!(
                    "softkey {} has KeyCode {code} ({key}), disagreeing with its name",
                    basic.name
                ),
            );
        }
        softkeys.insert(
            id,
            Softkey {
                key,
                code: code as u32,
            },
        );
    }
    (softkeys, all, softkey_items, !refused)
}

struct Entry {
    id: Id,
    position: i64,
    order: usize,
    function: Option<Id>,
}

struct Param {
    position: i64,
    order: usize,
    object: Option<Id>,
    native: Option<Vec<u8>>,
}

enum ParamValue {
    Object(Id),
    Native(NativeValue),
    Empty,
}

struct Functions {
    lists: Option<HashSet<Id>>,
    system: Option<HashSet<Id>>,
    entries: HashMap<Id, Vec<Entry>>,
    params: HashMap<Id, Vec<Param>>,
}

fn function_tables(
    db: &mdf::Database<'_>,
    basics: &HashMap<Id, BasicRow>,
    issues: &mut Issues,
) -> Functions {
    let lists = event_table(db, FUNCTION_LIST, issues).and_then(|table| {
        if !columns(&table, &["Id"], issues) {
            return None;
        }
        Some(
            active_rows(&table, basics, issues)
                .into_iter()
                .map(|row| row.0)
                .collect(),
        )
    });
    let system = event_table(db, SYSTEM_FUNCTION, issues).and_then(|table| {
        if !columns(&table, &["Id"], issues) {
            return None;
        }
        Some(
            active_rows(&table, basics, issues)
                .into_iter()
                .map(|row| row.0)
                .collect(),
        )
    });
    let mut entries: HashMap<Id, Vec<Entry>> = HashMap::new();
    if let Some(table) = event_table(db, FUNCTION_ENTRY, issues)
        && columns(&table, &["Id", "FunctionId", "Position"], issues)
    {
        for (order, (id, row, basic)) in active_rows(&table, basics, issues).into_iter().enumerate()
        {
            let Some(parent) = basic.parent else {
                issue(issues, "function entry without a function list");
                continue;
            };
            let Some(position) = value(&table, row, "Position").and_then(Value::as_i64) else {
                issue(issues, "invalid HmiFunctionListEntryTable.Position");
                continue;
            };
            // In all nine observed project databases, every row with
            // FunctionId NULL also has FunctionType NULL: an empty placeholder
            // row, not a script call. Keep it skipped without an issue.
            let function = match value(&table, row, "FunctionId") {
                None | Some(Value::Null) => None,
                Some(Value::Guid(id)) => Some(*id),
                Some(_) => {
                    issue(issues, "invalid HmiFunctionListEntryTable.FunctionId");
                    continue;
                }
            };
            entries.entry(parent).or_default().push(Entry {
                id,
                position,
                order,
                function,
            });
        }
        for list in entries.values_mut() {
            list.sort_by_key(|entry| (entry.position, entry.order));
        }
    }
    let mut params: HashMap<Id, Vec<Param>> = HashMap::new();
    if let Some(table) = event_table(db, PARAMETER, issues)
        && columns(
            &table,
            &["Id", "HmiObjectValueId", "NativeValueByteBlob", "Position"],
            issues,
        )
    {
        let blobs = Blobs::new(db, PARAMETER);
        for (order, (_, row, basic)) in active_rows(&table, basics, issues).into_iter().enumerate()
        {
            let Some(parent) = basic.parent else {
                issue(issues, "parameter without a function entry");
                continue;
            };
            let Some(position) = value(&table, row, "Position").and_then(Value::as_i64) else {
                issue(issues, "invalid HmiParameterInstanceTable.Position");
                continue;
            };
            let object = match value(&table, row, "HmiObjectValueId") {
                None | Some(Value::Null) => None,
                Some(Value::Guid(id)) => Some(*id),
                Some(_) => {
                    issue(issues, "invalid HmiParameterInstanceTable.HmiObjectValueId");
                    continue;
                }
            };
            let native = match value(&table, row, "NativeValueByteBlob") {
                None | Some(Value::Null) => None,
                Some(Value::Bytes(bytes)) => Some(bytes.clone()),
                Some(Value::LobPointer(_)) => {
                    match blobs.bytes(value(&table, row, "NativeValueByteBlob")) {
                        Ok(bytes) => Some(bytes),
                        Err(error) => {
                            issue(issues, format!("parameter NativeValue: {error}"));
                            None
                        }
                    }
                }
                Some(_) => {
                    issue(
                        issues,
                        "invalid HmiParameterInstanceTable.NativeValueByteBlob",
                    );
                    continue;
                }
            };
            if object.is_some() && native.is_some() {
                issue(issues, "parameter has both an object and a native value");
            }
            params.entry(parent).or_default().push(Param {
                position,
                order,
                object,
                native,
            });
        }
        for list in params.values_mut() {
            list.sort_by_key(|param| (param.position, param.order));
        }
    }
    Functions {
        lists,
        system,
        entries,
        params,
    }
}

fn parameter_values(params: &[Param]) -> Result<Vec<ParamValue>, String> {
    let mut values = Vec::with_capacity(params.len());
    for param in params {
        let value = match (&param.object, &param.native) {
            (Some(object), None) => ParamValue::Object(*object),
            (None, Some(bytes)) => {
                let fields = decode_blob(bytes)?;
                let native = fields.native_value.ok_or("parameter has no NativeValue")?;
                ParamValue::Native(native)
            }
            (None, None) => ParamValue::Empty,
            (Some(_), Some(_)) => {
                return Err("parameter has both an object and a native value".into());
            }
        };
        values.push(value);
    }
    Ok(values)
}

fn resolve_tag(
    id: Id,
    tags: &HashMap<Id, TagLink>,
    issues: &mut Issues,
) -> (Option<usize>, Option<String>, Option<TagAddress>) {
    match tags.get(&id) {
        Some(link) => {
            let address = match &link.address {
                super::Field::Understood(address) => Some(address.clone()),
                super::Field::NotUnderstood { .. } => None,
            };
            (Some(link.index), Some(link.name.clone()), address)
        }
        None => {
            issue(
                issues,
                format!("event tag reference {} not found", super::guid_hex(&id)),
            );
            (None, None, None)
        }
    }
}

fn tag_parameter(values: &[ParamValue]) -> Result<Id, String> {
    match values {
        [ParamValue::Object(tag)] => Ok(*tag),
        [] => Err("missing tag parameter".into()),
        [_] => Err("tag parameter is not a tag object".into()),
        _ => Err("expected one tag parameter".into()),
    }
}

fn tag_and_native(values: &[ParamValue], what: &str) -> Result<(Id, NativeValue), String> {
    match values {
        [ParamValue::Object(tag), ParamValue::Native(value)] => Ok((*tag, *value)),
        [ParamValue::Object(_)] => Err(format!("missing {what}")),
        [ParamValue::Object(_), ParamValue::Object(_)] => Err(format!("{what} is not a constant")),
        [ParamValue::Native(_), ..] => Err("tag parameter is not a tag object".into()),
        _ => Err(format!("expected a tag object and a constant {what}")),
    }
}

fn tag_and_bit(values: &[ParamValue]) -> Result<(Id, u32), String> {
    let (tag, value) = tag_and_native(values, "bit number")?;
    value
        .as_u32()
        .map(|bit| (tag, bit))
        .ok_or_else(|| "bit number is not a non-negative integer constant".into())
}

fn tag_and_step(values: &[ParamValue]) -> Result<(Id, i32), String> {
    let (tag, value) = tag_and_native(values, "step")?;
    value
        .as_i32()
        .map(|step| (tag, step))
        .ok_or_else(|| "step is not an integer constant".into())
}

fn action_for(
    name: &str,
    position: i64,
    params: &[Param],
    tags: &HashMap<Id, TagLink>,
    screens: &HashMap<Id, ScreenRef>,
    issues: &mut Issues,
) -> Result<Action, String> {
    let other = || Action::Other {
        section: name.to_owned(),
        index: usize::try_from(position).unwrap_or(0),
    };
    let values = parameter_values(params)?;
    match name {
        "ActivatePreviousScreen" | "AktiviereVorherigesBild" => {
            if !values.is_empty() {
                return Err("expected no parameters".into());
            }
            Ok(Action::ActivatePreviousScreen)
        }
        "SetLanguage" | "SetzeSprache" => match values.as_slice() {
            [ParamValue::Native(value)] => value
                .as_i32()
                .map(|value| Action::SetLanguage { value })
                .ok_or_else(|| "language value is not an integer".into()),
            _ => Err("expected one integer parameter".into()),
        },
        "SetDeviceMode" | "SetzeBetriebsart" => match values.as_slice() {
            [ParamValue::Native(value)] => value
                .as_u32()
                .map(|mode| Action::SetDeviceMode { mode })
                .ok_or_else(|| "device mode is not an unsigned integer".into()),
            _ => Err("expected one integer parameter".into()),
        },
        "ActivateScreen" | "BildAktivieren" => match values.as_slice() {
            [ParamValue::Object(screen_id), ParamValue::Native(trailing)] if trailing.is_zero() => {
                let screen = screens.get(screen_id).ok_or_else(|| {
                    format!("screen object {} not found", super::guid_hex(screen_id))
                })?;
                let number = u32::try_from(screen.number)
                    .map_err(|_| format!("screen number {} is not valid", screen.number))?;
                Ok(Action::ActivateScreen {
                    screen_number: number,
                })
            }
            _ => Err("expected a screen object and a zero trailing parameter".into()),
        },
        "SetValue" | "SetzeWert" => match values.as_slice() {
            [ParamValue::Object(tag_id), ParamValue::Native(value)] => {
                let (tag, tag_name, address) = resolve_tag(*tag_id, tags, issues);
                Ok(Action::SetTagValue {
                    tag,
                    tag_name,
                    address,
                    value: value.as_f64(),
                })
            }
            _ => Err("expected a tag object and a numeric value".into()),
        },
        "SetBit" => {
            let tag_id = tag_parameter(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::SetBit {
                tag,
                tag_name,
                address,
            })
        }
        "ResetBit" => {
            let tag_id = tag_parameter(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::ResetBit {
                tag,
                tag_name,
                address,
            })
        }
        "InvertBit" => {
            let tag_id = tag_parameter(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::InvertBit {
                tag,
                tag_name,
                address,
            })
        }
        "SetBitInTag" => {
            let (tag_id, bit) = tag_and_bit(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::SetBitInTag {
                tag,
                tag_name,
                address,
                bit,
            })
        }
        "ResetBitInTag" => {
            let (tag_id, bit) = tag_and_bit(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::ResetBitInTag {
                tag,
                tag_name,
                address,
                bit,
            })
        }
        "InvertBitInTag" => {
            let (tag_id, bit) = tag_and_bit(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::InvertBitInTag {
                tag,
                tag_name,
                address,
                bit,
            })
        }
        "IncreaseValue" => {
            let (tag_id, step) = tag_and_step(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::IncreaseValue {
                tag,
                tag_name,
                address,
                step,
            })
        }
        "DecreaseValue" => {
            let (tag_id, step) = tag_and_step(&values)?;
            let (tag, tag_name, address) = resolve_tag(tag_id, tags, issues);
            Ok(Action::DecreaseValue {
                tag,
                tag_name,
                address,
                step,
            })
        }
        _ => Ok(other()),
    }
}

/// Known compiler expansions, written once with the evidence for them.
///
/// In the 18/04 and 06/05 project pairs, 23 `SetBitWhileKeyPressed`
/// functions appear on OnKeyDown edges with a zero second parameter. Each
/// corresponds on the panel side to a press `SetBit` action and a release
/// `ResetBit` action, so the expansion is named here rather than inferred
/// from individual scripts. Any other shape stays visible through an issue.
fn expand_compiler_function(
    name: &str,
    params: &[Param],
    edge: KeyEdge,
    tags: &HashMap<Id, TagLink>,
    issues: &mut Issues,
) -> Result<Option<(Action, Option<Action>)>, String> {
    if name != "SetBitWhileKeyPressed" {
        return Ok(None);
    }
    if edge != KeyEdge::Press {
        return Err("SetBitWhileKeyPressed is only expanded on a press edge".into());
    }
    let values = parameter_values(params)?;
    match values.as_slice() {
        [ParamValue::Object(tag_id), ParamValue::Native(second)] if second.is_zero() => {
            let (tag, tag_name, address) = resolve_tag(*tag_id, tags, issues);
            let set = Action::SetBit {
                tag,
                tag_name: tag_name.clone(),
                address: address.clone(),
            };
            let reset = Action::ResetBit {
                tag,
                tag_name,
                address,
            };
            Ok(Some((set, Some(reset))))
        }
        _ => Err("expected a tag object and a zero second parameter".into()),
    }
}

const MAX_ACTIONS_PER_FILE: usize = 50_000;

type KeyBindings = Vec<KeyEvent>;
type ScreenMaps = BTreeMap<(i64, i64, String), KeyBindings>;

struct EventContext<'a> {
    basics: &'a HashMap<Id, BasicRow>,
    tags: &'a HashMap<Id, TagLink>,
    screens: &'a HashMap<Id, ScreenRef>,
    functions: &'a Functions,
}

struct ActionBudget {
    remaining: usize,
    limit: usize,
    hit: bool,
}

impl ActionBudget {
    fn new(limit: usize) -> Self {
        Self {
            remaining: limit,
            limit,
            hit: false,
        }
    }

    fn take(&mut self, issues: &mut Issues) -> bool {
        if self.remaining == 0 {
            if !self.hit {
                self.hit = true;
                issue(
                    issues,
                    format!(
                        "event action limit exceeded ({}); remaining actions skipped",
                        self.limit
                    ),
                );
            }
            return false;
        }
        self.remaining -= 1;
        true
    }
}

fn script_actions(
    table: &Table,
    row: &Row,
    edge: KeyEdge,
    context: &EventContext<'_>,
    issues: &mut Issues,
    budget: &mut ActionBudget,
) -> Option<(Vec<Action>, Vec<Action>)> {
    let list_id = match value(table, row, "ScriptHmiObjectId") {
        Some(Value::Guid(id)) => *id,
        None | Some(Value::Null) => {
            issue(issues, "event script: missing ScriptHmiObjectId");
            return None;
        }
        Some(_) => {
            issue(issues, "invalid HmiDynamicTable.ScriptHmiObjectId");
            return None;
        }
    };
    let Some(lists) = &context.functions.lists else {
        issue(
            issues,
            "event script function list table unavailable; cannot verify function list membership",
        );
        return None;
    };
    if !lists.contains(&list_id) {
        issue(
            issues,
            format!(
                "event script function list {} not found",
                super::guid_hex(&list_id)
            ),
        );
        return None;
    }
    let mut actions = Vec::new();
    let mut release_actions = Vec::new();
    if let Some(entries) = context.functions.entries.get(&list_id) {
        for entry in entries {
            if budget.remaining == 0 {
                budget.take(issues);
                break;
            }
            let Some(function_id) = entry.function else {
                continue;
            };
            let Some(system) = &context.functions.system else {
                issue(
                    issues,
                    "system function table unavailable; cannot verify system function membership",
                );
                continue;
            };
            if !system.contains(&function_id) {
                issue(
                    issues,
                    format!(
                        "system function {} not found",
                        super::guid_hex(&function_id)
                    ),
                );
                continue;
            }
            let Some(name) = context
                .basics
                .get(&function_id)
                .map(|basic| basic.name.clone())
            else {
                issue(
                    issues,
                    format!(
                        "system function {} has no basic object",
                        super::guid_hex(&function_id)
                    ),
                );
                continue;
            };
            let params = context
                .functions
                .params
                .get(&entry.id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            match expand_compiler_function(&name, params, edge, context.tags, issues) {
                Ok(Some((action, release))) => {
                    actions.push(action);
                    budget.take(issues);
                    if let Some(release) = release {
                        if !budget.take(issues) {
                            break;
                        }
                        release_actions.push(release);
                    }
                }
                Ok(None) => {
                    let action = match action_for(
                        &name,
                        entry.position,
                        params,
                        context.tags,
                        context.screens,
                        issues,
                    ) {
                        Ok(action) => action,
                        Err(error) => {
                            issue(issues, format!("event function {name}: {error}"));
                            Action::Other {
                                section: name,
                                index: usize::try_from(entry.position).unwrap_or(0),
                            }
                        }
                    };
                    actions.push(action);
                    budget.take(issues);
                }
                Err(error) => {
                    issue(issues, format!("event function {name}: {error}"));
                    actions.push(Action::Other {
                        section: name,
                        index: usize::try_from(entry.position).unwrap_or(0),
                    });
                    budget.take(issues);
                }
            }
        }
    }
    Some((actions, release_actions))
}

fn process_event(
    table: &Table,
    row: &Row,
    softkey: &Softkey,
    context: &EventContext<'_>,
    issues: &mut Issues,
    blobs: &Blobs<'_>,
    budget: &mut ActionBudget,
) -> Option<(String, KeyEdge, Vec<Action>, Vec<Action>)> {
    let bytes = match blobs.bytes(value(table, row, "ByteBlob")) {
        Ok(bytes) => bytes,
        Err(error) => {
            issue(issues, format!("event script: {error}"));
            return None;
        }
    };
    let fields = match decode_blob(&bytes) {
        Ok(fields) => fields,
        Err(error) => {
            issue(issues, format!("event script: {error}"));
            return None;
        }
    };
    let Some(event_name) = fields.parent_properties else {
        issue(issues, "event script: missing ParentProperties");
        return None;
    };
    let edge = match event_name.as_str() {
        "OnKeyDown" => KeyEdge::Press,
        "OnKeyUp" => KeyEdge::Release,
        other => {
            issue(issues, format!("unsupported event {other:?}"));
            return None;
        }
    };
    let (actions, release_actions) = script_actions(table, row, edge, context, issues, budget)?;
    Some((softkey.key.clone(), edge, actions, release_actions))
}

pub(super) fn read(
    db: &mdf::Database<'_>,
    basics: &HashMap<Id, BasicRow>,
    tags: &HashMap<Id, TagLink>,
    basic_table: &Table,
    warnings: &mut Vec<super::Warning>,
    issues: &mut Issues,
) -> ProjectEvents {
    read_with_budget(
        db,
        basics,
        tags,
        basic_table,
        warnings,
        issues,
        MAX_ACTIONS_PER_FILE,
    )
}

pub(super) fn read_with_budget(
    db: &mdf::Database<'_>,
    basics: &HashMap<Id, BasicRow>,
    tags: &HashMap<Id, TagLink>,
    basic_table: &Table,
    _warnings: &mut Vec<super::Warning>,
    issues: &mut Issues,
    budget: usize,
) -> ProjectEvents {
    let dynamic = match super::optional_table(db, DYNAMIC) {
        Ok(Some(table)) => table,
        Ok(None) => return ProjectEvents::default(),
        Err(error) => {
            issue(issues, format!("{DYNAMIC}: {error}"));
            return ProjectEvents::default();
        }
    };
    if !columns(
        &dynamic,
        &["Id", "DynamicType", "ScriptHmiObjectId", "ByteBlob"],
        issues,
    ) {
        return ProjectEvents::default();
    }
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
    ) {
        return ProjectEvents::default();
    }
    if !dynamic
        .rows()
        .iter()
        .any(|row| value(&dynamic, row, "DynamicType").and_then(Value::as_i64) == Some(2))
    {
        return ProjectEvents {
            item_scripts_known: true,
            ..ProjectEvents::default()
        };
    }
    let (screens, screen_ids, screens_ok) = screen_map(db, basics, issues);
    let (softkeys, item_ids, softkey_ids, items_ok) = item_map(db, basics, &screens, issues);
    let functions = function_tables(db, basics, issues);
    let blobs = Blobs::new(db, DYNAMIC);
    let mut global: BTreeMap<i64, KeyBindings> = BTreeMap::new();
    let mut by_screen: ScreenMaps = BTreeMap::new();
    let mut lifecycle_not_read = 0;
    let mut item_events = Vec::new();
    let mut item_scripts_not_read = Vec::new();
    let (dynamic_rows, dynamic_refused) = active_rows_checked(&dynamic, basics, issues);
    let mut item_script_dropped = dynamic_refused;
    let mut action_budget = ActionBudget::new(budget);
    for (_, row, basic) in dynamic_rows {
        if value(&dynamic, row, "DynamicType").and_then(Value::as_i64) != Some(2) {
            continue;
        }
        let Some(parent) = basic.parent else {
            issue(issues, "event script without a parent");
            item_script_dropped = true;
            continue;
        };
        if screen_ids.contains(&parent) {
            lifecycle_not_read += 1;
            continue;
        }
        if !softkeys.contains_key(&parent) {
            if softkey_ids.contains(&parent) {
                // item_map refused this softkey and already recorded why.
                continue;
            }
            if !item_ids.contains(&parent) {
                issue(issues, "event script parent is not a screen or screen item");
                item_script_dropped = true;
                continue;
            }
            let Some(item) = basics.get(&parent) else {
                issue(issues, "event script screen item has no basic object");
                item_script_dropped = true;
                continue;
            };
            let Some(screen) = item.parent.and_then(|screen_id| screens.get(&screen_id)) else {
                issue(
                    issues,
                    format!(
                        "event script screen item {} has no supported screen",
                        item.name
                    ),
                );
                item_script_dropped = true;
                continue;
            };
            let event_name = match blobs
                .bytes(value(&dynamic, row, "ByteBlob"))
                .and_then(|bytes| decode_blob(&bytes))
            {
                Ok(fields) => {
                    if fields.parent_properties.is_none() {
                        issue(issues, "event script: missing ParentProperties");
                    }
                    fields.parent_properties
                }
                Err(error) => {
                    issue(issues, format!("event script: {error}"));
                    None
                }
            };
            let supported = matches!(
                event_name.as_deref(),
                Some(
                    "OnClick"
                        | "OnButtonDown"
                        | "OnButtonUp"
                        | "OnFinishInput"
                        | "SelectField"
                        | "Changed"
                )
            );
            if supported {
                let name = event_name.clone().unwrap_or_default();
                let edge = if name == "OnButtonDown" {
                    KeyEdge::Press
                } else {
                    KeyEdge::Release
                };
                let context = EventContext {
                    basics,
                    tags,
                    screens: &screens,
                    functions: &functions,
                };
                if let Some((actions, release_actions)) =
                    script_actions(&dynamic, row, edge, &context, issues, &mut action_budget)
                {
                    item_events.push(ItemEvent {
                        device: screen.device,
                        screen_number: screen.number,
                        screen_name: screen.name.clone(),
                        item_name: item.name.clone(),
                        event_name: name.clone(),
                        actions,
                    });
                    if !release_actions.is_empty() {
                        item_events.push(ItemEvent {
                            device: screen.device,
                            screen_number: screen.number,
                            screen_name: screen.name.clone(),
                            item_name: item.name.clone(),
                            event_name: "OnButtonUp".into(),
                            actions: release_actions,
                        });
                    }
                    continue;
                }
            }
            item_scripts_not_read.push(ItemScriptNotRead {
                device: screen.device,
                screen_number: screen.number,
                screen_name: screen.name.clone(),
                item_name: item.name.clone(),
                event_name,
            });
            continue;
        }
        let Some(screen_id) = basics.get(&parent).and_then(|item| item.parent) else {
            issue(issues, "softkey has no screen parent");
            continue;
        };
        let Some(screen) = screens.get(&screen_id) else {
            issue(issues, "softkey has an unsupported screen");
            continue;
        };
        let owner = (
            screen.device,
            screen.number,
            screen.name.clone(),
            screen.global,
        );
        let softkey = &softkeys[&parent];
        let context = EventContext {
            basics,
            tags,
            screens: &screens,
            functions: &functions,
        };
        let Some((key, edge, actions, release_actions)) = process_event(
            &dynamic,
            row,
            softkey,
            &context,
            issues,
            &blobs,
            &mut action_budget,
        ) else {
            continue;
        };
        let mut groups = vec![(edge, actions)];
        if !release_actions.is_empty() {
            groups.push((KeyEdge::Release, release_actions));
        }
        // Keep separate scripts for the same key and edge as separate bindings
        // in their original order instead of merging their action lists.
        for (edge, actions) in groups {
            let binding = KeyEvent {
                key_name: key.clone(),
                key_code: softkey.code,
                edge,
                actions,
            };
            if owner.3 {
                global.entry(owner.0).or_default().push(binding);
            } else {
                by_screen
                    .entry((owner.0, owner.1, owner.2.clone()))
                    .or_default()
                    .push(binding);
            }
        }
    }
    ProjectEvents {
        global: global
            .into_iter()
            .map(|(device, bindings)| GlobalKeyEvents { device, bindings })
            .collect(),
        by_screen: by_screen
            .into_iter()
            .map(
                |((device, screen_number, screen_name), bindings)| ScreenKeyEvents {
                    device,
                    screen_number,
                    screen_name,
                    bindings,
                },
            )
            .collect(),
        lifecycle_not_read,
        item_events,
        item_scripts_not_read,
        item_scripts_known: screens_ok && items_ok && !item_script_dropped,
    }
}
