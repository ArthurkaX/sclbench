//! The UDTs a build has to write for the global DBs declared from one
//! (`0c lo hi`, [`sclbench_mc7::DbOrigin::Udt`]) when the folder lacks them: an
//! upload holds no UDT blocks. The UDT is reconstructed from the DB's own
//! layout, under the layer's names of the first DB that names it, so STEP 7
//! rebuilds the DB with the same header, layout and values from
//! `DATA_BLOCK DBn / UDT m / BEGIN ...`. The UDT carries no initial values:
//! the DB's own are in its BEGIN section.

use super::super::core::{
    naming::{InstanceNames, Names},
    subblocks::code_subblock,
};
use super::db_source::layout_lines;
use sclbench_mc7::DbOrigin;
use sclbench_s7p::{Block, BlockType};
use std::collections::{BTreeMap, BTreeSet};

/// What the build adds for the UDT-declared DBs of a program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UdtLayouts {
    /// The source of each missing UDT, by number.
    pub sources: BTreeMap<u16, String>,
    /// DBs whose layout differs from the first DB of the same UDT number:
    /// written with a STRUCT declaration of their own instead, by DB name,
    /// with the UDT number and the lines.
    pub fallback: BTreeMap<String, (u16, Vec<String>)>,
}

pub fn of(blocks: &[Block], names: &Names, udts: &BTreeMap<u16, String>) -> UdtLayouts {
    let held: BTreeSet<u32> = (blocks.iter())
        .filter(|b| b.kind == BlockType::Udt)
        .map(|b| b.number)
        .collect();
    let instances = InstanceNames::of(names, blocks, udts);
    let mut out = UdtLayouts::default();
    let mut first: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    let mut dbs: Vec<&Block> = blocks.iter().filter(|b| b.kind == BlockType::Db).collect();
    dbs.sort_by_key(|b| b.number);
    for db in dbs {
        let Some(code) = code_subblock(db) else {
            continue;
        };
        let Some(DbOrigin::Udt(udt)) = sclbench_mc7::db_origin(&code.interface) else {
            continue;
        };
        if held.contains(&u32::from(udt)) {
            continue;
        }
        let roots = instances.of_db(db.number, &code.interface);
        let Some(lines) = layout_lines(&code.interface, roots) else {
            continue;
        };
        // the layout as the DB itself declares it, whatever the names
        let key = sclbench_mc7::db_struct_declaration(&code.interface).unwrap_or_default();
        let key: Vec<String> = key.lines().map(str::to_owned).collect();
        match first.get(&udt) {
            None => {
                out.sources.insert(udt, source(udt, &lines));
                first.insert(udt, key);
            }
            Some(known) if *known == key => {}
            Some(_) => {
                out.fallback
                    .insert(format!("DB{}", db.number), (udt, lines));
            }
        }
    }
    out
}

fn source(udt: u16, lines: &[String]) -> String {
    let mut all = vec![format!("TYPE UDT {udt}"), "VERSION : 0.0".to_owned()];
    all.push(String::new());
    all.extend(lines.iter().cloned());
    all.push("END_TYPE".to_owned());
    all.join("\n")
}

#[cfg(test)]
mod tests {
    use super::source;

    #[test]
    fn udt_source_layout() {
        let lines = vec![
            "  STRUCT \t".to_owned(),
            "   n : INT;\t".to_owned(),
            "  END_STRUCT ;\t".to_owned(),
        ];
        assert_eq!(
            source(41, &lines),
            "TYPE UDT 41\nVERSION : 0.0\n\n  STRUCT \t\n   n : INT;\t\n  END_STRUCT ;\t\nEND_TYPE"
        );
    }
}
