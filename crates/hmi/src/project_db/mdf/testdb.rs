//! In-memory builder for small synthetic SQL Server data files used by the
//! unit tests. Names and values here are invented; no real project bytes.

use super::Version;
use super::page::PAGE_SIZE;

pub(crate) const KEY_INDEX: u16 = 256;

#[derive(Clone, Debug)]
pub(crate) enum TestVal {
    Null,
    Int(i64),
    Bool(bool),
    Text(String),
    Guid([u8; 16]),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug)]
pub(crate) enum TestPlace {
    Fixed(usize),
    Bit(usize, u8),
    Var(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Col {
    pub name: &'static str,
    pub colid: i32,
    pub xtype: u8,
    pub length: usize,
    pub place: TestPlace,
    pub nullbit: usize,
}

impl Col {
    pub fn fixed(
        name: &'static str,
        xtype: u8,
        length: usize,
        offset: usize,
        nullbit: usize,
    ) -> Self {
        Self {
            name,
            colid: 0,
            xtype,
            length,
            place: TestPlace::Fixed(offset),
            nullbit,
        }
    }

    pub fn bit(name: &'static str, offset: usize, bit: u8, nullbit: usize) -> Self {
        Self {
            name,
            colid: 0,
            xtype: 104,
            length: 1,
            place: TestPlace::Bit(offset, bit),
            nullbit,
        }
    }

    pub fn var(name: &'static str, slot: usize, nullbit: usize) -> Self {
        Self {
            name,
            colid: 0,
            xtype: 231,
            length: 0,
            place: TestPlace::Var(slot),
            nullbit,
        }
    }

    pub fn with_colid(mut self, colid: i32) -> Self {
        self.colid = colid;
        self
    }
}

#[derive(Clone, Debug)]
pub(crate) struct UserTable {
    pub name: &'static str,
    pub object_id: u32,
    pub rowset_id: u64,
    pub index_minor: i32,
    pub key_obj: u32,
    pub key_idx: u16,
    pub columns: Vec<Col>,
    pub rows: Vec<Vec<TestVal>>,
    pub extras: Vec<u8>,
    pub stale_rows: Vec<Vec<TestVal>>,
    pub via_pointers: bool,
    pub rcrows_override: Option<u64>,
    pub omit_hc: Option<&'static str>,
    pub zero_offset: Option<&'static str>,
    pub compression: u8,
}

impl UserTable {
    pub fn new(
        name: &'static str,
        object_id: u32,
        rowset_id: u64,
        key_obj: u32,
        columns: Vec<Col>,
    ) -> Self {
        Self {
            name,
            object_id,
            rowset_id,
            index_minor: 0,
            key_obj,
            key_idx: KEY_INDEX,
            columns,
            rows: Vec::new(),
            extras: Vec::new(),
            stale_rows: Vec::new(),
            via_pointers: false,
            rcrows_override: None,
            omit_hc: None,
            zero_offset: None,
            compression: 0,
        }
    }

    pub fn with_rows(mut self, rows: Vec<Vec<TestVal>>) -> Self {
        self.rows = rows;
        self
    }
}

fn put_u16(page: &mut [u8; PAGE_SIZE], offset: usize, value: u16) {
    page[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(page: &mut [u8; PAGE_SIZE], offset: usize, value: u32) {
    page[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn encode_utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

pub(crate) fn encode_record(columns: &[Col], values: &[TestVal]) -> Vec<u8> {
    let null_count = columns
        .iter()
        .map(|column| column.nullbit)
        .max()
        .unwrap_or(0);
    let mut fixed_end = 4usize;
    for column in columns {
        let end = match column.place {
            TestPlace::Fixed(offset) => offset + column.length,
            TestPlace::Bit(offset, _) => offset + 1,
            TestPlace::Var(_) => 4,
        };
        fixed_end = fixed_end.max(end);
    }
    let mut record = vec![0u8; fixed_end];
    record[0] = 0x10;
    record[2..4].copy_from_slice(&(fixed_end as u16).to_le_bytes());
    let null_bytes = null_count.div_ceil(8);
    let mut nulls = vec![0u8; null_bytes];
    let mut variable_bytes: Vec<Option<Vec<u8>>> = Vec::new();
    for (index, column) in columns.iter().enumerate() {
        let value = values.get(index).unwrap_or(&TestVal::Null);
        if matches!(value, TestVal::Null) {
            if column.nullbit > 0 {
                let bit = column.nullbit - 1;
                nulls[bit / 8] |= 1 << (bit % 8);
            }
            continue;
        }
        match column.place {
            TestPlace::Fixed(offset) => match value {
                TestVal::Int(value) => {
                    let bytes = value.to_le_bytes();
                    record[offset..offset + column.length].copy_from_slice(&bytes[..column.length]);
                }
                TestVal::Guid(guid) => {
                    record[offset..offset + 16].copy_from_slice(guid);
                }
                TestVal::Bytes(bytes) => {
                    let length = bytes.len().min(column.length);
                    record[offset..offset + length].copy_from_slice(&bytes[..length]);
                }
                TestVal::Text(text) => {
                    let bytes = text.as_bytes();
                    let length = bytes.len().min(column.length);
                    record[offset..offset + length].copy_from_slice(&bytes[..length]);
                }
                TestVal::Bool(_) | TestVal::Null => {}
            },
            TestPlace::Bit(offset, bit) => {
                if matches!(value, TestVal::Bool(true)) {
                    record[offset] |= 1 << bit;
                }
            }
            TestPlace::Var(slot) => {
                let bytes = match value {
                    TestVal::Text(text) => encode_utf16(text),
                    TestVal::Bytes(bytes) => bytes.clone(),
                    _ => Vec::new(),
                };
                if variable_bytes.len() < slot {
                    variable_bytes.resize(slot, None);
                }
                variable_bytes[slot - 1] = Some(bytes);
            }
        }
    }
    record.extend_from_slice(&(null_count as u16).to_le_bytes());
    record.extend_from_slice(&nulls);
    if !variable_bytes.is_empty() {
        record[0] = 0x30;
        let count = variable_bytes.len();
        record.extend_from_slice(&(count as u16).to_le_bytes());
        let ends_start = record.len();
        record.extend_from_slice(&vec![0u8; count * 2]);
        let data_start = record.len();
        let mut data = Vec::new();
        for (index, bytes) in variable_bytes.iter().enumerate() {
            if let Some(bytes) = bytes {
                data.extend_from_slice(bytes);
            }
            let end = (data_start + data.len()) as u16;
            record[ends_start + index * 2..ends_start + index * 2 + 2]
                .copy_from_slice(&end.to_le_bytes());
        }
        record.extend_from_slice(&data);
    }
    record
}

fn make_page(
    number: u32,
    kind: u8,
    key_obj: u32,
    key_idx: u16,
    records: &[Vec<u8>],
) -> [u8; PAGE_SIZE] {
    let mut page = [0u8; PAGE_SIZE];
    page[0] = 1;
    page[1] = kind;
    put_u16(&mut page, 6, key_idx);
    put_u16(&mut page, 22, records.len() as u16);
    put_u32(&mut page, 24, key_obj);
    put_u32(&mut page, 32, number);
    let data_end = PAGE_SIZE - records.len() * 2;
    let mut offset = 96usize;
    for (slot, record) in records.iter().enumerate() {
        assert!(offset + record.len() <= data_end, "test page overflow");
        page[offset..offset + record.len()].copy_from_slice(record);
        put_u16(&mut page, PAGE_SIZE - 2 - slot * 2, offset as u16);
        offset += record.len();
    }
    page
}

fn make_iam(number: u32, extents: &[u32], pointers: &[u32]) -> [u8; PAGE_SIZE] {
    let mut page = make_page(number, 10, 0, 0, &[]);
    put_u16(&mut page, 22, 2);
    put_u16(&mut page, PAGE_SIZE - 2, 96);
    put_u16(&mut page, PAGE_SIZE - 4, 190);
    // Slot 0 fixed data offset 36: range start page 0 in the primary file.
    put_u16(&mut page, 96 + 40, 0);
    put_u16(&mut page, 96 + 44, 1);
    for (slot, page_number) in pointers.iter().take(8).enumerate() {
        let base = 96 + 46 + slot * 6;
        put_u32(&mut page, base, *page_number);
        put_u16(&mut page, base + 4, 1);
    }
    // Slot 1 fixed-part end (relative to the record start at 190): the bitmap
    // fixed data starts at 194 and is 7,988 bytes long.
    put_u16(&mut page, 190 + 2, 7992);
    for extent in extents {
        let byte = 194 + (*extent as usize / 8);
        page[byte] |= 1 << (extent % 8);
    }
    page
}

fn sysobj(id: i32, name: &str) -> Vec<TestVal> {
    vec![
        TestVal::Int(i64::from(id)),
        TestVal::Text(name.to_string()),
        TestVal::Int(1),
        TestVal::Int(0),
        TestVal::Int(0),
        TestVal::Text("U ".to_string()),
        TestVal::Int(0),
        TestVal::Int(0),
        TestVal::Int(0),
        TestVal::Bytes(vec![0; 8]),
        TestVal::Bytes(vec![0; 8]),
    ]
}

fn sysobj_782(id: i32, name: &str) -> Vec<TestVal> {
    let mut row = sysobj(id, name);
    row.push(TestVal::Int(0));
    row
}

fn sys_schobjs_cols() -> Vec<Col> {
    vec![
        Col::fixed("id", 56, 4, 4, 1),
        Col::var("name", 1, 2),
        Col::fixed("nsid", 56, 4, 8, 3),
        Col::fixed("nsclass", 48, 1, 12, 4),
        Col::fixed("status", 56, 4, 13, 5),
        Col::fixed("type", 175, 2, 17, 6),
        Col::fixed("pid", 56, 4, 19, 7),
        Col::fixed("pclass", 48, 1, 23, 8),
        Col::fixed("intprop", 56, 4, 24, 9),
        Col::fixed("created", 61, 8, 28, 10),
        Col::fixed("modified", 61, 8, 36, 11),
    ]
}

fn sys_schobjs_cols_782() -> Vec<Col> {
    let mut columns = sys_schobjs_cols();
    columns.push(Col::fixed("status2", 56, 4, 44, 12));
    columns
}

fn sys_colpars_cols() -> Vec<Col> {
    vec![
        Col::fixed("id", 56, 4, 4, 1),
        Col::fixed("number", 52, 2, 8, 2),
        Col::fixed("colid", 56, 4, 10, 3),
        Col::var("name", 1, 4),
        Col::fixed("xtype", 48, 1, 14, 5),
        Col::fixed("utype", 56, 4, 15, 6),
        Col::fixed("length", 52, 2, 19, 7),
        Col::fixed("prec", 48, 1, 21, 8),
        Col::fixed("scale", 48, 1, 22, 9),
        Col::fixed("collationid", 56, 4, 23, 10),
        Col::fixed("status", 56, 4, 27, 11),
        Col::fixed("maxinrow", 52, 2, 31, 12),
        Col::fixed("xmlns", 56, 4, 33, 13),
        Col::fixed("dflt", 56, 4, 37, 14),
        Col::fixed("chk", 56, 4, 41, 15),
        Col {
            xtype: 165,
            ..Col::var("idtval", 2, 16)
        },
    ]
}

fn sys_rowsetcolumns_cols() -> Vec<Col> {
    vec![
        Col::fixed("rowsetid", 127, 8, 4, 1),
        Col::fixed("rowsetcolid", 56, 4, 12, 2),
        Col::fixed("hobtcolid", 56, 4, 16, 3),
        Col::fixed("status", 56, 4, 20, 4),
        Col::fixed("rcmodified", 127, 8, 24, 5),
        Col::fixed("maxinrowlen", 52, 2, 32, 6),
    ]
}

fn sys_hobtcolumns_cols() -> Vec<Col> {
    vec![
        Col::fixed("hobtid", 127, 8, 4, 1),
        Col::fixed("hobtcolumnid", 56, 4, 12, 2),
        Col::fixed("status", 56, 4, 16, 3),
        Col::fixed("ordkey", 52, 2, 20, 4),
        Col::fixed("xtype", 48, 1, 22, 5),
        Col::fixed("length", 52, 2, 23, 6),
        Col::fixed("prec", 48, 1, 25, 7),
        Col::fixed("scale", 48, 1, 26, 8),
        Col::fixed("collationid", 56, 4, 27, 9),
        Col::fixed("offsetleaf", 52, 2, 31, 10),
        Col::fixed("offsetint", 52, 2, 33, 11),
        Col::fixed("bitposleaf", 48, 1, 35, 12),
        Col::fixed("bitposint", 48, 1, 36, 13),
        Col::fixed("nullbitleaf", 52, 2, 37, 14),
        Col::fixed("nullbitint", 52, 2, 39, 15),
    ]
}

fn sys_rowsets_cols() -> Vec<Col> {
    vec![
        Col::fixed("rowsetid", 127, 8, 4, 1),
        Col::fixed("ownertype", 48, 1, 12, 2),
        Col::fixed("idmajor", 56, 4, 13, 3),
        Col::fixed("idminor", 56, 4, 17, 4),
        Col::fixed("numpart", 56, 4, 21, 5),
        Col::fixed("status", 56, 4, 25, 6),
        Col::fixed("fgidfs", 52, 2, 29, 7),
        Col::fixed("rcrows", 127, 8, 31, 8),
    ]
}

fn sys_rowsets_cols_782() -> Vec<Col> {
    vec![
        Col::fixed("rowsetid", 127, 8, 4, 1),
        Col::fixed("ownertype", 48, 1, 12, 2),
        Col::fixed("idmajor", 56, 4, 13, 3),
        Col::fixed("idminor", 56, 4, 17, 4),
        Col::fixed("numpart", 56, 4, 21, 5),
        Col::fixed("status", 56, 4, 25, 6),
        Col::fixed("fgidfs", 52, 2, 29, 7),
        Col::fixed("rcrows", 127, 8, 31, 8),
        Col::fixed("cmprlevel", 48, 1, 39, 9),
        Col::fixed("fillfact", 48, 1, 40, 10),
        Col::fixed("maxnullbit", 52, 2, 41, 11),
        Col::fixed("maxleaf", 56, 4, 43, 12),
        Col::fixed("maxint", 52, 2, 47, 13),
        Col::fixed("minleaf", 52, 2, 49, 14),
        Col::fixed("minint", 52, 2, 51, 15),
        Col {
            xtype: 165,
            ..Col::var("rsguid", 1, 16)
        },
        Col {
            xtype: 165,
            ..Col::var("lockres", 2, 17)
        },
        Col::fixed("scope_id", 56, 4, 53, 18),
    ]
}

fn sys_rscols_cols() -> Vec<Col> {
    vec![
        Col::fixed("rsid", 127, 8, 4, 1),
        Col::fixed("rscolid", 56, 4, 12, 2),
        Col::fixed("hbcolid", 56, 4, 16, 3),
        Col::fixed("rcmodified", 127, 8, 20, 4),
        Col::fixed("ti", 56, 4, 28, 5),
        Col::fixed("cid", 56, 4, 32, 6),
        Col::fixed("ordkey", 52, 2, 36, 7),
        Col::fixed("maxinrowlen", 52, 2, 38, 8),
        Col::fixed("status", 56, 4, 40, 9),
        Col::fixed("offset", 56, 4, 44, 10),
        Col::fixed("nullbit", 56, 4, 48, 11),
        Col::fixed("bitpos", 52, 2, 52, 12),
        Col {
            xtype: 165,
            ..Col::var("colguid", 1, 13)
        },
    ]
}

fn sys_allocunits_cols() -> Vec<Col> {
    vec![
        Col::fixed("auid", 127, 8, 4, 1),
        Col::fixed("type", 48, 1, 12, 2),
        Col::fixed("ownerid", 127, 8, 13, 3),
        Col::fixed("status", 56, 4, 21, 4),
        Col::fixed("fgid", 52, 2, 25, 5),
        Col::fixed("pgfirst", 173, 6, 27, 6),
        Col::fixed("pgroot", 173, 6, 33, 7),
        Col::fixed("pgfirstiam", 173, 6, 39, 8),
        Col::fixed("pcused", 127, 8, 45, 9),
        Col::fixed("pcdata", 127, 8, 53, 10),
        Col::fixed("pcreserved", 127, 8, 61, 11),
    ]
}

fn page_bytes(page: u32, file: u16) -> Vec<u8> {
    let mut bytes = page.to_le_bytes().to_vec();
    bytes.extend_from_slice(&file.to_le_bytes());
    bytes
}

fn table_cols(table: &UserTable) -> Vec<Col> {
    table
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let mut column = column.clone();
            if column.colid == 0 {
                column.colid = (index + 1) as i32;
            }
            column
        })
        .collect()
}

fn table_rows(table: &UserTable) -> Vec<Vec<u8>> {
    let columns = table_cols(table);
    let mut records: Vec<Vec<u8>> = table
        .rows
        .iter()
        .map(|row| encode_record(&columns, row))
        .collect();
    if let Some(first) = records.first().cloned() {
        for status in &table.extras {
            let mut extra = first.clone();
            extra[0] = *status;
            records.push(extra);
        }
    }
    records
}

fn make_page_for(number: u32, key_obj: u32, key_idx: u16, records: &[Vec<u8>]) -> [u8; PAGE_SIZE] {
    make_page(number, 1, key_obj, key_idx, records)
}

pub(crate) fn build(tables: &[UserTable], version: u16) -> Vec<u8> {
    let layout_version = Version::from_number(version).unwrap_or(Version::V611);
    let mut iam_pages = Vec::new();
    let mut data_pages = Vec::new();
    let mut extents_per_table = Vec::new();
    let mut pointers_per_table = Vec::new();
    let mut reserved = vec![0u32, 9, 20, 21, 22, 23, 24, 25];
    for (index, table) in tables.iter().enumerate() {
        let mut iam = 1u32 + index as u32;
        while reserved.contains(&iam) {
            iam += 1;
        }
        reserved.push(iam);
        let extent = 4u32 + index as u32;
        let data = extent * 8;
        iam_pages.push(iam);
        data_pages.push(data);
        extents_per_table.push(if table.via_pointers {
            Vec::new()
        } else {
            vec![extent]
        });
        pointers_per_table.push(if table.via_pointers {
            vec![data]
        } else {
            Vec::new()
        });
    }
    let max_page = [25u32]
        .into_iter()
        .chain(iam_pages.iter().copied())
        .chain(data_pages.iter().copied())
        .max()
        .unwrap_or(25);
    let mut pages: Vec<[u8; PAGE_SIZE]> = vec![[0u8; PAGE_SIZE]; max_page as usize + 1];
    pages[0][0] = 1;
    pages[0][1] = 15;
    pages[9][0] = 1;
    pages[9][1] = 13;
    put_u32(&mut pages[9], 32, 9);
    put_u16(&mut pages[9], 100, version);

    for (index, table) in tables.iter().enumerate() {
        let number = data_pages[index];
        pages[number as usize] =
            make_page_for(number, table.key_obj, table.key_idx, &table_rows(table));
        pages[iam_pages[index] as usize] = make_iam(
            iam_pages[index],
            &extents_per_table[index],
            &pointers_per_table[index],
        );
    }

    let mut schobjs = Vec::new();
    let mut colpars = Vec::new();
    let mut rowset_columns = Vec::new();
    let mut hobt_columns = Vec::new();
    let mut rscols = Vec::new();
    let mut rowsets = Vec::new();
    let mut allocunits = Vec::new();
    for (index, table) in tables.iter().enumerate() {
        let columns = table_cols(table);
        if layout_version == Version::V782 {
            schobjs.push(sysobj_782(table.object_id as i32, table.name));
        } else {
            schobjs.push(sysobj(table.object_id as i32, table.name));
        }
        for (position, column) in columns.iter().enumerate() {
            let length = column.length as i64;
            colpars.push(vec![
                TestVal::Int(i64::from(table.object_id as i32)),
                TestVal::Int(0),
                TestVal::Int(i64::from(column.colid)),
                TestVal::Text(column.name.to_string()),
                TestVal::Int(i64::from(column.xtype)),
                TestVal::Int(0),
                TestVal::Int(length),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(length),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Null,
            ]);
            let hobt_id = 1000 + column.colid;
            let (offset, bitpos) = match column.place {
                TestPlace::Fixed(offset) => (offset as i16, 0u8),
                TestPlace::Bit(offset, bit) => (offset as i16, bit),
                TestPlace::Var(slot) => (-(slot as i16), 0u8),
            };
            let offset = if table.zero_offset == Some(column.name) {
                0
            } else {
                offset
            };
            if layout_version == Version::V782 {
                if table.omit_hc != Some(column.name) {
                    let packed_length = column.length as i16 as u16;
                    let ti = i64::from(column.xtype) | (i64::from(packed_length) << 8);
                    rscols.push(vec![
                        TestVal::Int(table.rowset_id as i64),
                        TestVal::Int(i64::from(column.colid)),
                        TestVal::Int(i64::from(hobt_id)),
                        TestVal::Int(0),
                        TestVal::Int(ti),
                        TestVal::Int(0),
                        TestVal::Int((columns.len() - position) as i64),
                        TestVal::Int(i64::from(column.length as i16)),
                        TestVal::Int(0),
                        TestVal::Int(i64::from(offset)),
                        TestVal::Int(i64::from(column.nullbit as i16)),
                        TestVal::Int(i64::from(bitpos)),
                        TestVal::Null,
                    ]);
                }
            } else {
                rowset_columns.push(vec![
                    TestVal::Int(table.rowset_id as i64),
                    TestVal::Int(i64::from(column.colid)),
                    TestVal::Int(i64::from(hobt_id)),
                    TestVal::Int(0),
                    TestVal::Int(0),
                    TestVal::Int(length),
                ]);
                if table.omit_hc != Some(column.name) {
                    hobt_columns.push(vec![
                        TestVal::Int(table.rowset_id as i64),
                        TestVal::Int(i64::from(hobt_id)),
                        TestVal::Int(2),
                        TestVal::Int((columns.len() - position) as i64),
                        TestVal::Int(i64::from(column.xtype)),
                        TestVal::Int(i64::from(column.length as i16)),
                        TestVal::Int(0),
                        TestVal::Int(0),
                        TestVal::Int(0),
                        TestVal::Int(i64::from(offset)),
                        TestVal::Int(0),
                        TestVal::Int(i64::from(bitpos)),
                        TestVal::Int(0),
                        TestVal::Int(column.nullbit as i64),
                        TestVal::Int(0),
                    ]);
                }
            }
        }
        let mut rowset_row = vec![
            TestVal::Int(table.rowset_id as i64),
            TestVal::Int(1),
            TestVal::Int(i64::from(table.object_id as i32)),
            TestVal::Int(i64::from(table.index_minor)),
            TestVal::Int(1),
            TestVal::Int(0),
            TestVal::Int(0),
            TestVal::Int(table.rcrows_override.unwrap_or(table.rows.len() as u64) as i64),
        ];
        if layout_version == Version::V782 {
            rowset_row.extend([
                TestVal::Int(i64::from(table.compression)),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Int(0),
                TestVal::Null,
                TestVal::Null,
                TestVal::Int(0),
            ]);
        }
        rowsets.push(rowset_row);
        let auid = (u64::from(table.key_idx) << 48) | (u64::from(table.key_obj) << 16);
        allocunits.push(vec![
            TestVal::Int(auid as i64),
            TestVal::Int(1),
            TestVal::Int(table.rowset_id as i64),
            TestVal::Int(0),
            TestVal::Int(0),
            TestVal::Bytes(page_bytes(data_pages[index], 1)),
            TestVal::Bytes(page_bytes(data_pages[index], 1)),
            TestVal::Bytes(page_bytes(iam_pages[index], 1)),
            TestVal::Int(1),
            TestVal::Int(1),
            TestVal::Int(0),
        ]);
    }

    let encode_rows = |columns: &[Col], rows: &[Vec<TestVal>]| -> Vec<Vec<u8>> {
        rows.iter().map(|row| encode_record(columns, row)).collect()
    };
    let schobjs_cols = if layout_version == Version::V782 {
        sys_schobjs_cols_782()
    } else {
        sys_schobjs_cols()
    };
    let rowsets_cols = if layout_version == Version::V782 {
        sys_rowsets_cols_782()
    } else {
        sys_rowsets_cols()
    };
    pages[20] = make_page(20, 1, 34, 1, &encode_rows(&schobjs_cols, &schobjs));
    pages[21] = make_page(21, 1, 41, 1, &encode_rows(&sys_colpars_cols(), &colpars));
    if layout_version == Version::V782 {
        pages[22] = make_page(22, 1, 3, 0, &encode_rows(&sys_rscols_cols(), &rscols));
    } else {
        pages[22] = make_page(
            22,
            1,
            4,
            0,
            &encode_rows(&sys_rowsetcolumns_cols(), &rowset_columns),
        );
        pages[23] = make_page(
            23,
            1,
            13,
            0,
            &encode_rows(&sys_hobtcolumns_cols(), &hobt_columns),
        );
    }
    pages[24] = make_page(24, 1, 5, 0, &encode_rows(&rowsets_cols, &rowsets));
    pages[25] = make_page(
        25,
        1,
        7,
        0,
        &encode_rows(&sys_allocunits_cols(), &allocunits),
    );

    let mut stale_number = (4 + tables.len() as u32 + 2) * 8;
    for table in tables {
        if table.stale_rows.is_empty() {
            continue;
        }
        let number = stale_number;
        stale_number += 1;
        pages.resize(number as usize + 1, [0u8; PAGE_SIZE]);
        let records = encode_rows(&table_cols(table), &table.stale_rows);
        pages[number as usize] = make_page_for(number, table.key_obj, table.key_idx, &records);
    }
    let mut bytes = Vec::with_capacity(pages.len() * PAGE_SIZE);
    for page in &pages {
        bytes.extend_from_slice(page);
    }
    bytes
}
