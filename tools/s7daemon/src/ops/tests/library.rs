#![cfg(unix)]

//! The Standard Library swap picks only the undeclared SFB/SFC a compiled source needs,
//! through the project's block interfaces (`interface_graph::project_refs` + `library::select`).

use super::fake::{Tmp, edit, o, outcomes};
use super::partial::{BASE, SRC};
use super::sclb::{import_now, linked_batch};
use crate::desktop::selection::ProgramRef;
use crate::ops::sclb::library;
use std::fs;
use std::path::Path;

const ALL: [&str; 10] = [
    "SFB0", "SFB1", "SFB2", "SFB3", "SFB4", "SFB5", "SFB6", "SFB7", "SFB8", "SFB9",
];

fn all_undeclared() -> Vec<String> {
    ALL.iter().map(|b| (*b).to_owned()).collect()
}

/// One dBase table: `fields` as (name, kind, width), rows padded with blanks.
fn dbf(fields: &[(&str, u8, usize)], rows: &[&[String]]) -> Vec<u8> {
    let width = 1 + fields.iter().map(|(_, _, n)| *n).sum::<usize>();
    let mut bytes = vec![0u8; 32];
    bytes[0] = 3;
    bytes[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    let header = 33 + 32 * fields.len();
    bytes[8..10].copy_from_slice(&(header as u16).to_le_bytes());
    bytes[10..12].copy_from_slice(&(width as u16).to_le_bytes());
    for (name, kind, len) in fields {
        let mut f = [0u8; 32];
        f[..name.len()].copy_from_slice(name.as_bytes());
        f[11] = *kind;
        f[16] = *len as u8;
        bytes.extend(f);
    }
    bytes.push(0x0d);
    for row in rows {
        bytes.push(b' ');
        for ((_, _, len), cell) in fields.iter().zip(row.iter()) {
            bytes.extend(format!("{cell:<len$}").as_bytes());
        }
    }
    bytes.push(0x1a);
    bytes
}

fn dbt(memos: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0u8; 512];
    bytes[20..22].copy_from_slice(&512u16.to_le_bytes());
    for memo in memos {
        let mut block = vec![0u8; 512];
        block[..4].copy_from_slice(&[0xff, 0xff, 0x08, 0x00]);
        block[4..8].copy_from_slice(&((memo.len() + 8) as u32).to_le_bytes());
        block[8..8 + memo.len()].copy_from_slice(memo);
        bytes.extend(block);
    }
    bytes
}

struct Sub {
    kind: u32,
    code: Vec<u8>,
    interface: Vec<u8>,
}

struct Blk {
    typ: u32,
    number: u32,
    subs: Vec<Sub>,
}

impl Blk {
    fn code(typ: u32, number: u32, interface: &[u8]) -> Blk {
        Blk {
            typ,
            number,
            subs: vec![Sub {
                kind: typ,
                code: vec![0x65, 0x00],
                interface: interface.to_vec(),
            }],
        }
    }
    fn fb(number: u32, interface: &[u8]) -> Blk {
        Blk::code(14, number, interface)
    }
    fn db(number: u32, interface: &[u8]) -> Blk {
        Blk {
            typ: 10,
            number,
            subs: vec![Sub {
                kind: 10,
                code: Vec::new(),
                interface: interface.to_vec(),
            }],
        }
    }
    fn udt(number: u32, text: &str) -> Blk {
        Blk {
            typ: 0,
            number,
            subs: vec![Sub {
                kind: 1,
                code: text.as_bytes().to_vec(),
                interface: Vec::new(),
            }],
        }
    }
    fn text(mut self, kind: u32, text: &str) -> Blk {
        self.subs.push(Sub {
            kind,
            code: text.as_bytes().to_vec(),
            interface: Vec::new(),
        });
        self
    }
    fn no_interface(number: u32) -> Blk {
        Blk {
            typ: 14,
            number,
            subs: Vec::new(),
        }
    }
}

struct Prog {
    id: u32,
    name: &'static str,
    folder: u32,
    blocks: Vec<Blk>,
}

fn link_page(offset: usize, entries: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut p = vec![0u8; 512];
    p[..4].copy_from_slice(&(offset as u32).to_le_bytes());
    p[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
    let mut at = 24;
    for (kind, id, code) in entries {
        for word in [*kind, *id, *code, 2] {
            p[at..at + 4].copy_from_slice(&word.to_le_bytes());
            at += 4;
        }
        at += 8;
    }
    p
}

/// A STEP 7 project folder of `programs`, each with its own block folder, as `s7p` reads it.
fn write_project(root: &Path, programs: &[Prog]) {
    let offline = root.join("ombstx/offline");
    fs::create_dir_all(root.join("hrs")).unwrap();
    fs::create_dir_all(&offline).unwrap();
    fs::write(root.join("Plant.s7p"), []).unwrap();
    let folder_rows: Vec<Vec<String>> = programs
        .iter()
        .map(|p| vec![p.folder.to_string(), "Blocks".into(), "0".into()])
        .collect();
    let folder_rows: Vec<&[String]> = folder_rows.iter().map(Vec::as_slice).collect();
    fs::write(
        offline.join("BSTCNTOF.DBF"),
        dbf(
            &[("ID", b'C', 11), ("NAME", b'C', 24), ("ANZFC", b'N', 4)],
            &folder_rows,
        ),
    )
    .unwrap();
    let prog_rows: Vec<Vec<String>> = programs
        .iter()
        .map(|p| vec![p.id.to_string(), p.name.to_string()])
        .collect();
    let prog_rows: Vec<&[String]> = prog_rows.iter().map(Vec::as_slice).collect();
    fs::write(
        root.join("hrs/S7RESOFF.DBF"),
        dbf(&[("ID", b'N', 11), ("NAME", b'C', 24)], &prog_rows),
    )
    .unwrap();
    let mut link = vec![0u8; 512];
    link[..4].copy_from_slice(b"KNIL");
    for (i, p) in programs.iter().enumerate() {
        link.extend(link_page(
            (i + 1) * 512,
            &[
                (0x0011_2004, p.id, 0x62),
                (0x0011_3001, 1, 0x18),
                (0x0011_6001, p.folder, 0x1e),
            ],
        ));
    }
    fs::write(root.join("hrs/linkhrs.lnk"), link).unwrap();
    for p in programs {
        write_folder(&offline.join(format!("{:08x}", p.folder)), &p.blocks);
    }
}

fn write_folder(dir: &Path, blocks: &[Blk]) {
    fs::create_dir_all(dir).unwrap();
    let mut memos = Vec::new();
    let mut memo = |bytes: &[u8]| -> String {
        if bytes.is_empty() {
            String::new()
        } else {
            memos.push(bytes.to_vec());
            memos.len().to_string()
        }
    };
    let mut block_rows = Vec::new();
    let mut sub_rows = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let id = (i + 1).to_string();
        block_rows.push(vec![id.clone(), b.number.to_string(), b.typ.to_string()]);
        for s in &b.subs {
            sub_rows.push(vec![
                id.clone(),
                s.kind.to_string(),
                "4".into(),
                "0".into(),
                memo(&s.code),
                memo(&s.interface),
            ]);
        }
    }
    let rows: Vec<&[String]> = block_rows.iter().map(Vec::as_slice).collect();
    fs::write(
        dir.join("BAUSTEIN.DBF"),
        dbf(
            &[("ID", b'C', 11), ("NUMMER", b'N', 8), ("TYP", b'N', 4)],
            &rows,
        ),
    )
    .unwrap();
    let rows: Vec<&[String]> = sub_rows.iter().map(Vec::as_slice).collect();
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
    fs::write(dir.join("SUBBLK.DBT"), dbt(&memos)).unwrap();
}

fn ssb(entries: &[Vec<u8>]) -> Vec<u8> {
    let list_len: u16 = entries.iter().map(Vec::len).sum::<usize>() as u16;
    let mut out = vec![1, 0, 0, list_len as u8, (list_len >> 8) as u8, 0, 0];
    for entry in entries {
        out.extend(entry);
    }
    out
}

fn multi_sfb(number: u16) -> Vec<u8> {
    vec![0x1b, number as u8, (number >> 8) as u8, 0x11, 0x04, 0x00]
}

fn multi_fb(number: u16) -> Vec<u8> {
    vec![0x15, number as u8, (number >> 8) as u8, 0x11, 0x04, 0x00]
}

fn db_of_fb(number: u16) -> Vec<u8> {
    vec![0x0a, number as u8, (number >> 8) as u8, 0, 0, 0, 0]
}

fn program() -> ProgramRef {
    ProgramRef {
        name: "S7 Program".into(),
        parent: "CPU314".into(),
    }
}

fn select(
    dir: &Path,
    program: &ProgramRef,
    undeclared: &[String],
    source: &str,
) -> library::Selection {
    library::select(
        undeclared,
        &[source.into()],
        &Default::default(),
        Some(dir),
        program,
    )
}

/// Spec 1: FC313 -> FB108.DB300 -> SFB0/SFB3/SFB4 in FB108's STAT: only those three are copied.
#[test]
fn only_the_sfb_reachable_from_the_source_are_swapped() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("swap-closure");
    let dir = _t.0.join("project");
    write_project(
        &dir,
        &[Prog {
            id: 7,
            name: "S7 Program",
            folder: 13,
            blocks: vec![
                Blk::fb(108, &ssb(&[multi_sfb(0), multi_sfb(3), multi_sfb(4)])),
                Blk::db(300, &db_of_fb(108)),
            ],
        }],
    );
    s7.project_dir = Some(dir);
    s7.undeclared_sfb = all_undeclared();
    let new = BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n  FB108.DB300(IN0 := FALSE);\n",
    );
    edit(&sync, SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    assert_eq!(outcomes(&r), vec![o("Sources/batch002", "verified")]);
    let note = &r.items[0].note;
    assert!(
        note.contains(
            "SFB0, SFB3, SFB4 taken from the Standard Library for the compile and put back"
        ),
        "{note}"
    );
    assert!(!note.contains("fallback"), "{note}");
    let lib = s7
        .copy_batches
        .iter()
        .find(|(from, _)| from.is_none())
        .expect("library copy batch");
    assert_eq!(lib.1, ["SFB0", "SFB3", "SFB4"].map(String::from));
}

/// Spec 2: FB1 -> FB2 (STAT) -> SFB4 + UDT -> nested UDT -> SFB8: the closure recurses.
#[test]
fn the_closure_follows_multi_instance_udt_and_nested_udt_links() {
    let t =
        Tmp(std::env::temp_dir().join(format!("s7daemon-graph-deep-{}", crate::util::unique())));
    let dir = t.0.join("project");
    let fb2 = Blk::fb(2, &ssb(&[])).text(4, "VAR\n  t : SFB 4;\n  u : UDT 5;\nEND_VAR\n");
    write_project(
        &dir,
        &[Prog {
            id: 7,
            name: "S7 Program",
            folder: 13,
            blocks: vec![
                Blk::fb(1, &ssb(&[multi_fb(2)])),
                fb2,
                Blk::udt(
                    5,
                    "TYPE UDT 5\n STRUCT\n  nested : UDT 6;\n END_STRUCT\nEND_TYPE\n",
                ),
                Blk::udt(
                    6,
                    "TYPE UDT 6\n STRUCT\n  timer : SFB 8;\n END_STRUCT\nEND_TYPE\n",
                ),
            ],
        }],
    );
    let undeclared = all_undeclared();
    let source = "FUNCTION FC9 : VOID\nBEGIN\n  FB1;\nEND_FUNCTION\n";
    let picked = select(&dir, &program(), &undeclared, source);
    assert_eq!(picked.fallback, None);
    assert_eq!(picked.blocks, ["SFB4", "SFB8"].map(String::from));
}

/// Spec 3: an intermediate FB2 has no interface in the project files: every undeclared block is
/// swapped, with the reason.
#[test]
fn a_missing_intermediate_interface_falls_back_to_every_undeclared_block() {
    let t = Tmp(
        std::env::temp_dir().join(format!("s7daemon-graph-fallback-{}", crate::util::unique()))
    );
    let dir = t.0.join("project");
    write_project(
        &dir,
        &[Prog {
            id: 7,
            name: "S7 Program",
            folder: 13,
            blocks: vec![Blk::fb(1, &ssb(&[multi_fb(2)])), Blk::no_interface(2)],
        }],
    );
    let undeclared = all_undeclared();
    let source = "FUNCTION FC9 : VOID\nBEGIN\n  FB1;\nEND_FUNCTION\n";
    let picked = select(&dir, &program(), &undeclared, source);
    assert_eq!(picked.blocks, undeclared);
    let why = picked.fallback.expect("fallback reason");
    assert!(why.contains("FB2"), "{why}");
    assert!(why.contains("interface"), "{why}");
}

/// Spec 4: two S7 programs select from their own project folders and put each set back.
#[test]
fn two_programs_swap_and_put_back_their_own_sets() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("swap-two-programs");
    let dir = _t.0.join("project");
    write_project(
        &dir,
        &[
            Prog {
                id: 7,
                name: "S7 Program",
                folder: 13,
                blocks: vec![
                    Blk::fb(108, &ssb(&[multi_sfb(0), multi_sfb(3)])),
                    Blk::db(300, &db_of_fb(108)),
                ],
            },
            Prog {
                id: 11,
                name: "Other_Prog",
                folder: 21,
                blocks: vec![
                    Blk::fb(200, &ssb(&[multi_sfb(4), multi_sfb(5)])),
                    Blk::db(400, &db_of_fb(200)),
                ],
            },
        ],
    );
    s7.project_dir = Some(dir);
    s7.undeclared_by_program
        .insert("S7 Program".into(), all_undeclared());
    s7.undeclared_by_program
        .insert("Other_Prog".into(), all_undeclared());
    let new1 = BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n  FB108.DB300(IN0 := FALSE);\n",
    );
    edit(&sync, SRC, &new1);
    let src2 = sync.root.join("view/Other_Prog/Sources/fc9_Other.scl");
    fs::create_dir_all(src2.parent().unwrap()).unwrap();
    fs::write(
        &src2,
        "FUNCTION FC9 : VOID\nBEGIN\n  FB200.DB400(IN0 := FALSE);\nEND_FUNCTION\n",
    )
    .unwrap();
    let mut settings = sync.settings();
    settings.programs.insert(
        "Other_Prog".into(),
        ProgramRef {
            name: "Other_Prog".into(),
            parent: "CPU 315".into(),
        },
    );
    sync.save_settings(&settings).unwrap();
    // The fake keeps one program's snapshot, so the second program's source is reported
    // not-written after its compile; its swap and put-back still ran with its own set.
    let r = import_now(&sync, &project, &mut s7);
    let notes: Vec<&str> = r.items.iter().map(|i| i.note.as_str()).collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("SFB0, SFB3 taken from the Standard Library")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("SFB4, SFB5 taken from the Standard Library")),
        "{notes:?}"
    );
    assert!(notes.iter().all(|n| !n.contains("fallback")), "{notes:?}");
    let mut libs: Vec<Vec<String>> = s7
        .copy_batches
        .iter()
        .filter(|(from, _)| from.is_none())
        .map(|(_, blocks)| blocks.clone())
        .collect();
    libs.sort();
    assert_eq!(
        libs,
        vec![
            ["SFB0", "SFB3"].map(String::from).to_vec(),
            ["SFB4", "SFB5"].map(String::from).to_vec(),
        ]
    );
    let mut backs: Vec<Vec<String>> = s7
        .copy_batches
        .iter()
        .filter(|(from, _)| from.is_some())
        .map(|(_, blocks)| blocks.clone())
        .collect();
    backs.sort();
    assert_eq!(backs, libs, "each program puts back its own set");
}
/// A quoted symbol resolves through the sync folder's `Symbols.sdf`, including an SFB's symbol.
#[test]
fn a_symbol_in_symbols_sdf_selects_its_sfb() {
    let (_t, sync, project, mut s7, _tools) = linked_batch("swap-symbol");
    let dir = _t.0.join("project");
    write_project(
        &dir,
        &[Prog {
            id: 7,
            name: "S7 Program",
            folder: 13,
            blocks: vec![Blk::fb(108, &ssb(&[]))],
        }],
    );
    s7.project_dir = Some(dir);
    s7.undeclared_sfb = all_undeclared();
    edit(
        &sync,
        "view/S7_Program/Symbols/Symbols.sdf",
        "\"Timer\",\"SFB 4\",\"SFB 4\",\"\"\n",
    );
    let new = BASE.replace(
        "FUNCTION FC2 : VOID\nBEGIN\n",
        "FUNCTION FC2 : VOID\nBEGIN\n  \"Timer\";\n",
    );
    edit(&sync, SRC, &new);
    let r = import_now(&sync, &project, &mut s7);
    assert!(r.ok, "{r:?}");
    let lib = s7
        .copy_batches
        .iter()
        .find(|(from, _)| from.is_none())
        .expect("library copy batch");
    assert_eq!(lib.1, ["SFB4"].map(String::from));
}

/// A source the splitter refuses falls back to every undeclared block.
#[test]
fn an_unparsed_source_falls_back_to_every_undeclared_block() {
    let t =
        Tmp(std::env::temp_dir().join(format!("s7daemon-graph-source-{}", crate::util::unique())));
    let dir = t.0.join("project");
    write_project(
        &dir,
        &[Prog {
            id: 7,
            name: "S7 Program",
            folder: 13,
            blocks: Vec::new(),
        }],
    );
    let undeclared = all_undeclared();
    let source = "FUNCTION FC9 : VOID\nBEGIN\n";
    let picked = select(&dir, &program(), &undeclared, source);
    assert_eq!(picked.blocks, undeclared);
    let why = picked.fallback.expect("fallback reason");
    assert!(why.contains("does not parse"), "{why}");
}
