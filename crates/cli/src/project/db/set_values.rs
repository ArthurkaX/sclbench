//! The values of a DB that differ from what its declarations start it with
//! ([`sclbench_mc7::db_declared_start`]): what the DB editor or the
//! running program put there, which says what a member holds where its
//! name does not.

use super::super::core::{naming::InstanceNames, subblocks::code_subblock};
use super::db_source;
use sclbench_mc7::DbOrigin;
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeMap;

/// A value set apart from the declarations.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SetValue {
    /// The positional path (`STAT3`, `STAT2[1, 2]`): how the layer keys it.
    pub path: String,
    /// The path as the DB source shows it, under the layer's names.
    pub shown: String,
    pub value: String,
}

/// The DB's values set apart from its declarations, in DB order.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct SetValues {
    pub values: Vec<SetValue>,
    /// Whether the declarations' initial values were read; when not, the
    /// values were compared with their types' defaults only.
    pub initial_known: bool,
}

/// The values of DB `db` that differ from its declarations' start, the
/// FB of an instance DB found in `blocks`; none for a block without an
/// image. `instances` rename the paths as in [`db_source::named_values`].
pub fn set_values(
    db: &Block,
    blocks: &[Block],
    texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
) -> Option<SetValues> {
    let code = code_subblock(db)?;
    let fb_record = match sclbench_mc7::db_origin(&code.interface) {
        Some(DbOrigin::Fb(fb)) => blocks
            .iter()
            .find(|b| b.kind == BlockType::Fb && b.number == u32::from(fb))
            .and_then(code_subblock)
            .map(|fb| fb.interface.as_slice()),
        _ => None,
    };
    let start = sclbench_mc7::db_declared_start(&code.interface, code.code.len(), fb_record);
    let positional = sclbench_mc7::db_contents(&code.interface, &code.code).values;
    let shown = db_source::named_values(db, code, texts, instances);
    if positional.len() != start.literals.len() || positional.len() != shown.len() {
        return None;
    }
    let values = positional
        .into_iter()
        .zip(shown)
        .zip(start.literals)
        .filter_map(|((value, shown), start)| {
            let literal = value.literal?;
            (Some(&literal) != start.as_ref()).then_some(SetValue {
                path: value.path,
                shown: shown.path,
                value: literal,
            })
        })
        .collect();
    Some(SetValues {
        values,
        initial_known: start.initial_known,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_s7p::Subblock;
    use sclbench_s7p::{Language, SubblockKind};

    fn block(kind: BlockType, number: u32, sub: u32, interface: Vec<u8>, code: Vec<u8>) -> Block {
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
            subblocks: vec![Subblock {
                attributes: 0,

                password: 0,
                kind: SubblockKind::from_code(sub),
                instance_access: None,
                language: Language::Other(0),
                lengths: [code.len(), interface.len(), 0],
                local_data_length: 0,
                code,
                interface,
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

    /// FB10 (the record of oracle lift16 FB 1762): IN a INT := -1, d DINT
    /// := 2; OUT q DINT, m BOOL; VAR c INT := 32767, r REAL := 3.25, b BOOL
    /// := TRUE. Its instance DB15 holds a = 4 and b = FALSE, the rest as
    /// declared: only those two are set apart, under their positional
    /// paths, as a DB without a declaration text shows them (an instance DB
    /// numbers every member on: `b` is STAT6).
    #[test]
    fn an_instance_db_shows_the_values_its_fb_does_not_start_with() {
        let list = [
            0x05, 0x09, 0x07, 0x09, 0x07, 0x02, 0x01, 0x02, 0x05, 0x0c, 0x08, 0x0c, 0x01, 0x0c,
        ];
        let values = [
            0xff, 0xff, 0x02, 0, 0, 0, 0xff, 0x7f, 0, 0, 0x50, 0x40, 0x01,
        ];
        let fb_record = [&[0x01, 0, 0, 0x0e, 0, 0x0d, 0][..], &list, &values].concat();
        let db_record = [&[0x0a, 10, 0, 0x0e, 0, 0, 0][..], &list].concat();
        let image = vec![
            0, 4, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0x7f, 0xff, 0x40, 0x50, 0, 0, 0, 0,
        ];
        let blocks = [
            block(BlockType::Fb, 10, 14, fb_record, Vec::new()),
            block(BlockType::Db, 15, 10, db_record, image),
        ];
        let set = set_values(
            &blocks[1],
            &blocks,
            &BTreeMap::new(),
            &InstanceNames::default(),
        )
        .expect("DB15");
        assert!(set.initial_known);
        let shown: Vec<(&str, &str, &str)> = set
            .values
            .iter()
            .map(|v| (v.path.as_str(), v.shown.as_str(), v.value.as_str()))
            .collect();
        assert_eq!(shown, [("IN0", "IN0", "4"), ("STAT6", "STAT6", "FALSE")]);
    }
}
