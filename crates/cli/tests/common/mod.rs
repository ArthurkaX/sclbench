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
    pub local_data: u32,
}

impl Sub {
    pub fn new(kind: u32, code: &[u8], interface: &[u8]) -> Self {
        Sub {
            kind,
            language: 1,
            code: code.to_vec(),
            interface: interface.to_vec(),
            local_data: 0,
        }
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

fn write_folder(dir: &Path, folder: &Folder) {
    fs::create_dir_all(dir).unwrap();
    let mut blocks: Vec<[String; 3]> = Vec::new();
    let mut subs: Vec<[String; 6]> = Vec::new();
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
                keep(&sub.code),
                keep(&sub.interface),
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
                ("MC5CODE", b'M', 10),
                ("SSBPART", b'M', 10),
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
