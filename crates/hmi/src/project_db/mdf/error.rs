//! Typed failures of the generic SQL Server data-file reader.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotADatabase,
    WrongSize {
        len: usize,
    },
    Truncated {
        len: usize,
    },
    UnsupportedVersion {
        version: u16,
    },
    PageOutOfRange {
        page: u32,
        pages: usize,
    },
    Page {
        page: u32,
        reason: &'static str,
    },
    MissingSystemTable {
        object_id: u32,
    },
    UnknownObject {
        name: String,
    },
    AmbiguousObject {
        name: String,
    },
    MissingRowset {
        object_id: u32,
    },
    AmbiguousRowset {
        object_id: u32,
    },
    MissingAllocation {
        rowset: u64,
    },
    Allocation {
        rowset: u64,
        reason: &'static str,
    },
    Catalog {
        reason: &'static str,
    },
    CatalogValue {
        table: &'static str,
        column: &'static str,
    },
    MissingColumns {
        table: String,
    },
    UnprovenColumn {
        table: String,
        column: String,
        reason: &'static str,
    },
    Record {
        page: u32,
        slot: usize,
        reason: &'static str,
    },
    InvalidText {
        page: u32,
        slot: usize,
        reason: &'static str,
    },
    UnsupportedRecord {
        page: u32,
        slot: usize,
        status: u8,
    },
    UnsupportedCompression {
        rowset: u64,
        level: u8,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotADatabase => write!(f, "not a SQL Server database data file"),
            Self::WrongSize { len } => write!(
                f,
                "data file length {len} is not a whole number of 8192-byte pages"
            ),
            Self::Truncated { len } => write!(
                f,
                "data file is {len} bytes, too short to hold the boot page and catalog"
            ),
            Self::UnsupportedVersion { version } => write!(
                f,
                "unsupported SQL Server database version {version} (only 611 (SQL Server 2005) and 782 (SQL Server 2014) are read)"
            ),
            Self::PageOutOfRange { page, pages } => {
                write!(f, "page {page} is outside the {pages}-page data file")
            }
            Self::Page { page, reason } => write!(f, "page {page}: {reason}"),
            Self::MissingSystemTable { object_id } => {
                write!(f, "system table {object_id} has no readable data page")
            }
            Self::UnknownObject { name } => {
                write!(f, "table {name} is not in the database catalog")
            }
            Self::AmbiguousObject { name } => {
                write!(f, "table name {name} appears more than once in the catalog")
            }
            Self::MissingRowset { object_id } => {
                write!(f, "table object {object_id} has no base rowset")
            }
            Self::AmbiguousRowset { object_id } => {
                write!(f, "table object {object_id} has more than one base rowset")
            }
            Self::MissingAllocation { rowset } => {
                write!(f, "rowset {rowset} has no data allocation unit")
            }
            Self::Allocation { rowset, reason } => {
                write!(f, "rowset {rowset} allocation: {reason}")
            }
            Self::Catalog { reason } => write!(f, "database catalog is inconsistent: {reason}"),
            Self::CatalogValue { table, column } => {
                write!(f, "catalog table {table} has a missing or invalid {column}")
            }
            Self::MissingColumns { table } => {
                write!(f, "table {table} has no column definitions in the catalog")
            }
            Self::UnprovenColumn {
                table,
                column,
                reason,
            } => write!(
                f,
                "column {table}.{column} has no proven place in the row: {reason}"
            ),
            Self::Record { page, slot, reason } => {
                write!(f, "page {page} slot {slot}: invalid record: {reason}")
            }
            Self::InvalidText { page, slot, reason } => {
                write!(f, "page {page} slot {slot}: invalid text: {reason}")
            }
            Self::UnsupportedRecord { page, slot, status } => write!(
                f,
                "page {page} slot {slot}: unsupported record status 0x{status:02x}"
            ),
            Self::UnsupportedCompression { rowset, level } => write!(
                f,
                "rowset {rowset} uses compression level {level}, which is not read"
            ),
        }
    }
}

impl std::error::Error for Error {}
