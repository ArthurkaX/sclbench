//! The names the layer gives to what an instance DB or a global DB shows
//! first: the renamed top-level variables of the FBs and the members of the
//! global DBs, read from the blocks' interfaces and declaration texts.

use super::super::super::core::{
    interfaces::{block_interface, declaration_texts},
    naming::{InstanceNames, NONE, Names, RootName, plain_path},
    subblocks::code_subblock,
};
use super::super::db_source;
use sclbench_mc7::Interface;
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeMap;

/// The interface stamp of every FB of the project, by number.
pub(in crate::project) fn fb_stamps(blocks: &[Block]) -> sclbench_mc7::InstanceStamps {
    let mut stamps = sclbench_mc7::InstanceStamps::default();
    for fb in blocks.iter().filter(|b| b.kind == BlockType::Fb) {
        if let (Ok(number), Some(code)) = (u16::try_from(fb.number), code_subblock(fb))
            && let Some(stamp) = sclbench_mc7::InterfaceStamp::from_bytes(&code.timestamp2)
        {
            stamps.insert(number, stamp.order_key());
        }
    }
    stamps
}

impl InstanceNames {
    /// No renamed variables, only the stamps of the project's FBs.
    pub fn with_stamps(blocks: &[Block]) -> Self {
        Self {
            stamps: Some(fb_stamps(blocks)),
            ..Self::default()
        }
    }

    pub fn of(names: &Names, blocks: &[Block], udts: &BTreeMap<u16, String>) -> Self {
        let mut fbs = BTreeMap::new();
        for fb in blocks.iter().filter(|b| b.kind == BlockType::Fb) {
            let (Ok(number), Some(renamed)) = (
                u16::try_from(fb.number),
                names.blocks.get(&format!("FB{}", fb.number)),
            ) else {
                continue;
            };
            let Some(code) = code_subblock(fb) else {
                continue;
            };
            let positional = Interface::from_ssbpart(&code.interface);
            let declared = block_interface(fb, code, udts, &NONE);
            fbs.insert(number, renamed_paths(&positional, &declared, renamed));
            continue;
        }
        let named_db = |b: &&Block| {
            b.kind == BlockType::Db && names.blocks.contains_key(&format!("DB{}", b.number))
        };
        let texts = match blocks.iter().any(|b| named_db(&b)) {
            true => declaration_texts(blocks, udts),
            false => BTreeMap::new(),
        };
        let dbs = blocks
            .iter()
            .filter(named_db)
            .filter_map(|db| Some((db.number, global_db_roots(names, db, &texts)?)))
            .collect();
        InstanceNames {
            fbs,
            dbs,
            stamps: Some(fb_stamps(blocks)),
        }
    }
}

/// The members of global DB `db` the layer names; none for an instance
/// DB or a DB without names.
pub fn global_db_roots(
    names: &Names,
    db: &Block,
    texts: &BTreeMap<String, String>,
) -> Option<Vec<RootName>> {
    let renamed = names.blocks.get(&format!("DB{}", db.number))?;
    let code = code_subblock(db)?;
    if !sclbench_mc7::db_origin(&code.interface)?.is_global() {
        return None;
    }
    Some(renamed_roots(
        renamed,
        &db_source::db_variables(db, code, texts),
    ))
}

/// The variables of global DB `db` the layer names.
pub fn db_roots(names: &Names, db: u16, variables: &[db_source::DbVariable]) -> Vec<RootName> {
    match names.blocks.get(&format!("DB{db}")) {
        Some(renamed) => renamed_roots(renamed, variables),
        None => Vec::new(),
    }
}

fn renamed_roots(
    renamed: &BTreeMap<String, String>,
    variables: &[db_source::DbVariable],
) -> Vec<RootName> {
    let roots = variables.iter().filter_map(|v| {
        Some(RootName {
            name: renamed.get(&v.positional)?.clone(),
            positional: v.positional.clone(),
            declared: v.declared.clone(),
        })
    });
    roots.collect()
}

/// The variables of an FB the layer names, members by their path without
/// indices (`STAT2.STAT17`), under both names an instance DB may show.
fn renamed_paths(
    positional: &Interface,
    declared: &Interface,
    renamed: &BTreeMap<String, String>,
) -> Vec<RootName> {
    let roots = positional
        .declarations()
        .iter()
        .zip(declared.declarations());
    let mut paths = roots
        .clone()
        .filter_map(|(p, d)| {
            Some(RootName {
                positional: p.name.clone(),
                declared: d.name.clone(),
                name: renamed.get(&p.name)?.clone(),
            })
        })
        .collect::<Vec<_>>();
    let declared_members = declared.struct_members();
    for m in positional.struct_members() {
        let key = plain_path(&m.path);
        let Some(name) = renamed.get(&key) else {
            continue;
        };
        if paths.iter().any(|r| r.positional == key) {
            continue;
        }
        // the same member under the declared root of the same place
        let root = roots.clone().find(|(p, _)| p.name == m.root);
        let declared = root
            .and_then(|(_, d)| {
                declared_members
                    .iter()
                    .find(|o| o.root == d.name && o.position == m.position)
            })
            .map_or_else(|| key.clone(), |o| plain_path(&o.path));
        paths.push(RootName {
            positional: key,
            declared,
            name: name.clone(),
        });
    }
    paths
}
