use super::super::*;

/// The flag copy `CLR; A flag; SAVE` a jump reads is the source's ENO, not
/// the constant TRUE (oracle lblk1204f FC37312-FC37318, source_gate same;
/// mega11 FC225).
#[test]
fn an_eno_read_after_a_function_is_the_flag_copy() {
    check(probes::ENO_READ);
}

/// Without Scl_SetOKFlag the optimizer drops ENO's `A BR` where the RLO is
/// the prologue's, so `NOT; JCN` there is `IF NOT ENO`; the lifter held it as
/// constant TRUE and wrote `IF NOT TRUE` (oracle lblk1204h FC37528-FC37552).
#[test]
fn an_eno_left_in_the_rlo_after_a_store_is_eno() {
    check(probes::ENO_LEFTOVER);
}

/// The same RLO read by a jump after arithmetic, by a `NOT` before a jump
/// and through a temp bit, `done := ENO AND b` (oracle lq18a FC44004,
/// FC44005, FC44007, FC44009).
#[test]
fn the_prologue_rlo_read_after_arithmetic_or_not_is_eno() {
    check(probes::ENO_ENTRY_RLO);
}

/// Without Scl_SetOKFlag a `JCN` right after a standard function's `T` tests
/// the RLO the prologue left: the source's `IF ENO` (oracle lblk1204h
/// FC37527, every third block to FC37548 but FC37539).
#[test]
fn a_jump_on_the_rlo_a_function_left_is_if_eno() {
    check(probes::ENO_LEFTOVER_JUMP);
}

/// `T; SAVE; JCN` after ABS or a shift under Scl_SetOKFlag is `IF ENO`, and
/// the SAVE shows the option (oracle lblk1204f FC37315, FC37319).
#[test]
fn a_saved_jump_after_abs_or_a_shift_is_if_eno() {
    check(probes::ENO_SAVED_SHIFT);
}

/// `done := ENO` under Scl_SetOKFlag ends with the flag's copy as BR (oracle
/// lblk1204f FC37323).
#[test]
fn done_is_eno_under_the_ok_flag() {
    check(probes::ENO_DONE_FLAG);
}

/// A jump on the prologue's RLO after a plain `L; T` without the option is
/// `IF ENO` (oracle lblk1204h FC37539, FC37551).
#[test]
fn a_jump_after_a_plain_store_is_if_eno() {
    check(probes::ENO_AFTER_LOAD);
}

/// A DINT stored from a DATE difference, `outdi9 :=
/// TIME_TO_DINT(DINT_TO_DATE(..) - DINT_TO_DATE(..))`, takes the copy of the
/// OK flag after its store as TIME_TO_DINT's, so the constant the next
/// statement starts with folds nothing (oracle fz1126s1641 FC20716 and
/// FC21511; before, the store's value type was unknown and they refused as
/// SharedCopy).
#[test]
fn a_dint_stored_from_a_date_difference_owns_the_copy_after_it() {
    let blocks = Blocks {
        fcs: probes::CHECKED_CODELESS_FUZZ_CALLEES,
        fbs: probes::CHECKED_CODELESS_FUZZ_FBS,
        dbs: probes::CHECKED_CODELESS_FUZZ_DBS,
        ..Blocks::default()
    };
    for case in probes::DATE_SUB_STORE {
        let lifted = lift_with(case, case.code, &blocks).expect("lifts");
        assert!(
            lifted.contains("TIME_TO_DINT(DINT_TO_DATE("),
            "FC{}: {lifted}",
            case.number
        );
    }
}

/// A BYTE stored from `CHAR_TO_BYTE(INT_TO_CHAR(i))`: the mask before the store
/// is the recast's and the copy after the store belongs to the outer
/// conversion (oracle lshc1204 FC39604, FC39610; before, SharedCopy).
#[test]
fn a_byte_stored_from_a_char_conversion_owns_the_copy_after_it() {
    let blocks = Blocks {
        fcs: probes::CHECKED_CODELESS_FUZZ_CALLEES,
        fbs: probes::CHECKED_CODELESS_FUZZ_FBS,
        dbs: probes::CHECKED_CODELESS_FUZZ_DBS,
        ..Blocks::default()
    };
    for case in probes::CHAR_BYTE_STORE {
        let lifted = lift_with(case, case.code, &blocks).expect("lifts");
        // The DB's member is untyped here: only the refusal is pinned for those.
        assert!(
            case.number == 21534
                || lifted.contains("DB39600")
                || lifted.contains("CHAR_TO_BYTE(INT_TO_CHAR(i))"),
            "FC{}: {lifted}",
            case.number
        );
    }
}

/// Two numbers compared for equality that unoptimized code staged in local
/// words, with no copy of the OK flag to name the conversions, lift as the
/// bit strings each went through, in either operand order (oracle lnar1204
/// FC39520-FC39529, FC39552-FC39561).
#[test]
fn staged_numbers_compared_for_equality_are_bit_strings() {
    check(probes::STAGED_BIT_PAIR);
}

/// A DINT narrowed to a word and taken back into a double word without code
/// is DATE_TO_DINT of DINT_TO_DATE (oracle fz1125s1601 FC20748).
#[test]
fn a_word_taken_back_into_a_double_word_is_a_date() {
    let blocks = Blocks {
        fcs: probes::STAGED_DATE_ROUND_TRIP_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::STAGED_DATE_ROUND_TRIP, &blocks);
}

/// A staged conversion's copy of the OK flag stays its own when the stage is
/// a negation, when the right operand's code sits between the store and the
/// reload, and when the statement ends in a comparison (oracle fz1125s1601
/// FB21068, FC21310, FC20295; fz1126s1641 FB20901; fz1126s1681 FC21473).
#[test]
fn staged_time_operands_lift_with_their_conversions() {
    let blocks = Blocks {
        fcs: probes::STAGED_TIME_OPERANDS_CALLEES,
        fbs: probes::STAGED_TIME_OPERANDS_FBS,
        dbs: probes::STAGED_TIME_OPERANDS_DBS,
        ..Blocks::default()
    };
    check_with(probes::STAGED_TIME_OPERANDS, &blocks);
}
