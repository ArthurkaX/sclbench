//! Which stored subblock holds what for a block: the code, the info texts
//! with jump label names, the declaration text. The SUBBLKTYP codes are
//! the ones STEP 7 writes for each block type ([`SubblockKind`]).

use crate::text::stored_text;
use sclbench_s7p::{Block, BlockType, Subblock, SubblockKind};

/// The subblock carrying MC7 code (and the SSBPART interface record); the
/// first subblock for block types without a known code.
pub fn code_subblock(b: &Block) -> Option<&Subblock> {
    let Some(expected_kind) = SubblockKind::code_of(b.kind) else {
        return b.subblocks.first();
    };
    b.subblocks
        .iter()
        .find(|s| s.kind == expected_kind)
        .or_else(|| b.subblocks.first())
}

/// Whether `b`'s code subblock holds MC7 code: an OB, FC or FB. A DB or UDT
/// holds data. A VAT (block type 27) is a variable table: its subblocks 38
/// and 27 hold the table's entries and comment text (`**`, `//`, `--`
/// lines read as `2A 2A`, `2F 2F`, `2D 2D`), and STEP 7 exports no unit
/// for it. An SFC or SFB is implemented by the CPU's operating system: its
/// code subblock is a 2-byte stub in all 198 system blocks of the corpus
/// projects (`65 00`, and `00 65` in 45 of an upload's), whatever the
/// function, and STEP 7 exports no unit for it either.
pub fn holds_code(b: &Block) -> bool {
    matches!(b.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb)
}

/// The info subblock that carries titles, comments and the jump label names
/// for a code block: FC 19, FB 18, OB 17.
pub(in crate::project) fn info_subblock(b: &Block) -> Option<&Subblock> {
    let kind = SubblockKind::info_of(b.kind)?;
    b.subblocks.iter().find(|subblock| subblock.kind == kind)
}

/// The block title and block comment stored in the info subblock's SSBPART;
/// `None` when the block has no info subblock or its SSBPART does not read.
pub(in crate::project) fn block_info(b: &Block) -> Option<sclbench_mc7::BlockInfo> {
    info_subblock(b).and_then(|info| sclbench_mc7::block_info(&info.interface))
}

/// The network table of a code block, with the symbolic jump labels and
/// the separately written `OPN DB n` statements that STEP 7 stored in the
/// companion info subblock attached to it.
pub fn network_table(b: &Block, code: &Subblock) -> Option<sclbench_mc7::NetworkTable> {
    let mut table = sclbench_mc7::NetworkTable::parse(&code.extra)?;
    if let Some(info) = info_subblock(b) {
        // The stored label names belong to the code they were written with:
        // STEP 7 prints generated `M001` labels for code saved after its info
        // subblock (the code subblock's TIMESTAMP1 differs from the info's;
        // equal in every other block of the gate sets, an oracle run of a real
        // program against the same MC7 without the info subblock).
        if info.timestamp1 == code.timestamp1 {
            table = table.with_labels(sclbench_mc7::NetworkTable::label_names(&info.extra));
        }
        table = table.with_statement_records(&info.code, &info.extra);
    }
    Some(table.with_written_calls(editor_record(b)))
}

/// What the STL editor saved with a block: its CALL statements as written
/// and the symbols it used, in the declaration-text subblock's ADDINFO.
pub fn editor_record(b: &Block) -> Option<sclbench_mc7::EditorRecord> {
    declaration_text_subblock(b)
        .and_then(|subblock| sclbench_mc7::EditorRecord::parse(&subblock.extra))
}

/// The subblock with the block's declaration text (`VAR_INPUT ...`); an
/// OB keeps its `VAR_TEMP` text in subblock 3.
pub fn declaration_text_subblock(b: &Block) -> Option<&Subblock> {
    let kind = SubblockKind::text_of(b.kind)?;
    b.subblocks.iter().find(|subblock| subblock.kind == kind)
}

/// A UDT's declaration text subblock.
pub fn udt_declaration_text_subblock(b: &Block) -> Option<&Subblock> {
    (b.kind == sclbench_s7p::BlockType::Udt)
        .then(|| declaration_text_subblock(b))
        .flatten()
}

/// The declaration text of a block as stored.
pub fn declaration_text(b: &Block) -> Option<String> {
    declaration_text_subblock(b).map(|text| stored_text(&text.code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_s7p::Language;

    #[test]
    fn only_ob_fc_and_fb_hold_code() {
        let cases = [
            (BlockType::Ob, true),
            (BlockType::Fc, true),
            (BlockType::Fb, true),
            (BlockType::Db, false),
            (BlockType::Udt, false),
            (BlockType::Vat, false),
            (BlockType::Sfc, false),
            (BlockType::Sfb, false),
        ];
        for (kind, expected) in cases {
            let block = Block {
                problems: Vec::new(),
                id: String::new(),
                kind,
                number: 1,
                language: Language::Stl,
                family: Vec::new(),
                name: Vec::new(),
                author: Vec::new(),
                version: Vec::new(),
                subblocks: Vec::new(),
            };
            assert_eq!(holds_code(&block), expected, "{kind}");
        }
    }

    fn subblock(kind: u32, stamp: u8, extra: Vec<u8>) -> Subblock {
        Subblock {
            attributes: 0,
            password: 0,

            kind: SubblockKind::from_code(kind),
            language: Language::Scl,
            code: Vec::new(),
            interface: Vec::new(),
            extra,
            lengths: [0; 3],
            local_data_length: 0,
            instance_access: None,
            timestamp1: vec![0, 0, 0, 0, 0, stamp],
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    /// Stored labels count only when the info subblock carries the code's
    /// stamp (synthetic bytes; the rule is from an oracle run of a real program).
    #[test]
    fn stored_labels_need_equal_stamps() {
        // 1 network of 4 bytes; one jump at word 0; one label "AB".
        let code_extra = vec![1, 0, 4, 0, 1, 0, 0, 0];
        let info_extra = vec![1, 0, 4, 0, 1, 0, b'A', b'B', 0, 0, 0];
        for (info_stamp, labels) in [(7, 1), (8, 0)] {
            let block = Block {
                problems: Vec::new(),
                id: String::new(),
                kind: BlockType::Fb,
                number: 1,
                language: Language::Scl,
                family: Vec::new(),
                name: Vec::new(),
                author: Vec::new(),
                version: Vec::new(),
                subblocks: vec![subblock(18, info_stamp, info_extra.clone())],
            };
            let code = subblock(14, 7, code_extra.clone());
            let table = network_table(&block, &code).unwrap();
            assert_eq!(table.labels.len(), labels, "info stamp {info_stamp}");
        }
    }
}
