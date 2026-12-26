//! Block interfaces as the decoder needs them: the block's own interface,
//! the interfaces of every callee, and the declaration texts that name
//! DB values.

use super::super::names::Names;
use super::subblocks::{
    declaration_text, declaration_text_subblock, editor_record, udt_declaration_text_subblock,
};
use crate::text::stored_text;
use sclbench_mc7::{Interface, InterfaceStamp};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::collections::BTreeMap;

/// UDT declaration texts by UDT number, from all blocks given.
pub fn udt_declaration_texts(blocks: &[Block]) -> BTreeMap<u16, String> {
    blocks
        .iter()
        .filter_map(|block| {
            let number = u16::try_from(block.number).ok()?;
            let text = udt_declaration_text_subblock(block)?;
            Some((number, stored_text(&text.code)))
        })
        .collect()
}

/// UDT texts of the DB values of a folder: its own, then the names folder's
/// where it has no UDT of that number.
pub fn udt_texts_in(
    own: BTreeMap<u16, String>,
    names_from: Option<BTreeMap<u16, String>>,
) -> BTreeMap<u16, String> {
    names_from.into_iter().flatten().chain(own).collect()
}

/// The UDT texts the blocks of `folder` see: its own UDTs plus those of the
/// `--names-from` folder, whose declaration texts were written against them
/// (own wins on a number in both). An upload folder keeps no UDTs, so
/// Generate Source prints a DB member of a UDT by its declared name with the
/// positional names of the stored record below it (`x.STAT1.STAT2`); a code
/// block's UDT member names come from the STL editor record instead. With no
/// `--folder` it is the merge of all folders, the names folder's UDTs among
/// them, as whole-project operations use it.
pub fn udt_texts_for_project(
    project: &super::super::Project,
    folder: Option<&str>,
    names_from: Option<&str>,
) -> Result<BTreeMap<u16, String>, crate::exit::Failure> {
    match names_from {
        Some(spec) => udt_texts_for_project_many(project, folder, &[spec.to_owned()]),
        None => udt_texts_for_project_many(project, folder, &[]),
    }
}

pub fn udt_texts_for_project_many(
    project: &super::super::Project,
    folder: Option<&str>,
    names_from: &[String],
) -> Result<BTreeMap<u16, String>, crate::exit::Failure> {
    let own = super::super::project_blocks(project, folder)?;
    let mut merged = udt_declaration_texts(&own);
    if !names_from.is_empty() {
        for udts in super::super::donor_udts(project, names_from)? {
            merged = udt_texts_in(merged, Some(udts));
        }
    }
    Ok(merged)
}

/// The UDT texts of `own` blocks with the donor's merged over them.
#[cfg(test)]
pub fn udt_texts_seen(own: &[Block], names_from: Option<&[Block]>) -> BTreeMap<u16, String> {
    udt_texts_in(
        udt_declaration_texts(own),
        names_from.map(udt_declaration_texts),
    )
}

pub fn block_interface(
    b: &Block,
    code: &Subblock,
    udt_texts: &BTreeMap<u16, String>,
    names: &Names,
) -> Interface {
    let number = u16::try_from(b.number).unwrap_or(u16::MAX);
    // A system block in a project folder is usually a stub: the code is
    // `65 00` (or `00 65`) and the binary interface record may even be
    // absent. The built-in table written from the published system-function
    // reference gives the formals for the ones the corpus calls; anything
    // else falls back to the record the block does carry.
    let interface = matches!(b.kind, BlockType::Sfc | BlockType::Sfb)
        .then(|| Interface::system_signature(b.kind == BlockType::Sfc, number, usize::MAX))
        .flatten()
        .unwrap_or_else(|| Interface::from_ssbpart(&code.interface));
    let mut interface = with_texts(b, code, udt_texts, interface);
    names.apply(b, code, &mut interface);
    // The code subblock's interface stamp is the one a caller's CALL record
    // holds (checked on every record of four corpus projects, offline and
    // upload: the callee's subblock 12/14 `TIMESTAMP2`).
    if matches!(b.kind, BlockType::Fc | BlockType::Fb) {
        interface.stamp = InterfaceStamp::from_bytes(&code.timestamp2);
    }
    interface
}

/// The interface of an upload's copy of an IEC function (family IEC, author
/// SIMATIC) named from the library's text, for the lifter: the record has
/// no names. STEP 7's own STL of a call prints such a stub positionally
/// (`IN0 := ..`, a real upload against its export), so the decoder's
/// interface stays as [`block_interface`] gives it.
pub fn iec_named(b: &Block, mut interface: Interface) -> Interface {
    if b.kind == BlockType::Fc
        && super::super::blocks::field(&b.family) == "IEC"
        && super::super::blocks::field(&b.author) == "SIMATIC"
    {
        interface.apply_iec_text(&super::super::blocks::field(&b.name));
    }
    interface
}

/// The interface the block's own record gives, named by its texts, without
/// the built-in table of system blocks: a system function copied from the
/// Standard Library carries its record, where RET_VAL is the result as an
/// FC's is (oracle lift122 SFC 24), and the table lists it as an output.
pub fn recorded_interface(
    b: &Block,
    code: &Subblock,
    udt_texts: &BTreeMap<u16, String>,
    names: &Names,
) -> Interface {
    let mut interface = with_texts(b, code, udt_texts, Interface::from_ssbpart(&code.interface));
    names.apply(b, code, &mut interface);
    interface
}

fn with_texts(
    b: &Block,
    code: &Subblock,
    udt_texts: &BTreeMap<u16, String>,
    mut interface: Interface,
) -> Interface {
    // An FB whose record field does not parse keeps the multi-instance
    // default: its AR2-relative accesses are named, plain DI ones are not.
    interface.instance_access =
        matches!(b.kind, BlockType::Fb | BlockType::Sfb).then(|| match code.instance_access {
            Some(sclbench_s7p::InstanceAccess::Absolute) => sclbench_mc7::InstanceAccess::Absolute,
            Some(sclbench_s7p::InstanceAccess::Ar2Relative) | None => {
                sclbench_mc7::InstanceAccess::Ar2Relative
            }
        });
    if let Some(text) = declaration_text_subblock(b) {
        interface.apply_declaration_text_with_udts(&stored_text(&text.code), udt_texts);
    } else if matches!(b.kind, BlockType::Sfc | BlockType::Sfb) {
        // An upload's stub of a system block: the record has the types, the
        // Standard Library's text the names.
        let number = u16::try_from(b.number).unwrap_or(u16::MAX);
        interface.apply_system_text(b.kind == BlockType::Sfc, number);
    }
    // What STEP 7 itself recorded for the members goes last: it wins over
    // the names the texts give.
    if let Some(record) = editor_record(b) {
        interface.apply_editor_members(&record.members);
    }
    interface
}

/// Declaration texts of the FBs, SFBs, FCs and SFCs in `blocks` and of the
/// UDTs, keyed `FB7`, `UDT5`, for naming DB values.
pub fn declaration_texts(
    blocks: &[Block],
    udt_texts: &BTreeMap<u16, String>,
) -> BTreeMap<String, String> {
    let mut texts = blocks
        .iter()
        .filter(|block| {
            matches!(
                block.kind,
                BlockType::Fb | BlockType::Sfb | BlockType::Fc | BlockType::Sfc
            )
        })
        .filter_map(|block| {
            Some((
                format!("{}{}", block.kind, block.number),
                declaration_text(block)?,
            ))
        })
        .collect::<BTreeMap<_, _>>();
    texts.extend(
        udt_texts
            .iter()
            .map(|(number, text)| (format!("UDT{number}"), text.clone())),
    );
    texts
}

#[cfg(test)]
mod tests {
    use super::{udt_texts_in, udt_texts_seen};
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
    use std::collections::BTreeMap;

    fn texts(rows: &[(u16, &str)]) -> BTreeMap<u16, String> {
        rows.iter().map(|(n, t)| (*n, (*t).to_owned())).collect()
    }

    /// A UDT and its declaration text (subblock 1), so merging can name it.
    fn udt(number: u32, text: &str) -> Block {
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Udt,
            number,
            language: Language::Scl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![Subblock {
                attributes: 0,

                password: 0,
                kind: SubblockKind::UdtText,
                instance_access: None,
                language: Language::Scl,
                lengths: [text.len(), 0, 0],
                local_data_length: 0,
                code: text.as_bytes().to_vec(),
                interface: Vec::new(),
                extra: Vec::new(),
                timestamp1: Vec::new(),
                timestamp2: Vec::new(),
                author: Vec::new(),
                family: Vec::new(),
                name: Vec::new(),
                version: Vec::new(),
            }],
        }
    }

    /// DB values and code both see the own folder's UDTs and the names
    /// folder's, never another folder's; own wins on a number in both.
    #[test]
    fn udt_texts_are_the_own_folders_over_the_names_folders() {
        let own = texts(&[(5, "A")]);
        let names = texts(&[(5, "B"), (6, "C")]);
        assert_eq!(
            udt_texts_in(own.clone(), Some(names)),
            texts(&[(5, "A"), (6, "C")])
        );
        assert_eq!(udt_texts_in(own, None), texts(&[(5, "A")]));
    }

    /// One dBase table: `fields` as (name, kind, length), `rows` as the
    /// values of every record in field order.
    fn dbf(fields: &[(&str, u8, usize)], rows: &[&[&str]]) -> Vec<u8> {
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
            for ((_, _, length), cell) in fields.iter().zip(row.iter()) {
                let mut cell = cell.as_bytes().to_vec();
                cell.resize(*length, b' ');
                bytes.extend(cell);
            }
        }
        bytes.push(0x1a);
        bytes
    }

    /// A dBase IV memo file holding `memos` from block 1 on.
    fn dbt(memos: &[&str]) -> Vec<u8> {
        let mut bytes = vec![0; 512];
        bytes[20..22].copy_from_slice(&512u16.to_le_bytes());
        for memo in memos {
            let mut block = vec![0; 512];
            block[0..4].copy_from_slice(&[0xff, 0xff, 0x08, 0x00]);
            let length = memo.len() + 8;
            block[4..8].copy_from_slice(&(length as u32).to_le_bytes());
            block[8..8 + memo.len()].copy_from_slice(memo.as_bytes());
            bytes.extend(block);
        }
        bytes
    }

    /// A STEP 7 project folder of one block folder: a UDT with
    /// `udt_text` as its declaration text, or none for an upload's copy,
    /// which keeps no UDTs.
    fn project(root: &std::path::Path, udt_text: Option<&str>) {
        let offline = root.join("ombstx/offline");
        let blocks = offline.join("00000001");
        std::fs::create_dir_all(&blocks).unwrap();
        std::fs::write(root.join("Plant.s7p"), []).unwrap();
        let folders = dbf(&[("ID", b'C', 11), ("NAME", b'C', 24)], &[&["1", "Blocks"]]);
        std::fs::write(offline.join("BSTCNTOF.DBF"), folders).unwrap();
        // a UDT is block type 0 holding its text as memo 1
        let (table_rows, subblock_rows, memos) = match udt_text {
            Some(_) => (
                vec![&["5", "5", "0"][..]],
                vec![&["5", "1", "4", "1", "0"][..]],
                vec![udt_text.unwrap_or_default()],
            ),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        let table = dbf(
            &[("ID", b'C', 11), ("NUMMER", b'N', 8), ("TYP", b'N', 4)],
            &table_rows,
        );
        std::fs::write(blocks.join("BAUSTEIN.DBF"), table).unwrap();
        let subblocks = dbf(
            &[
                ("OBJECTID", b'C', 11),
                ("SUBBLKTYP", b'N', 4),
                ("BLKLANG", b'N', 4),
                ("MC5CODE", b'M', 10),
                ("SSBPART", b'M', 10),
            ],
            &subblock_rows,
        );
        std::fs::write(blocks.join("SUBBLK.DBF"), subblocks).unwrap();
        std::fs::write(blocks.join("SUBBLK.DBT"), dbt(&memos)).unwrap();
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sclbench-interfaces-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An upload keeps no UDTs, so a `--names-from` project's texts are all
    /// it sees: the merge happens with no `--folder` as well as with one
    /// (`project lift UPLOAD --names-from OFFLINE` on a single-folder
    /// upload).
    #[test]
    fn the_names_projects_udts_reach_an_upload_without_a_folder() {
        const TEXT: &str = "TYPE UDT 5\nSTRUCT\n level : INT;\nEND_STRUCT\nEND_TYPE\n";
        let dir = scratch("udts");
        let upload_dir = dir.join("upload");
        let offline_dir = dir.join("offline");
        project(&upload_dir, None);
        project(&offline_dir, Some(TEXT));
        let upload = sclbench_s7p::Project::open(&upload_dir).unwrap();
        let offline = offline_dir.to_str().unwrap().to_owned();
        let want = texts(&[(5, TEXT)]);
        let seen = |folder: Option<&str>, names: Option<&str>| {
            super::udt_texts_for_project(&upload, folder, names)
                .unwrap_or_else(|e| panic!("{}", e.message()))
        };
        // the whole upload (no --folder) still takes the names project's UDTs
        assert_eq!(seen(None, Some(&offline)), want);
        // and so does its one block folder named
        assert_eq!(seen(Some("00000001"), Some(&offline)), want);
        // with no names project there is nothing to see
        assert!(seen(None, None).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An upload folder keeps no UDTs: the names folder's texts are merged
    /// whether a `--folder` selects it or the whole project is read.
    #[test]
    fn the_names_folders_udts_are_seen_with_or_without_a_folder() {
        let own = [udt(5, "TYPE UDT 5 END_TYPE")];
        let names = [udt(6, "TYPE UDT 6 END_TYPE")];
        let want = texts(&[(5, "TYPE UDT 5 END_TYPE"), (6, "TYPE UDT 6 END_TYPE")]);
        assert_eq!(udt_texts_seen(&own, Some(&names)), want);
        // an upload with no UDT of its own takes each donor text
        assert_eq!(
            udt_texts_seen(&[], Some(&names)),
            texts(&[(6, "TYPE UDT 6 END_TYPE")])
        );
        // and no names folder leaves the own texts as they are
        assert_eq!(
            udt_texts_seen(&own, None),
            texts(&[(5, "TYPE UDT 5 END_TYPE")])
        );
    }
}
