//! Tags, limits, alarms, texts, screen layout and project languages from a WinCC
//! flexible `.hmi` project database (`HmiEs`).
//!
//! This is read-only and does not open every table: only the tag, address,
//! basic-object, data-type, message, text, text-list and language tables are
//! read along with screen, item, dynamic and constant tables. User administration is never
//! read.

use crate::address::{Address, Area, DataType, InternalType, TagAddress, TagType};
use crate::mdf::{self, Row, Table, Value};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Database(mdf::Error),
    NotProjectDatabase {
        missing: &'static str,
    },
    MissingColumn {
        table: &'static str,
        column: &'static str,
    },
    InvalidValue {
        table: &'static str,
        column: &'static str,
    },
    DuplicateId {
        table: &'static str,
    },
    MissingBasic {
        tag: String,
    },
    MissingConnection {
        tag: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(error) => write!(f, "{error}"),
            Self::NotProjectDatabase { missing } => write!(
                f,
                "not a WinCC flexible project database: required table {missing} is missing"
            ),
            Self::MissingColumn { table, column } => {
                write!(f, "table {table} has no {column} column")
            }
            Self::InvalidValue { table, column } => {
                write!(f, "table {table} has an invalid {column} value")
            }
            Self::DuplicateId { table } => write!(f, "table {table} has a duplicate Id"),
            Self::MissingBasic { tag } => {
                write!(f, "tag {tag} has no basic object row")
            }
            Self::MissingConnection { tag } => {
                write!(f, "tag {tag} points to a missing connection object")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<mdf::Error> for Error {
    fn from(error: mdf::Error) -> Self {
        Self::Database(error)
    }
}

/// One tag field that is either read into its typed value or kept as the raw
/// text written in the database, with the reason it was not understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field<T> {
    Understood(T),
    NotUnderstood { raw: Option<String>, reason: String },
}

impl<T> Field<T> {
    pub fn is_understood(&self) -> bool {
        matches!(self, Self::Understood(_))
    }

    pub fn raw_text(&self) -> Option<&str> {
        match self {
            Self::NotUnderstood { raw, .. } => raw.as_deref(),
            Self::Understood(_) => None,
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::NotUnderstood { reason, .. } => Some(reason),
            Self::Understood(_) => None,
        }
    }
}

impl<T: fmt::Display> Field<T> {
    /// The text to show: the normal form for an understood field, otherwise
    /// the raw text as written (if the row had one).
    pub fn display_text(&self) -> Option<String> {
        match self {
            Self::Understood(value) => Some(value.to_string()),
            Self::NotUnderstood { raw, .. } => raw.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub table: &'static str,
    pub rows_read: usize,
    pub catalog_rows: u64,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "table {}: {} rows read, catalog rcrows is {}",
            self.table, self.rows_read, self.catalog_rows
        )
    }
}

/// One PLC connection used by a tag of the project, kept with its GUID so
/// two connections with the same label stay apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// The connection object's GUID, lower-case hex.
    pub guid: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub index: usize,
    pub name: String,
    pub address: Field<TagAddress>,
    pub data_type: Field<TagType>,
    pub length: u32,
    pub array_count: u32,
    pub connection: Option<String>,
    /// The connection object's GUID, lower-case hex; `None` for an internal
    /// tag.
    pub connection_guid: Option<String>,
    /// Index in [`Database::connections`] (fixed order over the GUIDs in use).
    pub connection_index: Option<usize>,
    pub comment: String,
}

impl Tag {
    /// A tag is understood only when both its address and its data type were
    /// read into typed values.
    pub fn understood(&self) -> bool {
        self.address.is_understood() && self.data_type.is_understood()
    }

    /// Why this tag is not understood, naming the field(s) at fault.
    pub fn not_understood_reason(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(reason) = self.address.reason() {
            parts.push(format!("address: {reason}"));
        }
        if let Some(reason) = self.data_type.reason() {
            parts.push(format!("type: {reason}"));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("; "))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Language {
    /// The `LanguageNumber` of `HmiProjectLanguageTable`, also the suffix of
    /// the `LanguageN` text column.
    pub number: i64,
    /// Proven from the language object's own name; `None` when the database
    /// does not say which LCID the name is.
    pub lcid: Option<u16>,
    /// The locale name when proven, otherwise `language N`.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalizedText {
    pub lcid: Option<u16>,
    pub language: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmClass {
    pub number: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmBit {
    pub tag: String,
    pub bit: u32,
    pub address: Address,
    /// Index in [`Database::connections`] of the tag's connection.
    pub connection_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alarm {
    pub message_number: i64,
    pub number: i64,
    pub class: Field<AlarmClass>,
    pub trigger: Field<AlarmBit>,
    pub acknowledge: Option<Field<AlarmBit>>,
    pub texts: Vec<LocalizedText>,
    /// Text or row problems that leave the alarm listed but not understood.
    pub problems: Vec<String>,
}

impl Alarm {
    pub fn understood(&self) -> bool {
        self.class.is_understood()
            && self.trigger.is_understood()
            && self.acknowledge.as_ref().is_none_or(Field::is_understood)
            && self.problems.is_empty()
    }

    pub fn not_understood_reason(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(reason) = self.class.reason() {
            parts.push(format!("class: {reason}"));
        }
        if let Some(reason) = self.trigger.reason() {
            parts.push(format!("trigger: {reason}"));
        }
        if let Some(reason) = self.acknowledge.as_ref().and_then(Field::reason) {
            parts.push(format!("acknowledge: {reason}"));
        }
        parts.extend(self.problems.iter().cloned());
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("; "))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextListEntry {
    pub min: i32,
    pub max: i32,
    pub texts: Vec<LocalizedText>,
    pub reason: Option<String>,
}

impl TextListEntry {
    pub fn understood(&self) -> bool {
        self.reason.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextList {
    pub index: usize,
    pub name: String,
    pub list_type: String,
    pub list_range: String,
    pub entries: Vec<TextListEntry>,
    pub reason: Option<String>,
}

impl TextList {
    pub fn understood(&self) -> bool {
        self.reason.is_none() && self.entries.iter().all(TextListEntry::understood)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Database {
    pub limits: Vec<Limits>,
    pub limit_issues: std::collections::BTreeMap<String, usize>,
    pub screens: Vec<Screen>,
    pub screen_issues: std::collections::BTreeMap<String, usize>,
    pub events: ProjectEvents,
    pub event_issues: std::collections::BTreeMap<String, usize>,
    pub tags: Vec<Tag>,
    /// Connections used by the project's active tags, in fixed GUID order;
    /// an index here is the per-panel connection index.
    pub connections: Vec<Connection>,
    pub languages: Vec<Language>,
    pub alarms: Vec<Alarm>,
    pub text_lists: Vec<TextList>,
    /// Siemens system messages in `HmiSystemMessageTable` (counted only; their
    /// texts are Siemens' and are not read).
    pub system_message_count: usize,
    /// Active analog alarms (`HmiAnalogMessageTable`), not read.
    pub analog_alarm_count: usize,
    /// Controller alarms (`S7HmiAlarmSMsgTable`), not read.
    pub controller_alarm_count: usize,
    pub warnings: Vec<Warning>,
}

/// Whether the bytes look like a WinCC flexible `.hmi` project database
/// container. Invalid or unsupported database contents are refused by
/// [`parse`] with a typed error.
pub fn is_database(data: &[u8]) -> bool {
    mdf::looks_like_database(data)
}

struct AddressRow {
    text: String,
    data_type: String,
}

struct BasicRow {
    device: Option<i64>,
    name: String,
    parent: Option<[u8; 16]>,
    deleted: bool,
    destroyed: bool,
    prototype: bool,
}

impl BasicRow {
    fn active(&self) -> bool {
        !self.deleted && !self.destroyed && !self.prototype
    }
}

pub(super) struct TagLink {
    index: usize,
    name: String,
    address: Field<TagAddress>,
    connection_guid: Option<String>,
    connection_index: Option<usize>,
}

fn required_table(db: &mdf::Database<'_>, name: &'static str) -> Result<Table, Error> {
    match db.table(name) {
        Ok(table) => Ok(table),
        Err(mdf::Error::UnknownObject { .. }) => Err(Error::NotProjectDatabase { missing: name }),
        Err(error) => Err(Error::Database(error)),
    }
}

fn optional_table(db: &mdf::Database<'_>, name: &str) -> Result<Option<Table>, Error> {
    match db.table(name) {
        Ok(table) => Ok(Some(table)),
        Err(mdf::Error::UnknownObject { .. }) => Ok(None),
        Err(error) => Err(Error::Database(error)),
    }
}

fn required_column(
    table: &Table,
    table_name: &'static str,
    column: &'static str,
) -> Result<usize, Error> {
    table.column(column).ok_or(Error::MissingColumn {
        table: table_name,
        column,
    })
}

fn guid_at(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<[u8; 16], Error> {
    row.get(index)
        .and_then(Value::as_guid)
        .ok_or(Error::InvalidValue { table, column })
}

fn text_at(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<String, Error> {
    match row.get(index) {
        Some(Value::Text(text)) => Ok(text.clone()),
        Some(Value::Null) => Ok(String::new()),
        _ => Err(Error::InvalidValue { table, column }),
    }
}

fn optional_text_at(
    table: &Table,
    row: &Row,
    column: &'static str,
    table_name: &'static str,
) -> Result<String, Error> {
    match table.column(column) {
        Some(index) => text_at(row, index, table_name, column),
        None => Ok(String::new()),
    }
}

fn integer_at(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<i64, Error> {
    row.get(index)
        .and_then(Value::as_i64)
        .ok_or(Error::InvalidValue { table, column })
}

fn optional_bool_at(
    table: &Table,
    row: &Row,
    column: &'static str,
    table_name: &'static str,
) -> Result<bool, Error> {
    let Some(index) = table.column(column) else {
        return Ok(false);
    };
    match row.get(index) {
        Some(Value::Bool(value)) => Ok(*value),
        Some(Value::Null) => Ok(false),
        _ => Err(Error::InvalidValue {
            table: table_name,
            column,
        }),
    }
}

fn guid_hex(id: &[u8; 16]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse_numbers(operand: &str, with_bit: bool) -> Result<(u16, u16), &'static str> {
    if let Some((byte, bit)) = operand.split_once('.') {
        if !with_bit {
            return Err("a byte, word or dword address cannot have a bit");
        }
        let byte = byte
            .parse::<u16>()
            .map_err(|_| "byte is not a 16-bit number")?;
        let bit = bit
            .parse::<u8>()
            .map_err(|_| "bit is not a number from 0 to 7")?;
        if bit > 7 {
            return Err("bit is beyond 7");
        }
        return Ok((byte, u16::from(bit)));
    }
    if with_bit {
        return Err("a bit address needs byte.bit");
    }
    let byte = operand
        .parse::<u16>()
        .map_err(|_| "byte is not a 16-bit number")?;
    Ok((byte, 0))
}

fn area_prefix(code: &str) -> Option<(Area, u16, bool)> {
    match code {
        "E" | "I" => Some((Area::Input, 1, true)),
        "A" | "Q" => Some((Area::Output, 1, true)),
        "M" => Some((Area::Memory, 1, true)),
        "IB" | "EB" => Some((Area::Input, 8, false)),
        "IW" | "EW" => Some((Area::Input, 16, false)),
        "ID" | "ED" => Some((Area::Input, 32, false)),
        "QB" | "AB" => Some((Area::Output, 8, false)),
        "QW" | "AW" => Some((Area::Output, 16, false)),
        "QD" | "AD" => Some((Area::Output, 32, false)),
        "MB" => Some((Area::Memory, 8, false)),
        "MW" => Some((Area::Memory, 16, false)),
        "MD" => Some((Area::Memory, 32, false)),
        "T" => Some((Area::Timer, 16, false)),
        "C" | "Z" => Some((Area::Counter, 16, false)),
        "PI" | "PE" => Some((Area::PeripheralInput, 1, true)),
        "PIB" | "PEB" => Some((Area::PeripheralInput, 8, false)),
        "PIW" | "PEW" => Some((Area::PeripheralInput, 16, false)),
        "PID" | "PED" => Some((Area::PeripheralInput, 32, false)),
        "PQ" | "PA" => Some((Area::PeripheralOutput, 1, true)),
        "PQB" | "PAB" => Some((Area::PeripheralOutput, 8, false)),
        "PQW" | "PAW" => Some((Area::PeripheralOutput, 16, false)),
        "PQD" | "PAD" => Some((Area::PeripheralOutput, 32, false)),
        _ => None,
    }
}

pub(crate) fn parse_address(text: &str) -> Result<Address, &'static str> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("address is empty");
    }
    if tokens[0].eq_ignore_ascii_case("DB") {
        if tokens.len() != 4 {
            return Err("a database address needs DB, block, width and operand");
        }
        let block = tokens[1]
            .parse::<u16>()
            .map_err(|_| "block number is not a 16-bit number")?;
        let width = tokens[2].to_ascii_uppercase();
        let (width_bits, with_bit) = match width.as_str() {
            "DBX" => (1, true),
            "DBB" => (8, false),
            "DBW" => (16, false),
            "DBD" => (32, false),
            _ => return Err("unknown database operand width"),
        };
        let (byte, bit) = parse_numbers(tokens[3], with_bit)?;
        return Ok(Address {
            area: Area::DataBlock(block),
            byte,
            bit,
            width_bits,
            elements: 1,
            sub_type: 0,
        });
    }
    if tokens.len() != 2 {
        return Err("an address needs an area and one operand");
    }
    let code = tokens[0].to_ascii_uppercase();
    let (area, width_bits, with_bit) = area_prefix(&code).ok_or("unknown address area or width")?;
    let (byte, bit) = parse_numbers(tokens[1], with_bit)?;
    Ok(Address {
        area,
        byte,
        bit,
        width_bits,
        elements: 1,
        sub_type: 0,
    })
}

fn map_type(type_name: &str, length: u32, internal: bool) -> Result<TagType, &'static str> {
    let bytes = || u16::try_from(length).map_err(|_| "string length does not fit 16 bits");
    match type_name {
        "Bool" => Ok(TagType::Plc(DataType::Bool)),
        "Byte" => Ok(TagType::Plc(DataType::Byte)),
        "Char" | "SInt" => Ok(TagType::Plc(DataType::CharSInt)),
        "Int" => Ok(TagType::Plc(DataType::Int)),
        "Word" => Ok(TagType::Plc(DataType::Word)),
        "DInt" => Ok(TagType::Plc(DataType::DInt)),
        "DWord" => Ok(TagType::Plc(DataType::DWord)),
        "Real" | "Float" => Ok(TagType::Plc(DataType::Real)),
        "Timer" | "S5Time" => Ok(TagType::Plc(DataType::S5Time)),
        "StringChar" => Ok(TagType::Plc(DataType::StringChar { bytes: bytes()? })),
        "String" if internal => Ok(TagType::Internal(InternalType::String)),
        "String" => Ok(TagType::Plc(DataType::StringChar { bytes: bytes()? })),
        "DateTime" => Ok(TagType::Plc(DataType::DateTime)),
        _ => Err("the data type is not supported"),
    }
}

fn parse_addresses(table: &Table) -> Result<HashMap<[u8; 16], AddressRow>, Error> {
    let id_column = required_column(table, "HmiAddressTable", "Id")?;
    let address_column = required_column(table, "HmiAddressTable", "Address")?;
    let mut rows = HashMap::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiAddressTable", "Id")?;
        let text = text_at(row, address_column, "HmiAddressTable", "Address")?;
        let data_type = optional_text_at(table, row, "DataType", "HmiAddressTable")?;
        if rows.insert(id, AddressRow { text, data_type }).is_some() {
            return Err(Error::DuplicateId {
                table: "HmiAddressTable",
            });
        }
    }
    Ok(rows)
}

fn parse_basics(table: &Table) -> Result<HashMap<[u8; 16], BasicRow>, Error> {
    let id_column = required_column(table, "HmiBasicTable", "ObjId")?;
    let name_column = required_column(table, "HmiBasicTable", "ObjName")?;
    let parent_column = table.column("ParentId");
    let mut rows = HashMap::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiBasicTable", "ObjId")?;
        let name = text_at(row, name_column, "HmiBasicTable", "ObjName")?;
        let parent = match parent_column.and_then(|index| row.get(index)) {
            None | Some(Value::Null) => None,
            Some(Value::Guid(id)) => Some(*id),
            _ => {
                return Err(Error::InvalidValue {
                    table: "HmiBasicTable",
                    column: "ParentId",
                });
            }
        };
        let deleted = optional_bool_at(table, row, "Deleted", "HmiBasicTable")?;
        let destroyed = optional_bool_at(table, row, "Destroyed", "HmiBasicTable")?;
        let prototype = optional_bool_at(table, row, "Prototype", "HmiBasicTable")?;
        if rows
            .insert(
                id,
                BasicRow {
                    device: screens::value(table, row, "DeviceNumber").and_then(Value::as_i64),
                    name,
                    parent,
                    deleted,
                    destroyed,
                    prototype,
                },
            )
            .is_some()
        {
            return Err(Error::DuplicateId {
                table: "HmiBasicTable",
            });
        }
    }
    Ok(rows)
}

fn parse_data_types(table: &Table) -> Result<HashMap<[u8; 16], String>, Error> {
    let id_column = required_column(table, "HmiDataTypeTable", "Id")?;
    let name_column = required_column(table, "HmiDataTypeTable", "AsTypeId")?;
    let mut rows = HashMap::new();
    for row in table.rows() {
        let id = guid_at(row, id_column, "HmiDataTypeTable", "Id")?;
        let name = text_at(row, name_column, "HmiDataTypeTable", "AsTypeId")?;
        if rows.insert(id, name).is_some() {
            return Err(Error::DuplicateId {
                table: "HmiDataTypeTable",
            });
        }
    }
    Ok(rows)
}

fn check_row_count(table: &Table, name: &'static str, warnings: &mut Vec<Warning>) {
    if !table.rows_match_catalog() {
        warnings.push(Warning {
            table: name,
            rows_read: table.rows().len(),
            catalog_rows: table.catalog_rows(),
        });
    }
}

fn read_address<'a>(
    row: &Row,
    column: usize,
    addresses: &'a HashMap<[u8; 16], AddressRow>,
    elements: u16,
) -> Result<(Field<TagAddress>, Option<&'a AddressRow>), Error> {
    match row.get(column) {
        Some(Value::Null) => Ok((Field::Understood(TagAddress::Internal), None)),
        Some(Value::Guid(id)) => match addresses.get(id) {
            None => Ok((
                Field::NotUnderstood {
                    raw: None,
                    reason: format!("address row {} is missing", guid_hex(id)),
                },
                None,
            )),
            Some(address_row) => {
                let field = match parse_address(&address_row.text) {
                    Ok(mut address) => {
                        address.elements = elements;
                        Field::Understood(TagAddress::Plc(address))
                    }
                    Err(reason) => Field::NotUnderstood {
                        raw: Some(address_row.text.clone()),
                        reason: reason.to_string(),
                    },
                };
                Ok((field, Some(address_row)))
            }
        },
        _ => Err(Error::InvalidValue {
            table: "HmiTagTable",
            column: "AddressId",
        }),
    }
}

fn read_type(
    row: &Row,
    column: usize,
    address_row: Option<&AddressRow>,
    data_types: &HashMap<[u8; 16], String>,
    length: u32,
    internal: bool,
) -> Result<Field<TagType>, Error> {
    let address_type = || {
        address_row
            .map(|address| address.data_type.clone())
            .filter(|name| !name.is_empty())
    };
    let (type_name, missing_reason) = match row.get(column) {
        Some(Value::Guid(id)) => match data_types.get(id) {
            Some(name) => (Some(name.clone()), None),
            None => match address_type() {
                Some(name) => (Some(name), None),
                None => (
                    None,
                    Some(format!("data type row {} is missing", guid_hex(id))),
                ),
            },
        },
        Some(Value::Null) => match address_type() {
            Some(name) => (Some(name), None),
            None => (None, Some("no data type is recorded".to_string())),
        },
        _ => {
            return Err(Error::InvalidValue {
                table: "HmiTagTable",
                column: "DataTypeId",
            });
        }
    };
    let Some(type_name) = type_name else {
        return Ok(Field::NotUnderstood {
            raw: None,
            reason: missing_reason.unwrap_or_else(|| "no data type is recorded".to_string()),
        });
    };
    Ok(match map_type(&type_name, length, internal) {
        Ok(data_type) => Field::Understood(data_type),
        Err(reason) => Field::NotUnderstood {
            raw: Some(type_name),
            reason: reason.to_string(),
        },
    })
}

pub fn parse(data: &[u8]) -> Result<Database, Error> {
    let db = mdf::Database::parse(data)?;
    let mut warnings = Vec::new();
    let tag_table = required_table(&db, "HmiTagTable")?;
    check_row_count(&tag_table, "HmiTagTable", &mut warnings);
    let address_table = required_table(&db, "HmiAddressTable")?;
    check_row_count(&address_table, "HmiAddressTable", &mut warnings);
    let basic_table = required_table(&db, "HmiBasicTable")?;
    check_row_count(&basic_table, "HmiBasicTable", &mut warnings);
    let type_table = optional_table(&db, "HmiDataTypeTable")?;
    if let Some(table) = &type_table {
        check_row_count(table, "HmiDataTypeTable", &mut warnings);
    }

    let tag_id_column = required_column(&tag_table, "HmiTagTable", "TagId")?;
    let address_id_column = required_column(&tag_table, "HmiTagTable", "AddressId")?;
    let connection_id_column = required_column(&tag_table, "HmiTagTable", "ConnectionId")?;
    let data_type_id_column = required_column(&tag_table, "HmiTagTable", "DataTypeId")?;
    let length_column = required_column(&tag_table, "HmiTagTable", "Length")?;
    let array_column = required_column(&tag_table, "HmiTagTable", "ArrayCount")?;

    let addresses = parse_addresses(&address_table)?;
    let basics = parse_basics(&basic_table)?;
    let data_types = match &type_table {
        Some(table) => parse_data_types(table)?,
        None => HashMap::new(),
    };

    let mut tags = Vec::new();
    let mut limit_rows = Vec::new();
    let mut limit_issues = Default::default();
    let constants =
        limits::Constants::read(&db, &tag_table, &basics, &mut warnings, &mut limit_issues);
    let mut tag_links = HashMap::new();
    let mut connection_names: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for row in tag_table.rows() {
        let tag_id = guid_at(row, tag_id_column, "HmiTagTable", "TagId")?;
        let tag_hex = guid_hex(&tag_id);
        let basic = basics.get(&tag_id).ok_or_else(|| Error::MissingBasic {
            tag: tag_hex.clone(),
        })?;
        if !basic.active() {
            continue;
        }
        let name = basic.name.clone();
        let length = u32::try_from(integer_at(row, length_column, "HmiTagTable", "Length")?)
            .map_err(|_| Error::InvalidValue {
                table: "HmiTagTable",
                column: "Length",
            })?;
        let array_count =
            u32::try_from(integer_at(row, array_column, "HmiTagTable", "ArrayCount")?).map_err(
                |_| Error::InvalidValue {
                    table: "HmiTagTable",
                    column: "ArrayCount",
                },
            )?;
        if array_count == 0 || array_count > u32::from(u16::MAX) {
            return Err(Error::InvalidValue {
                table: "HmiTagTable",
                column: "ArrayCount",
            });
        }
        let elements = u16::try_from(array_count).map_err(|_| Error::InvalidValue {
            table: "HmiTagTable",
            column: "ArrayCount",
        })?;
        let (address, address_row) = read_address(row, address_id_column, &addresses, elements)?;
        let internal = matches!(row.get(address_id_column), Some(Value::Null));
        let data_type = read_type(
            row,
            data_type_id_column,
            address_row,
            &data_types,
            length,
            internal,
        )?;
        let connection = match row.get(connection_id_column) {
            Some(Value::Null) => None,
            Some(Value::Guid(id)) => Some(
                basics
                    .get(id)
                    .map(|basic| basic.name.clone())
                    .ok_or_else(|| Error::MissingConnection { tag: name.clone() })?,
            ),
            _ => {
                return Err(Error::InvalidValue {
                    table: "HmiTagTable",
                    column: "ConnectionId",
                });
            }
        };
        let connection_guid = match row.get(connection_id_column) {
            Some(Value::Guid(id)) => Some(guid_hex(id)),
            _ => None,
        };
        if let (Some(guid), Some(name)) = (&connection_guid, &connection) {
            connection_names.insert(guid.clone(), name.clone());
        }
        let comment = optional_text_at(&tag_table, row, "Comment", "HmiTagTable")?;
        let index = tags.len();
        limit_rows.push((row, index));
        tag_links.insert(
            tag_id,
            TagLink {
                index,
                name: name.clone(),
                address: address.clone(),
                connection_guid: connection_guid.clone(),
                connection_index: None,
            },
        );
        tags.push(Tag {
            index,
            name,
            address,
            data_type,
            length,
            array_count,
            connection,
            connection_guid,
            connection_index: None,
            comment,
        });
    }
    let connections: Vec<Connection> = connection_names
        .into_iter()
        .map(|(guid, name)| Connection { guid, name })
        .collect();
    let connection_indices: HashMap<String, usize> = connections
        .iter()
        .enumerate()
        .map(|(index, connection)| (connection.guid.clone(), index))
        .collect();
    for tag in &mut tags {
        tag.connection_index = tag
            .connection_guid
            .as_ref()
            .and_then(|guid| connection_indices.get(guid).copied());
    }
    for link in tag_links.values_mut() {
        link.connection_index = link
            .connection_guid
            .as_ref()
            .and_then(|guid| connection_indices.get(guid).copied());
    }
    let mut limits = Vec::new();
    for (row, index) in limit_rows {
        if let Some(range) = constants.range(&tag_table, row, index, &tag_links) {
            limits.push(range);
        }
    }
    let extras = messages::read_extras(&db, &basics, &tag_links, &mut warnings)?;
    let mut screen_issues = Default::default();
    let screens = screens::read(
        &extras,
        &tag_links,
        &db,
        &basic_table,
        &basics,
        &mut warnings,
        &mut screen_issues,
    );
    let mut event_issues = Default::default();
    let events = events::read(
        &db,
        &basics,
        &tag_links,
        &basic_table,
        &mut warnings,
        &mut event_issues,
    );
    Ok(Database {
        limits,
        limit_issues,
        screens,
        screen_issues,
        events,
        event_issues,
        tags,
        connections,
        languages: extras.languages,
        alarms: extras.alarms,
        text_lists: extras.text_lists,
        system_message_count: extras.system_message_count,
        analog_alarm_count: extras.analog_alarm_count,
        controller_alarm_count: extras.controller_alarm_count,
        warnings,
    })
}

mod limits;
mod messages;
pub use limits::Limits;
mod events;
mod properties;
mod screens;
pub use events::{
    GlobalKeyEvents, ItemEvent, ItemScriptNotRead, KeyEvent, ProjectEvents, ScreenKeyEvents,
};
pub use properties::Size;
pub use screens::{Screen, ScreenKind, Widget, WidgetKind};

#[cfg(test)]
mod events_tests;
#[cfg(any(test, feature = "testdb"))]
pub mod sample;
#[cfg(test)]
mod tests;
