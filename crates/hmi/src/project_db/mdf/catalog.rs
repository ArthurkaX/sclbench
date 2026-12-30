//! The fixed system catalog tables and the metadata used to prove every
//! user-table column place before any row is decoded.

use super::Version;
use super::error::Error;
use super::page::{Page, u16_at, u32_at};
use super::record::{ColumnLayout, Place, Row, Value, decode_record};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug)]
struct Object {
    id: u32,
    name: String,
}

#[derive(Debug)]
struct BaseRowset {
    id: u64,
    rcrows: u64,
    compression: u8,
}

#[derive(Debug)]
pub(super) struct Allocation {
    pub(super) auid: u64,
    pub(super) iam_page: Option<u32>,
}

#[derive(Debug)]
struct RowsetColumn {
    hobt_col_id: i32,
}

#[derive(Debug)]
struct HobtColumn {
    xtype: u8,
    length: i16,
    offset_leaf: i16,
    bitpos_leaf: u8,
    nullbit_leaf: i16,
}

#[derive(Debug)]
struct ColPar {
    name: String,
}

#[derive(Debug, Default)]
pub(crate) struct Catalog {
    objects: Vec<Object>,
    by_name: HashMap<String, Vec<usize>>,
    rowsets: HashMap<u32, BaseRowset>,
    allocations: HashMap<u64, Allocation>,
    lob_units: HashMap<u64, Option<Allocation>>,
    rowset_columns: HashMap<u64, BTreeMap<i32, RowsetColumn>>,
    hobt_columns: HashMap<u64, BTreeMap<i32, HobtColumn>>,
    colpars: HashMap<u32, BTreeMap<i32, ColPar>>,
}

pub(crate) struct TablePlan {
    name: String,
    columns: Vec<ColumnLayout>,
    rowset_id: u64,
    rcrows: u64,
    auid: u64,
    iam_page: Option<u32>,
}

impl TablePlan {
    pub fn into_parts(self) -> (String, Vec<ColumnLayout>, u64, u64, u64, Option<u32>) {
        (
            self.name,
            self.columns,
            self.rowset_id,
            self.rcrows,
            self.auid,
            self.iam_page,
        )
    }
}

struct SysDef {
    name: &'static str,
    xtype: u8,
    length: usize,
    place: Place,
    null_bit: usize,
}

fn fixed(name: &'static str, xtype: u8, length: usize, offset: usize, null_bit: usize) -> SysDef {
    SysDef {
        name,
        xtype,
        length,
        place: Place::Fixed { offset },
        null_bit,
    }
}

fn variable(name: &'static str, xtype: u8, slot: usize, null_bit: usize) -> SysDef {
    SysDef {
        name,
        xtype,
        length: 0,
        place: Place::Variable { slot },
        null_bit,
    }
}

fn layout(defs: Vec<SysDef>) -> Vec<ColumnLayout> {
    defs.into_iter()
        .map(|d| ColumnLayout {
            name: d.name.to_string(),
            xtype: d.xtype,
            length: d.length,
            place: d.place,
            null_bit: d.null_bit,
        })
        .collect()
}

const XT_BIT: u8 = 104;
const XT_TINYINT: u8 = 48;
const XT_SMALLINT: u8 = 52;
const XT_INT: u8 = 56;
const XT_BIGINT: u8 = 127;
const XT_NVARCHAR: u8 = 231;
const XT_CHAR: u8 = 175;
const XT_BINARY: u8 = 173;
const XT_DATETIME: u8 = 61;

fn sys_schobjs_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("id", XT_INT, 4, 4, 1),
        variable("name", XT_NVARCHAR, 1, 2),
        fixed("nsid", XT_INT, 4, 8, 3),
        fixed("nsclass", XT_TINYINT, 1, 12, 4),
        fixed("status", XT_INT, 4, 13, 5),
        fixed("type", XT_CHAR, 2, 17, 6),
        fixed("pid", XT_INT, 4, 19, 7),
        fixed("pclass", XT_TINYINT, 1, 23, 8),
        fixed("intprop", XT_INT, 4, 24, 9),
        fixed("created", XT_DATETIME, 8, 28, 10),
        fixed("modified", XT_DATETIME, 8, 36, 11),
    ])
}

fn sys_schobjs_layout_782() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("id", XT_INT, 4, 4, 1),
        variable("name", XT_NVARCHAR, 1, 2),
        fixed("nsid", XT_INT, 4, 8, 3),
        fixed("nsclass", XT_TINYINT, 1, 12, 4),
        fixed("status", XT_INT, 4, 13, 5),
        fixed("type", XT_CHAR, 2, 17, 6),
        fixed("pid", XT_INT, 4, 19, 7),
        fixed("pclass", XT_TINYINT, 1, 23, 8),
        fixed("intprop", XT_INT, 4, 24, 9),
        fixed("created", XT_DATETIME, 8, 28, 10),
        fixed("modified", XT_DATETIME, 8, 36, 11),
        fixed("status2", XT_INT, 4, 44, 12),
    ])
}

fn sys_colpars_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("id", XT_INT, 4, 4, 1),
        fixed("number", XT_SMALLINT, 2, 8, 2),
        fixed("colid", XT_INT, 4, 10, 3),
        variable("name", XT_NVARCHAR, 1, 4),
        fixed("xtype", XT_TINYINT, 1, 14, 5),
        fixed("utype", XT_INT, 4, 15, 6),
        fixed("length", XT_SMALLINT, 2, 19, 7),
        fixed("prec", XT_TINYINT, 1, 21, 8),
        fixed("scale", XT_TINYINT, 1, 22, 9),
        fixed("collationid", XT_INT, 4, 23, 10),
        fixed("status", XT_INT, 4, 27, 11),
        fixed("maxinrow", XT_SMALLINT, 2, 31, 12),
        fixed("xmlns", XT_INT, 4, 33, 13),
        fixed("dflt", XT_INT, 4, 37, 14),
        fixed("chk", XT_INT, 4, 41, 15),
        variable("idtval", 165, 2, 16),
    ])
}

fn sys_rowsets_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("rowsetid", XT_BIGINT, 8, 4, 1),
        fixed("ownertype", XT_TINYINT, 1, 12, 2),
        fixed("idmajor", XT_INT, 4, 13, 3),
        fixed("idminor", XT_INT, 4, 17, 4),
        fixed("numpart", XT_INT, 4, 21, 5),
        fixed("status", XT_INT, 4, 25, 6),
        fixed("fgidfs", XT_SMALLINT, 2, 29, 7),
        fixed("rcrows", XT_BIGINT, 8, 31, 8),
    ])
}

fn sys_rowsets_layout_782() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("rowsetid", XT_BIGINT, 8, 4, 1),
        fixed("ownertype", XT_TINYINT, 1, 12, 2),
        fixed("idmajor", XT_INT, 4, 13, 3),
        fixed("idminor", XT_INT, 4, 17, 4),
        fixed("numpart", XT_INT, 4, 21, 5),
        fixed("status", XT_INT, 4, 25, 6),
        fixed("fgidfs", XT_SMALLINT, 2, 29, 7),
        fixed("rcrows", XT_BIGINT, 8, 31, 8),
        fixed("cmprlevel", XT_TINYINT, 1, 39, 9),
        fixed("fillfact", XT_TINYINT, 1, 40, 10),
        fixed("maxnullbit", XT_SMALLINT, 2, 41, 11),
        fixed("maxleaf", XT_INT, 4, 43, 12),
        fixed("maxint", XT_SMALLINT, 2, 47, 13),
        fixed("minleaf", XT_SMALLINT, 2, 49, 14),
        fixed("minint", XT_SMALLINT, 2, 51, 15),
        variable("rsguid", 165, 1, 16),
        variable("lockres", 165, 2, 17),
        fixed("scope_id", XT_INT, 4, 53, 18),
    ])
}

fn sys_allocunits_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("auid", XT_BIGINT, 8, 4, 1),
        fixed("type", XT_TINYINT, 1, 12, 2),
        fixed("ownerid", XT_BIGINT, 8, 13, 3),
        fixed("status", XT_INT, 4, 21, 4),
        fixed("fgid", XT_SMALLINT, 2, 25, 5),
        fixed("pgfirst", XT_BINARY, 6, 27, 6),
        fixed("pgroot", XT_BINARY, 6, 33, 7),
        fixed("pgfirstiam", XT_BINARY, 6, 39, 8),
        fixed("pcused", XT_BIGINT, 8, 45, 9),
        fixed("pcdata", XT_BIGINT, 8, 53, 10),
        fixed("pcreserved", XT_BIGINT, 8, 61, 11),
    ])
}

fn sys_rowsetcolumns_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("rowsetid", XT_BIGINT, 8, 4, 1),
        fixed("rowsetcolid", XT_INT, 4, 12, 2),
        fixed("hobtcolid", XT_INT, 4, 16, 3),
        fixed("status", XT_INT, 4, 20, 4),
        fixed("rcmodified", XT_BIGINT, 8, 24, 5),
        fixed("maxinrowlen", XT_SMALLINT, 2, 32, 6),
    ])
}

fn sys_hobtcolumns_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("hobtid", XT_BIGINT, 8, 4, 1),
        fixed("hobtcolumnid", XT_INT, 4, 12, 2),
        fixed("status", XT_INT, 4, 16, 3),
        fixed("ordkey", XT_SMALLINT, 2, 20, 4),
        fixed("xtype", XT_TINYINT, 1, 22, 5),
        fixed("length", XT_SMALLINT, 2, 23, 6),
        fixed("prec", XT_TINYINT, 1, 25, 7),
        fixed("scale", XT_TINYINT, 1, 26, 8),
        fixed("collationid", XT_INT, 4, 27, 9),
        fixed("offsetleaf", XT_SMALLINT, 2, 31, 10),
        fixed("offsetint", XT_SMALLINT, 2, 33, 11),
        fixed("bitposleaf", XT_TINYINT, 1, 35, 12),
        fixed("bitposint", XT_TINYINT, 1, 36, 13),
        fixed("nullbitleaf", XT_SMALLINT, 2, 37, 14),
        fixed("nullbitint", XT_SMALLINT, 2, 39, 15),
    ])
}

fn sys_rscols_layout() -> Vec<ColumnLayout> {
    layout(vec![
        fixed("rsid", XT_BIGINT, 8, 4, 1),
        fixed("rscolid", XT_INT, 4, 12, 2),
        fixed("hbcolid", XT_INT, 4, 16, 3),
        fixed("rcmodified", XT_BIGINT, 8, 20, 4),
        fixed("ti", XT_INT, 4, 28, 5),
        fixed("cid", XT_INT, 4, 32, 6),
        fixed("ordkey", XT_SMALLINT, 2, 36, 7),
        fixed("maxinrowlen", XT_SMALLINT, 2, 38, 8),
        fixed("status", XT_INT, 4, 40, 9),
        fixed("offset", XT_INT, 4, 44, 10),
        fixed("nullbit", XT_INT, 4, 48, 11),
        fixed("bitpos", XT_SMALLINT, 2, 52, 12),
        variable("colguid", 165, 1, 13),
    ])
}

/// The catalog layouts of one database version. The tables whose layout did
/// not change between versions share the same definition; the others have one
/// layout per version here.
struct SystemLayouts {
    schobjs: Vec<ColumnLayout>,
    rowset_columns: Option<Vec<ColumnLayout>>,
    hobt_columns: Option<Vec<ColumnLayout>>,
    rscols: Option<Vec<ColumnLayout>>,
    colpars: Vec<ColumnLayout>,
    rowsets: Vec<ColumnLayout>,
    rowset_compression: Option<usize>,
    allocunits: Vec<ColumnLayout>,
}

impl SystemLayouts {
    fn for_version(version: Version) -> Self {
        match version {
            Version::V611 => Self {
                schobjs: sys_schobjs_layout(),
                rowset_columns: Some(sys_rowsetcolumns_layout()),
                hobt_columns: Some(sys_hobtcolumns_layout()),
                rscols: None,
                colpars: sys_colpars_layout(),
                rowsets: sys_rowsets_layout(),
                rowset_compression: None,
                allocunits: sys_allocunits_layout(),
            },
            Version::V782 => Self {
                schobjs: sys_schobjs_layout_782(),
                rowset_columns: None,
                hobt_columns: None,
                rscols: Some(sys_rscols_layout()),
                colpars: sys_colpars_layout(),
                rowsets: sys_rowsets_layout_782(),
                rowset_compression: Some(8),
                allocunits: sys_allocunits_layout(),
            },
        }
    }
}

/// Fixed SQL Server type lengths that do not store their length in `ti`.
fn intrinsic_length(xtype: u8) -> Option<i16> {
    match xtype {
        36 => Some(16),
        48 => Some(1),
        52 => Some(2),
        56 => Some(4),
        58 => Some(4),
        61 => Some(8),
        62 => Some(8),
        104 => Some(1),
        127 => Some(8),
        _ => None,
    }
}

fn system_rows(
    data: &[u8],
    pages: usize,
    object_id: u32,
    index_id: u16,
    columns: &[ColumnLayout],
) -> Result<Vec<Row>, Error> {
    let mut rows = Vec::new();
    let mut found = false;
    for number in 0..pages {
        let page = Page::new(data, number as u32, pages)?;
        if page.signature() != 1
            || page.kind() != 1
            || page.object_id() != object_id
            || page.index_id() != index_id
        {
            continue;
        }
        if page.own_page() != number as u32 {
            return Err(Error::Page {
                page: number as u32,
                reason: "own page number does not match the physical page",
            });
        }
        found = true;
        let data_end = page.data_end()?;
        for (slot, record) in page.records(data_end)?.into_iter().enumerate() {
            let Some(record) = record else {
                continue;
            };
            if let Some(row) = decode_record(number as u32, slot, record, columns)? {
                rows.push(row);
            }
        }
    }
    if !found {
        return Err(Error::MissingSystemTable { object_id });
    }
    Ok(rows)
}

fn integer(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<i64, Error> {
    row.get(index)
        .and_then(Value::as_i64)
        .ok_or(Error::CatalogValue { table, column })
}

fn positive_u64(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<u64, Error> {
    let value = integer(row, index, table, column)?;
    u64::try_from(value).map_err(|_| Error::CatalogValue { table, column })
}

/// SQL Server object ids and packed fields are signed 32-bit integers; system
/// objects may use the high bit. Keep the 32-bit bit pattern so lookups
/// between catalog tables compare equal and packed fields unpack correctly.
fn signed_bits(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<u32, Error> {
    let value = integer(row, index, table, column)?;
    i32::try_from(value)
        .map(|v| v as u32)
        .map_err(|_| Error::CatalogValue { table, column })
}

fn object_id(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<u32, Error> {
    signed_bits(row, index, table, column)
}

fn text(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<String, Error> {
    row.get(index)
        .and_then(Value::as_text)
        .map(ToOwned::to_owned)
        .ok_or(Error::CatalogValue { table, column })
}

fn bytes<'a>(
    row: &'a Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<&'a [u8], Error> {
    row.get(index)
        .and_then(Value::as_bytes)
        .ok_or(Error::CatalogValue { table, column })
}

fn small_i16(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<i16, Error> {
    let value = integer(row, index, table, column)?;
    i16::try_from(value).map_err(|_| Error::CatalogValue { table, column })
}

fn small_u8(
    row: &Row,
    index: usize,
    table: &'static str,
    column: &'static str,
) -> Result<u8, Error> {
    let value = integer(row, index, table, column)?;
    u8::try_from(value).map_err(|_| Error::CatalogValue { table, column })
}

impl Catalog {
    pub fn read(data: &[u8], pages: usize, version: Version) -> Result<Self, Error> {
        let layouts = SystemLayouts::for_version(version);
        let mut catalog = Self::default();
        let objects = system_rows(data, pages, 34, 1, &layouts.schobjs)?;
        for row in &objects {
            let id = object_id(row, 0, "sysschobjs", "id")?;
            let name = text(row, 1, "sysschobjs", "name")?;
            let index = catalog.objects.len();
            catalog.objects.push(Object {
                id,
                name: name.clone(),
            });
            catalog.by_name.entry(name).or_default().push(index);
        }

        if let Some(layout) = &layouts.rowset_columns {
            let rowset_columns = system_rows(data, pages, 4, 0, layout)?;
            for row in &rowset_columns {
                let rowset = positive_u64(row, 0, "sysrowsetcolumns", "rowsetid")?;
                let col_id = integer(row, 1, "sysrowsetcolumns", "rowsetcolid")?;
                let col_id = i32::try_from(col_id).map_err(|_| Error::CatalogValue {
                    table: "sysrowsetcolumns",
                    column: "rowsetcolid",
                })?;
                let hobt_col_id = integer(row, 2, "sysrowsetcolumns", "hobtcolid")?;
                let hobt_col_id = i32::try_from(hobt_col_id).map_err(|_| Error::CatalogValue {
                    table: "sysrowsetcolumns",
                    column: "hobtcolid",
                })?;
                let entry = catalog.rowset_columns.entry(rowset).or_default();
                if entry.insert(col_id, RowsetColumn { hobt_col_id }).is_some() {
                    return Err(Error::Catalog {
                        reason: "duplicate rowset column",
                    });
                }
            }
        }

        if let Some(layout) = &layouts.hobt_columns {
            let hobt_columns = system_rows(data, pages, 13, 0, layout)?;
            for row in &hobt_columns {
                let hobt = positive_u64(row, 0, "syshobtcolumns", "hobtid")?;
                let column_id = integer(row, 1, "syshobtcolumns", "hobtcolumnid")?;
                let column_id = i32::try_from(column_id).map_err(|_| Error::CatalogValue {
                    table: "syshobtcolumns",
                    column: "hobtcolumnid",
                })?;
                let column = HobtColumn {
                    xtype: small_u8(row, 4, "syshobtcolumns", "xtype")?,
                    length: small_i16(row, 5, "syshobtcolumns", "length")?,
                    offset_leaf: small_i16(row, 9, "syshobtcolumns", "offsetleaf")?,
                    bitpos_leaf: small_u8(row, 11, "syshobtcolumns", "bitposleaf")?,
                    nullbit_leaf: small_i16(row, 13, "syshobtcolumns", "nullbitleaf")?,
                };
                let entry = catalog.hobt_columns.entry(hobt).or_default();
                if entry.insert(column_id, column).is_some() {
                    return Err(Error::Catalog {
                        reason: "duplicate hobt column",
                    });
                }
            }
        }

        if let Some(layout) = &layouts.rscols {
            let rscols = system_rows(data, pages, 3, 0, layout)?;
            for row in &rscols {
                let rowset = positive_u64(row, 0, "sysrscols", "rsid")?;
                let col_id = integer(row, 1, "sysrscols", "rscolid")?;
                let col_id = i32::try_from(col_id).map_err(|_| Error::CatalogValue {
                    table: "sysrscols",
                    column: "rscolid",
                })?;
                let hobt_col_id = integer(row, 2, "sysrscols", "hbcolid")?;
                let hobt_col_id = i32::try_from(hobt_col_id).map_err(|_| Error::CatalogValue {
                    table: "sysrscols",
                    column: "hbcolid",
                })?;
                let ti = signed_bits(row, 4, "sysrscols", "ti")?;
                let xtype = (ti & 0xff) as u8;
                let packed_length = (ti >> 8) as i32;
                let length = if packed_length > 0 {
                    i16::try_from(packed_length).map_err(|_| Error::CatalogValue {
                        table: "sysrscols",
                        column: "ti",
                    })?
                } else {
                    intrinsic_length(xtype).unwrap_or(0)
                };
                let offset = signed_bits(row, 9, "sysrscols", "offset")?;
                let nullbit = signed_bits(row, 10, "sysrscols", "nullbit")?;
                let bitpos = signed_bits(row, 11, "sysrscols", "bitpos")?;
                let column = HobtColumn {
                    xtype,
                    length,
                    offset_leaf: (offset & 0xffff) as u16 as i16,
                    bitpos_leaf: (bitpos & 0xff) as u8,
                    nullbit_leaf: (nullbit & 0xffff) as u16 as i16,
                };
                if catalog
                    .rowset_columns
                    .entry(rowset)
                    .or_default()
                    .insert(col_id, RowsetColumn { hobt_col_id })
                    .is_some()
                {
                    return Err(Error::Catalog {
                        reason: "duplicate rowset column",
                    });
                }
                if catalog
                    .hobt_columns
                    .entry(rowset)
                    .or_default()
                    .insert(hobt_col_id, column)
                    .is_some()
                {
                    return Err(Error::Catalog {
                        reason: "duplicate hobt column",
                    });
                }
            }
        }

        let colpars = system_rows(data, pages, 41, 1, &layouts.colpars)?;
        for row in &colpars {
            let number = integer(row, 1, "syscolpars", "number")?;
            if number != 0 {
                continue;
            }
            let object = object_id(row, 0, "syscolpars", "id")?;
            let col_id = integer(row, 2, "syscolpars", "colid")?;
            let col_id = i32::try_from(col_id).map_err(|_| Error::CatalogValue {
                table: "syscolpars",
                column: "colid",
            })?;
            let column = ColPar {
                name: text(row, 3, "syscolpars", "name")?,
            };
            let entry = catalog.colpars.entry(object).or_default();
            if entry.insert(col_id, column).is_some() {
                return Err(Error::Catalog {
                    reason: "duplicate column definition",
                });
            }
        }

        let rowsets = system_rows(data, pages, 5, 0, &layouts.rowsets)?;
        for row in &rowsets {
            let rowset_id = positive_u64(row, 0, "sysrowsets", "rowsetid")?;
            let object = object_id(row, 2, "sysrowsets", "idmajor")?;
            let index = integer(row, 3, "sysrowsets", "idminor")?;
            if !matches!(index, 0 | 1) {
                continue;
            }
            let rcrows = positive_u64(row, 7, "sysrowsets", "rcrows")?;
            let compression = match layouts.rowset_compression {
                Some(index) => small_u8(row, index, "sysrowsets", "cmprlevel")?,
                None => 0,
            };
            if catalog.rowsets.contains_key(&object) {
                return Err(Error::AmbiguousRowset { object_id: object });
            }
            catalog.rowsets.insert(
                object,
                BaseRowset {
                    id: rowset_id,
                    rcrows,
                    compression,
                },
            );
        }

        let allocunits = system_rows(data, pages, 7, 0, &layouts.allocunits)?;
        for row in &allocunits {
            let auid = positive_u64(row, 0, "sysallocunits", "auid")?;
            let kind = small_u8(row, 1, "sysallocunits", "type")?;
            if kind == 2 {
                // LOB_DATA is owned by the partition. Keep malformed or
                // ambiguous chains unavailable without breaking inline reads.
                if let Ok(owner) = positive_u64(row, 2, "sysallocunits", "ownerid") {
                    let iam = bytes(row, 7, "sysallocunits", "pgfirstiam").ok();
                    let page = iam
                        .and_then(|p| u32_at(p, 0))
                        .filter(|n| *n != 0 && iam.and_then(|p| u16_at(p, 4)) == Some(1));
                    catalog
                        .lob_units
                        .entry(owner)
                        .and_modify(|a| *a = None)
                        .or_insert_with(|| {
                            page.map(|n| Allocation {
                                auid,
                                iam_page: Some(n),
                            })
                        });
                }
                continue;
            }
            if kind != 1 {
                continue;
            }
            let owner = positive_u64(row, 2, "sysallocunits", "ownerid")?;
            let iam = bytes(row, 7, "sysallocunits", "pgfirstiam")?;
            let page = u32_at(iam, 0).ok_or(Error::CatalogValue {
                table: "sysallocunits",
                column: "pgfirstiam",
            })?;
            let file = u16_at(iam, 4).ok_or(Error::CatalogValue {
                table: "sysallocunits",
                column: "pgfirstiam",
            })?;
            let iam_page = if page == 0 && file == 0 {
                None
            } else if file != 1 {
                return Err(Error::Allocation {
                    rowset: owner,
                    reason: "IAM page is not in the primary file",
                });
            } else if page == 0 {
                return Err(Error::Allocation {
                    rowset: owner,
                    reason: "IAM page is zero in the primary file",
                });
            } else {
                Some(page)
            };
            if catalog
                .allocations
                .insert(owner, Allocation { auid, iam_page })
                .is_some()
            {
                return Err(Error::Catalog {
                    reason: "duplicate allocation unit for a rowset",
                });
            }
        }
        Ok(catalog)
    }

    pub(super) fn lob_unit(&self, name: &str) -> Result<&Allocation, Error> {
        let object = self.object(name)?;
        let rowset = self.rowsets.get(&object.id).ok_or(Error::MissingRowset {
            object_id: object.id,
        })?;
        self.lob_units
            .get(&rowset.id)
            .and_then(Option::as_ref)
            .ok_or(Error::MissingAllocation { rowset: rowset.id })
    }
    pub fn table_plan(&self, name: &str) -> Result<TablePlan, Error> {
        let object = self.object(name)?;
        let rowset = self.rowsets.get(&object.id).ok_or(Error::MissingRowset {
            object_id: object.id,
        })?;
        if rowset.compression != 0 {
            return Err(Error::UnsupportedCompression {
                rowset: rowset.id,
                level: rowset.compression,
            });
        }
        let columns = self.layout(name, object.id, rowset.id)?;
        let allocation = self
            .allocations
            .get(&rowset.id)
            .ok_or(Error::MissingAllocation { rowset: rowset.id })?;
        Ok(TablePlan {
            name: object.name.clone(),
            columns,
            rowset_id: rowset.id,
            rcrows: rowset.rcrows,
            auid: allocation.auid,
            iam_page: allocation.iam_page,
        })
    }

    fn object(&self, name: &str) -> Result<&Object, Error> {
        let Some(indices) = self.by_name.get(name) else {
            return Err(Error::UnknownObject {
                name: name.to_string(),
            });
        };
        let Some(index) = indices.first() else {
            return Err(Error::UnknownObject {
                name: name.to_string(),
            });
        };
        if indices.len() > 1 {
            return Err(Error::AmbiguousObject {
                name: name.to_string(),
            });
        }
        Ok(&self.objects[*index])
    }

    pub fn layout(
        &self,
        table: &str,
        object_id: u32,
        rowset_id: u64,
    ) -> Result<Vec<ColumnLayout>, Error> {
        let Some(columns) = self.colpars.get(&object_id) else {
            return Err(Error::MissingColumns {
                table: table.to_string(),
            });
        };
        if columns.is_empty() {
            return Err(Error::MissingColumns {
                table: table.to_string(),
            });
        }
        let rowset_columns = self.rowset_columns.get(&rowset_id);
        let hobt_columns = self.hobt_columns.get(&rowset_id);
        let mut seen = BTreeSet::new();
        let mut layout = Vec::with_capacity(columns.len());
        for (col_id, column) in columns {
            let unproven = |reason: &'static str| Error::UnprovenColumn {
                table: table.to_string(),
                column: column.name.clone(),
                reason,
            };
            let rowset_column = rowset_columns
                .and_then(|mapping| mapping.get(col_id))
                .ok_or_else(|| unproven("no rowset column for this column"))?;
            let hobt = hobt_columns
                .and_then(|mapping| mapping.get(&rowset_column.hobt_col_id))
                .ok_or_else(|| unproven("no hobt column for the rowset column"))?;
            if hobt.xtype == 0 {
                return Err(unproven("the hobt column has no type"));
            }
            let place = if hobt.offset_leaf < 0 {
                let slot = usize::try_from(-i32::from(hobt.offset_leaf))
                    .map_err(|_| unproven("variable slot overflows"))?;
                if slot == 0 {
                    return Err(unproven("variable slot 0 is not valid"));
                }
                Place::Variable { slot }
            } else if hobt.offset_leaf > 0 {
                let offset = usize::try_from(hobt.offset_leaf)
                    .map_err(|_| unproven("fixed offset overflows"))?;
                if hobt.xtype == XT_BIT {
                    if hobt.bitpos_leaf >= 8 {
                        return Err(unproven("bit position is beyond the byte"));
                    }
                    if hobt.length < 1 {
                        return Err(unproven("bit column has no byte length"));
                    }
                    Place::Bit {
                        offset,
                        bit: hobt.bitpos_leaf,
                    }
                } else {
                    if hobt.length <= 0 {
                        return Err(unproven("fixed column has no positive length"));
                    }
                    Place::Fixed { offset }
                }
            } else {
                return Err(unproven("the leaf offset is zero"));
            };
            if hobt.nullbit_leaf <= 0 {
                return Err(unproven("the null-bit position is not positive"));
            }
            if !seen.insert(column.name.clone()) {
                return Err(unproven("the column name appears more than once"));
            }
            layout.push(ColumnLayout {
                name: column.name.clone(),
                xtype: hobt.xtype,
                length: usize::try_from(hobt.length)
                    .map_err(|_| unproven("column length is negative"))?,
                place,
                null_bit: usize::try_from(hobt.nullbit_leaf)
                    .map_err(|_| unproven("null-bit position overflows"))?,
            });
        }
        Ok(layout)
    }
}
