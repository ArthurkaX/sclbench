//! The put-back DBs on a cycle no order compiles: copied from the start.

use super::*;

fn input(block: &str, file: &str, needs: &[&str]) -> Input {
    Input {
        block: block.to_owned(),
        file: Some(file.to_owned()),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
    }
}

fn set(blocks: &[&str]) -> BTreeSet<String> {
    blocks.iter().map(|b| (*b).to_owned()).collect()
}

/// DB15 is the instance DB of FB10. FC7 reads it, and FB10 leads back to FC7:
/// with the DB copied, nothing is on a cycle and FB10's FB20 comes first.
#[test]
fn a_put_back_db_on_a_cycle_stays_a_copy() {
    let program = ProgramView::of_blocks(blocks(), Names::default());
    // (FC7's file, put back, regenerated, the cycle told, what stays a copy)
    let own = ("DB15", "FB10");
    let round = ("FB20", "FC7");
    for (fc, put_back, regenerated, cycle, expected) in [
        ("fc7.awl", &["DB15"][..], &[][..], own, &["DB15"][..]),
        ("fc7.awl", &["DB15"], &[], round, &["DB15"]),
        // SCL needs the DB's declaration, unless the DB cannot compile at all
        ("fc7.scl", &["DB15"], &[], round, &[]),
        ("fc7.scl", &["DB15"], &[], own, &["DB15"]),
        // a DB that compiles for good, or of an FB compiled from its
        // generated source, keeps its source
        ("fc7.awl", &[], &[], own, &[]),
        ("fc7.awl", &["DB15"], &["FB10"], own, &[]),
    ] {
        let inputs = vec![
            input("FC7", fc, &["DB15"]),
            input("DB15", "db15.awl", &["FB10"]),
            input("FB10", "fb10.awl", &["FB20"]),
            input("FB20", "fb20.awl", &["FC7"]),
        ];
        let left = [Cycle {
            block: cycle.0.to_owned(),
            names: cycle.1.to_owned(),
        }];
        let mut built = Built {
            put_back: set(put_back),
            regenerated: set(regenerated),
            sources: 1,
            files: [("db15.awl".to_owned(), String::new())].into(),
            ..Built::default()
        };
        let stay = built.uncompilable_put_backs(&program, &inputs, &left);
        assert_eq!(
            stay,
            set(expected),
            "{fc} {put_back:?} {regenerated:?} {cycle:?}"
        );
        let mut tables = Tables {
            inputs,
            ..Tables::default()
        };
        built.stay_copies(&stay, &mut tables);
        if expected.is_empty() {
            assert_eq!((built.copied, built.sources, built.files.len()), (0, 1, 1));
            continue;
        }
        assert_eq!((built.copied, built.sources, built.files.len()), (1, 0, 0));
        assert!(tables.inputs[1].file.is_none() && built.put_back.is_empty());
        let (order, cycles) = super::super::order::compile_order(&tables.inputs);
        assert!(cycles.is_empty(), "{cycles:?}");
        let at = |block: &str| order.iter().position(|i| i.block == block);
        assert!(at("FB20") < at("FB10"));
    }
}

/// A put-back DB off the cycle keeps its source.
#[test]
fn a_put_back_db_beside_a_cycle_keeps_its_source() {
    let program = ProgramView::of_blocks(blocks(), Names::default());
    let inputs = [
        input("FC7", "fc7.awl", &["FB20", "DB15"]),
        input("FB20", "fb20.awl", &["FC7"]),
        input("DB15", "db15.awl", &["FB10"]),
        input("FB10", "fb10.awl", &[]),
    ];
    let left = [Cycle {
        block: "FB20".to_owned(),
        names: "FC7".to_owned(),
    }];
    let built = Built {
        put_back: set(&["DB15"]),
        ..Built::default()
    };
    let stay = built.uncompilable_put_backs(&program, &inputs, &left);
    assert!(stay.is_empty(), "{stay:?}");
}
