use super::*;
use crate::project::edit::keep_original;
use sclbench_db::{KeepDecision, NewEdit, NewRun, RunItem, Verdict};
use sclbench_s7p::{Language, SubblockKind};
use std::fs;

trait Must<T> {
    fn must(self) -> T;
}

impl<T> Must<T> for Result<T, Failure> {
    fn must(self) -> T {
        self.unwrap_or_else(|e| panic!("{}", e.message()))
    }
}

impl<T> Must<T> for Result<T, sclbench_db::Error> {
    fn must(self) -> T {
        self.unwrap_or_else(|e| panic!("{e}"))
    }
}

impl<T> Must<T> for Result<T, std::io::Error> {
    fn must(self) -> T {
        self.unwrap_or_else(|e| panic!("{e}"))
    }
}

impl<T> Must<T> for Result<T, std::path::StripPrefixError> {
    fn must(self) -> T {
        self.unwrap_or_else(|e| panic!("{e}"))
    }
}

impl<T> Must<T> for Result<T, sclbench_s7p::Error> {
    fn must(self) -> T {
        self.unwrap_or_else(|e| panic!("{e}"))
    }
}

impl<T> Must<T> for Result<T, serde_json::Error> {
    fn must(self) -> T {
        self.unwrap_or_else(|e| panic!("{e}"))
    }
}

impl<T> Must<T> for Option<T> {
    fn must(self) -> T {
        self.unwrap_or_else(|| panic!("missing value"))
    }
}

const CODE_A: &[u8] = &[0x68, 0x1c, 0x00, 0x60, 0x00, 0x00, 0x68, 0x2c, 0x65, 0x00];
const CODE_B: &[u8] = &[0x68, 0x1c, 0x00, 0x02, 0x00, 0x00, 0x68, 0x2c, 0x65, 0x00];
const CODE_C: &[u8] = &[0x68, 0x1c, 0x00, 0x03, 0x00, 0x00, 0x68, 0x2c, 0x65, 0x00];

#[derive(Clone)]
struct TestBlock {
    kind: BlockType,
    number: u32,
    language: u32,
    code: Vec<u8>,
    interface: Vec<u8>,
    extra: Vec<u8>,
    text: Vec<u8>,
    local_data_length: u32,
    name: Vec<u8>,
    family: Vec<u8>,
    author: Vec<u8>,
    version: Vec<u8>,
}

fn fc(number: u32, code: &[u8]) -> TestBlock {
    TestBlock {
        kind: BlockType::Fc,
        number,
        language: 4,
        code: code.to_vec(),
        interface: Vec::new(),
        extra: Vec::new(),
        text: Vec::new(),
        local_data_length: 0,
        name: Vec::new(),
        family: Vec::new(),
        author: Vec::new(),
        version: Vec::new(),
    }
}

fn db(number: u32, values: &[u8]) -> TestBlock {
    TestBlock {
        kind: BlockType::Db,
        number,
        language: 1,
        code: values.to_vec(),
        interface: vec![0x0a, 0, 0x01, 0],
        extra: Vec::new(),
        text: Vec::new(),
        local_data_length: 0,
        name: Vec::new(),
        family: Vec::new(),
        author: Vec::new(),
        version: Vec::new(),
    }
}

fn dbf(fields: &[(&str, u8, u8)], rows: &[Vec<String>]) -> Vec<u8> {
    let header_len = 32 + fields.len() * 32 + 1;
    let record_len: usize = 1 + fields
        .iter()
        .map(|(_, _, len)| usize::from(*len))
        .sum::<usize>();
    let mut out = vec![0u8; 32];
    out[0] = 3;
    out[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    out[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
    out[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
    for (name, kind, len) in fields {
        let mut field = [0u8; 32];
        field[..name.len()].copy_from_slice(name.as_bytes());
        field[11] = *kind;
        field[16] = *len;
        out.extend(field);
    }
    out.push(0x0d);
    for row in rows {
        out.push(b' ');
        for ((_, _, len), value) in fields.iter().zip(row) {
            let mut bytes = value.as_bytes().to_vec();
            bytes.resize(usize::from(*len), b' ');
            out.extend_from_slice(&bytes);
        }
    }
    out.push(0x1a);
    debug_assert_eq!(
        (header_len, record_len),
        (32 + fields.len() * 32 + 1, record_len)
    );
    out
}

fn memo_db(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0u8; 512 * (parts.len() + 1)];
    for (index, part) in parts.iter().enumerate() {
        let start = (index + 1) * 512;
        let block = &mut out[start..start + 512];
        block[..4].copy_from_slice(&[0xff, 0xff, 0x08, 0x00]);
        block[4..8].copy_from_slice(&((part.len() + 8) as u32).to_le_bytes());
        block[8..8 + part.len()].copy_from_slice(part);
    }
    out
}

fn project_files(blocks: &[TestBlock]) -> BTreeMap<String, Vec<u8>> {
    let mut memos: Vec<Vec<u8>> = Vec::new();
    let mut add = |bytes: &[u8]| -> String {
        if bytes.is_empty() {
            return "0".to_owned();
        }
        memos.push(bytes.to_vec());
        memos.len().to_string()
    };
    let mut block_rows = Vec::new();
    let mut sub_rows = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let id = (index + 1).to_string();
        block_rows.push(vec![
            id.clone(),
            block.kind.code().to_string(),
            block.number.to_string(),
        ]);
        let sub_kind = match block.kind {
            BlockType::Ob => 8,
            BlockType::Db => 10,
            BlockType::Fc => 12,
            BlockType::Fb => 14,
            BlockType::Udt => 1,
            _ => 0,
        };
        let text = String::from_utf8_lossy(&block.name).into_owned();
        let family = String::from_utf8_lossy(&block.family).into_owned();
        let author = String::from_utf8_lossy(&block.author).into_owned();
        let version = String::from_utf8_lossy(&block.version).into_owned();
        sub_rows.push(vec![
            id.clone(),
            sub_kind.to_string(),
            "0".to_owned(),
            block.language.to_string(),
            block.local_data_length.to_string(),
            "0".to_owned(),
            String::new(),
            add(&block.code),
            add(&block.interface),
            add(&block.extra),
            text,
            family,
            author,
            version,
        ]);
        let text_kind = match block.kind {
            BlockType::Ob => 3,
            BlockType::Fb => 4,
            BlockType::Fc => 5,
            BlockType::Db => 6,
            _ => 0,
        };
        if text_kind != 0 && !block.text.is_empty() {
            sub_rows.push(vec![
                id,
                text_kind.to_string(),
                "0".to_owned(),
                "1".to_owned(),
                "0".to_owned(),
                "0".to_owned(),
                String::new(),
                add(&block.text),
                "0".to_owned(),
                "0".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ]);
        }
    }
    let blocks_dbf = dbf(
        &[("ID", b'C', 20), ("TYP", b'N', 5), ("NUMMER", b'N', 5)],
        &block_rows,
    );
    let sub_dbf = dbf(
        &[
            ("OBJECTID", b'C', 20),
            ("SUBBLKTYP", b'N', 5),
            ("ATTRIBUTE", b'N', 10),
            ("BLKLANG", b'N', 5),
            ("LOCDATALEN", b'N', 10),
            ("PASSWORD", b'N', 5),
            ("AGRESERVED", b'N', 5),
            ("MC5CODE", b'M', 10),
            ("SSBPART", b'M', 10),
            ("ADDINFO", b'M', 10),
            ("BLOCKNAME", b'C', 32),
            ("BLOCKFNAME", b'C', 32),
            ("USERNAME", b'C', 8),
            ("VERSION", b'C', 8),
        ],
        &sub_rows,
    );
    let cnt = dbf(
        &[
            ("ID", b'N', 10),
            ("NAME", b'C', 20),
            ("ANZFB", b'N', 5),
            ("ANZFC", b'N', 5),
            ("ANZDB", b'N', 5),
            ("ANZOB", b'N', 5),
            ("ANZUDT", b'N', 5),
        ],
        &[vec![
            "1".into(),
            "Blocks".into(),
            "0".into(),
            blocks
                .iter()
                .filter(|b| b.kind == BlockType::Fc)
                .count()
                .to_string(),
            blocks
                .iter()
                .filter(|b| b.kind == BlockType::Db)
                .count()
                .to_string(),
            "0".into(),
            "0".into(),
        ]],
    );
    [
        ("Plant.s7p", b"s7p\x00\xff".to_vec()),
        ("ombstx/offline/BSTCNTOF.DBF", cnt),
        ("ombstx/offline/00000001/BAUSTEIN.DBF", blocks_dbf),
        ("ombstx/offline/00000001/SUBBLK.DBF", sub_dbf),
        ("ombstx/offline/00000001/SUBBLK.DBT", memo_db(&memos)),
    ]
    .into_iter()
    .map(|(path, bytes)| (path.to_owned(), bytes))
    .collect()
}

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sclbench-accept-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).must();
    dir
}

fn write_tree(root: &Path, files: &BTreeMap<String, Vec<u8>>) {
    for (rel, bytes) in files {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).must();
        }
        fs::write(path, bytes).must();
    }
}

fn tree_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).must() {
            let path = entry.must().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .must()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, fs::read(&path).must());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn fixture(label: &str, original: &[TestBlock], copy: &[TestBlock]) -> (PathBuf, PathBuf) {
    let dir = scratch(label);
    let store_path = dir.join("plant.sclb");
    let copy_dir = dir.join("Plant_R");
    let mut store = Store::create(&store_path).must();
    store
        .import_step7(Path::new("/plants/Plant"), &project_files(original))
        .must();
    write_tree(&copy_dir, &project_files(copy));
    record_write(&mut store, &store_path, &copy_dir);
    (store_path, copy_dir)
}

fn record_import(store: &mut Store, copy: &Path) {
    let args = format!("from=/build/import.json plc=Plant copy={}", copy.display());
    store
        .record_run(&NewRun {
            kind: RunKind::Import,
            tool: "test",
            args: &args,
            verdict: Verdict::Ok,
            summary: "compiled 3, failed 0, kept 0",
            note: "",
            items: &[],
        })
        .must();
}

fn record_import_items(store: &mut Store, copy: &Path, items: &[(&str, &str, &str)]) {
    let args = format!("from=/build/import.json plc=Plant copy={}", copy.display());
    let items: Vec<RunItem> = items
        .iter()
        .map(|(item, outcome, note)| RunItem {
            item: (*item).into(),
            outcome: (*outcome).into(),
            note: (*note).into(),
        })
        .collect();
    store
        .record_run(&NewRun {
            kind: RunKind::Import,
            tool: "test",
            args: &args,
            verdict: Verdict::Ok,
            summary: "compiled 3, failed 0, kept 0",
            note: "",
            items: &items,
        })
        .must();
}

fn record_write(store: &mut Store, store_path: &Path, copy: &Path) {
    record_import(store, copy);
    let args = format!(
        "orig={} new={} folder=00000001",
        store_path.display(),
        copy.display()
    );
    store
        .record_run(&NewRun {
            kind: RunKind::Verify,
            tool: "test",
            args: &args,
            verdict: Verdict::Differs,
            summary: "",
            note: "",
            items: &[],
        })
        .must();
}

fn original_blocks() -> Vec<TestBlock> {
    vec![fc(100, CODE_A), fc(101, CODE_A), db(200, &[1, 2])]
}

fn copy_blocks(code: &[u8], db_values: &[u8]) -> Vec<TestBlock> {
    vec![fc(100, code), fc(101, CODE_A), db(200, db_values)]
}

/// FC7 of the build tests: SCL that lifts, with the interface record it
/// was compiled from (an upload's: no declaration text).
const LIFT_CODE: &[u8] = &[
    0x68, 0x1d, 0x68, 0x2c, 0x41, 0x61, 0x00, 0x10, 0xfb, 0xc2, 0x00, 0x02, 0x30, 0x07, 0x00, 0x00,
    0x21, 0xa0, 0x70, 0x02, 0xff, 0xf8, 0x00, 0x03, 0x09, 0x00, 0xfb, 0xc6, 0x00, 0x0c, 0x68, 0x1c,
    0x00, 0x61, 0x00, 0x10, 0x68, 0x2c, 0x65, 0x00,
];
const LIFT_RECORD: &[u8] = &[
    0x01, 0x00, 0x00, 0x1b, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x07, 0x01, 0x08, 0x01, 0x05,
    0x01, 0x05, 0x02, 0x07, 0x02, 0x08, 0x02, 0x01, 0x02, 0x10, 0x05, 0x01, 0x01, 0x00, 0x08, 0x00,
    0x05, 0x05,
];

fn liftable_fc(number: u32) -> TestBlock {
    let mut b = fc(number, LIFT_CODE);
    b.language = 4;
    b.interface = LIFT_RECORD.to_vec();
    b
}

fn keep_err(result: Result<(), Failure>) -> String {
    match result {
        Ok(()) => panic!("keep unexpectedly succeeded"),
        Err(e) => e.message(),
    }
}

#[test]
fn names_labels_and_comments_give_no_code_difference_but_a_real_change_does() {
    let with_sub = |extra: Vec<u8>, decl: &[u8]| {
        let mut b = fc(100, CODE_A);
        b.extra = extra.clone();
        b.interface = vec![0x22];
        let mut block = sclbench_s7p::Block {
            problems: Vec::new(),
            id: String::new(),
            kind: b.kind,
            number: b.number,
            language: Language::from_code(b.language),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![sclbench_s7p::Subblock {
                kind: SubblockKind::FcCode,
                attributes: 0,
                instance_access: None,
                language: Language::from_code(b.language),
                code: b.code,
                interface: b.interface,
                extra: b.extra.clone(),
                lengths: [0; 3],
                local_data_length: 0,
                password: 0,
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }],
        };
        block.subblocks.push(sclbench_s7p::Subblock {
            kind: SubblockKind::FcText,
            attributes: 0,
            instance_access: None,
            language: Language::from_code(1),
            code: decl.to_vec(),
            interface: Vec::new(),
            extra: extra.clone(),
            lengths: [0; 3],
            local_data_length: 0,
            password: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        });
        canonical_code(&block)
    };
    let a = with_sub(vec![1, 2, 3], b"VAR_INPUT\n speed : INT;\nEND_VAR");
    let b = with_sub(vec![9, 8, 7], b"VAR_INPUT\n renamed : INT;\nEND_VAR");
    assert_eq!(
        a, b,
        "comments, titles and declaration names do not change code"
    );
    assert!(!a.is_empty());
    let changed = canonical_code(&sclbench_s7p::Block {
        subblocks: vec![sclbench_s7p::Subblock {
            kind: SubblockKind::FcCode,
            code: CODE_B.to_vec(),
            interface: vec![0x22],
            ..sclbench_s7p::Subblock {
                kind: SubblockKind::FcCode,
                attributes: 0,
                instance_access: None,
                language: Language::from_code(4),
                code: Vec::new(),
                interface: Vec::new(),
                extra: Vec::new(),
                lengths: [0; 3],
                local_data_length: 0,
                password: 0,
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }
        }],
        ..sclbench_s7p::Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Fc,
            number: 100,
            language: Language::from_code(4),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: Vec::new(),
        }
    });
    assert_ne!(a, changed);
}

#[test]
fn accept_then_same_content_again_stays_accepted_and_changes_fall_away() {
    let (store_path, copy_dir) =
        fixture("cycle", &original_blocks(), &copy_blocks(CODE_B, &[1, 3]));
    let overview = super::overview(&store_path).must();
    assert_eq!(overview.rows.len(), 2);
    let fc_row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(fc_row.state, State::ToDecide);
    assert!(fc_row.lines > 0);
    assert_eq!(
        super::compare(&store_path, "FC100", Some(&copy_dir), None)
            .must()
            .diff_lines,
        fc_row.lines
    );
    let db_row = overview.rows.iter().find(|r| r.block == "DB200").must();
    assert_eq!(db_row.lines, 0, "a DB value difference has no code line");
    assert!(db_row.detail.contains("VALUES"), "{}", db_row.detail);

    // wrong --expect writes nothing
    let err = super::accept(
        &store_path,
        "FC100",
        "reason",
        "wrong",
        Some(&copy_dir),
        None,
    )
    .unwrap_err();
    assert!(
        err.message().contains("does not match"),
        "{}",
        err.message()
    );
    assert!(
        Store::open(&store_path)
            .must()
            .accept_decision("00000001", "FC100")
            .must()
            .is_none()
    );

    let accepted = super::accept(
        &store_path,
        "FC100",
        "checked against the CPU",
        &fc_row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    assert_eq!(accepted.row.state, State::Accepted);
    assert_eq!(
        accepted.row.reason.as_deref(),
        Some("checked against the CPU")
    );
    assert!(accepted.row.by.as_deref().is_some_and(|u| !u.is_empty()));
    assert!(accepted.row.at.as_deref().is_some_and(|t| t.ends_with('Z')));
    let saved = Store::open(&store_path)
        .must()
        .accept_decision("00000001", "FC100")
        .must()
        .must();
    assert_eq!(saved.new_code, accepted.row.new_code);
    assert_ne!(saved.original_code, saved.new_code);

    // the same content in another write is still accepted
    let copy2 = copy_dir.with_file_name("Plant_R2");
    write_tree(&copy2, &project_files(&copy_blocks(CODE_B, &[1, 3])));
    let mut store = Store::open(&store_path).must();
    record_write(&mut store, &store_path, &copy2);
    let overview = super::overview(&store_path).must();
    let fc_row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(fc_row.state, State::Accepted);
    assert!(!fc_row.changed);

    // the new side changed: to decide and marked changed
    write_tree(&copy2, &project_files(&copy_blocks(CODE_C, &[1, 3])));
    let overview = super::overview(&store_path).must();
    let fc_row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(fc_row.state, State::ToDecide);
    assert!(fc_row.changed);
    assert_eq!(overview.accepted, 0);

    // the original side changed: with the decision's original hash different,
    // the stored acceptance no longer holds
    let mut store = Store::open(&store_path).must();
    let mut stale = saved.clone();
    stale.original_hash = "old-original".into();
    store.set_accept_decision(&stale).must();
    write_tree(&copy2, &project_files(&copy_blocks(CODE_B, &[1, 3])));
    let overview = super::overview(&store_path).must();
    let fc_row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(fc_row.state, State::ToDecide);
    assert!(fc_row.changed);

    // withdraw takes the decision back
    let accepted = super::accept(
        &store_path,
        "FC100",
        "again",
        &fc_row.hash,
        Some(&copy2),
        None,
    )
    .must();
    assert_eq!(accepted.row.state, State::Accepted);
    assert!(super::withdraw(&store_path, "FC100", Some("00000001")).must());
    let overview = super::overview_at(&store_path, Some(&copy2), None).must();
    let fc_row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(fc_row.state, State::ToDecide);
    assert!(!fc_row.changed);
    assert!(!super::withdraw(&store_path, "FC100", Some("00000001")).must());
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn a_difference_without_a_code_line_says_what_differs() {
    let (store_path, copy_dir) =
        fixture("nocode", &original_blocks(), &copy_blocks(CODE_B, &[1, 3]));
    let db = super::compare(&store_path, "DB200", Some(&copy_dir), None).must();
    assert_eq!(db.diff_lines, 0);
    assert_eq!(db.row.lines, 0);
    assert!(db.row.detail.contains("VALUES"), "{}", db.row.detail);
    assert!(db.lines.is_empty());
    let accepted = super::accept(
        &store_path,
        "DB200",
        "",
        &db.row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    assert_eq!(accepted.row.state, State::Accepted);
    // an interface difference with the same code also reports verify's words
    let mut original = original_blocks();
    original.push(fc(102, CODE_A));
    let mut copy = copy_blocks(CODE_B, &[1, 3]);
    copy.push(TestBlock {
        interface: vec![1, 2, 3, 4],
        ..fc(102, CODE_A)
    });
    let (store2, copy2) = fixture("interface", &original, &copy);
    let cmp = super::compare(&store2, "FC102", Some(&copy2), None).must();
    assert_eq!(cmp.diff_lines, 0, "{}", cmp.row.detail);
    assert!(cmp.row.detail.contains("SSBPART"), "{}", cmp.row.detail);
    let _ = fs::remove_dir_all(store_path.parent().must());
    let _ = fs::remove_dir_all(store2.parent().must());
}

#[test]
fn a_missing_block_cannot_be_accepted() {
    let original = original_blocks();
    let mut copy = copy_blocks(CODE_B, &[1, 3]);
    copy.retain(|b| !(b.kind == BlockType::Fc && b.number == 101));
    let (store_path, copy_dir) = fixture("missing", &original, &copy);
    let err = super::compare(&store_path, "FC101", Some(&copy_dir), None).unwrap_err();
    assert!(err.message().contains("missing"), "{}", err.message());
    let err =
        super::accept(&store_path, "FC101", "", "anything", Some(&copy_dir), None).unwrap_err();
    assert!(err.message().contains("missing"), "{}", err.message());
    assert!(
        Store::open(&store_path)
            .must()
            .accept_decision("00000001", "FC101")
            .must()
            .is_none()
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn status_and_reopening_see_the_stored_decisions_and_a_gone_copy() {
    let (store_path, copy_dir) = fixture(
        "standing",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    let first = crate::report::status::collect(&store_path).must();
    assert_eq!(first.accept.total(), 2);
    assert_eq!(first.accept.accepted, 0);
    assert_eq!(first.accept.undecided(), 2);
    let row = first.accept.rows.iter().find(|r| r.block == "FC100").must();
    super::accept(&store_path, "FC100", "ok", &row.hash, None, None).must();
    super::accept(
        &store_path,
        "DB200",
        "values checked",
        &first
            .accept
            .rows
            .iter()
            .find(|r| r.block == "DB200")
            .must()
            .hash,
        None,
        None,
    )
    .must();
    // reading the file again (a new collect) shows both accepted
    let second = crate::report::status::collect(&store_path).must();
    assert_eq!(second.accept.accepted, 2);
    assert_eq!(second.accept.undecided(), 0);
    assert!(
        second
            .accept
            .rows
            .iter()
            .all(|r| r.state == State::Accepted)
    );
    // a gone written copy says so and offers no green state
    fs::remove_dir_all(&copy_dir).must();
    let gone = crate::report::status::collect(&store_path).must();
    assert!(
        gone.accept
            .problem
            .as_deref()
            .is_some_and(|p| p.contains("gone"))
    );
    assert_eq!(gone.accept.total(), 0);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn the_report_data_carries_accepted_blocks() {
    let (store_path, copy_dir) =
        fixture("report", &original_blocks(), &copy_blocks(CODE_B, &[1, 3]));
    let row = super::overview(&store_path)
        .must()
        .rows
        .into_iter()
        .find(|r| r.block == "FC100")
        .must();
    super::accept(
        &store_path,
        "FC100",
        "checked",
        &row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    let data = crate::report::collect(&store_path, false).must();
    assert_eq!(data.accepted.len(), 1);
    assert_eq!(data.accepted[0].block, "FC100");
    assert_eq!(data.accepted[0].reason, "checked");
    assert!(data.status.accept.accepted == 1);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn alignment_byte_and_renamed_parameter_keep_the_acceptance() {
    let mut orig = fc(100, CODE_A);
    orig.interface = vec![0x01, 0, 0, 2, 0, 0, 0, 2, 5, 9];
    orig.text = b"VAR_INPUT\n speed : INT;\nEND_VAR".to_vec();
    let mut copy = orig.clone();
    copy.code = CODE_B.to_vec();
    let (store_path, copy_dir) = fixture(
        "pad",
        &[orig.clone(), fc(101, CODE_A)],
        &[copy.clone(), fc(101, CODE_A)],
    );
    let row = overview(&store_path)
        .must()
        .rows
        .into_iter()
        .find(|r| r.block == "FC100")
        .must();
    assert_eq!(row.state, State::ToDecide);
    accept(
        &store_path,
        "FC100",
        "checked",
        &row.hash,
        Some(&copy_dir),
        None,
    )
    .must();

    // another alignment byte and the block's own number against 0 are
    // excused by verify, and a renamed declaration parameter is not content
    let mut changed = copy.clone();
    changed.interface[1] = 100;
    changed.interface[9] = 0;
    changed.text = b"VAR_INPUT\n renamed : INT;\nEND_VAR".to_vec();
    write_tree(&copy_dir, &project_files(&[changed, fc(101, CODE_A)]));
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(row.state, State::Accepted, "{}", row.detail);
    assert!(!row.changed);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn attribute_changes_and_other_bytes_with_the_same_text_ask_again() {
    let mut orig_fc = fc(100, CODE_A);
    orig_fc.name = b"NAMEA".to_vec();
    let mut copy_fc = fc(100, CODE_B);
    copy_fc.name = b"NAMEB".to_vec();
    let orig_db = db(200, &[1, 2]);
    let copy_db = db(200, &[1, 3]);
    let (store_path, copy_dir) = fixture(
        "attrbytes",
        &[orig_fc.clone(), orig_db.clone()],
        &[copy_fc.clone(), copy_db.clone()],
    );
    let rows = overview(&store_path).must().rows;
    let fc_row = rows.iter().find(|r| r.block == "FC100").must();
    accept(
        &store_path,
        "FC100",
        "checked",
        &fc_row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    let db_row = rows.iter().find(|r| r.block == "DB200").must();
    accept(
        &store_path,
        "DB200",
        "values checked",
        &db_row.hash,
        Some(&copy_dir),
        None,
    )
    .must();

    // an attribute verify compares is part of the content hash
    let mut changed_fc = copy_fc.clone();
    changed_fc.name = b"NAMEC".to_vec();
    write_tree(&copy_dir, &project_files(&[changed_fc, copy_db.clone()]));
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let fc_row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(fc_row.state, State::ToDecide);
    assert!(fc_row.changed);

    // a DB's shown code is empty on both sides, but other stored bytes differ
    let changed_db = db(200, &[4, 5, 6]);
    assert_eq!(
        canonical_code(&changed_db_block(&orig_db)),
        Vec::<String>::new()
    );
    assert_eq!(
        canonical_code(&changed_db_block(&changed_db)),
        Vec::<String>::new()
    );
    write_tree(&copy_dir, &project_files(&[copy_fc.clone(), changed_db]));
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let db_row = overview.rows.iter().find(|r| r.block == "DB200").must();
    assert_eq!(db_row.state, State::ToDecide);
    assert!(db_row.changed);
    assert_eq!(db_row.lines, 0);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

fn changed_db_block(b: &TestBlock) -> Block {
    let files = project_files(std::slice::from_ref(b));
    let dir = scratch("dbblock");
    write_tree(&dir, &files);
    let project = sclbench_s7p::Project::open(&dir).must();
    let blocks = crate::project::blocks_in(&project, Some("00000001")).must();
    let block = blocks
        .into_iter()
        .find(|x| x.kind == BlockType::Db && x.number == b.number)
        .must();
    let _ = fs::remove_dir_all(&dir);
    block
}

#[test]
fn udt_hash_uses_shape_not_declaration_text() {
    let udt = |text: &str, name: &str| Block {
        problems: Vec::new(),
        id: String::new(),
        kind: BlockType::Udt,
        number: 1,
        language: Language::Scl,
        family: Vec::new(),
        name: name.as_bytes().to_vec(),
        author: Vec::new(),
        version: Vec::new(),
        subblocks: vec![sclbench_s7p::Subblock {
            kind: SubblockKind::UdtText,
            attributes: 0,
            instance_access: None,
            language: Language::Scl,
            code: text.as_bytes().to_vec(),
            interface: Vec::new(),
            extra: Vec::new(),
            lengths: [0; 3],
            local_data_length: 0,
            password: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }],
    };
    let a = udt(
        "TYPE UDT 1\nSTRUCT\n speed : INT;\nEND_STRUCT\nEND_TYPE\n",
        "ONE",
    );
    let b = udt(
        "// comment\nTYPE UDT 1\nSTRUCT\n renamed : INT; // member\nEND_STRUCT\nEND_TYPE\n",
        "TWO",
    );
    assert_eq!(
        content_hash(&a),
        content_hash(&b),
        "declaration names and comments do not change the shape"
    );
    let c = udt(
        "TYPE UDT 1\nSTRUCT\n renamed : REAL;\nEND_STRUCT\nEND_TYPE\n",
        "TWO",
    );
    assert_ne!(content_hash(&a), content_hash(&c));
}

#[test]
fn an_edited_block_is_shown_and_cannot_be_accepted() {
    let (store_path, copy_dir) =
        fixture("edited", &original_blocks(), &copy_blocks(CODE_B, &[1, 3]));
    let mut store = Store::open(&store_path).must();
    store
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "FC100",
            text: Some("FUNCTION FC100 : VOID\nBEGIN\nEND_FUNCTION\n"),
            base: "",
            note: "mine",
        })
        .must();
    let found = overview(&store_path).must();
    let row = found.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(row.state, State::Edited);
    assert_eq!(row.state.label(), "edited by you");
    assert_eq!(found.undecided(), 1, "only DB200 asks to decide");
    let comparison = compare(&store_path, "FC100", Some(&copy_dir), None).must();
    assert_eq!(comparison.row.state, State::Edited);
    let err = accept(
        &store_path,
        "FC100",
        "",
        &comparison.row.hash,
        Some(&copy_dir),
        None,
    )
    .unwrap_err();
    assert!(err.message().contains("edited by you"), "{}", err.message());
    assert!(
        Store::open(&store_path)
            .must()
            .accept_decision("00000001", "FC100")
            .must()
            .is_none()
    );
    store
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "FC100",
            text: None,
            base: "",
            note: "reverted",
        })
        .must();
    let found = overview(&store_path).must();
    let row = found.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(row.state, State::ToDecide);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn only_a_folder_an_import_wrote_is_a_written_copy() {
    let (store_path, copy_dir) = fixture(
        "writtencopy",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    let dir = store_path.parent().must();
    let other = dir.join("Other");
    fs::create_dir_all(&other).must();
    assert!(is_written_copy(&store_path, &copy_dir).must());
    assert!(!is_written_copy(&store_path, &other).must());
    let alias = copy_dir.join(".");
    assert!(is_written_copy(&store_path, &alias).must());
    // a later hand verify of another folder is not a written copy
    let mut store = Store::open(&store_path).must();
    store
        .record_run(&NewRun {
            kind: RunKind::Verify,
            tool: "test",
            args: &format!(
                "orig={} new={} folder=00000001",
                store_path.display(),
                other.display()
            ),
            verdict: Verdict::Differs,
            summary: "",
            note: "",
            items: &[],
        })
        .must();
    assert!(!is_written_copy(&store_path, &other).must());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn only_a_copy_written_by_the_ledger_is_used() {
    let (store_path, copy_dir) = fixture(
        "whichcopy",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    let mut store = Store::open(&store_path).must();
    // a hand verify of another project is newer and must be ignored
    store
        .record_run(&NewRun {
            kind: RunKind::Verify,
            tool: "test",
            args: "orig=/elsewhere/Other new=/elsewhere/Other_R folder=00000001",
            verdict: Verdict::Differs,
            summary: "",
            note: "",
            items: &[],
        })
        .must();
    let found = overview(&store_path).must();
    assert_eq!(
        found.copy.as_deref(),
        Some(copy_dir.to_string_lossy().as_ref())
    );
    assert_eq!(found.rows.len(), 2);

    // a patch verify has the backup as orig and the written copy as new;
    // older ledger rows carry the copy only in their note
    let copy2 = copy_dir.with_file_name("Plant_R2");
    write_tree(&copy2, &project_files(&copy_blocks(CODE_C, &[1, 3])));
    store
        .record_run(&NewRun {
            kind: RunKind::Import,
            tool: "test",
            args: "from=/build/import.json plc=Plant",
            verdict: Verdict::Ok,
            summary: "compiled 3, failed 0, kept 0",
            note: &format!("s7daemon: changes written into {}", copy2.display()),
            items: &[],
        })
        .must();
    store
        .record_run(&NewRun {
            kind: RunKind::Verify,
            tool: "test",
            args: &format!(
                "orig=/backup/Before new={} folder=00000001",
                copy2.display()
            ),
            verdict: Verdict::Differs,
            summary: "",
            note: "",
            items: &[],
        })
        .must();
    let found = overview(&store_path).must();
    assert_eq!(
        found.copy.as_deref(),
        Some(copy2.to_string_lossy().as_ref())
    );
    let row = found.rows.iter().find(|r| r.block == "FC100").must();
    assert!(row.new_code.contains("L"), "{}", row.new_code);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn a_block_whose_source_failed_in_the_import_cannot_be_accepted() {
    let (store_path, copy_dir) =
        fixture("failed", &original_blocks(), &copy_blocks(CODE_B, &[1, 3]));
    fs::write(
        copy_dir.join("import.json"),
        r#"{"kind":"import","blocks":[{"item":"FC100","outcome":"failed","note":"compile error"}]}"#,
    )
    .must();
    let err = compare(&store_path, "FC100", Some(&copy_dir), None).unwrap_err();
    assert!(
        err.message().contains("failed in the import"),
        "{}",
        err.message()
    );
    let err = accept(&store_path, "FC100", "", "anything", Some(&copy_dir), None).unwrap_err();
    assert!(
        err.message().contains("failed in the import"),
        "{}",
        err.message()
    );
    assert!(
        Store::open(&store_path)
            .must()
            .accept_decision("00000001", "FC100")
            .must()
            .is_none()
    );
    let overview = overview(&store_path).must();
    assert!(overview.rows.iter().all(|r| r.block != "FC100"));
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn report_lists_only_holding_decisions_and_says_when_not_checked() {
    let (store_path, copy_dir) = fixture(
        "report-stale",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    let row = overview(&store_path)
        .must()
        .rows
        .into_iter()
        .find(|r| r.block == "FC100")
        .must();
    accept(
        &store_path,
        "FC100",
        "checked",
        &row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    let data = crate::report::collect(&store_path, false).must();
    assert_eq!(data.accepted.len(), 1);
    assert!(data.no_longer_valid.is_empty());
    assert!(data.accept_problem.is_none());

    // the new side changes: the stored decision is no longer valid
    write_tree(&copy_dir, &project_files(&copy_blocks(CODE_C, &[1, 3])));
    let data = crate::report::collect(&store_path, false).must();
    assert!(data.accepted.is_empty());
    assert_eq!(data.no_longer_valid.len(), 1);
    assert_eq!(data.no_longer_valid[0].block, "FC100");
    let html = crate::report::html::render(&data);
    assert!(html.contains("no longer valid"), "{html}");
    assert!(html.contains("FC100"));

    // a gone copy means the decisions were not checked
    fs::remove_dir_all(&copy_dir).must();
    let data = crate::report::collect(&store_path, false).must();
    assert!(data.accepted.is_empty());
    assert!(data.no_longer_valid.is_empty());
    assert!(
        data.accept_problem
            .as_deref()
            .is_some_and(|p| p.contains("gone")),
        "{:?}",
        data.accept_problem
    );
    let html = crate::report::html::render(&data);
    assert!(html.contains("not checked"), "{html}");
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn decision_hash_covers_block_fields_and_both_hashes() {
    let base = decision_hash("FC100", "aa", "bb", "MC5CODE");
    assert_eq!(base, decision_hash("FC100", "aa", "bb", "MC5CODE"));
    assert_ne!(base, decision_hash("FC101", "aa", "bb", "MC5CODE"));
    assert_ne!(base, decision_hash("FC100", "ab", "bb", "MC5CODE"));
    assert_ne!(base, decision_hash("FC100", "aa", "bc", "MC5CODE"));
    assert_ne!(base, decision_hash("FC100", "aa", "bb", "MC5CODE,SSBPART"));
}

#[test]
fn another_hash_version_or_field_list_asks_again() {
    let (store_path, copy_dir) =
        fixture("version", &original_blocks(), &copy_blocks(CODE_B, &[1, 3]));
    let row = overview(&store_path)
        .must()
        .rows
        .into_iter()
        .find(|r| r.block == "FC100")
        .must();
    accept(
        &store_path,
        "FC100",
        "checked",
        &row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    let mut store = Store::open(&store_path).must();
    let saved = store.accept_decision("00000001", "FC100").must().must();
    let mut old_version = saved.clone();
    old_version.hash_version = HASH_VERSION - 1;
    store.set_accept_decision(&old_version).must();
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(row.state, State::ToDecide);
    assert!(row.changed);
    let mut other_fields = saved.clone();
    other_fields.fields = "VALUES".into();
    store.set_accept_decision(&other_fields).must();
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(row.state, State::ToDecide);
    assert!(row.changed);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn missing_and_failed_blocks_are_named_in_the_overview_and_json() {
    // missing only: FC101 is not in the written copy
    let (store_path, copy_dir) = fixture(
        "overview-missing",
        &original_blocks(),
        &[fc(100, CODE_B), db(200, &[1, 3])],
    );
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(overview.missing, vec!["FC101"]);
    assert!(overview.failed.is_empty());
    assert!(overview.rows.iter().all(|r| r.block != "FC101"));
    let json = serde_json::to_value(&overview).must();
    assert_eq!(json["missing"], serde_json::json!(["FC101"]));
    assert_eq!(json["failed"], serde_json::json!([]));
    let _ = fs::remove_dir_all(store_path.parent().must());

    // failed only, from the ledger: FC100 cannot be accepted and is not a row
    let (store_path, copy_dir) = fixture(
        "overview-failed",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    let mut store = Store::open(&store_path).must();
    record_import_items(
        &mut store,
        &copy_dir,
        &[
            ("FC100", "failed", "compile error"),
            ("DB200", "compiled", ""),
        ],
    );
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(overview.failed, vec!["FC100"]);
    assert!(overview.missing.is_empty());
    assert!(overview.rows.iter().all(|r| r.block != "FC100"));
    let json = serde_json::to_value(&overview).must();
    assert_eq!(json["failed"], serde_json::json!(["FC100"]));
    assert!(
        compare(&store_path, "FC100", Some(&copy_dir), None)
            .unwrap_err()
            .message()
            .contains("failed in the import")
    );
    let _ = fs::remove_dir_all(store_path.parent().must());

    // both, with everything else accepted and with no differing row at all
    let (store_path, copy_dir) = fixture(
        "overview-both",
        &original_blocks(),
        &[fc(100, CODE_B), db(200, &[1, 3])],
    );
    let mut store = Store::open(&store_path).must();
    record_import_items(&mut store, &copy_dir, &[("FC100", "failed", "syntax")]);
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let row = overview.rows.iter().find(|r| r.block == "DB200").must();
    accept(
        &store_path,
        "DB200",
        "values checked",
        &row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(overview.accepted, 1);
    assert_eq!(
        overview
            .rows
            .iter()
            .map(|r| r.block.as_str())
            .collect::<Vec<_>>(),
        vec!["DB200"]
    );
    assert_eq!(overview.missing, vec!["FC101"]);
    assert_eq!(overview.failed, vec!["FC100"]);
    let _ = fs::remove_dir_all(store_path.parent().must());

    // no differing row at all, yet missing and failed stay named
    let (store_path, copy_dir) = fixture(
        "overview-no-rows",
        &original_blocks(),
        &[fc(100, CODE_A), db(200, &[1, 2])],
    );
    let mut store = Store::open(&store_path).must();
    record_import_items(&mut store, &copy_dir, &[("FC100", "failed", "syntax")]);
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert!(overview.rows.is_empty());
    assert_eq!(overview.missing, vec!["FC101"]);
    assert_eq!(overview.failed, vec!["FC100"]);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn failures_come_from_the_ledger_and_newest_outcome_counts() {
    // ledger only, no import.json in or beside the copy
    let (store_path, copy_dir) = fixture(
        "ledger-failed",
        &original_blocks(),
        &[fc(100, CODE_B), fc(101, CODE_B), db(200, &[1, 3])],
    );
    assert!(!copy_dir.join("import.json").exists());
    assert!(!copy_dir.with_file_name("Plant_R.json").exists());
    let mut store = Store::open(&store_path).must();
    record_import_items(&mut store, &copy_dir, &[("FC100", "failed", "syntax")]);
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(overview.failed, vec!["FC100"]);
    assert!(overview.rows.iter().all(|r| r.block != "FC100"));
    assert!(
        compare(&store_path, "FC100", Some(&copy_dir), None)
            .unwrap_err()
            .message()
            .contains("failed in the import")
    );

    // a later patch puts the original back (restored): failed, then restored
    // by a patch is no failure any more
    let mut store = Store::open(&store_path).must();
    record_import_items(
        &mut store,
        &copy_dir,
        &[
            ("FC100", "put-back", "the original put back"),
            ("FC101", "compiled", ""),
        ],
    );
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert!(overview.failed.is_empty(), "{:?}", overview.failed);
    assert!(overview.rows.iter().any(|r| r.block == "FC100"));
    assert!(
        compare(&store_path, "FC100", Some(&copy_dir), None).is_ok(),
        "the restored block can be compared again"
    );

    // the newest outcome of each block counts across imports: a compiled
    // block clears an earlier failure, another block's failure stays
    let mut store = Store::open(&store_path).must();
    record_import_items(
        &mut store,
        &copy_dir,
        &[
            ("FC100", "compiled", ""),
            ("FC101", "failed", "still broken"),
        ],
    );
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(overview.failed, vec!["FC101"]);
    assert!(overview.rows.iter().any(|r| r.block == "FC100"));
    assert!(
        compare(&store_path, "FC100", Some(&copy_dir), None).is_ok(),
        "the patched block can be compared again"
    );
    assert!(
        compare(&store_path, "FC101", Some(&copy_dir), None)
            .unwrap_err()
            .message()
            .contains("failed in the import")
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn planned_put_backs_are_not_failures_in_the_ledger_or_the_file() {
    // a clean import with planned put-backs (failed 0) names no failed block
    let (store_path, copy_dir) = fixture(
        "put-back",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    let mut store = Store::open(&store_path).must();
    record_import_items(
        &mut store,
        &copy_dir,
        &[
            ("FC100", "put-back", "the original put back"),
            (
                "FC101",
                "put-back",
                "the original put back; differs from what the source gave",
            ),
            ("DB200", "compiled", ""),
        ],
    );
    drop(store);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert!(overview.failed.is_empty(), "{:?}", overview.failed);
    assert!(overview.rows.iter().any(|r| r.block == "FC100"));
    assert!(
        compare(&store_path, "FC100", Some(&copy_dir), None).is_ok(),
        "a put-back block can still be compared"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());

    // the file fallback does not count a put-back either
    let (store_path, copy_dir) = fixture(
        "put-back-file",
        &original_blocks(),
        &copy_blocks(CODE_B, &[1, 3]),
    );
    fs::write(
        copy_dir.join("import.json"),
        r#"{"kind":"import","compiled":1,"failed":0,"kept":0,"blocks":[
            {"item":"FC100","outcome":"put-back","note":"the original put back"},
            {"item":"FC101","outcome":"put-back","note":"the original put back"},
            {"item":"DB200","outcome":"compiled","note":""}
        ]}"#,
    )
    .must();
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    assert!(overview.failed.is_empty(), "{:?}", overview.failed);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn keeping_a_block_stores_its_hash_and_keeps_an_acceptance() {
    let orig = liftable_fc(100);
    let mut copy = liftable_fc(100);
    copy.code = CODE_B.to_vec();
    let (store_path, copy_dir) = fixture("keep-accept", std::slice::from_ref(&orig), &[copy]);
    let row = overview(&store_path)
        .must()
        .rows
        .into_iter()
        .find(|r| r.block == "FC100")
        .must();
    assert_eq!(row.state, State::ToDecide);
    accept(
        &store_path,
        "FC100",
        "checked",
        &row.hash,
        Some(&copy_dir),
        None,
    )
    .must();
    keep_original::keep(&store_path, "FC100", "the original wins", None, false).must();
    let store = Store::open(&store_path).must();
    let kept = store.keep_decision("00000001", "FC100").must().must();
    assert_eq!(kept.hash_version, HASH_VERSION);
    assert_eq!(kept.reason, "the original wins");
    assert!(!kept.content_hash.is_empty());
    assert!(!kept.kept_by.is_empty());
    assert!(!kept.kept_at.is_empty());
    assert!(
        store.accept_decision("00000001", "FC100").must().is_some(),
        "keeping removes no acceptance"
    );
    let after_keep = overview(&store_path).must();
    assert_eq!(after_keep.kept, 1);
    assert_eq!(after_keep.kept_not_written, 1);
    let row = after_keep.rows.iter().find(|r| r.block == "FC100").must();
    assert_eq!(row.state, State::Kept);
    assert_eq!(State::Kept.label(), "original kept, not in the copy yet");
    // accepting a kept block is refused, naming the withdraw command
    let why = keep_err(
        accept(
            &store_path,
            "FC100",
            "again",
            &row.hash,
            Some(&copy_dir),
            None,
        )
        .map(|_| ()),
    );
    assert!(
        why.contains("original kept") && why.contains("--withdraw"),
        "{why}"
    );
    keep_original::withdraw(&store_path, "FC100", None, false).must();
    let store = Store::open(&store_path).must();
    assert!(store.keep_decision("00000001", "FC100").must().is_none());
    assert!(store.accept_decision("00000001", "FC100").must().is_some());
    let row = overview(&store_path)
        .must()
        .rows
        .into_iter()
        .find(|r| r.block == "FC100")
        .must();
    assert_eq!(row.state, State::Accepted);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn undo_of_a_withdrawn_keep_stores_the_same_decision_and_writes_nothing() {
    let orig = liftable_fc(100);
    let copy = orig.clone();
    let (store_path, copy_dir) = fixture("keep-undo", std::slice::from_ref(&orig), &[copy]);
    keep_original::keep(&store_path, "FC100", "the original wins", None, false).must();
    let before = Store::open(&store_path)
        .must()
        .keep_decision("00000001", "FC100")
        .must()
        .must();
    let copy_before = tree_files(&copy_dir);
    let withdrawn = keep_original::withdraw_with_undo(&store_path, "00000001", "FC100").must();
    assert!(
        Store::open(&store_path)
            .must()
            .keep_decision("00000001", "FC100")
            .must()
            .is_none()
    );
    let restored = keep_original::undo(&store_path, &withdrawn).must();
    assert_eq!(restored, before, "reason, who and time stay as they were");
    let saved = Store::open(&store_path)
        .must()
        .keep_decision("00000001", "FC100")
        .must()
        .must();
    assert_eq!(saved, before);
    assert_eq!(
        tree_files(&copy_dir),
        copy_before,
        "nothing is written in STEP 7"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn undo_restores_a_keep_withdrawn_while_the_copy_differed() {
    let orig = liftable_fc(100);
    let mut copy = liftable_fc(100);
    copy.code = CODE_B.to_vec();
    let (store_path, copy_dir) =
        fixture("keep-undo-differed", std::slice::from_ref(&orig), &[copy]);
    keep_original::keep(&store_path, "FC100", "mine", None, false).must();
    let before = Store::open(&store_path)
        .must()
        .keep_decision("00000001", "FC100")
        .must()
        .must();
    let withdrawn = keep_original::withdraw_with_undo(&store_path, "00000001", "FC100").must();
    keep_original::undo(&store_path, &withdrawn).must();
    let saved = Store::open(&store_path)
        .must()
        .keep_decision("00000001", "FC100")
        .must()
        .must();
    assert_eq!(saved, before);
    assert!(tree_files(&copy_dir).len() > 1);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn undo_refuses_when_the_block_in_the_copy_changed_meanwhile() {
    let orig = liftable_fc(100);
    let copy = orig.clone();
    let (store_path, copy_dir) = fixture("keep-undo-changed", std::slice::from_ref(&orig), &[copy]);
    keep_original::keep(&store_path, "FC100", "mine", None, false).must();
    let withdrawn = keep_original::withdraw_with_undo(&store_path, "00000001", "FC100").must();
    let mut changed = liftable_fc(100);
    changed.code = CODE_B.to_vec();
    write_tree(&copy_dir, &project_files(&[changed]));
    let why = keep_err(keep_original::undo(&store_path, &withdrawn).map(|_| ()));
    assert!(
        why.contains("changed in the written copy since the keep was withdrawn")
            && why.contains("differs"),
        "{why}"
    );
    assert!(
        Store::open(&store_path)
            .must()
            .keep_decision("00000001", "FC100")
            .must()
            .is_none(),
        "a refused undo stores nothing"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn keep_refuses_what_cannot_be_kept_with_a_plain_reason() {
    // not an FC or FB
    let orig = vec![db(200, &[1, 2])];
    let (store_path, _) = fixture("keep-db", &orig, &orig);
    let why = keep_err(keep_original::keep(&store_path, "DB200", "", None, false));
    assert!(why.contains("only FC and FB"), "{why}");
    let _ = fs::remove_dir_all(store_path.parent().must());

    // not lifted: STL FC that the lifter does not lift
    let mut stl = fc(100, CODE_A);
    stl.language = 1;
    let orig = vec![stl];
    let (store_path, _) = fixture("keep-stl", &orig, &orig);
    let why = keep_err(keep_original::keep(&store_path, "FC100", "", None, false));
    assert!(why.contains("not lifted"), "{why}");
    let _ = fs::remove_dir_all(store_path.parent().must());

    // a Siemens system block (STANDARD flag)
    let mut system = liftable_fc(100);
    system.author = b"SIEMENS".to_vec();
    let orig = vec![system];
    let (store_path, _) = fixture("keep-system", &orig, &orig);
    let why = keep_err(keep_original::keep(&store_path, "FC100", "", None, false));
    assert!(why.contains("Siemens system block"), "{why}");
    let _ = fs::remove_dir_all(store_path.parent().must());

    // a block with an edit in force
    let orig = vec![liftable_fc(100)];
    let (store_path, _) = fixture("keep-edit", &orig, &orig);
    let mut store = Store::open(&store_path).must();
    store
        .add_edit(&NewEdit {
            folder: "00000001",
            block: "FC100",
            text: Some("FUNCTION FC100 : VOID\nBEGIN\nEND_FUNCTION\n"),
            base: "",
            note: "",
        })
        .must();
    drop(store);
    let why = keep_err(keep_original::keep(&store_path, "FC100", "", None, false));
    assert!(
        why.contains("edit in force") && why.contains("--revert"),
        "{why}"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());

    // an interface not provably the original's: copy SSBPART differs
    let orig = vec![liftable_fc(100)];
    let mut copy = liftable_fc(100);
    copy.interface.push(0);
    let (store_path, _) = fixture("keep-interface", &orig, &[copy]);
    let why = keep_err(keep_original::keep(&store_path, "FC100", "", None, false));
    assert!(
        why.contains("interface is not provably") && why.contains("SSBPART"),
        "{why}"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());

    // no written copy recorded: not provable, refused
    let dir = scratch("keep-nocopy");
    let store_path = dir.join("plant.sclb");
    let mut store = Store::create(&store_path).must();
    store
        .import_step7(
            Path::new("/plants/Plant"),
            &project_files(&[liftable_fc(100)]),
        )
        .must();
    drop(store);
    let why = keep_err(keep_original::keep(&store_path, "FC100", "", None, false));
    assert!(why.contains("no written copy is recorded"), "{why}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn locdatalen_alone_or_with_code_is_kept_but_ssbpart_is_refused() {
    // local data length alone is not the interface: keep succeeds
    let orig = liftable_fc(100);
    let mut copy = liftable_fc(100);
    copy.local_data_length = 8;
    let (store_path, copy_dir) = fixture("keep-locdatalen", std::slice::from_ref(&orig), &[copy]);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert!(row.detail.contains("LOCDATALEN"), "{}", row.detail);
    assert!(!row.detail.contains("SSBPART"), "{}", row.detail);
    keep_original::keep(&store_path, "FC100", "stack only", None, false).must();
    assert!(
        Store::open(&store_path)
            .must()
            .keep_decision("00000001", "FC100")
            .must()
            .is_some()
    );
    let _ = fs::remove_dir_all(store_path.parent().must());

    // LOCDATALEN together with a code difference is still keepable
    let orig = liftable_fc(100);
    let mut copy = liftable_fc(100);
    copy.local_data_length = 8;
    copy.code = CODE_B.to_vec();
    let (store_path, copy_dir) = fixture("keep-locdatalen-code", &[orig], &[copy]);
    let overview = overview_at(&store_path, Some(&copy_dir), None).must();
    let row = overview.rows.iter().find(|r| r.block == "FC100").must();
    assert!(
        row.detail.contains("MC5CODE") && row.detail.contains("LOCDATALEN"),
        "{}",
        row.detail
    );
    keep_original::keep(&store_path, "FC100", "code and stack", None, false).must();
    assert!(
        Store::open(&store_path)
            .must()
            .keep_decision("00000001", "FC100")
            .must()
            .is_some()
    );
    let _ = fs::remove_dir_all(store_path.parent().must());

    // SSBPART is the interface and still refuses
    let orig = liftable_fc(100);
    let mut copy = liftable_fc(100);
    copy.interface.push(0);
    let (store_path, _) = fixture("keep-ssbpart", &[orig], &[copy]);
    let why = keep_err(keep_original::keep(&store_path, "FC100", "", None, false));
    assert!(
        why.contains("interface is not provably") && why.contains("SSBPART"),
        "{why}"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn a_kept_row_is_pending_until_a_later_write_makes_the_copy_equal() {
    let orig = vec![liftable_fc(100)];
    let mut copy = liftable_fc(100);
    copy.code = CODE_B.to_vec();
    let (store_path, copy_dir) = fixture("keep-pending", &orig, &[copy]);
    keep_original::keep(&store_path, "FC100", "", None, false).must();
    let pending = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(pending.kept, 1);
    assert_eq!(pending.kept_not_written, 1);
    assert_eq!(pending.rows.len(), 1);
    assert_eq!(pending.rows[0].state, State::Kept);
    assert_eq!(State::Kept.label(), "original kept, not in the copy yet");

    // a later write copies the equal original: no row, nothing pending
    write_tree(&copy_dir, &project_files(&orig));
    let mut store = Store::open(&store_path).must();
    record_write(&mut store, &store_path, &copy_dir);
    drop(store);
    let equal = overview_at(&store_path, Some(&copy_dir), None).must();
    assert_eq!(equal.kept, 1);
    assert_eq!(equal.kept_not_written, 0);
    assert!(equal.rows.is_empty(), "{:?}", equal.rows);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn edit_from_and_check_refuse_a_kept_block_and_name_withdraw() {
    let orig = vec![liftable_fc(100)];
    let (store_path, _) = fixture("keep-edit-refuse", &orig, &orig);
    keep_original::keep(&store_path, "FC100", "", None, false).must();
    let store = Store::open(&store_path).must();
    let edit = store.edits(None, Rows::InForce).must();
    assert!(edit.is_empty());
    let why = crate::project::edit::kept_refusal_for(&store_path, &store, "FC100", None)
        .must()
        .must();
    assert!(
        why.1.contains("cannot be edited") && why.1.contains("--withdraw"),
        "{:?}",
        why
    );
    // check::outcome is private; the same helper is what both --from and --check use
    drop(store);
    let _ = fs::remove_dir_all(store_path.parent().must());
}

fn build_ask(out: &Path) -> crate::project::build::Ask<'_> {
    crate::project::build::Ask {
        target: crate::project::build::Target::Step7,
        out: Some(out),
        folder: None,
        proposed: false,
        patch: None,
        stl_sources: false,
        retry_stl_sources: false,
        allow_stale_callers: false,
    }
}

#[test]
fn build_stops_when_the_kept_original_no_longer_matches_its_hash() {
    let orig = liftable_fc(100);
    let mut copy = liftable_fc(100);
    copy.code = CODE_B.to_vec();
    let (store_path, _copy_dir) = fixture("keep-build-hash", &[orig], &[copy]);
    let view = crate::project::context::open(&store_path, false).must();
    let program = view
        .programs
        .iter()
        .find(|p| p.is_folder("00000001"))
        .must();
    let raw = program.block("FC100").must();
    let good_hash = content_hash(raw);
    let out = store_path.parent().must().join("out");
    let mut store = Store::open(&store_path).must();
    let wrong = KeepDecision {
        folder: "00000001".into(),
        block: "FC100".into(),
        content_hash: "not-the-kept-hash".into(),
        hash_version: HASH_VERSION,
        reason: String::new(),
        kept_by: "test".into(),
        kept_at: String::new(),
    };
    store.set_keep_decision(&wrong).must();
    drop(store);
    let why = keep_err(crate::project::build::build(&store_path, &build_ask(&out)).map(|_| ()));
    assert!(why.contains("no longer matches the hash you kept"), "{why}");
    assert!(!out.exists(), "nothing is written when the build stops");

    // the real hash builds: the kept block is copied, no lifted file, report says so
    let mut store = Store::open(&store_path).must();
    let good = KeepDecision {
        content_hash: good_hash,
        ..wrong
    };
    store.set_keep_decision(&good).must();
    drop(store);
    let done = crate::project::build::build(&store_path, &build_ask(&out)).must();
    let lines = done.lines().join("\n");
    assert!(lines.contains("original kept by you"), "{lines}");
    let plc = out.join("00000001");
    let order = fs::read_to_string(plc.join("order.txt")).must();
    assert!(order.contains("FC100\tcopy\r\n"), "{order}");
    assert!(
        !plc.join("fc100.scl").exists(),
        "{:?}",
        fs::read_dir(&plc).must().collect::<Vec<_>>()
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn merge_build_is_refused_while_a_keep_is_in_force() {
    let orig = liftable_fc(100);
    let copy = orig.clone();
    let (store_path, _) = fixture("keep-merge", &[orig], &[copy]);
    keep_original::keep(&store_path, "FC100", "", None, false).must();
    let out = store_path.parent().must().join("merged");
    let ask = crate::project::build::merge::Ask {
        out: Some(&out),
        folder: None,
        offline_folder: None,
        proposed: false,
    };
    let why = keep_err(crate::project::build::merge::run(&store_path, &ask).map(|_| ()));
    assert!(
        why.contains("merge build refused") && why.contains("kept originals in force"),
        "{why}"
    );
    assert!(!out.exists());
    let _ = fs::remove_dir_all(store_path.parent().must());
}

#[test]
fn status_and_the_html_report_count_kept_blocks() {
    let orig = liftable_fc(100);
    let copy = orig.clone();
    let (store_path, _) = fixture("keep-report", &[orig], &[copy]);
    keep_original::keep(&store_path, "FC100", "mine", None, false).must();
    let status = crate::report::status::collect(&store_path).must();
    assert_eq!(status.kept, 1);
    let data = crate::report::collect(&store_path, false).must();
    assert_eq!(data.kept.len(), 1);
    let html = crate::report::html::render(&data);
    assert!(html.contains("Kept originals"), "{html}");
    assert!(
        html.contains("1 block kept as the original: 00000001 FC100"),
        "{html}"
    );
    let _ = fs::remove_dir_all(store_path.parent().must());
}
