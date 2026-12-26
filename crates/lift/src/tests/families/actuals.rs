//! Families of call actuals: what a call's parameter block says about the
//! variable the source passes.

use super::super::*;

/// An ARRAY OF STRUCT in a global DB passed for ANY: the whole array and
/// an element are BYTE times their bytes, a dimension with one index takes
/// the element's size from the declared shape, and where an element, its
/// first member or the enclosing STRUCT are the same bytes the outermost
/// is named (oracle lift535: FC13083-FC13088, recompiled as liftgate5279;
/// found on a corpus block).
#[test]
fn any_rows_of_a_global_db() {
    let blocks = Blocks {
        fcs: probes::ANY_DB_ROWS_CALLEES,
        dbs: probes::ANY_DB_ROWS_DBS,
        ..Blocks::default()
    };
    check_with(probes::ANY_DB_ROWS_CALLEES, &Blocks::default());
    check_with(probes::ANY_DB_ROWS, &blocks);
}

/// An FC's composite inputs are computed first in the source's order, the
/// plain ones copied after them in the order of the formals; a conversion
/// without code makes a variable composite (oracle lift607
/// FB13827-FB13835, lift608 FB13838-FB13845).
#[test]
fn inputs_keep_their_order_of_evaluation() {
    let blocks = Blocks {
        fcs: probes::EVALUATION_ORDERS_CALLEES,
        dbs: probes::EVALUATION_ORDERS_DBS,
        ..Blocks::default()
    };
    let callees = Blocks {
        dbs: probes::EVALUATION_ORDERS_DBS,
        ..Blocks::default()
    };
    check_with(probes::EVALUATION_ORDERS_CALLEES, &callees);
    check_with(probes::EVALUATION_ORDERS, &blocks);
}

#[test]
fn narrowings_keep_the_whole_value() {
    check_with(probes::NARROWED_REUSES, &Blocks::default());
}

#[test]
fn restaged_conversions_stay() {
    check_with(probes::RESTAGED_CONVERSIONS, &Blocks::default());
}

/// A global DB's members named from its declaration text where the code
/// reaches them by address: `DB20000.gword`, not the `DB20000.DW[12]` a
/// decode without the DB's members falls back to. The project path has the
/// DBs; a family that names none lifted the positional paths, which is not
/// the text `project lift` gives (fz1121s919 FC20042, found by cf1's report).
#[test]
fn a_global_dbs_members_keep_their_declared_names() {
    let blocks = Blocks {
        dbs: probes::DB_DECLARED_NAMES_DBS,
        ..Blocks::default()
    };
    // Both inputs the project path has: the DBs' members and the jump labels
    // (FC20042's chain is an ELSIF only with the labels, structure::branch).
    for case in probes::DB_DECLARED_NAMES {
        let labels = probes::DB_DECLARED_NAMES_LABELS
            .iter()
            .find(|(number, _)| *number == case.number)
            .map_or(&[][..], |(_, labels)| *labels);
        match lift_labeled_with(case, case.code, labels, &blocks) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}
