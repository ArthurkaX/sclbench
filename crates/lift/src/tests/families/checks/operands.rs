//! Operands, order and control flow.
//!
//! Held operands and constants, evaluation order, spills, comparisons,
//! branches, loops and returns.

use super::super::super::*;

#[test]
fn unoptimized_code_keeps_its_option() {
    check(probes::UNOPTIMIZED_FCS);
}

#[test]
fn unoptimized_code_loads_operands_in_source_order() {
    check(probes::UNOPTIMIZED_ORDER_FCS);
}

/// Without `Scl_OptimizeObjectCode` a CASE range's two tests are kept in
/// bits (oracle lift499 FC11550, lift496 FB11474).
#[test]
fn unoptimized_case_ranges_lift() {
    let blocks = Blocks {
        fcs: probes::CASE_RANGE_BITS,
        fbs: probes::CASE_RANGE_BITS,
        dbs: probes::CASE_RANGE_BITS_DBS,
        ..Blocks::default()
    };
    check_with(probes::CASE_RANGE_BITS, &blocks);
}

/// Without `Scl_OptimizeObjectCode` both operands of AND and OR are
/// spilled to bits; the one computed first is the left (oracle lift504
/// FB11720).
#[test]
fn unoptimized_spilled_operands_keep_their_order() {
    let blocks = Blocks {
        fcs: probes::SPILLED_ORDER,
        fbs: probes::SPILLED_ORDER,
        dbs: probes::SPILLED_ORDER_DBS,
        ..Blocks::default()
    };
    check_with(probes::SPILLED_ORDER, &blocks);
}

/// Without `Scl_OptimizeObjectCode` a composite operand is spilled first
/// and the operands are then checked in the source's order, `b & (c & d)`
/// `A #c; A #d; = L 30.2; A #b; A L 30.2` (oracle lift496 FC11491).
#[test]
fn unoptimized_operands_keep_the_source_order() {
    let blocks = Blocks {
        fcs: probes::SOURCE_ORDER,
        dbs: probes::SOURCE_ORDER_DBS,
        ..Blocks::default()
    };
    check_with(probes::SOURCE_ORDER, &blocks);
}

/// A THEN ending in a nested IF whose THEN only jumps where the outer
/// JCN goes has that jump as the nested IF's CONTINUE, `JCN c; JU c; c:`,
/// not an empty ELSE (oracle lift507 FB11810).
#[test]
fn nested_continue_is_no_empty_else() {
    let blocks = Blocks {
        fcs: probes::NESTED_CONTINUE,
        fbs: probes::NESTED_CONTINUE,
        dbs: probes::NESTED_CONTINUE_DBS,
        ..Blocks::default()
    };
    check_with(&probes::NESTED_CONTINUE[1..], &blocks);
}

/// The dead `JU` of `IF FALSE THEN RETURN` in a nested ELSE goes to a
/// block a branch inside the outer THEN goes to: it is nested, not the
/// outer IF's folded ELSIF (oracle lift508 FB11824, whose other folded
/// constants SCL keeps no trace of).
#[test]
fn nested_folded_return_is_no_outer_elsif() {
    let blocks = Blocks {
        fcs: probes::NESTED_FOLDED_RETURN,
        fbs: probes::NESTED_FOLDED_RETURN,
        dbs: probes::NESTED_FOLDED_RETURN_DBS,
        ..Blocks::default()
    };
    let case = &probes::NESTED_FOLDED_RETURN[1];
    let text = lift_with(case, case.code, &blocks).expect("FB11824 lifts");
    assert!(text.contains(
        "      ELSE\n        IF FALSE THEN\n          RETURN;\n        END_IF;\n      END_IF;"
    ));
}

/// A RETURN in an IF ends the statement before its jump's landing, so the
/// copy of the flag after the landing is the next statement's fold,
/// optimized or not (oracle lift574 FC13359-FC13368).
#[test]
fn a_return_before_a_landing_ends_the_statement() {
    check_with(probes::RETURN_LANDING_FOLDS, &Blocks::default());
}

#[test]
fn an_accumulator_reused_after_a_store_is_one_operand() {
    check_with(
        probes::REUSED_ACCU_FCS
            .iter()
            .chain(probes::REUSED_ACCU_FBS),
        &Blocks::default(),
    );
}

/// A DINT stored as an INT stays whole in ACCU1 for a DWORD's word logic
/// (oracle lift694; the pairwise fuzzer, seed 191's FB20332).
#[test]
fn a_held_dint_is_whole_for_word_logic() {
    check_with(probes::HELD_WHOLE_LOGIC, &Blocks::default());
}

/// In an FB the save of AR2 before an FC call may come before the operand
/// left of the call is staged, of any width (oracle lift646 and
/// the FC1451 they call; the pairwise fuzzer found it, seed 28's FB20046
/// and seed 27's FB20056).
#[test]
fn an_operand_spilled_past_the_ar2_save_is_the_calls() {
    let blocks = Blocks {
        fcs: probes::SPILLED_CALL_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::SPILLED_CALL_CALLEES, &Blocks::default());
    check_with(probes::SPILLED_CALL_OPERANDS, &blocks);
}

/// A BOOL variable holding a constant is an operand of logic by its name
/// (oracle lift644; the pairwise fuzzer found it, seed 27's FC20020).
#[test]
fn a_held_constant_is_a_logic_operand_by_name() {
    check_with(probes::HELD_LOGIC_OPERANDS, &Blocks::default());
}

/// A variable holding a constant is a shift's, NOT's, ABS's, SQRT's and
/// the minus's operand by its name (oracle lift652; the pairwise fuzzer
/// found it, seed 31's FB20045).
#[test]
fn a_held_constant_is_a_function_operand_by_name() {
    check_with(probes::HELD_FUNCTION_OPERANDS, &Blocks::default());
}

/// A FOR's constant step ACCU holds from the body's last statement, stored,
/// compared with or brought back by `TAK`: the increment loads the counter
/// alone, `L #i; +I` (the pairwise fuzzer, seeds 95, 519, 503, 1071; seed
/// 2's FB20027 stores it through a conversion of a folded DINT).
#[test]
fn a_for_step_kept_in_accu() {
    let blocks = Blocks {
        fcs: probes::KEPT_FOR_STEP_CALLEES,
        fbs: probes::KEPT_FOR_STEP_FB_CALLEES,
        dbs: probes::KEPT_FOR_STEP_DBS,
        ..Blocks::default()
    };
    check_with(probes::KEPT_FOR_STEPS, &blocks);
    let folded = Blocks {
        fcs: probes::KEPT_FOR_STEP_CALLEES,
        dbs: probes::KEPT_FOR_STEP_FOLDED_DBS,
        ..Blocks::default()
    };
    check_with(probes::KEPT_FOR_STEP_FOLDED, &folded);
}

/// A stored value pushed for the other operand is the stored variable
/// twice (oracle lift697; the pairwise fuzzer, seed 221's FB20249).
#[test]
fn a_pushed_operand_is_the_stored_variable() {
    let blocks = Blocks {
        fbs: probes::PUSHED_OPERAND_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::PUSHED_OPERANDS, &blocks);
}

/// A CASE selector just set to its first label is pushed for the label
/// (oracle lift697; the pairwise fuzzer, seed 230's FC20605).
#[test]
fn a_case_selector_holding_its_first_label() {
    check_with(probes::HELD_CASE_SELECTORS, &Blocks::default());
}

/// A constant a variable holds that `TAK` brings back as a comparison's
/// right operand is that variable; a literal on the right is loaded again,
/// a CASE label on the left stays (the pairwise fuzzer, seed 1162's
/// FC20461; oracle lift433 FB10194).
#[test]
fn a_held_constant_swapped_into_a_comparison() {
    let blocks = Blocks {
        fcs: probes::HELD_RIGHT_OPERAND_CALLEES,
        fbs: probes::HELD_RIGHT_OPERAND_FB_CALLEES,
        dbs: probes::HELD_RIGHT_OPERAND_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_RIGHT_OPERANDS, &blocks);
    check_with(probes::HELD_RIGHT_OPERAND_LITERALS, &Blocks::default());
}

/// A comparison's right operand brought back from ACCU2 by `TAK` stays its
/// variable even when RLO instructions sit between `TAK` and the comparison
/// (`fz1120s1351 FC20510`: `= L 34.2` before `==R`).
#[test]
fn a_held_constant_swapped_past_rlo_into_a_comparison() {
    let blocks = Blocks {
        fcs: probes::HELD_RIGHT_OPERAND_RLO_CALLEES,
        fbs: probes::HELD_RIGHT_OPERAND_RLO_FBS,
        dbs: probes::HELD_RIGHT_OPERAND_RLO_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_RIGHT_OPERAND_RLO, &blocks);
}

/// The code after a folded branch whose own `JU` the compiler left in
/// front of the next arm: the arm's only predecessor is a dead `JU`, which
/// is neither no predecessor nor a live path (the pairwise fuzzer, seed
/// 1231's FC20306, seed 455's FC20541 and FC20457).
/// An orphan `JU` looks past a dead `JU` that goes elsewhere, which the
/// compiler wrote for a statement of the code it skips, so the fold behind
/// both is its: `JU A7d2; JU A7d4; JU A7d5; <the fold>; A7d4:` (oracle
/// fz1122s1431 FB21102).
#[test]
fn an_orphan_looks_past_a_jump_that_goes_elsewhere() {
    let blocks = Blocks {
        fcs: probes::ORPHAN_LOOKS_PAST_CALLEES,
        dbs: probes::ORPHAN_LOOKS_PAST_DBS,
        ..Blocks::default()
    };
    check_with(probes::ORPHAN_LOOKS_PAST, &blocks);
}

#[test]
fn a_folded_jump_run_lifts_its_next_arm() {
    let blocks = Blocks {
        fcs: probes::FOLDED_JUMP_RUN_CALLEES,
        dbs: probes::FOLDED_JUMP_RUN_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_JUMP_RUNS, &blocks);
}

/// An FB's `VAR_OUTPUT` holding a constant across a branch is not kept
/// held when `TAK` brings the constant back from ACCU2 (oracle lift700,
/// lift701; the pairwise fuzzer, seed 236's FB20494).
#[test]
fn a_tak_after_a_branch_drops_a_held_output_constant() {
    check_with(probes::TAK_OUT_CONSTANTS, &Blocks::default());
}

/// A DINT constant a variable holds is that variable as the left operand
/// of arithmetic with a constant, which SCL would fold (the pairwise
/// fuzzer, seed 384's FB20402).
#[test]
fn a_held_dint_dividend_is_its_variable() {
    let blocks = Blocks {
        fcs: probes::HELD_DINT_DIVIDEND_CALLEES,
        dbs: probes::HELD_DINT_DIVIDEND_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_DINT_DIVIDENDS, &blocks);
}

/// lift736: the `OPN DB` in front of a DB load is that load's, and a second
/// copy of a value before its `PUSH` is the other of two conversions (the
/// pairwise fuzzer, seed 728's FB20079 and seed 735's FB20345).
#[test]
fn operands_split_by_an_open_or_a_push() {
    let blocks = Blocks {
        dbs: probes::OPENED_DB_OPERANDS_DBS,
        ..Blocks::default()
    };
    check_with(probes::OPENED_DB_OPERANDS, &blocks);
    check_with(probes::PUSHED_CONVERSIONS, &blocks);
}

/// A variable holding the constant zero is both operands of a `PUSH`, and
/// the identity SCL folds away must not be the one the text prints: `0 - t`
/// keeps the subtraction's `PUSH`, `t + t` and `t * t` theirs, where `t - t`,
/// `t - 0`, `0 + t` and `0 * t` are the store alone (oracle lift738b; the
/// pairwise fuzzer, seed 831's FC20348 and seed 835's FB20509).
#[test]
fn a_held_zero_keeps_the_operation_of_the_pushed_value() {
    check_with(probes::ZERO_IDENTITY_FCS, &Blocks::default());
}

/// Where the `PUSH` left one value as both operands and the literal spelling
/// would fold the operation away, the text prints the variable twice: `t := 1;
/// r := t * t` is `PUSH; *D`, which `t * 1` does not compile to (oracle
/// lift750b FC17501, FC17513, FC17558). A constant that does not fold keeps
/// the literal spelling the source wrote.
#[test]
fn same_operands_keep_the_operation() {
    check_with(probes::SAME_OPERAND_FCS, &Blocks::default());
}

/// A division or MOD the code keeps must print a spelling SCL does not fold:
/// `t := 1; r := 1 / t` is `PUSH; /D`, where `t / 1` and `t / t` both fold to
/// a store, so the literal goes on the left (oracle lift750b FC17562,
/// FC17509). A zero is the divisor and not the dividend, `t / 0` keeping the
/// operation where `0 / t` folds (FC17548 against FC17547).
#[test]
fn a_held_one_keeps_its_division() {
    check_with(probes::HELD_ONE_DIVISIONS, &Blocks::default());
}

/// A store whose value is a global DB read holds nothing for the option:
/// `L DBW 2; T #tmpin14; L #inwo3; TAK; ==I` is `tmpin14 := DB20003.o; IF
/// inwo3 = INT_TO_WORD(tmpin14)`, and the same block compiled with
/// Scl_CreateDebugInfo keeps the `TAK` (oracle fz1124s1511 FC20781 against
/// its recompilation fz1124s1511_r), so the comparison's operand was not
/// carried by the option and the block has no such pragma.
#[test]
fn a_store_from_a_global_db_holds_no_value_for_the_option() {
    let blocks = Blocks {
        fcs: probes::A_COMPARISON_OPERAND_TAKEN_FROM_DB_CALLEES,
        fbs: probes::A_COMPARISON_OPERAND_TAKEN_FROM_DB_FB_CALLEES,
        dbs: probes::A_COMPARISON_OPERAND_TAKEN_FROM_DB_DBS,
        ..Blocks::default()
    };
    check_with(probes::A_COMPARISON_OPERAND_TAKEN_FROM_DB, &blocks);
}
