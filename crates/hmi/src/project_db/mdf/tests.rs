use super::testdb::{Col, TestVal, UserTable, build};
use super::{Database, Error, Table, Value, Version};

fn simple_table() -> UserTable {
    UserTable::new(
        "DemoTable",
        900,
        5001,
        700,
        vec![
            Col::var("Label", 2, 2).with_colid(3),
            Col::fixed("Number", 56, 4, 4, 1).with_colid(1),
            Col::bit("Flag", 8, 2, 3).with_colid(2),
        ],
    )
}

fn row(number: TestVal, label: TestVal, flag: bool) -> Vec<TestVal> {
    vec![label, number, TestVal::Bool(flag)]
}

fn table(db: &Database<'_>, name: &str) -> Table {
    db.table(name).unwrap()
}

#[test]
fn rows_are_decoded_through_catalog_column_places_not_column_ids() {
    let table = simple_table().with_rows(vec![
        row(TestVal::Int(42), TestVal::Text("Pump".into()), true),
        row(TestVal::Null, TestVal::Null, false),
    ]);
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let table = self::table(&db, "DemoTable");
    assert_eq!(table.columns(), &["Number", "Flag", "Label"]);
    assert_eq!(table.rows().len(), 2);
    let first = &table.rows()[0];
    assert_eq!(first.get(0), Some(&Value::Integer(42)));
    assert_eq!(first.get(1), Some(&Value::Bool(true)));
    assert_eq!(
        first.get(2).and_then(Value::as_text),
        Some("Pump"),
        "variable slot 2 must not be read from column-id order"
    );
    let second = &table.rows()[1];
    assert_eq!(second.get(0), Some(&Value::Null));
    assert_eq!(second.get(1), Some(&Value::Bool(false)));
    assert_eq!(second.get(2), Some(&Value::Null));
}

#[test]
fn ghost_forwarded_and_forwarding_stub_rows_are_handled() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("One".into()),
        true,
    )]);
    table.extras = vec![0x32, 0x3c, 0x04];
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let table = self::table(&db, "DemoTable");
    assert_eq!(
        table.rows().len(),
        2,
        "forwarded target is kept, ghost and stub skipped"
    );
    assert_eq!(table.rows()[1].get(0), Some(&Value::Integer(1)));
}

#[test]
fn an_unknown_record_status_is_an_error_not_a_row() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("One".into()),
        true,
    )]);
    table.extras = vec![0x0e];
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert!(
        matches!(error, Error::UnsupportedRecord { .. }),
        "{error:?}"
    );
}

#[test]
fn stale_unallocated_pages_are_not_read() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("Real".into()),
        false,
    )]);
    table.stale_rows = vec![row(TestVal::Int(99), TestVal::Text("Old".into()), true)];
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let table = self::table(&db, "DemoTable");
    assert_eq!(table.rows().len(), 1);
    assert_eq!(table.rows()[0].get(0), Some(&Value::Integer(1)));
    assert_eq!(
        table.rows()[0].get(2).and_then(Value::as_text),
        Some("Real")
    );
}

#[test]
fn single_page_pointer_lists_are_followed() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(5),
        TestVal::Text("Pointer".into()),
        true,
    )]);
    table.via_pointers = true;
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let table = self::table(&db, "DemoTable");
    assert_eq!(table.rows().len(), 1);
    assert_eq!(table.rows()[0].get(0), Some(&Value::Integer(5)));
}

#[test]
fn a_column_without_a_proven_hobt_place_is_an_error() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("One".into()),
        true,
    )]);
    table.omit_hc = Some("Label");
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert!(matches!(error, Error::UnprovenColumn { .. }), "{error:?}");
}

#[test]
fn a_zero_leaf_offset_is_an_error() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("One".into()),
        true,
    )]);
    table.zero_offset = Some("Number");
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert!(matches!(error, Error::UnprovenColumn { .. }), "{error:?}");
}

#[test]
fn other_database_versions_and_non_database_bytes_are_refused() {
    assert_eq!(Version::from_number(611), Some(Version::V611));
    assert_eq!(Version::from_number(782), Some(Version::V782));
    assert_eq!(Version::from_number(539), None);
    assert_eq!(Version::V611.number(), 611);
    assert_eq!(Version::V782.number(), 782);
    let table = simple_table();
    let bytes = build(&[table], 612);
    let error = Database::parse(&bytes).err().unwrap();
    assert_eq!(error, Error::UnsupportedVersion { version: 612 });
    let text = error.to_string();
    assert!(text.contains("611") && text.contains("782"), "{text}");
    let error = Database::parse(b"not a database").err().unwrap();
    assert_eq!(error, Error::NotADatabase);
    let mut wrong = build(&[simple_table()], 611);
    wrong.pop();
    assert!(matches!(
        Database::parse(&wrong),
        Err(Error::WrongSize { .. })
    ));
}

#[test]
fn version_782_reads_the_same_table_columns_and_rows() {
    let table = simple_table().with_rows(vec![
        row(TestVal::Int(42), TestVal::Text("Pump".into()), true),
        row(TestVal::Null, TestVal::Null, false),
    ]);
    let bytes_611 = build(std::slice::from_ref(&table), 611);
    let bytes_782 = build(&[table], 782);
    let db_611 = Database::parse(&bytes_611).unwrap();
    let db_782 = Database::parse(&bytes_782).unwrap();
    let table_611 = db_611.table("DemoTable").unwrap();
    let table_782 = db_782.table("DemoTable").unwrap();
    assert_eq!(table_782.columns(), &["Number", "Flag", "Label"]);
    assert_eq!(table_611.columns(), table_782.columns());
    assert_eq!(table_611.rows(), table_782.rows());
    assert!(table_782.rows_match_catalog());
}

#[test]
fn version_782_object_ids_with_the_high_bit_set_are_kept() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(7),
        TestVal::Text("Signed".into()),
        true,
    )]);
    table.object_id = 0xf000_0001;
    let bytes = build(&[table], 782);
    let db = Database::parse(&bytes).unwrap();
    let table = db.table("DemoTable").unwrap();
    assert_eq!(table.rows().len(), 1);
    assert_eq!(table.rows()[0].get(0), Some(&Value::Integer(7)));
    assert_eq!(
        table.rows()[0].get(2).and_then(Value::as_text),
        Some("Signed")
    );
}

#[test]
fn a_compressed_rowset_is_refused_with_a_typed_error() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(7),
        TestVal::Text("Packed".into()),
        true,
    )]);
    table.compression = 2;
    let bytes = build(&[table], 782);
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert_eq!(
        error,
        Error::UnsupportedCompression {
            rowset: 5001,
            level: 2
        }
    );
    assert!(error.to_string().contains("compression level 2"));
}

#[test]
fn version_tag_and_unknown_high_status_bits_are_refused() {
    for status in [0x50u8, 0x90u8] {
        let mut table = simple_table().with_rows(vec![row(
            TestVal::Int(1),
            TestVal::Text("One".into()),
            true,
        )]);
        table.extras = vec![status];
        let bytes = build(&[table], 611);
        let db = Database::parse(&bytes).unwrap();
        let error = db.table("DemoTable").unwrap_err();
        assert!(
            matches!(error, Error::UnsupportedRecord { status: s, .. } if s == status),
            "{error:?}"
        );
    }
}

#[test]
fn a_corrupted_slot_offset_is_an_error_not_a_panic() {
    let mut table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("One".into()),
        true,
    )]);
    table.rows[0][0] = TestVal::Text("One".into());
    let bytes = build(&[table], 611);
    let mut broken = bytes.clone();
    // Corrupt the slot offset of the user page at the end of the page.
    let page = 32 * 8192;
    broken[page + 8190..page + 8192].copy_from_slice(&0xfffeu16.to_le_bytes());
    let db = Database::parse(&broken).unwrap();
    assert!(db.table("DemoTable").is_err());
}

#[test]
fn unknown_tables_are_refused_with_their_name() {
    let bytes = build(&[simple_table()], 611);
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("MissingTable").unwrap_err();
    assert!(matches!(error, Error::UnknownObject { .. }), "{error:?}");
}

fn one_row_bytes() -> Vec<u8> {
    let table = simple_table().with_rows(vec![row(
        TestVal::Int(1),
        TestVal::Text("One".into()),
        true,
    )]);
    build(&[table], 611)
}

#[test]
fn an_iam_page_chain_is_followed() {
    let mut bytes = one_row_bytes();
    let page = 8192usize;
    let first = page; // IAM page 1
    let second = 2 * page;
    // Clear the first IAM page's bitmap so only the second page allocates the
    // data page, then link it to page 2.
    bytes[first + 194] = 0;
    bytes[first + 16..first + 20].copy_from_slice(&2u32.to_le_bytes());
    bytes[first + 20..first + 22].copy_from_slice(&1u16.to_le_bytes());
    let copied = bytes[first..first + page].to_vec();
    bytes[second..second + page].copy_from_slice(&copied);
    bytes[second + 32..second + 36].copy_from_slice(&2u32.to_le_bytes());
    bytes[second + 16..second + 20].fill(0);
    bytes[second + 20..second + 22].fill(0);
    let base = second + 96 + 46;
    bytes[base..base + 4].copy_from_slice(&32u32.to_le_bytes());
    bytes[base + 4..base + 6].copy_from_slice(&1u16.to_le_bytes());
    let db = Database::parse(&bytes).unwrap();
    let table = db.table("DemoTable").unwrap();
    assert_eq!(table.rows().len(), 1);
    assert_eq!(table.rows()[0].get(0), Some(&Value::Integer(1)));
    assert!(table.rows_match_catalog());
}

#[test]
fn an_iam_page_chain_loop_is_refused() {
    let mut bytes = one_row_bytes();
    bytes[8192 + 16..8192 + 20].copy_from_slice(&1u32.to_le_bytes());
    bytes[8192 + 20..8192 + 22].copy_from_slice(&1u16.to_le_bytes());
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert!(
        matches!(
            error,
            Error::Allocation { reason, .. } if reason.contains("loops")
        ),
        "{error:?}"
    );
}

#[test]
fn an_iam_start_page_must_be_the_assumed_range_start() {
    let mut bytes = one_row_bytes();
    bytes[8192 + 96 + 40..8192 + 96 + 44].copy_from_slice(&8u32.to_le_bytes());
    let db = Database::parse(&bytes).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert!(
        matches!(
            error,
            Error::Allocation { reason, .. } if reason.contains("start page")
        ),
        "{error:?}"
    );
}

#[test]
fn extent_bits_past_the_file_end_are_ignored() {
    let mut bytes = one_row_bytes();
    // A set bit for extent 1000 (page 8000) lies past the 33-page file; it is
    // a stale out-of-file allocation bit and must not become a page read.
    bytes[8192 + 194 + 1000 / 8] |= 1 << (1000 % 8);
    let db = Database::parse(&bytes).unwrap();
    let table = db.table("DemoTable").unwrap();
    assert_eq!(table.rows().len(), 1);
}

#[test]
fn a_table_carries_the_catalog_row_count() {
    let mut table = simple_table().with_rows(vec![
        row(TestVal::Int(1), TestVal::Text("One".into()), true),
        row(TestVal::Int(2), TestVal::Text("Two".into()), false),
    ]);
    table.rcrows_override = Some(5);
    let bytes = build(&[table], 611);
    let db = Database::parse(&bytes).unwrap();
    let table = db.table("DemoTable").unwrap();
    assert_eq!(table.rows().len(), 2);
    assert_eq!(table.catalog_rows(), 5);
    assert!(!table.rows_match_catalog());
}

#[test]
fn duplicate_slot_offsets_are_refused_as_a_damaged_page() {
    let table = simple_table().with_rows(vec![
        row(TestVal::Int(1), TestVal::Text("One".into()), true),
        row(TestVal::Int(2), TestVal::Text("Two".into()), false),
    ]);
    let bytes = build(&[table], 611);
    let mut broken = bytes.clone();
    let page = 32 * 8192;
    let first = u16::from_le_bytes([broken[page + 8190], broken[page + 8191]]);
    let second = u16::from_le_bytes([broken[page + 8188], broken[page + 8189]]);
    assert_ne!(first, second);
    broken[page + 8188..page + 8190].copy_from_slice(&first.to_le_bytes());
    let db = Database::parse(&broken).unwrap();
    let error = db.table("DemoTable").unwrap_err();
    assert!(
        matches!(error, Error::Page { page: 32, reason } if reason.contains("duplicate slot offset")),
        "{error:?}"
    );
}

#[test]
fn a_record_running_into_the_next_record_is_refused() {
    let table = UserTable::new(
        "FixedTable",
        900,
        5001,
        700,
        vec![Col::fixed("Number", 56, 4, 4, 1).with_colid(1)],
    )
    .with_rows(vec![vec![TestVal::Int(1)], vec![TestVal::Int(2)]]);
    let bytes = build(&[table], 611);
    let mut broken = bytes.clone();
    let page = 32 * 8192;
    let first = usize::from(u16::from_le_bytes([
        broken[page + 8190],
        broken[page + 8191],
    ]));
    let second = usize::from(u16::from_le_bytes([
        broken[page + 8188],
        broken[page + 8189],
    ]));
    assert!(first < second);
    let fixed_end = u16::try_from(second - first + 3).unwrap();
    broken[page + first + 2..page + first + 4].copy_from_slice(&fixed_end.to_le_bytes());
    let db = Database::parse(&broken).unwrap();
    let error = db.table("FixedTable").unwrap_err();
    assert!(
        matches!(
            error,
            Error::Record { page: 32, slot: 0, reason }
                if reason.contains("fixed-part end")
        ),
        "{error:?}"
    );
}

#[test]
fn duplicate_catalog_page_slot_offsets_are_refused() {
    let second = UserTable::new(
        "OtherTable",
        901,
        5002,
        701,
        vec![Col::fixed("Number", 56, 4, 4, 1).with_colid(1)],
    )
    .with_rows(vec![vec![TestVal::Int(2)]]);
    let bytes = build(&[simple_table(), second], 611);
    let mut broken = bytes.clone();
    let page = 20 * 8192;
    let first = u16::from_le_bytes([broken[page + 8190], broken[page + 8191]]);
    let second_slot = u16::from_le_bytes([broken[page + 8188], broken[page + 8189]]);
    assert_ne!(first, second_slot);
    broken[page + 8188..page + 8190].copy_from_slice(&first.to_le_bytes());
    let error = Database::parse(&broken).err().unwrap();
    assert!(
        matches!(error, Error::Page { page: 20, reason } if reason.contains("duplicate slot offset")),
        "{error:?}"
    );
}
