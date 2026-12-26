//! Bounds and fail-closed guards.
//!
//! Indexed and array bounds checks, folded elements, and the blocks refused when
//! a check or conversion cannot be named.

use super::super::super::*;

/// The end's lone `SAVE` copies the flag a bounds check of the last
/// statement stored (oracle lift502 FB11632).
#[test]
fn bounds_check_before_the_end_saves_its_flag() {
    let blocks = Blocks {
        fcs: probes::BOUNDS_END,
        fbs: probes::BOUNDS_END,
        dbs: probes::BOUNDS_END_DBS,
        ..Blocks::default()
    };
    check_with(probes::BOUNDS_END, &blocks);
}

#[test]
fn a_logic_copy_stored_as_its_bits_is_refused() {
    for case in probes::FOLDED_LOGIC_FCS
        .iter()
        .chain(probes::FOLDED_LOGIC_FBS)
    {
        let error = lift_with(case, case.code, &Blocks::default()).unwrap_err();
        assert_eq!(
            error.reason,
            Reason::FlagCopyAfterBitsStore,
            "{}",
            case.number
        );
    }
}

/// An element whose value the compiler folded away keeps its bounds check
/// but no `LAR1`: the 0 stored after it is `av[ki] * 0 + 0` of the one
/// array with the check's bounds, `arv[ixi] * 0` where an array of the
/// instance gets its address after the store, also where a WHILE's body
/// stores the pointer in a cell nothing reads before the loop's `JU`; the
/// code without the checks lifts as the constant (oracle lift653, lift680,
/// lift808 FB25127, pr1123l, pr1123p, pr1123s).
#[test]
fn a_checked_index_of_a_folded_element_names_its_array() {
    check_with(probes::DEAD_CHECKED_INDEX, &Blocks::default());
    check_with(probes::DEAD_CHECKED_INDEX_FOLDED, &Blocks::default());
}

/// Fail-closed: a bounds check taken out whose index reaches no element of
/// the lifted text refuses the block (`checks::every_check_indexed`), whatever
/// rule let the index go. Without their `FlagHint::FoldedElement` the folded
/// elements above lose the element and keep the check: the constant alone,
/// `count_out := 0` for lift808 FB25127, is what a dead index taken for a
/// used one lifted to before that rule read the WHILE's `JU`. Each such row
/// is refused at its check; the rows with no folded element, without the
/// option (pr1123l FC23404) or with an element read (FC23405), lift as they do.
#[test]
fn a_checked_index_without_an_element_is_refused() {
    use crate::checks::FlagHint;
    for case in probes::DEAD_CHECKED_INDEX_FOLDED {
        let mut checked = Vec::new();
        let mut folded = false;
        let lifted = lift_changed(case, |stripped| {
            let before = stripped.hints.len();
            stripped
                .hints
                .retain(|_, hint| !matches!(hint, FlagHint::FoldedElement(_)));
            folded = stripped.hints.len() < before;
            checked = stripped.checked.clone();
        });
        // the rows without a folded element lift as they do, checked or not
        if !folded {
            assert_eq!(
                lifted.as_deref().ok(),
                Some(case.source),
                "block {}",
                case.number
            );
            continue;
        }
        let error = lifted
            .map(|text| panic!("block {} lifted without its element:\n{text}", case.number))
            .unwrap_err();
        assert_eq!(error.reason, Reason::LostElement, "block {}", case.number);
        assert_eq!(
            error.offset,
            checked.first().map(|check| check.offset),
            "block {}",
            case.number
        );
    }
}

/// A block compiled against an older declaration of an array checks the
/// bounds of then, which no dimension declares now: its source compiled now
/// checks other bounds, other code, so it is refused and copied (a real
/// upload's FC checked `Bytes_Count` up to 30 against `ARRAY[1..20]`). The
/// code of `oxi := arv[ixi]` (pr1123l FC23405) with the check's upper bound
/// made 5 against `ARRAY[1..4]`.
#[test]
fn a_check_of_bounds_no_declaration_has_refuses_the_block() {
    let case = probes::DEAD_CHECKED_INDEX_FOLDED
        .iter()
        .find(|case| case.number == 23405)
        .expect("the row of an element read");
    let stale = case
        .code
        .replace("38 03 00 00 00 04 39 c0", "38 03 00 00 00 05 39 c0");
    assert_ne!(stale, case.code);
    let error = lift_with(case, &stale, &Blocks::default()).unwrap_err();
    assert_eq!(error.reason, Reason::StaleBounds { lower: 1, upper: 5 });
}

#[test]
fn checks_in_a_dead_branch() {
    check_with(probes::DEAD_BRANCH_CHECKS, &Blocks::default());
}

/// fz1121s1151: a branch SCL folds to FALSE right after a RETURN's `BEU`
/// has its subscripts checked from the /FC 0 the `BEU` leaves (the pairwise
/// fuzzer, seed 1190's FC21571).
#[test]
fn checks_in_a_dead_branch_after_return() {
    let blocks = Blocks {
        fbs: probes::RETURNED_DEAD_CHECK_FB_CALLEES,
        dbs: probes::RETURNED_DEAD_CHECK_DBS,
        ..Blocks::default()
    };
    check_with(probes::RETURNED_DEAD_CHECKS, &blocks);
}

#[test]
fn bound_saves_after_a_stored_check() {
    check_with(probes::STORED_BOUND_SAVES, &Blocks::default());
}

/// The same dead checked index inside a branch: seed 83's FB20085 stores
/// the folded product and sets the index aside in `LD 32` with no `LAR1`
/// (`outin11 := arrv[kidx] * (outin11 MOD 1)`), as `arv[ixi] * 0` does
/// inside an IF (oracle pr1123p FC23635): it lifts as `arrv[kidx] * 0 + 0`.
/// Seed 39's FB20030 (`0 MOD arrv[..]`) stays refused.
#[test]
fn a_folded_element_inside_a_branch_names_its_array() {
    let blocks = Blocks {
        fcs: probes::DEAD_ELEMENT_INDEX_CALLEES,
        fbs: probes::DEAD_ELEMENT_INDEX_FBS,
        dbs: probes::DEAD_ELEMENT_INDEX_DBS,
        ..Blocks::default()
    };
    check_with(probes::DEAD_ELEMENT_INDEX, &blocks);
    check_with(probes::DEAD_ELEMENT_INDEX_FOLDED, &blocks);
    for case in probes::DEAD_ELEMENT_INDEX_REFUSED {
        let error = lift_with(case, case.code, &blocks).unwrap_err();
        assert_eq!(error.reason, Reason::ArrayIndex, "FB{}", case.number);
    }
}

/// The length byte of a STRING read through an AT view is no `LEN` call:
/// without the views of the retry it is refused as StringLength, not as
/// STRING bytes in general (oracle ltxt1204; mega11 FC201).
#[test]
fn string_length_byte_is_refused_as_such() {
    for case in probes::STRING_LENGTH_BYTE {
        let error = lift_changed(case, |_| {}).expect_err("length byte");
        assert_eq!(error.reason, Reason::StringLength, "FC{}", case.number);
    }
}
