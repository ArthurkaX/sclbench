//! Generic reader of a SQL Server 2005 or SQL Server 2014 primary data file
//! (database versions 611 and 782). It knows pages, catalog tables, columns
//! and rows, but nothing about WinCC flexible. The caller supplies `&[u8]`;
//! every table column place is proven through the version's catalog tables
//! (`sysrowsetcolumns` and `syshobtcolumns` for 611, `sysrscols` for 782),
//! and table rows come only from pages listed by the table's allocation unit.

mod catalog;
mod error;
mod iam;
mod lob;
pub(crate) use lob::Lobs;
mod page;
mod record;
#[cfg(any(test, feature = "testdb"))]
pub(crate) mod testdb;
#[cfg(test)]
mod tests;

pub use error::Error;
pub use record::{ColumnLayout, Place, Row, Value};

use catalog::Catalog;

/// The SQL Server database versions whose catalog and record layout are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// SQL Server 2005: version 611.
    V611,
    /// SQL Server 2014: version 782.
    V782,
}

impl Version {
    pub fn from_number(number: u16) -> Option<Self> {
        match number {
            611 => Some(Self::V611),
            782 => Some(Self::V782),
            _ => None,
        }
    }

    pub fn number(self) -> u16 {
        match self {
            Self::V611 => 611,
            Self::V782 => 782,
        }
    }
}
use page::{PAGE_SIZE, Page, u16_at};
use std::collections::BTreeMap;

/// One decoded table: its catalog column names and typed rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    name: String,
    columns: Vec<String>,
    index: BTreeMap<String, usize>,
    rows: Vec<Row>,
    catalog_rows: u64,
}

impl Table {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The row count recorded in the catalog (`sysrowsets.rcrows`).
    pub fn catalog_rows(&self) -> u64 {
        self.catalog_rows
    }

    /// Whether the decoded row count agrees with the catalog row count.
    pub fn rows_match_catalog(&self) -> bool {
        self.rows.len() as u64 == self.catalog_rows
    }
}

/// A parsed data file with its catalog ready to read named tables.
pub struct Database<'a> {
    data: &'a [u8],
    pages: usize,
    catalog: Catalog,
}

/// Whether the bytes start like a SQL Server primary data file. The full
/// version and catalog checks happen in [`Database::parse`].
pub fn looks_like_database(data: &[u8]) -> bool {
    data.len() >= PAGE_SIZE && data[0] == 1 && data[1] == 15
}

#[cfg(test)]
thread_local! {pub(crate) static TABLE_READS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };}
impl<'a> Database<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < PAGE_SIZE {
            return Err(Error::NotADatabase);
        }
        if !data.len().is_multiple_of(PAGE_SIZE) {
            return Err(Error::WrongSize { len: data.len() });
        }
        let pages = data.len() / PAGE_SIZE;
        if pages < 10 {
            return Err(Error::Truncated { len: data.len() });
        }
        let first = Page::new(data, 0, pages)?;
        if first.signature() != 1 || first.kind() != 15 {
            return Err(Error::NotADatabase);
        }
        let boot = Page::new(data, 9, pages)?;
        if boot.signature() != 1 || boot.kind() != 13 || boot.own_page() != 9 {
            return Err(Error::NotADatabase);
        }
        let number = u16_at(boot.bytes(), 100).ok_or(Error::NotADatabase)?;
        let version =
            Version::from_number(number).ok_or(Error::UnsupportedVersion { version: number })?;
        let catalog = Catalog::read(data, pages, version)?;
        Ok(Self {
            data,
            pages,
            catalog,
        })
    }

    pub fn table(&self, name: &str) -> Result<Table, Error> {
        #[cfg(test)]
        TABLE_READS.with_borrow_mut(|v| v.push(name.into()));
        let (table_name, layout, rowset_id, rcrows, auid, iam_page) =
            self.catalog.table_plan(name)?.into_parts();
        let allocated = iam::allocated_pages(self.data, self.pages, rowset_id, rcrows, iam_page)?;
        let key_object = ((auid >> 16) & 0xffff_ffff) as u32;
        let key_index = u16::try_from(auid >> 48).map_err(|_| Error::Allocation {
            rowset: rowset_id,
            reason: "page index id does not fit the page header",
        })?;
        let mut rows = Vec::new();
        for number in allocated {
            let page = Page::new(self.data, number, self.pages)?;
            if page.signature() != 1 || page.kind() != 1 {
                continue;
            }
            if page.object_id() != key_object || page.index_id() != key_index {
                continue;
            }
            if page.own_page() != number {
                return Err(Error::Page {
                    page: number,
                    reason: "own page number does not match the physical page",
                });
            }
            let data_end = page.data_end()?;
            for (slot, record) in page.records(data_end)?.into_iter().enumerate() {
                let Some(record) = record else {
                    continue;
                };
                if let Some(row) = record::decode_record(number, slot, record, &layout)? {
                    rows.push(row);
                }
            }
        }
        let columns: Vec<String> = layout.into_iter().map(|column| column.name).collect();
        let index = columns
            .iter()
            .enumerate()
            .map(|(position, name)| (name.clone(), position))
            .collect();
        Ok(Table {
            name: table_name,
            columns,
            index,
            rows,
            catalog_rows: rcrows,
        })
    }
}
