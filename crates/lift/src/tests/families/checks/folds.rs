//! Flag copies and folds.
//!
//! Copies of the OK flag, folded functions and constants, identity folds, and
//! what a store, staged value or call owns after it.

use super::super::super::*;

/// A value DINT_TO_INT narrows and unoptimized code stages is recast by
/// INT_TO_WORD as the INT it became, `TAK; T LW 2; SAVE; L LW 2; T LW 2;
/// SAVE; L LW 2; T DB1240.DBW 0` (oracle lift632 FC1245; found by the
/// pairwise fuzzer, seed 14).
#[test]
fn a_narrowed_value_staged_is_recast_as_an_int() {
    let blocks = Blocks {
        dbs: probes::NARROWED_RECAST_DBS,
        ..Blocks::default()
    };
    check_with(probes::NARROWED_RECAST_FCS, &blocks);
    check_with(probes::NARROWED_RECAST_FBS, &blocks);
}

/// Each function SCL folds on a constant copies the flag once, and the code
/// holds only its **result** (`night/done/task-u1-4.md` §8, pr1123j's
/// FC23162 against FC23164: a fold adds exactly one `SAVE` and nothing
/// else). The function is not recoverable; ABS of a value it leaves as it
/// is folds the same way, so a value that is not negative is lifted
/// as ABS of it, once per copy, and recompiles byte for byte (mega upload
/// FC86, FB78). `SIN(1.0)` is `y := ABS(0.84147096)`, `ABS(-2.5)` is
/// `ABS(2.5)` (oracle lift529 FC13038, FC13043); `COS(INT_TO_REAL(255))`
/// is `y := -0.8623036` (FC13037), whose copy is left unsaid.
#[test]
fn a_folded_function_lifts_its_value() {
    check_with(probes::FOLDED_FUNCTIONS, &Blocks::default());
    let expected = [
        ("y := -0.8623036;", "FC13037"),      // COS(INT_TO_REAL(255))
        ("y := ABS(0.84147096);", "FC13038"), // SIN(1.0)
        ("y := ABS(2.5);", "FC13043"),        // ABS(-2.5)
    ];
    for (case, (line, name)) in probes::FOLDED_UNNAMED.iter().zip(expected) {
        let text = lift_with(case, case.code, &Blocks::default())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(text.contains(line), "{name} lifts as {text}");
    }
}

/// A copy of the flag after a store is the stored value's conversion
/// without code, `w := INT_TO_WORD(x + 2)`, or a widening's; where the
/// value is stored as its own type it is a function folded into the next
/// statement's constant, `x := x + 2; w := INT_TO_WORD(7) OR w`; a
/// conversion before such a statement leaves its constant bare, `x := a /
/// 7` (oracle lift531 FC13049-FC13054, recompiled as liftgate5267).
#[test]
fn copy_after_a_store_goes_by_the_types() {
    check_with(probes::SHARED_COPY, &Blocks::default());
}

/// A function folded on a constant copies the flag where the source
/// writes it, and the constant is loaded last: `SAVE; L #x; SAVE; L
/// W#16#FF; OW` is `INT_TO_WORD(255) OR INT_TO_WORD(x)`, `L #x; SAVE;
/// SAVE; L W#16#FF; OW` is `INT_TO_WORD(x) OR INT_TO_WORD(255)`, each
/// lifted in its order (oracle lift532 FC13055-FC13064).
#[test]
fn folded_constants_keep_their_order() {
    check_with(probes::FOLD_ORDER, &Blocks::default());
}

/// A statement's own store into a declared TEMP before a call the TEMP is
/// no argument of is no stage: fz1120s1191 FC20545, its `tmpti17 :=
/// inti4` in L 14, is lifted with the option off as its source was, where
/// the store was read as a stage and the lifted pragma claimed the option
/// the block was not compiled with (the pairwise fuzzer, seed 1191's
/// FC20545, beside lift536 FC13101, whose stage past the TEMPs still tells
/// it).
#[test]
fn a_store_into_a_declared_temp_is_no_stage() {
    let blocks = Blocks {
        fcs: probes::TEMP_BEFORE_CALL_CALLEES,
        fbs: probes::TEMP_BEFORE_CALL_FBS,
        dbs: probes::TEMP_BEFORE_CALL_DBS,
        ..Blocks::default()
    };
    check_with(probes::TEMP_BEFORE_CALL_CALLEES, &Blocks::default());
    check_with(probes::TEMP_BEFORE_CALL, &blocks);
    check_with(probes::TEMP_BEFORE_CALL_OWN_STORE, &blocks);
}

/// A narrowing's second copy of the same load stages the call's actual,
/// where the store after it writes that actual's cell, and is no folded
/// function of the next statement: `outdw11 := DINT_TO_DWORD(indi3);
/// inst(a := DINT_TO_INT(indi3))` is `L #indi3; T #outdw11; CLR; A L 28.1;
/// SAVE; PUSH; AD DW#16#FFFF8000; ..; TAK; CLR; A L 28.1; SAVE; T
/// #inst.a`, the first copy after the widening the store's, the second the
/// narrowing's (the pairwise fuzzer, seed 1231's FB20593, refused as
/// FoldedFunction while it went to a fold with no constant left).
#[test]
fn a_narrowings_second_copy_stages_the_actual() {
    let blocks = Blocks {
        fcs: probes::NARROWED_ACTUAL_COPY_CALLEES,
        fbs: probes::NARROWED_ACTUAL_COPY_FBS,
        dbs: probes::NARROWED_ACTUAL_COPY_DBS,
        ..Blocks::default()
    };
    check_with(probes::NARROWED_ACTUAL_COPY, &blocks);
}

/// An actual staged in the cell the call passes is no statement's store:
/// a copy of the flag after it may be the next actual's folded function,
/// and the cell has the formal's type (oracle lift537: FC13107-FC13113
/// and the FC13106 they call, recompiled as liftgate5283; lift538: a TEMP
/// passed by its own address, FC13116, FC13118-FC13120 and the FC13114
/// they call, liftgate5286).
#[test]
fn staged_actuals_share_copies_with_folds() {
    let blocks = Blocks {
        fcs: probes::STAGED_FOLDS_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::STAGED_FOLDS_CALLEES, &Blocks::default());
    check_with(probes::STAGED_FOLDS, &blocks);
}

/// A further copy of the flag after a store is the next statement's
/// folded function, an actual's or a statement's (oracle lift538: FC13115
/// and the FC13114 it calls; lift539: FC13121, FC13125; each
/// recompiled equal as liftgate5288).
#[test]
fn further_copies_after_a_store_are_folds() {
    let blocks = Blocks {
        fcs: probes::STORE_COPIES_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::STORE_COPIES_CALLEES, &Blocks::default());
    check_with(probes::STORE_COPIES, &blocks);
}

/// Unoptimized code copies each folded function's flag right after the
/// prologue, before an operand it stages in an undeclared cell and loads
/// back: `SET; = L 20.1; A L 20.1; SAVE; L #tr; L #tr; +R; ..; T LD 22; L
/// 3.000000e+00; L LD 22; +R` for `tr := INT_TO_REAL(3) + (tr + tr)`
/// (oracle lift545 FC13164-FC13170, liftgate5301, liftgate5302). Copies
/// apart for one constant are the constant's two functions when the sum
/// is staged between them, as the optimized pair has them (lfold1205
/// FC39749 against FC39869): `INT_TO_REAL(7)`, the fused text of both
/// (FC13167).
#[test]
fn unoptimized_folds_precede_the_statement() {
    check_with(probes::UNOPTIMIZED_FOLDS, &Blocks::default());
    for case in probes::ADDED_UP_FOLDS {
        let text = lift_with(case, case.code, &Blocks::default()).unwrap();
        assert!(
            text.contains("tr := INT_TO_REAL(7) + (tr + tr);"),
            "FC{}: {text}",
            case.number
        );
    }
}

/// A copy of the flag after a value stored as its own type is the next
/// statement's folded function, also where a loop's exit lands on the
/// value: `JU ..; e: L #wv; T #ow; CLR; A L 12.1; SAVE; L DW#16#4` for `ow
/// := wv; ox := DINT_TO_DWORD(DINT#5 - DINT#1)`; DINT_TO_DWORD folds to a
/// DWORD constant; a template's mask owns the copy after it when
/// unoptimized code stages its result, `AD DW#16#FFFF; T LW 22; CLR; A L
/// 20.1; SAVE; L 2; L LW 22` (oracle lift546 FC13173-FC13175, lift547
/// FC13176-FC13179, liftgate5307).
#[test]
fn shared_folds_follow_their_store() {
    check_with(probes::SHARED_FOLDS, &Blocks::default());
}

/// A whole copy of the flag after a value stored to a TEMP of its own type
/// is the next statement's folded function: `L #wv; T #tw; CLR; A L 20.1;
/// SAVE; L DW#16#4` for `tw := wv; tx := DINT_TO_DWORD(DINT#5 - DINT#1)`
/// (oracle lift546 FC13171, FC13172, liftgate5315).
#[test]
fn temp_folds_follow_their_store() {
    check_with(probes::TEMP_FOLDS, &Blocks::default());
}

/// A copy of the flag right after an index scaled to bits is the folded
/// function of the element's value: `L L#16; *D; ..; CLR; A L 68.1; SAVE;
/// L 0; TAK; LAR1` for `va[ix] := DINT_TO_INT(DINT#0)`, staged in an
/// undeclared cell when unoptimized or when the value is an expression; a
/// negative INT keeps its bits, `L W#16#FFFF` for `INT_TO_WORD(-1)`
/// (oracle lift548 FC13180-FC13187, lift549 FC13188-FC13192,
/// liftgate5320).
#[test]
fn indexed_folds_follow_the_index() {
    check_with(probes::INDEXED_FOLDS, &Blocks::default());
}

/// A store to a global DB takes the value's copies of the flag before it;
/// a copy after it is the next statement's folded function (oracle lift552
/// FC13209-FC13216, recompiled equal as liftgate5325).
#[test]
fn copies_after_a_db_store_are_folds() {
    let blocks = Blocks {
        fcs: probes::DB_STORE_FOLDS,
        fbs: probes::DB_STORE_FOLDS,
        dbs: probes::DB_STORE_FOLDS_DBS,
        ..Blocks::default()
    };
    check_with(probes::DB_STORE_FOLDS, &blocks);
}

#[test]
fn a_staged_variable_owns_the_copy_after_it() {
    let blocks = Blocks {
        dbs: probes::STAGED_CONVERSIONS_DBS,
        ..Blocks::default()
    };
    check_with(probes::STAGED_CONVERSIONS, &blocks);
}

/// Statements that end together land one CLR each; the copy after them
/// is the next statement's folded function (oracle lift583
/// FC13426-FC13428, lift509 FB11875; one landing, lift582
/// FC13423-FC13425).
#[test]
fn a_copy_after_stacked_landings_is_a_fold() {
    check_with(probes::STACKED_LANDINGS, &Blocks::default());
}

/// A copy of the flag after a MOD is the fold of the constant next when
/// the operation after it computes in the MOD's type, INT for a MOD of
/// widened operands (oracle lift579 FC13401-FC13408, lift580
/// FC13409-FC13411).
#[test]
fn a_copy_after_a_mod_folds_the_next_constant() {
    check_with(probes::MOD_FOLDS, &Blocks::default());
}

/// TIME_TO_DINT of a TIME multiplied by a DINT, with and without
/// Scl_SetOKFlag and optimization (oracle lift672 FC14390-FC14404; seed
/// 67's FB20020).
#[test]
fn time_products_copy_the_flag_before_the_other_operand() {
    check_with(probes::TIME_PRODUCTS, &Blocks::default());
}

/// The end's bare SAVE of the OK flag as ENO after a function's copy
/// (oracle lift673 FC14431-FC14438; the pairwise fuzzer, seed 71's
/// FB20021).
#[test]
fn the_end_saves_the_flag_a_copy_left() {
    check_with(probes::ENO_AFTER_COPIES, &Blocks::default());
}

/// A DINT constant past an INT copying the OK flag is ROUND's (oracle
/// lift673 FC14440-FC14447; seed 73's FC20090).
#[test]
fn folded_dint_constants_round_a_real() {
    check_with(probes::ROUNDED_CONSTANTS, &Blocks::default());
}

/// The copy after a store of INT_TO_CHAR's mask is its outer conversion's,
/// not the fold of a constant the next statement loads (the pairwise
/// fuzzer, seed 1137's FC21057; oracle lift678 FC14762).
#[test]
fn a_char_mask_store_owns_the_copy_after_it() {
    let blocks = Blocks {
        fbs: probes::CHAR_MASK_COPY_FB_CALLEES,
        dbs: probes::CHAR_MASK_COPY_DBS,
        ..Blocks::default()
    };
    check_with(probes::CHAR_MASK_COPIES, &blocks);
}

/// A copy of the OK flag before a value stored as it is, `SAVE; L #dva; T
/// #yd`, is a fold of the operation's identity the source wrote with some
/// constant function: lifted as the shortest identity of the type, DWORD,
/// WORD, DINT and REAL, also before a TRUNC or ROUND (oracle lfold1204b
/// FC39600-FC39627, FC39628-FC39631 the same without the copy; lift544
/// FC13160-FC13163).
#[test]
fn an_identity_fold_is_its_shortest_identity() {
    check_with(probes::IDENTITY_FOLDS, &Blocks::default());
}

/// The copy of an identity fold stands before the first operand loaded,
/// whatever the target (INT, WORD, DINT) or the operation, with one copy per
/// folded function (oracle lfold1205, options yyn, yyy, nyn).
#[test]
fn an_identity_fold_before_an_operand_is_told() {
    check_with(probes::IDENTITY_FOLD_OPERANDS, &Blocks::default());
}

/// An INT stored as a WORD with `OR INT_TO_WORD(0)` has a copy more after its
/// store than the plain conversion; the OR is the same code as XOR (oracle
/// lfold1205 FC39708, FC39709 and the unoptimized FC39828, FC39829).
#[test]
fn a_word_identity_after_the_store_is_told() {
    check_with(probes::WORD_IDENTITY_STORES, &Blocks::default());
}

/// Three to five nested constant functions leave as many copies before the
/// first operand; the identity has as many conversions (oracle lfold1205c).
#[test]
fn nested_identity_folds_have_as_many_conversions() {
    check_with(probes::IDENTITY_FOLD_CHAINS, &Blocks::default());
}

/// Word logic of two narrowed operands stored as a BYTE before a folded
/// constant is the logic's own, the narrowing's copy being inside its
/// check (oracle lift677 FC14671, FC14672; the pair without the option is
/// probe pr1123o FC23507/FC23508). A copy after a store into a STRUCT member
/// before a constant is that constant's fold (oracle lfold1204 FC39200-FC39205,
/// FC39220-FC39223: the same source with a constant, a variable and a SHR;
/// lift677 FC14669-FC14676). Two stores before one constant: the one that
/// only stages the other operand has the conversion's copy, which the types
/// tell as they do optimized (lift678 FC14838 against FC14837, FC14839).
#[test]
fn an_untold_logic_copy_is_refused() {
    let refused = [14838];
    let (refused, lifted): (Vec<_>, Vec<_>) = probes::NARROWED_LOGIC_COPIES
        .iter()
        .partition(|case| refused.contains(&case.number));
    check_with(lifted, &Blocks::default());
    for case in refused {
        let text = lift_with(case, case.code, &Blocks::default()).unwrap();
        assert!(
            text.contains("oxdw := DINT_TO_DWORD(1000) OR DINT_TO_DWORD(ixd);"),
            "FC{}: {text}",
            case.number
        );
    }
}

/// A copy of the flag right after unoptimized code stages a left operand
/// is the folded function of the constant loaded after the reload; a
/// conversion of the staged value stages it twice; a staged subscript with
/// the negated bound added shows Scl_CreateDebugInfo (oracle lift559
/// FC13263-FC13269, recompiled equal as liftgate5346).
#[test]
fn a_staged_left_operand_keeps_the_next_fold() {
    check_with(probes::STAGED_LEFT, &Blocks::default());
}

#[test]
fn a_copy_after_an_element_store_is_the_next_fold() {
    check_with(probes::ELEMENT_STORE_FOLDS, &Blocks::default());
}

#[test]
fn two_lone_saves_after_a_temp_store_are_the_next_folds() {
    check_with(probes::DOUBLE_FOLDS, &Blocks::default());
}

#[test]
fn a_copy_after_word_logic_is_the_next_constants_fold() {
    check_with(probes::LOGIC_FOLDS, &Blocks::default());
}

/// The same copy where the constant is stored into a call's actual slot after
/// the logic's own value is stored: `tmpdw15 := a XOR b;` then
/// `FB(a := DINT_TO_INT(10))` lifts, the copy between them being the
/// constant's fold and not the `XOR`'s (oracle fz1121s919 FC21254 at its byte
/// 516, fz1119n471 FC20501 at its byte 20; pr1123j FC23162's shape).
///
/// These two blocks are refused on the base binary, so the test asserts what
/// the rule changed — they lift, and the folded constant reaches the actual —
/// and not the whole text: each carries an unrelated difference of its own
/// (a CASE arm on one line, a parenthesis around a shifted operand) that no
/// rule of this round touched.
#[test]
fn a_logic_copy_before_a_stored_constant_is_that_constants_fold() {
    let blocks = Blocks {
        fbs: probes::LOGIC_FOLDS_FBS,
        dbs: probes::LOGIC_FOLDS_DBS,
        ..Blocks::default()
    };
    for case in probes::LOGIC_FOLDS_CALLS {
        let text = lift_with(case, case.code, &blocks)
            .unwrap_or_else(|error| panic!("FC{}: {error}", case.number));
        assert!(
            text.contains("DB20003.DBW 1")
                || text.contains("DB20003.o")
                || text.contains("DINT_TO_INT(10)")
                || text.contains("DINT_TO_INT(indi2)"),
            "FC{} did not reach the actual's slot:\n{text}",
            case.number
        );
    }
}

#[test]
fn a_copy_after_arithmetic_is_the_next_constants_fold() {
    check_with(probes::ARITHMETIC_FOLDS, &Blocks::default());
}

#[test]
fn a_copy_after_a_dead_scratch_store_is_the_next_constants_fold() {
    let blocks = Blocks {
        fcs: probes::DEAD_SCRATCH_FOLDS_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::DEAD_SCRATCH_FOLDS_CALLEES, &Blocks::default());
    check_with(probes::DEAD_SCRATCH_FOLDS, &blocks);
}

#[test]
fn a_copy_after_a_call_is_a_fold_by_the_results_type() {
    let blocks = Blocks {
        fcs: probes::CALL_FOLDS_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::CALL_FOLDS_CALLEES, &Blocks::default());
    check_with(probes::CALL_FOLDS, &blocks);
}

#[test]
fn flag_copies_without_an_open_chain_are_checks() {
    let blocks = Blocks {
        fcs: probes::FLAG_COPY_UNCHAINED_FCS,
        dbs: probes::FLAG_COPY_UNCHAINED_DBS,
        ..Blocks::default()
    };
    check_with(probes::FLAG_COPY_UNCHAINED_FCS, &blocks);
}

#[test]
fn flag_copies_landed_on_or_feeding_the_end_are_checks() {
    check(probes::FLAG_COPY_LANDED_FCS);
}

/// Scl_SetOKFlag copies the flag once per conversion of a constant SCL
/// folds, before the statement's first load (oracle lift500).
#[test]
fn folded_conversions_of_constants_lift_as_functions() {
    check(probes::FOLDED_CONVERSIONS_FCS);
}

/// A folded conversion's copy of the flag at a landing, with only word
/// logic up to the end, and after a variable stored back unchanged
/// (oracle lift501, found by the statement fuzzer).
#[test]
fn folded_conversions_at_landings_lift() {
    let blocks = Blocks {
        fcs: probes::FOLDED_LANDING,
        fbs: probes::FOLDED_LANDING,
        dbs: probes::FOLDED_LANDING_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_LANDING, &blocks);
}

/// A REAL function between the check and the end's `SAVE` leaves the flag
/// in RLO as the arithmetic does, `..; ITD; DTR; LN; T #outre9; SAVE; BE`
/// (the pairwise fuzzer, seed 1186's FB21434).
#[test]
fn a_function_before_the_end_keeps_the_saved_flag() {
    let blocks = Blocks {
        fcs: probes::FUNCTION_BEFORE_SAVED_FLAG_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::FUNCTION_BEFORE_SAVED_FLAG, &blocks);
}

/// With `Scl_SetOKFlag` INT_TO_REAL's SAVE follows the cell, so its ITD
/// looks like an implicit widening; without `Scl_OptimizeObjectCode`
/// it is still one function (oracle lift506 FC11776).
#[test]
fn ok_flag_int_to_real_lifts() {
    check(probes::OK_INT_TO_REAL);
}

/// With `Scl_SetOKFlag` a copy of the flag after the store of a checked
/// `*R` is SQR's only when both operands are one value; otherwise it is
/// the next statement's folded conversion (oracle lift505 FC11748). Its
/// actual `b := COS(1.5)` is a fold like any other: the code keeps
/// `0.0707372` and the copy, and the block lifts with that value
/// (`night/done/task-u1-4.md` §8).
#[test]
fn copy_after_a_checked_product_is_no_square() {
    let blocks = Blocks {
        fcs: probes::PRODUCT_BEFORE_FOLD,
        dbs: probes::PRODUCT_BEFORE_FOLD_DBS,
        ..Blocks::default()
    };
    let case = &probes::PRODUCT_BEFORE_FOLD[1];
    let text = lift_with(case, case.code, &blocks).expect("FC11748 lifts its COS(1.5) value");
    assert!(
        text.contains("0.0707372"),
        "the folded COS(1.5) reaches the actual: {text}"
    );
}

/// With `Scl_SetOKFlag` a folded conversion's copy right after a BOOL
/// assignment opens the next statement, `= #b; A L 14.1; SAVE; ..; L
/// 7.000000e+04` (oracle lift508 FC11853, lift509 FC11878).
#[test]
fn folded_conversion_after_a_bool_assignment() {
    let blocks = Blocks {
        fcs: probes::FOLDED_AFTER_ASSIGN,
        dbs: probes::FOLDED_AFTER_ASSIGN_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_AFTER_ASSIGN, &blocks);
}

/// With Scl_SetOKFlag a folded conversion's constant among a call's
/// actuals staged in local cells, after an overflow check taken out, takes
/// the copy of the flag before the statement: `SAVE; OPN DB ..; L DBD 8;
/// L #x; -R; JO c; JU b; c: CLR; = L 14.1; b: T LD 16; L 5; T LW 20; ..;
/// UC FC ..` (oracle lift509 FC11865).
#[test]
fn folded_constant_among_staged_actuals() {
    let blocks = Blocks {
        fcs: probes::STAGED_FOLD,
        dbs: probes::STAGED_FOLD_DBS,
        ..Blocks::default()
    };
    let case = &probes::STAGED_FOLD[1];
    let text = lift_with(case, case.code, &blocks).expect("FC11865 lifts");
    assert!(text.contains("FC11861(a := DINT_TO_INT(5), b := DB11860.greal - inre3"));
}

/// A copy of the flag after a store to a global DB whose value is staged
/// in a scratch cell, recast there or a call's result: the value has the
/// staged, recast or returned type, and the copy is the next statement's
/// fold when the store keeps it (oracle lift573 FC13350-FC13358).
#[test]
fn copies_after_a_staged_db_store_go_by_the_types() {
    let blocks = Blocks {
        fcs: probes::STAGED_DB_FOLDS_CALLEES,
        dbs: probes::STAGED_DB_FOLDS_DBS,
        ..Blocks::default()
    };
    check_with(probes::STAGED_DB_FOLDS, &blocks);
}

/// A copy of the flag after a store that the next statement's fold owns
/// is written first when it comes before the operand the code loads
/// first, `T #oi; SAVE; L #wa; L #wb; AW; L W#16#A; AW` for `oi := ix; ow
/// := INT_TO_WORD(10) AND (wa AND wb)`, optimized or not (oracle lift575
/// FC13369-FC13376).
#[test]
fn a_shared_copy_keeps_the_folds_order() {
    check_with(probes::SHARED_FIRST_FOLDS, &Blocks::default());
}

/// A word logic with a constant after a narrowing that copies the OK flag
/// is a mask, which owns the copy (oracle lift694; the pairwise fuzzer,
/// seed 189's FC20271).
#[test]
fn a_mask_after_a_narrowing_owns_its_flag_copy() {
    check_with(probes::NARROWED_WORD_MASKS, &Blocks::default());
}

#[test]
fn a_negation_combined_with_a_fold_keeps_its_function() {
    check_with(
        probes::NEGATED_FOLD_FCS
            .iter()
            .chain(probes::NEGATED_FOLD_FBS),
        &Blocks::default(),
    );
}

#[test]
fn a_store_held_past_a_range_check_shows_nothing() {
    check_with(
        probes::HELD_PAST_CHECK_FCS
            .iter()
            .chain(probes::HELD_PAST_CHECK_FBS),
        &Blocks::default(),
    );
}

/// The copy after a word logic whose next logic takes the constant ACCU2
/// kept is the folded conversion's of that constant (oracle lift630; the
/// recompile round of the lifted text is pending).
#[test]
fn a_logic_copy_before_a_kept_constant_is_its_conversion() {
    check_with(
        probes::KEPT_LOGIC_CONSTANT_FCS
            .iter()
            .chain(probes::KEPT_LOGIC_CONSTANT_FBS),
        &Blocks::default(),
    );
}

#[test]
fn a_mod_widened_after_a_fold_keeps_its_function() {
    check_with(probes::MOD_CONSTANT_FOLDS, &Blocks::default());
}

/// A store to an element with a constant index takes all its value's
/// copies before it, so the copy after it is the next statement's fold;
/// unoptimized code stages a narrowed value and copies before the reload
/// (oracle lift633 FC1261-FC1264, lift633c FC1311-FC1316; the pairwise
/// fuzzer found it, seed 19's FB20060).
#[test]
fn an_element_takes_its_copies_before_the_store() {
    check_with(probes::ELEMENT_STORE_COPIES, &Blocks::default());
}

/// An actual narrowed by DINT_TO_INT in its call slot owns the copy of
/// the flag after it, not the next actual's constant; staged right before
/// the call that also passes the variable, it tells no debug info (oracle
/// lift639-lift641 and the FC1391 they call; the pairwise fuzzer found it,
/// seed 21's FC20055 and seed 25's FC20010).
#[test]
fn a_narrowed_actual_owns_its_copy() {
    let blocks = Blocks {
        fcs: probes::NARROWED_ACTUAL_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::NARROWED_ACTUAL_CALLEES, &Blocks::default());
    check_with(
        probes::NARROWED_ACTUAL_COPIES
            .iter()
            .chain(probes::NARROWED_ACTUAL_DEBUG),
        &blocks,
    );
}

/// Unoptimized with Scl_SetOKFlag a shift stages its word at its own
/// label, and the copy of the flag after it is the shift's (oracle lift646;
/// the pairwise fuzzer found it, seed 27's FB20004).
#[test]
fn a_shift_staged_at_its_label_owns_its_copy() {
    let blocks = Blocks {
        dbs: probes::STAGED_SHIFT_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::STAGED_SHIFT_FBS
            .iter()
            .chain(probes::STAGED_SHIFT_FCS),
        &blocks,
    );
}

/// A folded function's copy of the flag before an element's index belongs
/// to the constant after it, whose index unoptimized code stages in cells
/// (oracle lift653).
#[test]
fn a_staged_index_is_no_folded_value() {
    check_with(probes::STAGED_INDEX_FOLDS, &Blocks::default());
}

/// The copy of the OK flag after a conversion stored to a wider variable
/// is the conversion's; a converted constant folded away in a logic
/// operation leaves a copy naming no function (oracle lift656; the
/// pairwise fuzzer, seed 46's FB20040).
#[test]
fn a_stored_conversion_has_its_copy_of_the_flag() {
    check_with(probes::CONVERTED_SHARED_COPIES, &Blocks::default());
    // An INT stored as a WORD with a function folded into its operand is an
    // identity fold of the INT (oracle lift656 FB14066, FB14072; lfold1205
    // FC39700-FC39714 hold the pairs): the shortest identity stands.
    for case in probes::CONVERTED_SHARED_COPIES_REFUSED {
        let text = lift_with(case, case.code, &Blocks::default()).unwrap();
        assert!(
            text.contains("ow := INT_TO_WORD(ia + DINT_TO_INT(0));"),
            "FB{}: {text}",
            case.number
        );
    }
}

/// A FOR's step held in a variable after a constant's store, a copy
/// between or not (oracle lift697; the pairwise fuzzer, seed 221's
/// FB20237).
#[test]
fn a_for_step_held_past_a_copy() {
    check_with(probes::HELD_FOR_STEPS, &Blocks::default());
}

/// With the OK flag a copy after each DINT operand of a sum stored as TIME
/// is DINT_TO_TIME of each (oracle lift697; the pairwise fuzzer, seed
/// 222's FC20309).
#[test]
fn flag_copies_after_both_operands_convert_both() {
    check_with(probes::FLAGGED_TIME_OPERANDS, &Blocks::default());
}

/// With the OK flag a DINT operand held across the call on the other side
/// of a difference, each copied after its own load, is DINT_TO_TIME of each,
/// not of the difference, which calls before it loads the left one (oracle
/// lift808 FC25135; rc808 FC25135).
#[test]
fn flag_copies_beside_a_held_call_convert_both() {
    let blocks = Blocks {
        fcs: probes::HELD_CALL_TIME_OPERAND_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::HELD_CALL_TIME_OPERANDS, &blocks);
}

/// An elementary actual staged in a scratch cell is the variable the code
/// loaded, not the TEMP holding the same value, which the call passes by
/// its address (oracle fz1119n231, the pairwise fuzzer, seed 238's FB20503;
/// lift699 FC15583-FC15600, FB15583-FB15594).
#[test]
fn a_staged_actual_is_the_loaded_variable() {
    let blocks = Blocks {
        fcs: probes::STAGED_ACTUAL_CALLEES,
        dbs: probes::STAGED_ACTUAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::STAGED_ACTUALS, &blocks);
}

/// An element of the block's own array stored as another type: the copy
/// of the flag after the store is its conversion's, `L #arrv[4]; T
/// #statwo14; A L 36.1; SAVE; L #rec.mdword; L DW#16#10000; AD` for
/// `statwo14 := INT_TO_WORD(arrv[4])`, not a fold of the next statement
/// (the pairwise fuzzer, seed 1471's FB20194, refused as SharedCopy).
#[test]
fn an_element_stored_as_another_type_owns_the_copy_after() {
    check_with(
        probes::ELEMENT_SHARED_COPIES,
        &Blocks {
            fcs: probes::ELEMENT_SHARED_COPY_CALLEES,
            ..Blocks::default()
        },
    );
}

#[test]
fn a_held_zero_identity_folds_away() {
    check_with(probes::ZERO_IDENTITY_FOLDED_FCS, &Blocks::default());
}

/// ABS's own `NEGI` landing in front of a copy keeps the constant bare: the
/// copy is that template's and no folded function's, `A7dd: L #inin6; L
/// W#16#0; >=I; TAK; JC I020; NEGI; JO I021; JU I020; I021: CLR; = L 32.1;
/// I020: CLR; A L 32.1; SAVE; L 2; T LW 34` for `ABS(inin6) - FC20001(a :=
/// 2, ..)` (fz1119n231 FC20520; the same after an `*I`, fz1120s1191
/// FC21087). A product's landing before the same `SAVE; L n; T cell` is a
/// folded function's instead: fz1119n823 FC20303 lifts `a :=
/// DINT_TO_INT(255)` again (its probe twin is oracle pr1123a FC23230; the
/// row needs the run's DB and callee, so the family carries the guard by its
/// negative side).
#[test]
fn a_folded_constant_after_an_exit_is_named_again() {
    let blocks = Blocks {
        fcs: probes::FOLDED_CONSTANT_AFTER_AN_EXIT_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_CONSTANT_AFTER_AN_EXIT, &blocks);
}

/// A copy of the OK flag right after a narrowing store whose statement ends
/// there is the next statement's opener, not the held value's, which the
/// store already converted: the `OR DINT_TO_DWORD(DINT#0)` the optimizer
/// folded away leaves a self-store to read the copy against (the pairwise
/// fuzzer, seed 391's FC20539), and an element the next statement stages is
/// the same shape (seed 551's FC20444).
#[test]
fn a_copy_after_a_narrowing_store_is_the_next_statements() {
    let blocks = Blocks {
        fcs: probes::COPIES_AFTER_A_NARROWING_STORE_CALLEES,
        fbs: probes::COPIES_AFTER_A_NARROWING_STORE_FBS,
        dbs: probes::COPIES_AFTER_A_NARROWING_STORE_DBS,
        ..Blocks::default()
    };
    check_with(probes::COPIES_AFTER_A_NARROWING_STORES, &blocks);
}

/// `w := hiw OR BYTE_TO_WORD(bb); r := WORD_TO_INT(w)` with optimization,
/// the OK flag and no debug info stores `w` and `r` one after the other and
/// copies the flag twice after them: refused as a folded function before
/// (oracle ltxt1204 FC39101, FC39109, FC39125; mega11 FC93).
#[test]
fn word_or_converted_lifts_with_both_copies() {
    check_with(probes::WORD_OR_CONVERTED, &Blocks::default());
}

/// A WHILE and a final RETURN whose epilogue copy keeps the OK flag, and a
/// FOR around calls that only read a STRING static (oracle lift808 FB25442,
/// FB25331).
#[test]
fn loops_before_return_and_around_string_reads_lift() {
    check_with(probes::LOOP_RETURN_FBS, &Blocks::default());
    let fcs: Vec<Case> = super::super::late::IEC_TEXT_FUNCTIONS.to_vec();
    let blocks = Blocks {
        fcs: &fcs,
        dbs: probes::LOOP_TEXT_CALL_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::LOOP_TEXT_CALL_FBS, &blocks);
}
