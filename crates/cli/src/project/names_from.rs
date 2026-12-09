//! Names for an upload folder from an offline one. Uploaded code has lost
//! declaration and label names; the offline block is authoritative when its
//! interface and code match, while its declaration can still name a matching
//! interface when code differs (docs/DESIGN.md, "Offline against upload").

use super::equivalence::same_interface;
use super::subblocks::{code_subblock, declaration_text_subblock, info_subblock};
use crate::exit::Failure;
use sclbench_s7p::{Block, BlockType, Project, Subblock};
use std::path::Path;

/// The donor blocks `--names-from SPEC` names, and a label for the note.
/// `SPEC` is a block folder id of `project` itself, or another project: a
/// path to its folder or `.sclb`, `PATH:FOLDER` for one of its block
/// folders (the folder may be left out when the project has only one).
/// A spec that exists as a path whole is never split, so `C:\plant` works.
pub(super) fn donor_blocks(project: &Project, spec: &str) -> Result<(Vec<Block>, String), Failure> {
    let own = project.folders.iter().find(|entry| {
        !entry.deleted
            && entry
                .id
                .eq_ignore_ascii_case(&sclbench_s7p::normalize_folder_id(spec))
    });
    if let Some(entry) = own {
        return Ok((
            super::project_blocks(project, Some(&entry.id))?,
            format!("folder {}", entry.id),
        ));
    }
    let (path, folder) = match spec.rsplit_once(':') {
        Some((path, folder))
            if !Path::new(spec).exists() && !path.is_empty() && !folder.is_empty() =>
        {
            (path, Some(folder))
        }
        _ => (spec, None),
    };
    if !Path::new(path).exists() {
        return Err(Failure::input(format!(
            "--names-from {spec}: neither a block folder of this project nor a project path"
        )));
    }
    let donor = super::open(Path::new(path))?;
    let id = super::program_id(&donor, folder)
        .map_err(|e| Failure::input(format!("--names-from {spec}: {}", e.message())))?;
    Ok((
        super::project_blocks(&donor, Some(&id))?,
        format!("{path} folder {id}"),
    ))
}

/// Restores names from a same-number donor with an equal nonempty interface.
/// Equal code makes its label names and editor record authoritative too;
/// otherwise only the interface declaration remains valid. Returns blocks
/// that took donor data, counting each block once.
pub fn borrow_names(blocks: &mut [Block], donors: &[Block]) -> usize {
    blocks
        .iter_mut()
        .filter(|block| declaration_text_subblock(block).is_none())
        .map(|block| borrow_one(block, donors))
        .filter(|&borrowed| borrowed)
        .count()
}

/// The blocks `pick` selects named as their donors are, in place of their
/// own declaration texts, where the interfaces are equal: a merge build,
/// whose merged project holds the donor's block (or one compiled against
/// it), so the SCL written for it must use the donor's names. Returns the
/// names (`FB10`) of the blocks that took them.
pub fn lend_names(
    blocks: &mut [Block],
    donors: &[Block],
    pick: impl Fn(&Block) -> bool,
) -> Vec<String> {
    let mut lent = Vec::new();
    for block in blocks.iter_mut().filter(|block| pick(block)) {
        if donor_for(block, donors).is_none() {
            continue;
        }
        if let Some(own) = declaration_text_subblock(block).map(|s| s.kind) {
            block.subblocks.retain(|s| s.kind != own);
        }
        if borrow_one(block, donors) {
            lent.push(format!("{}{}", block.kind, block.number));
        }
    }
    lent
}

/// `block` takes its donor's declaration text (and with equal code its
/// labels); false when no donor names it.
fn borrow_one(block: &mut Block, donors: &[Block]) -> bool {
    let Some(Donor {
        block: donor,
        same_code,
        mut text,
    }) = donor_for(block, donors)
    else {
        return false;
    };
    if same_code {
        if info_subblock(block).is_none()
            && let Some(info) = info_subblock(donor)
        {
            block.subblocks.push(info.clone());
        }
    } else {
        text.extra.clear();
        text.lengths[2] = 0;
    }
    block.subblocks.push(text);
    true
}

/// The offline block that may name an upload block.
struct Donor<'a> {
    block: &'a Block,
    /// The code bytes are equal too, so labels and the editor record apply.
    same_code: bool,
    /// A copy of the donor's declaration text.
    text: Subblock,
}

fn donor_for<'a>(block: &Block, donors: &'a [Block]) -> Option<Donor<'a>> {
    let code = code_subblock(block)?;
    if code.interface.is_empty() {
        return None;
    }
    let donor = donors
        .iter()
        .find(|donor| donor.kind == block.kind && donor.number == block.number)?;
    let donor_code = code_subblock(donor)?;
    let is_db = block.kind == BlockType::Db;
    if !same_interface(is_db, block.number, code, donor_code) {
        return None;
    }
    let same_code = !code.code.is_empty() && code.code == donor_code.code;
    Some(Donor {
        block: donor,
        same_code,
        text: declaration_text_subblock(donor)?.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::{borrow_names, lend_names};
    use crate::project::subblocks::{declaration_text, editor_record, info_subblock};
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};

    fn subblock(kind: u32, interface: &[u8], code: &[u8], extra: &[u8]) -> Subblock {
        Subblock {
            kind: SubblockKind::from_code(kind),
            instance_access: None,
            language: Language::Other(0),
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: extra.to_vec(),
            lengths: [code.len(), interface.len(), extra.len()],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    fn block(kind: BlockType, number: u32, subblocks: Vec<Subblock>) -> Block {
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Other(0),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks,
        }
    }

    /// A global DB with one BOOL (type code 1) and one INT (5).
    const TWO: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 1, 1, 5, 1];
    const TEXT: &[u8] = b"STRUCT\r\n flag : BOOL;\r\n count : INT;\r\nEND_STRUCT;";

    #[test]
    fn an_upload_block_takes_the_offline_text_only_for_an_equal_interface() {
        let mut upload = vec![
            block(BlockType::Db, 1, vec![subblock(10, TWO, &[0; 4], &[])]),
            block(
                BlockType::Db,
                2,
                vec![subblock(10, &[1, 0, 0, 1, 0, 0, 0, 1, 1], &[0; 2], &[])],
            ),
            block(BlockType::Db, 3, vec![subblock(10, TWO, &[0; 4], &[])]),
        ];
        let offline = vec![
            block(
                BlockType::Db,
                1,
                vec![
                    subblock(10, TWO, &[0; 4], &[]),
                    subblock(6, &[], TEXT, &[7; 40]),
                ],
            ),
            block(
                BlockType::Db,
                2,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
        ];
        assert_eq!(borrow_names(&mut upload, &offline), 1);
        assert_eq!(
            declaration_text(&upload[0]).as_deref(),
            Some(std::str::from_utf8(TEXT).unwrap())
        );
        assert!(editor_record(&upload[0]).is_none());
        // DB 2 changed its interface, DB 3 has no offline counterpart.
        assert_eq!(declaration_text(&upload[1]), None);
        assert_eq!(declaration_text(&upload[2]), None);
    }

    /// The pad byte after an odd-length record is filler: an upload and a
    /// compile of the same FC differ there (verify's `SSBPART-pad`).
    #[test]
    fn a_pad_byte_difference_still_matches_an_fc_interface() {
        let record = |pad: u8| [1, 0, 0, 2, 0, 0, 0, 1, 5, pad];
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, &record(0), &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, &record(9), &[1, 2, 3], &[]),
                subblock(5, &[], TEXT, &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        // A changed member is no pad.
        let mut other = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, &[1, 0, 0, 2, 0, 0, 0, 1, 6, 0], &[1], &[])],
        )];
        assert_eq!(borrow_names(&mut other, &donors), 0);
    }

    /// A DB is matched by its decoded members, not by record bytes.
    #[test]
    fn a_db_with_the_same_decoded_layout_matches() {
        // STRUCT (STRUCT (BOOL)), INT as the interface list of a DB; one
        // record has a trailing filler byte the other lacks.
        let nested = [
            5, 1, 0, 13, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 1, 0x11, 4, 1, 1, 4, 5, 4,
        ];
        let mut longer = nested.to_vec();
        longer.push(0xAA);
        let mut upload = vec![block(
            BlockType::Db,
            1,
            vec![subblock(10, &longer, &[0; 4], &[])],
        )];
        let donors = vec![block(
            BlockType::Db,
            1,
            vec![
                subblock(10, &nested, &[0; 4], &[]),
                subblock(6, &[], TEXT, &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
    }

    #[test]
    fn a_lent_name_replaces_the_own_text_only_for_an_equal_interface() {
        let own = b"STRUCT\r\n a : BOOL;\r\n b : INT;\r\nEND_STRUCT;";
        let mut blocks = vec![
            block(
                BlockType::Db,
                1,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], own, &[])],
            ),
            block(BlockType::Db, 2, vec![subblock(10, TWO, &[0; 4], &[])]),
            block(
                BlockType::Db,
                3,
                vec![subblock(10, &[1, 0, 0, 1, 0, 0, 0, 1, 1], &[0; 2], &[])],
            ),
        ];
        let donors = vec![
            block(
                BlockType::Db,
                1,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
            block(
                BlockType::Db,
                2,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
            block(
                BlockType::Db,
                3,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
        ];
        // DB 2 is not picked; DB 3 has another interface.
        let lent = lend_names(&mut blocks, &donors, |b| b.number != 2);
        assert_eq!(lent, ["DB1"]);
        let texts: Vec<_> = blocks.iter().map(declaration_text).collect();
        assert_eq!(
            texts[0].as_deref(),
            Some(std::str::from_utf8(TEXT).unwrap())
        );
        assert_eq!(
            blocks[0]
                .subblocks
                .iter()
                .filter(|s| s.kind == SubblockKind::DbText)
                .count(),
            1
        );
        assert_eq!(texts[1], None);
        assert_eq!(texts[2], None);
    }

    #[test]
    fn a_block_with_its_own_text_keeps_it() {
        let own = b"STRUCT\r\n a : BOOL;\r\n b : INT;\r\nEND_STRUCT;";
        let mut blocks = vec![block(
            BlockType::Db,
            1,
            vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], own, &[])],
        )];
        let donors = vec![block(
            BlockType::Db,
            1,
            vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
        )];
        assert_eq!(borrow_names(&mut blocks, &donors), 0);
        assert_eq!(
            declaration_text(&blocks[0]).as_deref(),
            Some(std::str::from_utf8(own).unwrap())
        );
    }

    #[test]
    fn equal_code_carries_info_labels_and_editor_record() {
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, TWO, &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, TWO, &[1, 2, 3], &[]),
                subblock(19, &[], &[], &[9, 8]),
                subblock(5, &[], TEXT, &[7; 40]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert_eq!(info_subblock(&upload[0]).unwrap().extra, [9, 8]);
        assert_eq!(
            upload[0]
                .subblocks
                .iter()
                .find(|s| s.kind == SubblockKind::FcText)
                .unwrap()
                .extra,
            [7; 40]
        );
    }

    #[test]
    fn different_code_keeps_only_interface_text_without_editor_record() {
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, TWO, &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, TWO, &[1, 2, 4], &[]),
                subblock(19, &[], &[], &[9, 8]),
                subblock(5, &[], TEXT, &[7; 40]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert!(info_subblock(&upload[0]).is_none());
        assert!(editor_record(&upload[0]).is_none());
        let text = upload[0]
            .subblocks
            .iter()
            .find(|s| s.kind == SubblockKind::FcText)
            .unwrap();
        assert!(text.extra.is_empty());
        assert_eq!(text.lengths[2], 0);
    }

    #[test]
    fn existing_info_subblock_is_preserved() {
        let own_info = subblock(19, &[], &[], &[4, 5]);
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, TWO, &[1, 2, 3], &[]), own_info.clone()],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, TWO, &[1, 2, 3], &[]),
                subblock(19, &[], &[], &[9, 8]),
                subblock(5, &[], TEXT, &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert_eq!(info_subblock(&upload[0]).unwrap().extra, own_info.extra);
        assert_eq!(
            upload[0]
                .subblocks
                .iter()
                .filter(|s| s.kind == SubblockKind::FcInfo)
                .count(),
            1
        );
    }
}
