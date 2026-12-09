//! Does the lifter take a block? Asked where a name is proposed or listed
//! and the block is not lifted otherwise (`propose`, `names`, `status`):
//! one answer per block of a program, under the names a build gives it. A
//! build copies a block that does not lift, and a copy keeps its own names,
//! so a name the layer gives such a block is stored and decided like any
//! other and then left out of the sources.

use super::{
    find_block,
    interfaces::{declaration_texts, udt_texts_for_project},
    lift::lift_each,
    names::Names,
    program::Program,
    view::Language,
};
use crate::exit::Failure;
use sclbench_s7p::{Block, BlockType};
use std::{collections::BTreeMap, path::Path};

/// How many blocks a one-line summary of the names a build leaves out names
/// before `(first 5)`: a project of a few hundred blocks must not print a
/// line each, and `names --block` lists the rest.
pub const SHOWN: usize = 5;

/// `N names in M blocks are left out of a build (copied as they are: not SCL, or not lifted):
/// FB100, FB98 (first 5)`, the line `status` and `propose` both give instead
/// of one line per block.
pub fn left_out_summary(names: usize, blocks: &[String]) -> String {
    let first = blocks
        .iter()
        .take(SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let more = match blocks.len() > SHOWN {
        true => format!(" (first {SHOWN})"),
        false => String::new(),
    };
    format!(
        "{names} {} in {} {} left out of a build (copied as they are: not SCL, or not lifted): {first}{more}",
        match names {
            1 => "name",
            _ => "names",
        },
        blocks.len(),
        match blocks.len() {
            1 => "block",
            _ => "blocks",
        },
    )
}

/// A program's blocks and UDTs, read once: what the lifter needs of a block
/// it is asked about. Kept per program where many blocks are asked (a batch
/// of names), so the tables are parsed once.
pub type Loaded = (Vec<Block>, BTreeMap<u16, String>);

/// The blocks and UDTs of a program of the project at `path`.
pub fn load(path: &Path, program: Option<&str>) -> Result<Loaded, Failure> {
    let scope = super::variables::scope(path, program)?;
    let id = Some(scope.program.as_str());
    let blocks = super::blocks_in(&scope.project, id)?;
    let udts = udt_texts_for_project(&scope.project, id, None)?;
    Ok((blocks, udts))
}

/// The lifter's answers for the blocks of one program under one name layer.
pub struct Lifter<'a> {
    blocks: &'a [Block],
    udts: &'a BTreeMap<u16, String>,
    texts: BTreeMap<String, String>,
    names: &'a Names,
}

impl<'a> Lifter<'a> {
    /// The lifter for `blocks` as a build reads it: the declaration texts
    /// once, so each answer lifts with the callees' interfaces.
    pub fn of(blocks: &'a [Block], udts: &'a BTreeMap<u16, String>, names: &'a Names) -> Self {
        Self {
            blocks,
            udts,
            texts: declaration_texts(blocks, udts),
            names,
        }
    }

    /// Why a build writes no source for `block`, when it writes none:
    /// `FB61 does not lift: Eno at byte 4`. `None` for a block that lifts,
    /// for a DB or a UDT (their source carries the names), and for a block
    /// the program does not hold.
    pub fn left_out(&self, block: &str) -> Option<String> {
        find_block(self.blocks, block).and_then(|b| self.why(b))
    }

    /// The blocks of `wanted` a build writes no source for, with the reason,
    /// keyed by the block's name within the reason (`FB61 does not lift: ..`):
    /// the FCs and FBs are lifted once, in parallel, as a build lifts them.
    pub fn left_out_many(&self, wanted: &[String]) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut targets = Vec::new();
        for block in wanted {
            let Some(b) = find_block(self.blocks, block) else {
                continue;
            };
            match matches!(b.kind, BlockType::Fc | BlockType::Fb) {
                // lifted below, all of them at once, not once per answer
                true => targets.push(b),
                false => {
                    if let Some(why) = self.why(b) {
                        out.insert(format!("{}{}", b.kind, b.number), why);
                    }
                }
            }
        }
        if targets.is_empty() {
            return out;
        }
        let program = Program::new(self.blocks, self.udts, &self.texts, self.names);
        for (b, result) in targets.iter().zip(lift_each(&targets, &program)) {
            if let Err(refusal) = result {
                out.insert(format!("{}{}", b.kind, b.number), self.refused(b, &refusal));
            }
        }
        out
    }

    /// Why a block written in SCL the lifter refuses is copied: the lifter's
    /// own reason. A block not written in SCL is no SCL source at all, and
    /// the lifter's reason for it (the first instruction it does not take)
    /// would mislead: it is copied as it is, as the view's [`Status::Native`]
    /// says. [`Status::Native`]: super::view::Status::Native
    fn refused(&self, b: &Block, refusal: &super::lift::Refusal) -> String {
        let name = format!("{}{}", b.kind, b.number);
        match b.language {
            Language::Scl => format!("{name} does not lift: {}", refusal.explain()),
            _ => format!("{name} is not SCL (copied as it is)"),
        }
    }

    /// Why a build writes no source for `b`: none for a DB or a UDT (their
    /// source carries the names) and for a block that lifts.
    fn why(&self, b: &Block) -> Option<String> {
        let name = format!("{}{}", b.kind, b.number);
        match b.kind {
            BlockType::Db | BlockType::Udt => None,
            BlockType::Fc | BlockType::Fb => {
                let program = Program::new(self.blocks, self.udts, &self.texts, self.names);
                super::lift::lift_ast(b, &program)
                    .err()
                    .map(|refusal| self.refused(b, &refusal))
            }
            _ => Some(format!(
                "{name} is not a block the build writes from a source"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_s7p::Subblock;
    use sclbench_s7p::SubblockKind;

    fn block(kind: BlockType, number: u32, subblocks: Vec<Subblock>) -> Block {
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Stl,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks,
        }
    }

    /// The block written in `language` (`BLKLANG`).
    fn in_language(mut block: Block, language: u32) -> Block {
        block.language = Language::from_code(language);
        block
    }

    fn subblock(kind: u32) -> Subblock {
        Subblock {
            kind: SubblockKind::from_code(kind),
            instance_access: None,
            language: Language::Stl,
            code: Vec::new(),
            interface: Vec::new(),
            extra: Vec::new(),
            lengths: [0; 3],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    /// What a build writes from a source, one row per case: a DB (its source
    /// carries the names) and a block the program lacks give none; an OB one;
    /// an FC without code one from the lifter, in the lifter's words only
    /// when the block is SCL. A block not written in SCL is copied as it is,
    /// as the view's `Status::Native` says, and the lifter's reason for it
    /// (the first instruction it does not take) would mislead.
    #[test]
    fn only_a_block_the_build_writes_from_a_source_is_kept() {
        // 4 is SCL (`BLKLANG`), 1 STL: the oracle's unlink patch shows both
        let scl = 4;
        let stl = 1;
        let blocks = vec![
            block(BlockType::Db, 10, vec![subblock(10)]),
            block(BlockType::Ob, 1, vec![subblock(8)]),
            in_language(block(BlockType::Fc, 7, Vec::new()), scl),
            in_language(block(BlockType::Fb, 8, Vec::new()), stl),
            in_language(block(BlockType::Fc, 9, Vec::new()), 5),
        ];
        let udts = BTreeMap::new();
        let names = Names::default();
        let lifter = Lifter::of(&blocks, &udts, &names);
        let cases = [
            ("DB10", None),
            (
                "OB1",
                Some("OB1 is not a block the build writes from a source"),
            ),
            // SCL the lifter refuses: its own reason, which a reader acts on
            ("FC7", Some("FC7 does not lift: block has no code subblock")),
            // STL, LAD, FBD and the DB editor's language: no SCL source
            ("FB8", Some("FB8 is not SCL (copied as it is)")),
            ("FC9", Some("FC9 is not SCL (copied as it is)")),
            // a block the program does not hold is no answer of this function
            ("FC99", None),
        ];
        for (block, want) in cases {
            assert_eq!(lifter.left_out(block).as_deref(), want, "{block}");
        }
        let wanted = [
            "DB10".to_owned(),
            "OB1".to_owned(),
            "FC7".to_owned(),
            "FB8".to_owned(),
        ];
        let many = lifter.left_out_many(&wanted);
        assert_eq!(many.len(), 3, "{many:?}");
        assert!(many.contains_key("OB1"));
        assert_eq!(many["FC7"], "FC7 does not lift: block has no code subblock");
        assert_eq!(many["FB8"], "FB8 is not SCL (copied as it is)");
    }
}
