//! Debug-info signs.
//!
//! What Scl_CreateDebugInfo keeps or re-reads: reloads, rereads, identities,
//! self operations and the signs that tell the option apart.

use super::super::super::*;

/// Scl_CreateDebugInfo in code compiled without optimisation: a product
/// with a constant 0 is kept only with the option, and an IN_OUT actual
/// is staged in a cell the call is not passed, `L #tv; T LW 16; UC`
/// (oracle lift536: FC13090-FC13105 and the FC13100 they call, each
/// lifted and recompiled equal as liftgate5281).
#[test]
fn unoptimized_debug_info_is_told() {
    let blocks = Blocks {
        fcs: probes::DEBUG_UNOPTIMIZED_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_UNOPTIMIZED_CALLEES, &Blocks::default());
    check_with(probes::DEBUG_UNOPTIMIZED, &blocks);
}

/// A formal's AND or OR with itself shows Scl_CreateDebugInfo, and in an
/// FB its parentheses stay (oracle lift551 FC13200-FB13207, recompiled
/// equal as liftgate5325); a BOOL's or a global DB word's compiles the
/// same with them (lift554 FB13227-FB13234).
#[test]
fn self_logic_shows_debug_info() {
    let blocks = Blocks {
        dbs: probes::SELF_LOGIC_DBS,
        ..Blocks::default()
    };
    check_with(probes::SELF_LOGIC, &blocks);
}

/// A formal's subtraction or XOR with itself shows Scl_CreateDebugInfo
/// (oracle lift557 FC13251-FB13254, recompiled equal as liftgate5338;
/// folded to 0 without the option, lift555 FC13235, FB13239).
#[test]
fn self_operations_show_debug_info() {
    check_with(probes::SELF_OPERATIONS, &Blocks::default());
}

/// A comparison of a value with itself shows Scl_CreateDebugInfo when the
/// option routes it through ACCU2, `L #kv; PUSH; <I`; the code without the
/// option compares the value plainly or folds the comparison away (oracle
/// pr1123g FC23371-FC23384, one twin pair per comparison).
#[test]
fn pushed_self_comparisons_show_debug_info() {
    check_with(probes::PUSHED_SELF, &Blocks::default());
}

/// A reload of a variable ACCU1 still holds, after nothing or only bit
/// logic, shows Scl_CreateDebugInfo in optimized code: a static, a TEMP,
/// a BOOL TEMP written between (oracle lift577 FB13385-FB13392, lift578
/// FC13393-FB13400); a STRUCT member is loaded again either way, so
/// FB13395 lifts without the option it was compiled with.
#[test]
fn a_kept_reload_shows_debug_info() {
    check_with(probes::KEPT_RELOADS, &Blocks::default());
}

/// A load reloaded **two** statements later is Scl_CreateDebugInfo's: the
/// loaded value waits in ACCU2 past the next statement's own load and
/// store, and the option loads it again, `L #tmpdires; T #tmpinres; L
/// #indi19; T #outin7; L #tmpdires; T #tmpdw13` for `tmpinres :=
/// DINT_TO_INT(tmpdires); outin7 := DINT_TO_INT(indi19); tmpdw13 :=
/// DINT_TO_DWORD(tmpdires)` (oracle lift755 FB17871, FB17873); the same
/// source at debug=n takes it back out of ACCU1, `T #outin7; TAK; T
/// #tmpdw13` (FB17872, FB17874), which is why both halves are rows: the
/// option's half must lift with its pragma and the other must not have
/// one.
#[test]
fn a_reload_two_statements_after_its_load_shows_debug_info() {
    check_with(probes::RELOADS_TWO_STATEMENTS, &Blocks::default());
    for case in probes::RELOADS_TWO_STATEMENT_TAKS {
        let text = lift_with(case, case.code, &Blocks::default())
            .unwrap_or_else(|error| panic!("block {}: {error}", case.number));
        assert_eq!(
            text.lines().next(),
            case.source.lines().next(),
            "block {}",
            case.number
        );
    }
}

/// A comparison's second operand loaded again after the comparison shows
/// Scl_CreateDebugInfo in an optimized FB (oracle lift591 FB13570-FB13591);
/// an FC loads its formals again either way (FC13568-FC13589), and the
/// first operand, `sc := sa` after `sa > sb`, is loaded again always.
/// A variable kept in ACCU2 past a load masked with a constant is loaded
/// again only with Scl_CreateDebugInfo (oracle lift671 FB14343-FC14346;
/// the pairwise fuzzer found it, seed 63's FB20207).
#[test]
fn a_reload_past_a_mask_shows_debug_info() {
    check_with(probes::MASKED_RELOADS, &Blocks::default());
}

/// An IF ending in a CASE's last branch or ELSE, or a CASE ending in a
/// THEN with ELSE or ELSIF, lands on a CLR and a forward JU only with
/// Scl_CreateDebugInfo (oracle lift672 FC14360-FB14371; the pairwise
/// fuzzer found it, seed 67's FC20006).
#[test]
fn an_if_ending_on_a_jump_shows_debug_info() {
    check_with(probes::IF_ENDS_ON_JUMPS, &Blocks::default());
}

/// A variable kept past a global DB's bit assignment is loaded again only
/// with Scl_CreateDebugInfo (oracle lift672 FC14380-FB14387; seed 69's
/// FB20042).
#[test]
fn a_reload_past_a_db_bit_shows_debug_info() {
    let blocks = Blocks {
        dbs: probes::RELOADS_PAST_DB_BITS_DBS,
        ..Blocks::default()
    };
    check_with(probes::RELOADS_PAST_DB_BITS, &blocks);
}

/// A variable's identity passed to a call shows Scl_CreateDebugInfo
/// (oracle lift673 FB14450-FB14465; seed 73's FB20092).
#[test]
fn a_passed_identity_shows_debug_info() {
    let blocks = Blocks {
        fbs: probes::PASSED_IDENTITY_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::PASSED_IDENTITIES, &blocks);
}

/// An identity on a STRUCT member is kept only with Scl_CreateDebugInfo
/// (oracle lift678 FC14700-FB14723; seed 81's FC20073).
#[test]
fn a_member_identity_shows_debug_info() {
    check_with(
        probes::MEMBER_IDENTITIES.into_iter().flatten(),
        &Blocks::default(),
    );
    check_with(probes::MEMBER_IDENTITY_FBS, &Blocks::default());
}

/// An IF's end after a loop's jump back and a TEMP bit read again show
/// Scl_CreateDebugInfo (oracle lift678 FC14840-FB14867; seeds 79 and 81:
/// FC20042, FC20106).
/// The ELSIF chains among them are told by the compiler's label numbers,
/// which come by offset here (`project stl --offsets`), as the tests
/// decode without the network table.
#[test]
fn loop_ends_and_rereads_show_debug_info() {
    for case in probes::LOOP_ENDS_AND_REREADS.into_iter().flatten() {
        let labels = LOOP_END_LABELS
            .iter()
            .find(|(number, _)| *number == case.number)
            .map_or(&[][..], |(_, labels)| *labels);
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
    check_with(probes::REREAD_FBS, &Blocks::default());
}

const LOOP_END_LABELS: &[(u16, &[(usize, &str)])] = &[
    (
        14848,
        &[
            (0x1c, "A7d0"),
            (0x2e, "A7d3"),
            (0x5c, "A7d2"),
            (0x5e, "A7d5"),
            (0x7e, "A7d6"),
        ],
    ),
    (
        14850,
        &[
            (0x1e, "A7d0"),
            (0x30, "A7d3"),
            (0x66, "A7d2"),
            (0x68, "A7d5"),
            (0x90, "A7d6"),
        ],
    ),
    (14852, &[(0x1c, "A7d0"), (0x26, "A7d3"), (0x46, "A7d2")]),
    (14853, &[(0x1c, "A7d0"), (0x26, "A7d3"), (0x46, "A7d2")]),
    (14854, &[(0x1e, "A7d0"), (0x28, "A7d3"), (0x50, "A7d2")]),
    (14855, &[(0x1e, "A7d0"), (0x28, "A7d3"), (0x50, "A7d2")]),
];

#[test]
fn a_kept_compared_operand_shows_debug_info() {
    check_with(probes::KEPT_COMPARED, &Blocks::default());
}

/// A formal's MOD or division by itself shows Scl_CreateDebugInfo, with
/// or without parentheses (oracle lift581 FB13412-FB13419, lift582
/// FC13420-FB13422, lift509 FB11872).
#[test]
fn self_divisions_show_debug_info() {
    check_with(probes::SELF_DIVISIONS, &Blocks::default());
}

/// A TEMP's AND, XOR, subtraction or MOD with itself shows
/// Scl_CreateDebugInfo, unlike a TEMP STRUCT's member (oracle lift585
/// FC13440-FB13471, lift584 FC13429-FC13439, lift504 FC11712).
#[test]
fn temp_self_operations_show_debug_info() {
    check_with(probes::TEMP_SELF_OPERATIONS, &Blocks::default());
}

/// An IF's end before the head of a WHILE or a REPEAT lands on a CLR of its
/// own with Scl_CreateDebugInfo and on the head without it, after THEN, ELSE
/// or ELSIF; a CASE's end has the CLR either way, a FOR's head and a plain
/// end none (oracle lift587 FC13478-FB13505).
#[test]
fn an_if_ending_before_a_loop_shows_debug_info() {
    check_with(probes::CLEARED_HEADS, &Blocks::default());
}

/// An IF that ends in a CASE's last branch on a CLR of its own before the
/// CASE's end shows Scl_CreateDebugInfo (oracle lift592 FC13593, FB13595,
/// FC13597, FB13599, FC13601, FB13603, FC13609, FB13611, recompiled equal
/// as liftgate5393); without the option the IF jumps to the CASE's end,
/// and an IF in another branch or at the block's end jumps there either
/// way (FC13604-FB13607, FC13612-FB13615).
#[test]
fn an_if_ending_a_case_shows_debug_info() {
    check_with(probes::STACKED_CLEARS, &Blocks::default());
}

/// An element's or a member's `= TRUE` is computed as a comparison with
/// Scl_CreateDebugInfo: a single read on either side of a spilled AND or
/// OR is lifted as `x = TRUE` and shows the option, `A #sx[32]; = L 0.2; A
/// #sy[1]; A L 0.2` (oracle lift596 FB13675, lift597 FB13688-FB13708,
/// FC13710); without the option the comparison is a single read (FB13683).
#[test]
fn a_member_compared_with_true_shows_debug_info() {
    check_with(
        probes::COMPARED_TRUES.into_iter().flatten(),
        &Blocks::default(),
    );
}

/// The JCN over a CASE arm's RETURN that lands on a CLR of its own shows
/// Scl_CreateDebugInfo (oracle lift556 FC13248, FC13250, recompiled equal
/// as liftgate5338; without the option it jumps to the CASE's end,
/// FC13247, FC13249).
#[test]
fn a_cleared_landing_shows_debug_info() {
    check_with(probes::CLEARED_LANDINGS, &Blocks::default());
}

/// A local passed by its own address and copied into the call's RET_VAL
/// cell shows Scl_CreateDebugInfo in unoptimized code (oracle lift558
/// FC13261; without the option, FC13259, there is no such copy).
#[test]
fn a_dead_copy_in_shows_debug_info() {
    let blocks = Blocks {
        fcs: probes::DEAD_COPIES_IN_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::DEAD_COPIES_IN_CALLEES, &Blocks::default());
    check_with(probes::DEAD_COPIES_IN, &blocks);
}

#[test]
fn a_real_product_with_zero_shows_debug_info() {
    check_with(probes::REAL_KEPT_ZERO, &Blocks::default());
}

#[test]
fn kept_zero_products_show_debug_info() {
    check(probes::KEPT_ZERO_FCS);
}

#[test]
fn kept_identities_show_debug_info() {
    check_with(
        probes::KEPT_IDENTITY_FCS
            .iter()
            .chain(probes::KEPT_IDENTITY_FBS),
        &Blocks::default(),
    );
}

/// An identity after SHR or ROR of a DWORD, `SRD 3; L DW#16#0; OD` or
/// `L #xcn; L #xdw; RRD; L DW#16#0; XOD` (no tested count for a DWORD),
/// is kept only with the option, a literal zero and a folded one alike
/// (oracle pr1124f FC24424-FC24455).
#[test]
fn identities_after_a_dword_shift_show_debug_info() {
    check(probes::SHIFTED_DWORD_IDENTITIES);
}

#[test]
fn swapped_back_accumulators_show_debug_info() {
    check(probes::SWAPPED_BACK_FCS);
}

#[test]
fn reloaded_actuals_show_debug_info() {
    let blocks = Blocks {
        fcs: probes::RELOADED_ACTUAL_FCS,
        fbs: probes::RELOADED_ACTUAL_FBS,
        ..Blocks::default()
    };
    check_with(probes::RELOADED_ACTUAL_FCS, &blocks);
    check_with(probes::RELOADED_ACTUAL_FBS, &blocks);
}

#[test]
fn indexed_debug_info_shows_behind_checks() {
    check(probes::INDEXED_CHECKED_FCS);
}

#[test]
fn staged_temp_actuals_show_debug_info() {
    let blocks = Blocks {
        fcs: probes::STAGED_TEMP_FCS,
        fbs: probes::STAGED_TEMP_FBS,
        ..Blocks::default()
    };
    check_with(probes::STAGED_TEMP_FBS, &blocks);
}

#[test]
fn reloaded_temp_actuals_show_debug_info() {
    check(probes::RELOADED_ACTUALS_FCS);
}

/// A jump the option leaves unthreaded, with no load it keeps, is its
/// only sign: the emitter explains the jumps with the option alone (oracle
/// lift513 FC12902, lift492 FC11408). Only the options line is compared:
/// without its DB's declarations FC11408 names the members by address.
#[test]
fn unthreaded_jumps_show_debug_info() {
    for case in probes::UNTHREADED_JUMP_FCS {
        let text = match lift_with(case, case.code, &Blocks::default()) {
            Ok(text) => text,
            Err(error) => panic!("block {}: {error}", case.number),
        };
        assert_eq!(
            text.lines().next(),
            case.source.lines().next(),
            "block {}",
            case.number
        );
    }
}

/// Without `Scl_OptimizeObjectCode` a bounds check goes through a bit of
/// its own and reloads the subscript's cell (oracle lift511 FC11951); a
/// folded `IF FALSE THEN CONTINUE` before a WHILE's latch is a third dead
/// `JU` (FC11961); `Scl_CreateDebugInfo` clears RLO where an IF's JCN
/// skips a CONTINUE (FB11963).
#[test]
fn spilled_checks_folded_continue_and_debug_skip() {
    let blocks = Blocks {
        fcs: probes::SPILLED_CHECKS,
        dbs: probes::SPILLED_CHECKS_DBS,
        ..Blocks::default()
    };
    check_with(&probes::SPILLED_CHECKS[1..], &blocks);
    let text = |at: usize| {
        lift_with(
            &probes::SPILLED_CHECKS[at],
            probes::SPILLED_CHECKS[at].code,
            &blocks,
        )
        .expect("lifts")
    };
    assert!(text(1).starts_with(
        "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'}"
    ));
    assert!(!text(1).contains("OK := kidx"));
    assert!(text(2).contains("IF FALSE THEN\n      CONTINUE;\n    END_IF;\n  END_WHILE;"));
    assert!(text(3).contains("Scl_CreateDebugInfo:='y'"));
}

/// A BOOL element's step of 1 multiplied shows Scl_CreateDebugInfo, also
/// after a subtracted bound, `ITD; L L#1; -D; L L#1; *D; L L#0; +D` for
/// `z1[i]` of `ARRAY[1..20] OF BOOL` (oracle lift614 FB968, FC971; lift613
/// FB953), and after a multi-dimensional ARRAY's constant bit, `L L#7; +D;
/// L L#1; *D` (lift613 FB951), recompiled equal as liftgate5405; without the
/// option no index is multiplied by 1 (lift614 FB972-FC982, lift613 FB955).
#[test]
fn a_step_of_one_shows_debug_info() {
    check_with(probes::STEPPED_ONES, &Blocks::default());
}

/// A BOOL of a WORD ARRAY whose index adds its negative bound and
/// multiplies no step of 1 after the bit is the member of an ARRAY OF
/// STRUCT AT view under Scl_CreateDebugInfo, `ITD; L L#-1; +D; L L#16;
/// *D; L L#7; +D` for `sv[i].b7` (oracle lift614 FB961-FB963, recompiled
/// equal as liftgate5406); a BOOL ARRAY view multiplies the bit by 1 with
/// the option (lift613 FB951).
#[test]
fn a_member_view_keeps_debug_info() {
    check_with(probes::MEMBER_VIEWS, &Blocks::default());
}

#[test]
fn a_reload_of_a_copied_load_shows_debug_info() {
    check_with(
        probes::COPIED_RELOAD_FCS
            .iter()
            .chain(probes::COPIED_RELOAD_FBS),
        &Blocks::default(),
    );
}

/// A reload right where the operation follows is the code without the
/// option reusing ACCU1 for a comparison's left operand, not a kept load:
/// `L #inre3; T #tmpre17; L #inre3; <R` for `tmpre17 := inre3; IF tmpre17 <
/// inre3` (the pairwise fuzzer, seed 535's FB20105, recompiled as
/// rc1120m13).
#[test]
fn a_reload_before_its_operation_is_no_kept_load() {
    let blocks = Blocks {
        fcs: probes::REUSED_ACCU_CHECK_CALL_FC,
        fbs: probes::REUSED_ACCU_CHECK_CALL_FB,
        dbs: probes::REUSED_ACCU_CHECK_DBS,
        ..Blocks::default()
    };
    check_with(probes::REUSED_ACCU_CHECK_FBS, &blocks);
}

#[test]
fn an_identity_on_a_global_member_shows_debug_info() {
    let blocks = Blocks {
        dbs: probes::GLOBAL_IDENTITY_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::GLOBAL_IDENTITY_FCS
            .iter()
            .chain(probes::GLOBAL_IDENTITY_FBS),
        &blocks,
    );
}

/// A multi-instance member's product or quotient by 1 shows
/// Scl_CreateDebugInfo (oracle lift692; the pairwise fuzzer, seed 152's
/// FB20072).
#[test]
fn an_instance_member_identity_shows_debug_info() {
    let blocks = Blocks {
        fbs: probes::INSTANCE_IDENTITY_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::INSTANCE_IDENTITIES, &blocks);
}

/// Scl_CreateDebugInfo reads a bit again after a CLR, after arithmetic and
/// after a comparison assigned, and a store held in ACCU1 across TRUNC or
/// RND (oracle lift693b; the pairwise fuzzer, seeds 189, 191, 196 and 198).
#[test]
fn debug_info_rereads_bits_and_stores() {
    check_with(
        probes::DEBUG_REREADS.into_iter().flatten(),
        &Blocks::default(),
    );
}

/// Scl_CreateDebugInfo keeps a zero dividend of an INT MOD whose divisor
/// was computed first (oracle lift693; the pairwise fuzzer, seed 195's
/// FC20517).
#[test]
fn a_zero_mod_of_a_computed_divisor_shows_debug_info() {
    check_with(probes::COMPUTED_DIVISOR_ZEROS, &Blocks::default());
}

/// Scl_CreateDebugInfo keeps a zero dividend of an INT MOD after a
/// computed operand it spills, INT or DINT (oracle lift695, lift696; the pairwise fuzzer, seed
/// 200's FB20045).
#[test]
fn a_zero_remainder_after_a_spill_shows_debug_info() {
    check_with(probes::SPILLED_ZERO_REMAINDERS, &Blocks::default());
}

/// Scl_CreateDebugInfo keeps a multi-instance member's sum and difference
/// with 0 (oracle lift695; the pairwise fuzzer, seed 205's FB20248).
#[test]
fn an_instance_member_plus_zero_shows_debug_info() {
    let blocks = Blocks {
        fbs: probes::INSTANCE_ZERO_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::INSTANCE_ZERO_IDENTITIES, &blocks);
}

/// Scl_CreateDebugInfo loads a stored variable again after another's store
/// to a global DB opened after the load (oracle lift696; the pairwise
/// fuzzer, seed 206's FC20312).
#[test]
fn a_reload_past_a_db_store_shows_debug_info() {
    let blocks = Blocks {
        dbs: probes::DB_STORE_RELOAD_DBS,
        ..Blocks::default()
    };
    check_with(probes::DB_STORE_RELOADS, &blocks);
}

/// With Scl_CreateDebugInfo a difference of a variable with itself is
/// computed, one conversion of it (oracle lift695; the pairwise fuzzer,
/// seed 214's FC20634).
#[test]
fn a_self_difference_with_debug_info_is_converted_once() {
    check_with(probes::DEBUG_SELF_DIFFERENCES, &Blocks::default());
}

/// An identity on a global DB member after a spill of the operation's
/// left operand, or after the constant, shows Scl_CreateDebugInfo (oracle
/// lift688, lift689; the pairwise fuzzer, seed 119's FC20027).
#[test]
fn a_spilled_identity_on_a_global_member_shows_debug_info() {
    let blocks = Blocks {
        dbs: probes::SPILLED_IDENTITY_DBS,
        ..Blocks::default()
    };
    check_with(probes::SPILLED_IDENTITY_FCS, &blocks);
}

#[test]
fn a_store_held_past_a_copy_shows_debug_info() {
    let blocks = Blocks {
        dbs: probes::HELD_PAST_COPY_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::HELD_PAST_COPY_FCS
            .iter()
            .chain(probes::HELD_PAST_COPY_FBS),
        &blocks,
    );
}

/// A local loaded last for a comparison is loaded again for the next
/// operation only with Scl_CreateDebugInfo; an FC's formal either way
/// (oracle lift633c; the pairwise fuzzer found it, seed 18's FC20011).
#[test]
fn a_local_compared_last_is_reloaded_with_debug_info() {
    check_with(
        probes::COMPARED_RELOAD_FCS
            .iter()
            .chain(probes::COMPARED_RELOAD_FBS),
        &Blocks::default(),
    );
}

/// The DINT identities on a constant fold without Scl_CreateDebugInfo
/// and stay with it, `L L#0; L #s; MOD` for `0 MOD s` (oracle lift634,
/// lift634b; the pairwise fuzzer found it, seed 18's FB20009 and seed
/// 19's FB20030).
#[test]
fn dint_identities_on_a_constant_tell_debug_info() {
    let folded = Blocks {
        dbs: probes::FOLDED_DINT_IDENTITY_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::FOLDED_DINT_IDENTITY_FBS
            .iter()
            .chain(probes::FOLDED_DINT_IDENTITY_FCS),
        &folded,
    );
    let kept = Blocks {
        dbs: probes::KEPT_DINT_IDENTITY_DBS,
        ..Blocks::default()
    };
    check_with(probes::KEPT_DINT_IDENTITY_FBS, &kept);
}

/// A store still in ACCU2 past conversions of ACCU1 alone is loaded again
/// only with Scl_CreateDebugInfo; after a loop it is loaded either way
/// (oracle lift637, lift636; the pairwise fuzzer found it, seed 22's
/// FB20009).
#[test]
fn a_reload_past_a_conversion_tells_debug_info() {
    check_with(
        probes::CONVERTED_RELOAD_FCS
            .iter()
            .chain(probes::CONVERTED_RELOAD_FBS)
            .chain(probes::UNTIL_RELOAD_FCS)
            .chain(probes::UNTIL_RELOAD_FBS),
        &Blocks::default(),
    );
}

/// A word logic's left operand taken back from ACCU2 for the next word
/// logic, `AD; TAK; OD`, shows Scl_CreateDebugInfo (oracle lift682
/// FC14930-FC14932; `AD; OD` without it, FC14937-FC14939; the pairwise
/// fuzzer, seed 89's FB20202).
#[test]
fn a_shared_swap_shows_debug_info() {
    check_with(probes::SHARED_SWAPS, &Blocks::default());
}

/// With Scl_CreateDebugInfo a call's result stored to a TEMP and an actual
/// staged past an OPN are loaded again (oracle lift644, lift646; the
/// pairwise fuzzer found it, seed 27's FC20053).
#[test]
fn a_reloaded_call_result_tells_debug_info() {
    check_with(probes::RELOADED_RESULT_CALLEES, &Blocks::default());
    check_with(
        probes::RELOADED_RESULTS,
        &Blocks {
            fcs: probes::RELOADED_RESULT_CALLEES,
            ..Blocks::default()
        },
    );
    check_with(probes::RELOADED_DB_CALLEES, &Blocks::default());
    check_with(
        probes::RELOADED_DB_RESULTS,
        &Blocks {
            fcs: probes::RELOADED_DB_CALLEES,
            dbs: probes::RELOADED_DB_DBS,
            ..Blocks::default()
        },
    );
}

/// Scl_CreateDebugInfo keeps a zero in ACCU2 while the operand before it
/// is spilled (oracle lift648; the pairwise fuzzer found it, seed 30's
/// FB20016).
#[test]
fn a_zero_kept_past_a_spill_tells_debug_info() {
    check_with(probes::SPILLED_KEPT_ZERO, &Blocks::default());
}

/// A DINT `1 MOD e` kept in ACCU2 past a spill tells the option as well:
/// SCL folds it to 1 without it (oracle lift718; the pairwise fuzzer,
/// seed 704's FC20367).
#[test]
fn a_one_kept_past_a_spill_tells_debug_info() {
    check_with(probes::SPILLED_KEPT_ONE, &Blocks::default());
}

/// Scl_CreateDebugInfo keeps a product with a negative zero (oracle
/// lift651; the pairwise fuzzer found it, seed 31's FB20007).
#[test]
fn a_negative_kept_zero_tells_debug_info() {
    check_with(probes::NEGATIVE_KEPT_ZERO, &Blocks::default());
}

/// Unoptimized code with Scl_CreateDebugInfo stores an output's actual
/// after the call in a cell nothing reads; the pairs without the option
/// do not (oracle lift653; the pairwise fuzzer, seed 38's FB20003).
#[test]
fn restaged_actuals_show_debug_info() {
    let blocks = Blocks {
        fcs: probes::RESTAGED_ACTUAL_FCS,
        ..Blocks::default()
    };
    check_with(probes::RESTAGED_ACTUAL_FCS, &blocks);
    check_with(probes::RESTAGED_ACTUAL_FBS, &blocks);
}

/// Scl_CreateDebugInfo keeps word logic with a constant, `+ 0`, `* 1`
/// and `0 MOD x` after a computed operand, folded without the option;
/// unoptimized code stages the operand first (oracle lift654, lift655;
/// the pairwise fuzzer, seed 45's FB20011 and seed 46's FB20053).
#[test]
fn identities_after_a_computed_operand_show_debug_info() {
    check_with(probes::KEPT_CONSTANT_LOGIC, &Blocks::default());
    check_with(
        probes::LOGIC_IDENTITIES.into_iter().flatten(),
        &Blocks::default(),
    );
}

/// The RLO right after `= v` that optimized code takes for the input it
/// came from is no operation of `v` with itself, which would show
/// Scl_CreateDebugInfo (oracle lift657; the pairwise fuzzer, seed 42's
/// FB20048).
#[test]
fn a_reused_rlo_is_its_source() {
    check_with(probes::REUSED_RLO_FCS, &Blocks::default());
    check_with(probes::REUSED_RLO_FBS, &Blocks::default());
}

#[test]
fn reloaded_bits_show_debug_info() {
    check_with(probes::RELOADED_BITS, &Blocks::default());
    // The twins read the bit back under either option: FB17201 and FB17205
    // are one source with and without it, and one code.
    check_with(probes::REREAD_EITHER_WAY, &Blocks::default());
}

#[test]
fn kept_one_mods_show_debug_info() {
    check(probes::KEPT_ONE_MODS);
}

#[test]
fn absorbing_constants_show_debug_info() {
    let cases: Vec<_> = probes::ABSORBING_CONSTANTS
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    check(&cases);
}

/// Scl_CreateDebugInfo keeps a STRUCT member's sum with REAL 0.0 (oracle
/// lift697; the pairwise fuzzer, seed 216's FC20047).
#[test]
fn a_real_member_plus_zero_shows_debug_info() {
    check_with(probes::REAL_MEMBER_IDENTITIES, &Blocks::default());
}

/// A FOR whose end value is computed from a variable is not spilled; with
/// Scl_CreateDebugInfo its exit before a label is a lone `CLR`, which tells
/// it from the WHILE of the same test (oracle lift806).
#[test]
fn a_cleared_exit_tells_an_unspilled_for() {
    check_with(probes::CLEARED_FOR_EXITS, &Blocks::default());
}

/// A swap before a sum or a product of a value held in ACCU1 and a
/// conversion's argument shows the option (oracle lift724, lift724b; the
/// pairwise fuzzer, seed 748's FC20206).
#[test]
fn a_held_swap_shows_debug_info() {
    check_with(probes::HELD_SWAPS, &Blocks::default());
}

/// A REAL function leaves ACCU2 alone, so what the code stored before it
/// comes back by a load with Scl_CreateDebugInfo and by `TAK` without it
/// (the pairwise fuzzer, seed 815's FC20327, recompiled as rc1121a).
#[test]
fn a_real_function_shows_the_reload_of_a_stored_variable() {
    let blocks = Blocks {
        fcs: probes::FUNCTION_RELOAD_CALL_FC,
        fbs: probes::FUNCTION_RELOAD_CALL_FB,
        dbs: probes::FUNCTION_RELOAD_DBS,
        ..Blocks::default()
    };
    check_with(probes::FUNCTION_RELOAD_FCS, &blocks);
}

/// A sign that turns `Scl_CreateDebugInfo` on after the statements were
/// first read parses them again with it: a difference of a variable with
/// itself is one conversion then, `L #kda; L #kda; -D` (oracle lift691
/// FC15184, lift695 FC15447), and the spelling that converts each operand is
/// the one the `TAK; TAK` name (FC15180, FC15451, both with the option). The
/// pairwise fuzzer's seed 385 found the case the first pass got wrong: a
/// `KeptReload` beside `DINT_TO_TIME(indi16 - indi16)` in a FOR lifted as two
/// conversions and recompiled with a `TAK; TAK` the code does not have
/// (FC20442).
///
/// Oracle lift749a was built to place a block under each of the four signs
/// that read the option after the first parse; only `KeptIdentity` fired
/// (FC16959-FC16962, beside `rec.mdint := rec.mdint + 0`), and FC16959 is the
/// one block of the run whose text changes. The other three did not show:
/// KeptReload and ComparedTrue left the code the same with the option on and
/// off (a VAR_OUTPUT TEMP and `IF cb = TRUE` on an input), and SelfOperation's
/// blocks did not compile (`kn := kn - kn` writes a VAR_INPUT). So the re-read
/// is proven here for two signs — `kept_reload` by the fuzzer's block and
/// `kept_identity` by FC16959 — and not per sign.
#[test]
fn a_late_sign_reads_the_statements_with_the_option() {
    let blocks = Blocks {
        fcs: probes::LATE_SIGN_CALLEES,
        fbs: probes::FUNCTION_RELOAD_CALL_FB,
        dbs: probes::LATE_SIGN_DBS,
        ..Blocks::default()
    };
    check_with(probes::LATE_SIGNS, &blocks);
}

/// Scl_CreateDebugInfo reloads a variable right before a unary that
/// replaces ACCU1, `L #x; T #a; L #x; NEGD; T #x` for `a :=
/// DINT_TO_WORD(x); x := -x`, where the code without the option reads what
/// the store left in ACCU1 (oracle fz1120s1191 FB20174, whose source
/// declares the option).
#[test]
fn a_reload_before_a_unary_shows_debug_info() {
    let blocks = Blocks {
        fbs: probes::RELOAD_BEFORE_A_UNARY_CALLEES,
        dbs: probes::RELOAD_BEFORE_A_UNARY_DBS,
        ..Blocks::default()
    };
    check_with(probes::RELOAD_BEFORE_A_UNARY, &blocks);
}

/// A subscript's negative bound follows its own RLO store, `ITD; = L 34.2;
/// L L#-1; +D; L L#16; *D` for `(inwo24 = W#1) XOR (inin21 >
/// arrv[kidx])`, and still tells the option: without it the same code
/// subtracts (oracle fz1120s1231 FC21455, which declares the option).
#[test]
fn a_bound_after_a_flag_store_shows_debug_info() {
    let blocks = Blocks {
        fbs: probes::BOUNDS_AFTER_A_FLAG_STORE_CALLEES,
        dbs: probes::BOUNDS_AFTER_A_FLAG_STORE_DBS,
        ..Blocks::default()
    };
    check_with(probes::BOUNDS_AFTER_A_FLAG_STORE, &blocks);
}

/// A `CLR` at a CASE's end, which has no entry of its own when the jump
/// list's default above it is the one that skips it, is not an IF's end
/// falling into a loop head (oracle fz1120s1271 FC20457).
#[test]
fn a_case_end_before_a_loop_head_is_no_debug_sign() {
    let blocks = Blocks {
        fbs: probes::A_CASE_END_BEFORE_A_LOOP_HEAD_CALLEES,
        dbs: probes::A_CASE_END_BEFORE_A_LOOP_HEAD_DBS,
        ..Blocks::default()
    };
    for case in probes::A_CASE_END_BEFORE_A_LOOP_HEAD {
        let text = lift_with(case, case.code, &blocks)
            .unwrap_or_else(|error| panic!("block {}: {error}", case.number));
        assert_eq!(
            text.lines().next(),
            case.source.lines().next(),
            "block {}",
            case.number
        );
    }
}

/// A formal's identity the source writes out is kept only with
/// Scl_CreateDebugInfo (oracle fz1120s1271 FC20711, FC20828).
#[test]
fn an_identity_kept_on_a_formal_shows_debug_info() {
    let blocks = Blocks {
        fbs: probes::AN_IDENTITY_KEPT_ON_A_FORMAL_CALLEES,
        dbs: probes::AN_IDENTITY_KEPT_ON_A_FORMAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::AN_IDENTITY_KEPT_ON_A_FORMAL, &blocks);
}

/// A stored value the option carried in ACCU2 and took back with `TAK` for
/// a commutative operation is Scl_CreateDebugInfo's (oracle lift802
/// FB18645, FB18646; the naming probe's twins, lift800-lift802).
#[test]
fn a_stored_value_taken_for_commutative_shows_debug_info() {
    check_with(
        probes::A_STORED_VALUE_TAKEN_FOR_COMMUTATIVE,
        &Blocks::default(),
    );
}

/// A comparison's operand taken from ACCU2 rather than loaded again is
/// Scl_CreateDebugInfo's (oracle lift801 FB18943, FB18944).
#[test]
fn a_comparison_operand_taken_from_the_store_shows_debug_info() {
    check_with(
        probes::A_COMPARISON_OPERAND_TAKEN_FROM_THE_STORE,
        &Blocks::default(),
    );
}

/// A comparison whose operand is itself a conversion of the source's own
/// does not make both operands one function's arguments: the conversion's
/// code stands between it and the `TAK; TAK`, `INT_TO_DINT(x) =
/// INT_TO_DINT(y)` is `L #x; ITD; L #y; ITD; TAK; TAK; ==D` (the family
/// matrix, mx1118b FC22356; oracle lift800 FC18933).
#[test]
fn a_converted_operand_is_no_debug_argument() {
    let blocks = Blocks {
        fcs: probes::BOTH_CONVERTED,
        ..Blocks::default()
    };
    check_with(probes::COMPARED_CONVERTED_OPERANDS, &blocks);
}

/// The OK flag read again right after its assignment in optimized code shows
/// Scl_CreateDebugInfo (oracle lblk1204c FC37009, FC37013); the same sources
/// without it do not reload (FC37023, FC37027, which lift refuses as Eno).
#[test]
fn a_reloaded_ok_flag_shows_debug_info() {
    check_with(probes::OK_FLAG_REREAD, &Blocks::default());
}
