//! Synthetic STEP 7 project folders for the tests that run the binary: the
//! tables and memos are written here, so no STEP 7 and no real project is
//! needed. Every name and byte in them is invented.
#![allow(dead_code)] // each test file uses a part

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// One dBase table: `fields` as (name, kind, length), `rows` as the
/// values of every record in field order. Kind `C` is text, `M` a memo
/// pointer.
pub fn dbf(fields: &[(&str, u8, usize)], rows: &[&[&str]]) -> Vec<u8> {
    let width = 1 + fields.iter().map(|(_, _, n)| *n).sum::<usize>();
    let mut bytes = vec![0; 32];
    bytes[0] = 3;
    bytes[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    let header = 33 + 32 * fields.len();
    bytes[8..10].copy_from_slice(&(header as u16).to_le_bytes());
    bytes[10..12].copy_from_slice(&(width as u16).to_le_bytes());
    for (name, kind, length) in fields {
        let mut field = [0u8; 32];
        field[..name.len()].copy_from_slice(name.as_bytes());
        field[11] = *kind;
        field[16] = *length as u8;
        bytes.extend(field);
    }
    bytes.push(0x0d);
    for row in rows {
        bytes.push(b' ');
        for ((_, _, length), value) in fields.iter().zip(row.iter()) {
            let mut cell = format!("{value:<length$}", length = *length).into_bytes();
            cell.truncate(*length);
            bytes.extend(cell);
        }
    }
    bytes.push(0x1a);
    bytes
}

/// A dBase IV memo file holding `memos` from block 1 on.
pub fn dbt(memos: &[&[u8]]) -> Vec<u8> {
    let mut bytes = vec![0; 512];
    bytes[20..22].copy_from_slice(&512u16.to_le_bytes());
    for memo in memos {
        let mut block = vec![0; 512];
        block[0..4].copy_from_slice(&[0xff, 0xff, 0x08, 0x00]);
        let length = memo.len() + 8;
        block[4..8].copy_from_slice(&(length as u32).to_le_bytes());
        block[8..8 + memo.len()].copy_from_slice(memo);
        bytes.extend(block);
    }
    bytes
}

/// FC7's code: `A I 0.0`, `A I 0.1`, `L QW 4`, `L IB 1`, `T PQW 300`,
/// then `BE`. Bytes of the decoder's own tables (opcode/load.rs,
/// opcode/bits.rs).
pub const CODE: &[u8] = &[
    0xc0, 0x00, // A  I 0.0
    0xc1, 0x00, // A  I 0.1
    0x7e, 0x22, 0x00, 0x04, // L  QW 4
    0x7e, 0x11, 0x00, 0x01, // L  IB 1
    0x7e, 0x06, 0x01, 0x2c, // T  PQW 300
    0x00, 0x65, 0x00, // BE
];

/// One subblock record of a block: its SUBBLKTYP (12 an FC's code, 14 an
/// FB's, 10 a DB's values, 5 an FC's declaration text), language and the
/// memos.
#[derive(Clone)]
pub struct Sub {
    pub kind: u32,
    pub language: u32,
    pub code: Vec<u8>,
    pub interface: Vec<u8>,
    /// ADDINFO: the network table of a code subblock or the info texts of an info subblock.
    pub extra: Vec<u8>,
    pub local_data: u32,
    /// The SUBBLK ATTRIBUTE mask (bit 0 set on code blocks and DBs, bit 1
    /// standard library blocks, bit 6 know-how protected blocks outside it).
    pub attributes: u32,
    /// SUBBLK AGRESERVED: 0 absolute instance access, 1 AR2 relative; empty absent.
    pub agreserved: Option<u32>,
    pub password: u32,
    pub author: String,
    pub family: String,
    pub name: String,
    pub version: String,
}

impl Sub {
    pub fn new(kind: u32, code: &[u8], interface: &[u8]) -> Self {
        Sub {
            kind,
            language: 1,
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: Vec::new(),
            local_data: 0,
            attributes: 0,
            agreserved: None,
            password: 0,
            author: String::new(),
            family: String::new(),
            name: String::new(),
            version: String::new(),
        }
    }

    /// The subblock with ATTRIBUTE set.
    pub fn with_attributes(mut self, attributes: u32) -> Self {
        self.attributes = attributes;
        self
    }

    /// The subblock with ADDINFO set.
    pub fn with_extra(mut self, extra: &[u8]) -> Self {
        self.extra = extra.to_vec();
        self
    }

    /// The subblock with AGRESERVED set (0 absolute, 1 AR2 relative).
    pub fn with_instance_access(mut self, code: u32) -> Self {
        self.agreserved = Some(code);
        self
    }

    pub fn with_password(mut self, password: u32) -> Self {
        self.password = password;
        self
    }

    pub fn with_author(mut self, author: &str) -> Self {
        self.author = author.to_owned();
        self
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.name = name.to_owned();
        self
    }

    pub fn with_family(mut self, family: &str) -> Self {
        self.family = family.to_owned();
        self
    }

    pub fn with_version(mut self, version: &str) -> Self {
        self.version = version.to_owned();
        self
    }
}

/// A block of a folder: BAUSTEIN's TYP (8 OB, 10 DB, 12 FC, 14 FB, 0 UDT).
#[derive(Clone)]
pub struct Blk {
    pub typ: u32,
    pub number: u32,
    pub subs: Vec<Sub>,
}

impl Blk {
    /// An FC with its code and interface, as an uploaded one: no declaration text.
    pub fn fc(number: u32, code: &[u8], interface: &[u8]) -> Self {
        Blk {
            typ: 12,
            number,
            subs: vec![Sub::new(12, code, interface)],
        }
    }

    /// A DB with its layout record and values.
    pub fn db(number: u32, interface: &[u8], values: &[u8]) -> Self {
        Blk {
            typ: 10,
            number,
            subs: vec![Sub::new(10, values, interface)],
        }
    }

    /// A UDT with its declaration text.
    pub fn udt(number: u32, text: &str) -> Self {
        Blk {
            typ: 0,
            number,
            subs: vec![Sub::new(1, text.as_bytes(), &[])],
        }
    }

    /// The block with one more subblock.
    pub fn with(mut self, sub: Sub) -> Self {
        self.subs.push(sub);
        self
    }
}

/// A block folder: its id as BSTCNTOF writes it (`1` is folder 00000001).
pub struct Folder {
    pub id: u32,
    pub blocks: Vec<Blk>,
}

/// A STEP 7 project folder at `root` with `folders`.
pub fn write_project(root: &Path, folders: &[Folder]) {
    let offline = root.join("ombstx/offline");
    fs::create_dir_all(&offline).unwrap();
    fs::write(root.join("Plant.s7p"), []).unwrap();
    let ids: Vec<String> = folders.iter().map(|f| f.id.to_string()).collect();
    let rows: Vec<Vec<&str>> = ids
        .iter()
        .map(|id| vec![id.as_str(), "Blocks", "0"])
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    fs::write(
        offline.join("BSTCNTOF.DBF"),
        dbf(
            &[("ID", b'C', 11), ("NAME", b'C', 24), ("ANZFC", b'N', 4)],
            &rows,
        ),
    )
    .unwrap();
    for folder in folders {
        write_folder(&offline.join(format!("{:08x}", folder.id)), folder);
    }
}

/// Writes `hrs/S7RESOFF.DBF` and `hrs/linkhrs.lnk` for programs
/// `(name, program id, block folder id)`, all live and each linked to its
/// block folder as STEP 7's project tables do.
pub fn write_programs(root: &Path, programs: &[(&str, u32, u32)]) {
    let rows: Vec<(&str, u32)> = programs.iter().map(|(name, id, _)| (*name, *id)).collect();
    let links: Vec<(u32, u32)> = programs
        .iter()
        .map(|(_, id, folder)| (*id, *folder))
        .collect();
    write_programs_and_links(root, &rows, &links);
}

/// Writes `hrs/S7RESOFF.DBF` live programs `(name, program id)` and one
/// complete link page for each `(program id, block folder id)`.
pub fn write_programs_and_links(root: &Path, programs: &[(&str, u32)], links: &[(u32, u32)]) {
    let dir = root.join("hrs");
    fs::create_dir_all(&dir).unwrap();
    let ids: Vec<String> = programs.iter().map(|(_, id)| id.to_string()).collect();
    let rows: Vec<[&str; 2]> = programs
        .iter()
        .zip(&ids)
        .map(|((name, _), id)| [id.as_str(), *name])
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(|r| r.as_slice()).collect();
    fs::write(
        dir.join("S7RESOFF.DBF"),
        dbf(&[("ID", b'C', 11), ("NAME", b'C', 24)], &rows),
    )
    .unwrap();
    let mut link = vec![0u8; 512];
    link[..4].copy_from_slice(b"KNIL");
    for (i, (program, folder)) in links.iter().enumerate() {
        let entries = [
            (0x0011_2004u32, *program, 0x62u32),
            (0x0011_3001, *program, 0x18),
            (0x0011_6001, *folder, 0x1e),
        ];
        let mut page = vec![0u8; 512];
        page[..4].copy_from_slice(&(((i + 1) * 512) as u32).to_le_bytes());
        page[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        let mut at = 24;
        for (kind, id, code) in entries {
            for word in [kind, id, code, 2] {
                page[at..at + 4].copy_from_slice(&word.to_le_bytes());
                at += 4;
            }
            at += 8;
        }
        link.extend(page);
    }
    fs::write(dir.join("linkhrs.lnk"), link).unwrap();
}

/// One source of a synthetic source folder: its name, file name and text.
pub type SourceFile<'a> = (&'a str, &'a str, &'a str);

/// Writes `s7asrcom/S7CNTREF.DBF` live source containers `(id, sources)`
/// and each `s7asrcom/<id>/S7CONTAI.DBF` with its
/// `(name, file name, source text)`; every source file is written too.
pub fn write_sources(root: &Path, containers: &[(u32, &[SourceFile<'_>])]) {
    let top = root.join("s7asrcom");
    fs::create_dir_all(&top).unwrap();
    let ids: Vec<String> = containers.iter().map(|(id, _)| id.to_string()).collect();
    let rows: Vec<[&str; 2]> = ids.iter().map(|id| [id.as_str(), "Sources"]).collect();
    let rows: Vec<&[&str]> = rows.iter().map(|r| r.as_slice()).collect();
    fs::write(
        top.join("S7CNTREF.DBF"),
        dbf(&[("ID", b'C', 11), ("NAME", b'C', 24)], &rows),
    )
    .unwrap();
    for (id, sources) in containers {
        let dir = top.join(format!("{id:08x}"));
        fs::create_dir_all(&dir).unwrap();
        let mut cells = Vec::new();
        for (n, (name, file, text)) in sources.iter().enumerate() {
            fs::write(dir.join(file), text).unwrap();
            cells.push([(n + 1).to_string(), (*name).to_owned(), (*file).to_owned()]);
        }
        let rows: Vec<[&str; 3]> = cells
            .iter()
            .map(|r| [r[0].as_str(), r[1].as_str(), r[2].as_str()])
            .collect();
        let rows: Vec<&[&str]> = rows.iter().map(|r| r.as_slice()).collect();
        fs::write(
            dir.join("S7CONTAI.DBF"),
            dbf(
                &[("ID", b'C', 11), ("NAME", b'C', 24), ("FILENAME", b'C', 12)],
                &rows,
            ),
        )
        .unwrap();
    }
}

fn write_folder(dir: &Path, folder: &Folder) {
    fs::create_dir_all(dir).unwrap();
    let mut blocks: Vec<[String; 3]> = Vec::new();
    let mut subs: Vec<[String; 14]> = Vec::new();
    let mut memos: Vec<Vec<u8>> = Vec::new();
    let mut keep = |bytes: &[u8]| match bytes.is_empty() {
        true => String::new(),
        false => {
            memos.push(bytes.to_vec());
            memos.len().to_string()
        }
    };
    for (n, block) in folder.blocks.iter().enumerate() {
        let id = (n + 1).to_string();
        blocks.push([id.clone(), block.number.to_string(), block.typ.to_string()]);
        for sub in &block.subs {
            subs.push([
                id.clone(),
                sub.kind.to_string(),
                sub.language.to_string(),
                sub.local_data.to_string(),
                sub.attributes.to_string(),
                keep(&sub.code),
                keep(&sub.interface),
                keep(&sub.extra),
                sub.agreserved.map(|v| v.to_string()).unwrap_or_default(),
                sub.password.to_string(),
                sub.author.clone(),
                sub.family.clone(),
                sub.name.clone(),
                sub.version.clone(),
            ]);
        }
    }
    let rows: Vec<Vec<&str>> = blocks
        .iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    fs::write(
        dir.join("BAUSTEIN.DBF"),
        dbf(
            &[("ID", b'C', 11), ("NUMMER", b'N', 8), ("TYP", b'N', 4)],
            &rows,
        ),
    )
    .unwrap();
    let rows: Vec<Vec<&str>> = subs
        .iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    fs::write(
        dir.join("SUBBLK.DBF"),
        dbf(
            &[
                ("OBJECTID", b'C', 11),
                ("SUBBLKTYP", b'N', 4),
                ("BLKLANG", b'N', 4),
                ("LOCDATALEN", b'N', 6),
                ("ATTRIBUTE", b'N', 3),
                ("MC5CODE", b'M', 10),
                ("SSBPART", b'M', 10),
                ("ADDINFO", b'M', 10),
                ("AGRESERVED", b'N', 4),
                ("PASSWORD", b'N', 4),
                ("USERNAME", b'C', 32),
                ("BLOCKFNAME", b'C', 24),
                ("BLOCKNAME", b'C', 24),
                ("VERSION", b'C', 8),
            ],
            &rows,
        ),
    )
    .unwrap();
    let memos: Vec<&[u8]> = memos.iter().map(Vec::as_slice).collect();
    fs::write(dir.join("SUBBLK.DBT"), dbt(&memos)).unwrap();
}

/// A project of one FC7 reading and writing IO, so an IO template holds
/// addresses the code uses.
pub fn project(root: &Path) {
    write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![Blk::fc(7, CODE, &[])],
        }],
    );
}

/// IN0 INT, TEMP1 INT: the interface of the blocks of [`oracle_project`].
pub const IFACE: &[u8] = &[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 5];

/// A project of two FCs that no code calls: FC7 compiled from SCL
/// (language 4) and FC8 from STL, both with the interface `IN0 : INT,
/// TEMP1 : INT` and no declaration text, as an upload holds them. FC8's STL
/// body is empty (`65 00`), so it is not lifted to SCL and exports as
/// `FC8.awl`. Names are given to `IN0` of either.
pub fn named_project(root: &Path) {
    let mut scl = Sub::new(12, &[0x65, 0x00], IFACE);
    scl.language = 4;
    write_project(
        root,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk {
                    typ: 12,
                    number: 7,
                    subs: vec![scl],
                },
                Blk::fc(8, &[0x65, 0x00], IFACE),
            ],
        }],
    );
}

/// A symbol table (`YDBs/1/SYMLIST.DBF`) of `rows` as (name, address),
/// written into the project folder at `root`.
pub fn write_symbols(root: &Path, rows: &[(&str, &str)]) {
    let typed: Vec<(&str, &str, &str)> = rows.iter().map(|(n, a)| (*n, *a, "BOOL")).collect();
    write_symbols_typed(root, &typed);
}

/// A symbol table (`YDBs/1/SYMLIST.DBF`) of `rows` as (name, address, data
/// type), written into the project folder at `root`.
pub fn write_symbols_typed(root: &Path, rows: &[(&str, &str, &str)]) {
    let dir = root.join("YDBs/1");
    fs::create_dir_all(&dir).unwrap();
    let cells: Vec<[&str; 3]> = rows.iter().map(|(n, a, t)| [*n, *a, *t]).collect();
    let cells: Vec<&[&str]> = cells.iter().map(|r| r.as_slice()).collect();
    fs::write(
        dir.join("SYMLIST.DBF"),
        dbf(
            &[
                ("_SKZ", b'C', 24),
                ("_OPIEC", b'C', 12),
                ("_DATATYP", b'C', 10),
            ],
            &cells,
        ),
    )
    .unwrap();
}

/// What a run of the binary printed.
pub struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub fn sclbench<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Ran {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .args(args)
        .output()
        .unwrap();
    Ran {
        code: out.status.code().unwrap(),
        out: String::from_utf8(out.stdout).unwrap(),
        err: String::from_utf8(out.stderr).unwrap(),
    }
}

/// An empty folder of its own under the target's scratch directory.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// `sclbench import --step7 PROJECT STORE`: the store of a project folder.
pub fn import(project: &Path, store: &Path) {
    let r = sclbench(&[
        "import".as_ref(),
        "--step7".as_ref(),
        project.as_os_str(),
        store.as_os_str(),
    ]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
}

pub const VAR_ID: u16 = 1;
pub const DATALINK_ID: u16 = 2;
pub const STRINGSTORE_ID: u16 = 3;
pub const AREAPTR_ID: u16 = 4;
pub const HANDLER_ID: u16 = 5;
pub const EVENT_ID: u16 = 6;
pub const SCREEN_ID: u16 = 7;
pub const SYMB_ID: u16 = 8;
pub const VIEW_OUT_ID: u16 = 9;
pub const VIEW_IN_ID: u16 = 10;
pub const DEVICE_ID: u16 = 11;
pub const CONNECTION_ID: u16 = 12;

pub fn align4(value: usize) -> usize {
    (value + 3) & !3
}

pub fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

pub fn name_header(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(units.len() as u16).to_le_bytes());
    for unit in &units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

pub fn put_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

pub fn put_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub struct Builder {
    device: String,
    sections: Vec<(&'static str, u16, Vec<Vec<u8>>)>,
}

impl Builder {
    pub fn new(device: &str) -> Self {
        Builder {
            device: device.into(),
            sections: Vec::new(),
        }
    }

    pub fn section(mut self, name: &'static str, id: u16, records: Vec<Vec<u8>>) -> Self {
        self.sections.push((name, id, records));
        self
    }

    pub fn build(self) -> Vec<u8> {
        let mut data = vec![0u8; 0x5c];
        data[..4].copy_from_slice(&[0xef, 0xbe, 0x0c, 0x00]);
        let mut pos = 0x5cusize;
        let mut device = utf16(&self.device);
        device.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&device);
        pos += device.len();
        let mut slots = Vec::new();
        for (name, id, records) in &self.sections {
            slots.push(pos as u32);
            let name_units: Vec<u16> = name.encode_utf16().collect();
            let mut header = Vec::with_capacity(0x34);
            header.extend_from_slice(&(records.len() as u16).to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&id.to_le_bytes());
            header.extend_from_slice(&(name_units.len() as u16).to_le_bytes());
            for unit in &name_units {
                header.extend_from_slice(&unit.to_le_bytes());
            }
            header.resize(0x34, 0);
            let mut body = Vec::new();
            let mut offsets = Vec::new();
            for record in records {
                offsets.push(body.len() as u32);
                body.extend_from_slice(record);
            }
            for offset in offsets {
                header.extend_from_slice(&offset.to_le_bytes());
            }
            header.extend_from_slice(&body);
            pos += header.len();
            data.extend_from_slice(&header);
        }
        let table_at = data.len();
        for slot in slots {
            data.extend_from_slice(&slot.to_le_bytes());
        }
        let table_at = table_at as u32;
        data[0x1c..0x20].copy_from_slice(&table_at.to_le_bytes());
        data
    }
}

pub fn string_store(strings: &[&str]) -> Vec<u8> {
    let count = strings.len();
    let table_end = 0x24 + count * 4;
    let text_base = table_end + align4(4);
    let mut pool = Vec::new();
    let mut offsets = vec![0u32; count];
    for (i, text) in strings.iter().enumerate() {
        offsets[i] = pool.len() as u32;
        pool.extend_from_slice(&utf16(text));
        pool.extend_from_slice(&0u16.to_le_bytes());
    }
    let total = text_base + pool.len();
    let mut out = vec![0u8; total];
    put_u32(&mut out, 0x00, 1);
    put_u32(&mut out, 0x08, (total - 8) as u32);
    put_u16(&mut out, 0x0c, 2);
    put_u16(&mut out, 0x0e, 1);
    put_u32(&mut out, 0x14, (table_end - 8) as u32);
    put_u32(&mut out, 0x18, 24);
    put_u32(&mut out, 0x1c, (table_end - 4) as u32);
    put_u32(&mut out, 0x20, count as u32);
    for (i, offset) in offsets.iter().enumerate() {
        put_u32(&mut out, 0x24 + i * 4, *offset);
    }
    put_u16(&mut out, table_end, 1);
    put_u16(&mut out, table_end + 2, 0x0409);
    out[text_base..].copy_from_slice(&pool);
    out
}

#[allow(clippy::too_many_arguments)]
pub fn datalink(
    area: u16,
    sub_type: u8,
    db_number: u16,
    byte: u16,
    bit: u16,
    vt_type: u16,
    width_bits: u16,
    elements: u16,
    cycle_ms: u32,
    connection: u8,
) -> Vec<u8> {
    let mut out = vec![0u8; 48];
    put_u32(&mut out, 16, cycle_ms);
    out[23] = connection;
    put_u16(&mut out, 28, area);
    out[30] = sub_type;
    put_u16(&mut out, 31, db_number);
    put_u16(&mut out, 33, byte);
    put_u16(&mut out, 35, bit);
    put_u16(&mut out, 38, vt_type);
    put_u16(&mut out, 40, width_bits);
    put_u16(&mut out, 42, elements);
    out
}

pub fn var(name: &str, refs: &[(u16, u16)]) -> Vec<u8> {
    let mut out = name_header(name);
    out.resize(align4(out.len()), 0);
    out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    for &(section, index) in refs {
        out.extend_from_slice(&section.to_le_bytes());
        out.extend_from_slice(&index.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out.resize(out.len() + 10, 0);
    out
}

pub fn area_ptr(
    name: &str,
    ref_sec: u16,
    ref_idx: u16,
    ref_attr: u32,
    body_kind: u16,
    pairs: &[(u16, u16)],
) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = Vec::new();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(units.len() as u16).to_le_bytes());
    for unit in &units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.resize(align4(out.len()), 0);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&ref_sec.to_le_bytes());
    out.extend_from_slice(&ref_idx.to_le_bytes());
    out.extend_from_slice(&ref_attr.to_le_bytes());
    if body_kind == 0x40 {
        for word in [0x40u16, 2, 0, 1, 0, 5] {
            out.extend_from_slice(&word.to_le_bytes());
        }
    } else {
        for word in [body_kind, 1, pairs.len() as u16, 10, 1, 9] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        for &(message, bit) in pairs {
            out.extend_from_slice(&message.to_le_bytes());
            out.extend_from_slice(&bit.to_le_bytes());
        }
    }
    out
}

pub fn msg_handler(pairs: &[(u16, u16)]) -> Vec<u8> {
    let count = pairs.len();
    let mut out = vec![0u8; 0x2c + 2 + count * 4];
    put_u16(&mut out, 6, 0);
    put_u16(&mut out, 0x2c, count as u16);
    for (i, &(message, event)) in pairs.iter().enumerate() {
        put_u16(&mut out, 0x2e + i * 2, message);
        put_u16(&mut out, 0x2e + count * 2 + i * 2, event);
    }
    out
}

pub fn msg_event(text_id: u32, alarm_number: u16) -> Vec<u8> {
    let mut out = vec![0u8; 20];
    put_u16(&mut out, 6, 0);
    put_u32(&mut out, 8, text_id);
    put_u32(&mut out, 12, 0);
    put_u32(&mut out, 16, u32::from(alarm_number));
    out
}

pub fn symb(tag_var: u16, values: &[u32], text_ids: &[u32]) -> Vec<u8> {
    let mut out = vec![0u8; 8];
    put_u16(&mut out, 0, 1);
    put_u16(&mut out, 4, 1);
    put_u16(&mut out, 6, 0);
    out.resize(16, 0);
    put_u16(&mut out, 8, 0x01);
    put_u16(&mut out, 10, tag_var);
    out.extend_from_slice(&(values.len() as u16).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.push(0);
    out.push(1);
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for id in text_ids {
        out.extend_from_slice(&id.to_le_bytes());
    }
    out
}

pub fn widget(
    caption_id: Option<u32>,
    bound: Option<(u16, u16)>,
    rect: (u16, u16, u16, u16),
    named: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    if named {
        out.extend_from_slice(&3u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&utf16("W"));
        out.resize(align4(out.len()), 0);
        out.extend_from_slice(&u16::from(bound.is_some()).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    } else {
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&u16::from(bound.is_some()).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    if let Some((section, index)) = bound {
        out.extend_from_slice(&section.to_le_bytes());
        out.extend_from_slice(&index.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(&[0x00, 0x00, 0x00, 0x50]);
    for value in [rect.0, rect.1, rect.2, rect.3] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    if let Some(id) = caption_id {
        out.extend_from_slice(&[0xfa, 0xfd, 0xff, 0x0f]);
        out.extend_from_slice(&id.to_le_bytes());
        out.resize(out.len() + 16, 0);
    }
    out
}

pub fn screen(name: &str, width: u16, height: u16, objects: &[(u16, u16)]) -> Vec<u8> {
    let mut out = name_header(name);
    out.resize(align4(out.len()), 0);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let mut body = vec![0u8; 20 + objects.len() * 4];
    body[..4].copy_from_slice(&[0x40, 0x00, 0x00, 0x40]);
    put_u16(&mut body, 8, width);
    put_u16(&mut body, 10, height);
    put_u16(&mut body, 18, objects.len() as u16);
    for (i, &(oid, section)) in objects.iter().enumerate() {
        put_u16(&mut body, 20 + i * 4, oid);
        put_u16(&mut body, 20 + i * 4 + 2, section);
    }
    out.extend_from_slice(&body);
    out
}

pub fn device_s7() -> Vec<u8> {
    let mut out = vec![0u8; 84];
    out[34..42].copy_from_slice(b"S7ONLINE");
    out[12] = 1;
    out[30] = 5;
    put_u32(&mut out, 70, 0x0852_0000);
    out
}

pub fn connection_s7(name: &str, device_index: u16) -> Vec<u8> {
    let mut out = name_header(name);
    out.resize(align4(out.len()), 0);
    let m = out.len();
    out.resize(m + 44, 0);
    put_u32(&mut out, m, 1);
    put_u16(&mut out, m + 6, device_index);
    put_u16(&mut out, m + 16, 2);
    put_u16(&mut out, m + 18, 2);
    out[m + 38] = 0;
    out[m + 39] = 1;
    out
}

/// A panel with evidence at the four DB match kinds and at M: an exact
/// member, an alarm word bit, a member inside a wider tag, no DB block, a
/// text list with 25 value texts, an alarm, an LED, and a bound widget with
/// a nearby label (a guess). With `multi`, it has two PLC connections.
pub fn panel_bytes(device: &str, multi: bool) -> Vec<u8> {
    let mut connections = vec![connection_s7("LinkA", 0)];
    if multi {
        connections.push(connection_s7("LinkB", 1));
    }
    let conn_b: u8 = if multi { 1 } else { 0 };
    let links = vec![
        datalink(0, 2, 20, 0, 0, 2, 16, 1, 100, 0),
        datalink(0, 2, 21, 0, 0, 2, 16, 1, 100, conn_b),
        datalink(0, 6, 22, 0, 0, 4, 32, 1, 200, 0),
        datalink(0, 2, 99, 0, 0, 2, 16, 1, 100, 0),
        datalink(2, 7, 0, 10, 3, 0x0b, 1, 1, 100, conn_b),
    ];
    let values: Vec<u32> = (1..=25).collect();
    let text_ids = vec![1u32; 25];
    Builder::new(device)
        .section(
            "STRINGSTORE",
            STRINGSTORE_ID,
            vec![string_store(&[
                "Value text",
                "Alarm text",
                "Caption",
                "Nearby",
            ])],
        )
        .section("DEVICE_S7", DEVICE_ID, vec![device_s7()])
        .section("CONNECTION_S7", CONNECTION_ID, connections)
        .section("DATALINK_READWR", DATALINK_ID, links)
        .section(
            "VAR",
            VAR_ID,
            vec![
                var("ExactTag", &[(0x35, 0)]),
                var("BitsTag", &[(0x35, 1), (0x32, 0), (0x32, 1)]),
                var("WideTag", &[(0x35, 2)]),
                var("MissingTag", &[(0x35, 3)]),
                var("MemoryTag", &[(0x35, 4)]),
            ],
        )
        .section("SYMB", SYMB_ID, vec![symb(0, &values, &text_ids)])
        .section(
            "VIEW_OUT",
            VIEW_OUT_ID,
            vec![widget(Some(3), Some((0x01, 2)), (50, 20, 150, 40), false)],
        )
        .section(
            "VIEW_IN",
            VIEW_IN_ID,
            vec![widget(Some(4), None, (10, 22, 45, 35), true)],
        )
        .section(
            "SCREEN",
            SCREEN_ID,
            vec![screen(
                "Main",
                320,
                240,
                &[(0, VIEW_OUT_ID), (0, VIEW_IN_ID)],
            )],
        )
        .section(
            "AREAPTR",
            AREAPTR_ID,
            vec![
                area_ptr("AlarmTrigger", 0x1b, 1, 0x8035_004e, 0x0010, &[(1, 0)]),
                area_ptr("AlarmAck", 0x1b, 1, 0x8035_004f, 0x0010, &[(1, 8)]),
                area_ptr("LedOne", VAR_ID, 0, 0, 0x40, &[]),
            ],
        )
        .section("MSG_NUMHANDLER", HANDLER_ID, vec![msg_handler(&[(1, 0)])])
        .section("MSG_NUMEVENT", EVENT_ID, vec![msg_event(2, 7)])
        .build()
}

/// A project with DB20, DB21 and DB22, each one INT at byte 0, and FC7.
pub fn project_with_dbs(dir: &Path) {
    let int_interface: &[u8] = &[5, 0, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
    write_project(
        dir,
        &[Folder {
            id: 1,
            blocks: vec![
                Blk::fc(7, CODE, &[]),
                Blk::db(20, int_interface, &[0, 0]),
                Blk::db(21, int_interface, &[0, 0]),
                Blk::db(22, int_interface, &[0, 0]),
            ],
        }],
    );
    write_symbols(dir, &[("MemoryTag", "M 10.3")]);
}

pub fn store(name: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(name);
    let plant = dir.join("plant");
    project_with_dbs(&plant);
    let store = dir.join("plant.sclb");
    import(&plant, &store);
    (dir, store)
}
