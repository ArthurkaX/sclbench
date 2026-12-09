//! Families of the options' checks: what `Scl_SetOKFlag`'s checks, taken
//! out before lowering, still tell about the source.

use super::super::*;

/// The range check of a DINT narrowed to INT shows the INT between:
/// `INT_TO_WORD(DINT_TO_INT(d))` checks the range where `DINT_TO_WORD(d)`
/// masks (oracle lift530: FC13044, in a condition FC13048; FC13045
/// DINT_TO_WORD, FC13046 in an arithmetic, FC13047 REAL_TO_INT and
/// DINT_TO_INT(ROUND()) beside it; found on fuzzed lift528 FB13027).
#[test]
fn narrowing_check_shows_the_int() {
    check_with(probes::NARROWED_INT, &Blocks::default());
}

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

/// The inner conversion without code of a chain copies the flag right
/// after its value, before the store or the outer one's check, and is
/// written out (oracle lift539: FC13122-FC13124, FC13126-FC13128,
/// liftgate5294; lift540: FC13129-FC13136, liftgate5295). Unoptimized
/// code stages it in an undeclared cell and copies after that store
/// (lift541: FC13137-FC13144, liftgate5297).
#[test]
fn chains_keep_their_inner_conversion() {
    check_with(probes::CONVERSION_CHAINS, &Blocks::default());
}

/// In a comparison the copy of the flag right after an operand's load is
/// that operand's conversion without code, also where the other operand
/// stays in ACCU1 from its store: `L #wv; T #tw; L #ix; SAVE; ==I` for `tw
/// := wv; IF tw = INT_TO_WORD(ix)` (oracle lift542 FC13145-FC13152, lift543
/// FC13153-FC13159, liftgate5299). A folded function whose operand the
/// compiler folds away entirely leaves a copy no constant takes and is
/// refused (lift544 FC13162, where the value is converted as it is stored;
/// the others are identity folds, `an_identity_fold_is_its_shortest_identity`).
#[test]
fn compared_operands_keep_their_conversion() {
    check_with(probes::COMPARED_RECASTS, &Blocks::default());
    // Two functions folded into an INT's operand, `SAVE; SAVE; L #ix`, are
    // two conversions of the identity (lift544 FC13162; lfold1205 FC39700).
    for case in probes::FOLDED_AWAY
        .iter()
        .filter(|case| case.number == 13162)
    {
        let text = lift_with(case, case.code, &Blocks::default()).unwrap();
        assert!(
            text.contains("ti := ix + DINT_TO_INT(INT_TO_DINT(0));"),
            "FC{}: {text}",
            case.number
        );
    }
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

/// TIME_TO_DINT of a TIME multiplied by a DINT, with and without
/// Scl_SetOKFlag and optimization (oracle lift672 FC14390-FC14404; seed
/// 67's FB20020).
#[test]
fn time_products_copy_the_flag_before_the_other_operand() {
    check_with(probes::TIME_PRODUCTS, &Blocks::default());
}

/// CHAR and BYTE through masks of BYTE_TO_CHAR and BYTE_TO_WORD (oracle
/// lift672 FC14410-FC14423; seed 70's FC20104).
#[test]
fn char_masks_lift_to_their_conversions() {
    check_with(probes::CHAR_MASKS, &Blocks::default());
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

/// BYTE_TO_WORD under a word's mask, a CHAR staged in a byte and two
/// copies before a STRUCT member's store (oracle lift674 FC14470-FC14484;
/// seed 71's FB20037, seed 74's FC20132).
#[test]
fn staged_char_masks_lift_to_their_conversions() {
    check_with(probes::STAGED_CHAR_MASKS, &Blocks::default());
}

/// A TIME converted to DINT after a computed operand swaps the
/// accumulators twice with Scl_CreateDebugInfo (oracle lift675
/// FC14490-FC14525; the pairwise fuzzer, seed 76's FB20061).
#[test]
fn swapped_times_are_their_conversion() {
    check_with(probes::SWAPPED_TIMES, &Blocks::default());
}

/// A jump lands on the load before the conversion its copy of the flag
/// stands for (oracle lift676b FC14530-FC14541; seed 78's FC20152).
#[test]
fn a_landing_load_keeps_its_conversion() {
    check_with(probes::LANDED_CONVERSIONS, &Blocks::default());
}

/// Unoptimized INT_TO_BYTE stages its INT_TO_WORD before the mask,
/// INT_TO_CHAR does not; optimized with the OK flag INT_TO_CHAR copies
/// right after its mask (oracle lift678 FC14724-FB14779; seeds 79 to 82:
/// FC20047, FC20056, FB20153).
#[test]
fn int_masks_tell_char_from_byte() {
    check_with(probes::INT_CHAR_MASKS, &Blocks::default());
    check_with(probes::INT_CHAR_MASK_FBS, &Blocks::default());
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

/// A mask's INT a wider instruction reads is the CHAR's CHAR_TO_INT that is
/// no code, so the mask is INT_TO_CHAR; a variable holding it stays the
/// holder, `t := CHAR_TO_INT(INT_TO_CHAR(i)); FC := INT_TO_DINT(t)` (oracle
/// lift742 FC16724-FC16726; seed 865's FC20417).
#[test]
fn a_mask_read_by_a_wider_type_is_the_char() {
    check_with(probes::MASKED_OPERANDS, &Blocks::default());
}

/// An identity on a STRUCT member is kept only with Scl_CreateDebugInfo
/// (oracle lift678 FC14700-FB14723; seed 81's FC20073).
#[test]
fn a_member_identity_shows_debug_info() {
    check_with(probes::MEMBER_IDENTITIES, &Blocks::default());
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
    for case in probes::LOOP_ENDS_AND_REREADS {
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

/// Two functions without code there and back between the numbers of a
/// DINT operation, staged and read back by unoptimized code, recompile
/// whichever they are (oracle lift678 FC14804-FC14810); both operands
/// staged are DINT_TO_TIME of each, also under TIME_TO_DINT (lift677
/// FC14641-FC14651, lift678 FC14820-FC14822; lift694), with the OK flag
/// each copies after its own staging, FC14821 (lift697 FC15523).
#[test]
fn staged_conversions_there_and_back_recompile() {
    check_with(probes::UNNAMED_STAGINGS, &Blocks::default());
}

/// One function without code staged for an operand of a DINT operation is
/// DINT_TO_TIME, the one such function from a DINT to a type SCL
/// multiplies by a number, adds or compares: the left factor beside a
/// plain DINT, `DINT_TO_TIME(ixd) * iyd`, both terms of a sum, the left a
/// composite staged once more, and both sides of a comparison, with the
/// OK flag or without (oracle lift678 FC14792-FC14802).
#[test]
fn a_staged_conversion_between_numbers_is_dint_to_time() {
    check_with(probes::STAGED_TIMES, &Blocks::default());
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

/// The STRING[1] the code builds is the literal; with the conversion's copy
/// of the flag before it, CHAR_TO_STRING of the character (oracle lq25a
/// FC50000-FC50024, lchs1205 FC39722-FC39772).
#[test]
fn a_char_string_with_a_copy_of_the_flag_is_the_conversion() {
    check_with(probes::CHAR_TO_STRING_CONSTANTS, &Blocks::default());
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
    check_with(probes::COMPARED_TRUES, &Blocks::default());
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
fn a_real_product_with_zero_shows_debug_info() {
    check_with(probes::REAL_KEPT_ZERO, &Blocks::default());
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
fn unoptimized_code_keeps_its_option() {
    check(probes::UNOPTIMIZED_FCS);
}

#[test]
fn unoptimized_code_loads_operands_in_source_order() {
    check(probes::UNOPTIMIZED_ORDER_FCS);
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
fn masked_narrowings_are_checks() {
    check(probes::MASKED_NARROWING_FCS);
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

/// Without `Scl_OptimizeObjectCode` an `ITD` right before its `DTR` is
/// INT_TO_REAL; the two functions go through a scratch cell (oracle lift503).
#[test]
fn unoptimized_int_to_real_lifts_as_one_function() {
    check(probes::INT_TO_REAL);
}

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

/// A RETURN in an IF ends the statement before its jump's landing, so the
/// copy of the flag after the landing is the next statement's fold,
/// optimized or not (oracle lift574 FC13359-FC13368).
#[test]
fn a_return_before_a_landing_ends_the_statement() {
    check_with(probes::RETURN_LANDING_FOLDS, &Blocks::default());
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
fn an_accumulator_reused_after_a_store_is_one_operand() {
    check_with(
        probes::REUSED_ACCU_FCS
            .iter()
            .chain(probes::REUSED_ACCU_FBS),
        &Blocks::default(),
    );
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

/// ACCU1 holds the variable a conversion without code was stored to: a
/// DINT constant passed as an INT, DINT_TO_TIME and TIME_TO_DINT (oracle
/// lift692; the pairwise fuzzer, seed 161's FC20443 and seed 164's FC20536).
#[test]
fn a_conversion_stored_is_held_as_the_variable() {
    let blocks = Blocks {
        fcs: probes::HELD_CONVERSION_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::HELD_CONVERSIONS, &blocks);
}

/// Scl_CreateDebugInfo reads a bit again after a CLR, after arithmetic and
/// after a comparison assigned, and a store held in ACCU1 across TRUNC or
/// RND (oracle lift693b; the pairwise fuzzer, seeds 189, 191, 196 and 198).
#[test]
fn debug_info_rereads_bits_and_stores() {
    check_with(probes::DEBUG_REREADS, &Blocks::default());
}

/// Scl_CreateDebugInfo keeps a zero dividend of an INT MOD whose divisor
/// was computed first (oracle lift693; the pairwise fuzzer, seed 195's
/// FC20517).
#[test]
fn a_zero_mod_of_a_computed_divisor_shows_debug_info() {
    check_with(probes::COMPUTED_DIVISOR_ZEROS, &Blocks::default());
}

/// A word logic with a constant after a narrowing that copies the OK flag
/// is a mask, which owns the copy (oracle lift694; the pairwise fuzzer,
/// seed 189's FC20271).
#[test]
fn a_mask_after_a_narrowing_owns_its_flag_copy() {
    check_with(probes::NARROWED_WORD_MASKS, &Blocks::default());
}

/// Unoptimized code stages both operands of a difference of conversions
/// without code (oracle lift694; the pairwise fuzzer, seed 183's FC20042).
#[test]
fn staged_operands_are_converted_both() {
    check_with(probes::STAGED_TIME_DIFFERENCES, &Blocks::default());
}

/// A DINT stored as an INT stays whole in ACCU1 for a DWORD's word logic
/// (oracle lift694; the pairwise fuzzer, seed 191's FB20332).
#[test]
fn a_held_dint_is_whole_for_word_logic() {
    check_with(probes::HELD_WHOLE_LOGIC, &Blocks::default());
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

/// A difference of a variable with itself computed without
/// Scl_CreateDebugInfo is of two conversions, no sign of the option
/// (oracle lift691; the pairwise fuzzer, seed 143's FC20337).
#[test]
fn a_converted_difference_is_of_two_conversions() {
    check_with(probes::CONVERTED_DIFFERENCES, &Blocks::default());
}

/// A CHAR stored as an INT: ACCU1 holds both, the INT passed on and the
/// CHAR compared; a BYTE's mask stored as an INT copies the OK flag after
/// the store (oracle lift690; the pairwise fuzzer, seed 132's FB20542 and
/// seed 134's FB20627).
#[test]
fn a_char_stored_as_an_int_is_held_as_both() {
    let blocks = Blocks {
        fbs: probes::HELD_CHAR_CALLEES,
        dbs: probes::HELD_CHAR_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_CHARS, &blocks);
}

/// A CHAR stored through two conversions without code in a row is still
/// the CHAR in ACCU1, so a comparison with what is no number is the
/// CHAR's (the pairwise fuzzer, seed 831's FB20358).
#[test]
fn a_char_stored_through_two_conversions_is_held_as_the_char() {
    let blocks = Blocks {
        fcs: probes::HELD_CHAR_CHAIN_CALLEES,
        fbs: probes::HELD_CHAR_CHAIN_FB_CALLEES,
        dbs: probes::HELD_CHAR_CHAIN_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_CHAR_CHAINS, &blocks);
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

/// A BOOL variable holding a constant is an operand of logic by its name
/// (oracle lift644; the pairwise fuzzer found it, seed 27's FC20020).
#[test]
fn a_held_constant_is_a_logic_operand_by_name() {
    check_with(probes::HELD_LOGIC_OPERANDS, &Blocks::default());
}

/// A constant a variable holds, converted by a mask, is that variable
/// (oracle lift681; the pairwise fuzzer found it, seed 90's FC20197).
#[test]
fn a_held_constant_under_a_mask_is_the_variable() {
    check_with(probes::HELD_MASKS, &Blocks::default());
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

/// A variable holding a constant is a shift's, NOT's, ABS's, SQRT's and
/// the minus's operand by its name (oracle lift652; the pairwise fuzzer
/// found it, seed 31's FB20045).
#[test]
fn a_held_constant_is_a_function_operand_by_name() {
    check_with(probes::HELD_FUNCTION_OPERANDS, &Blocks::default());
}

/// A sum a variable holds is that plain variable beside INT_TO_REAL
/// (oracle lift652; the pairwise fuzzer found it, seed 32's FC20060).
#[test]
fn a_held_sum_keeps_the_conversion_beside_it() {
    check_with(probes::HELD_COMPARED_CONVERSIONS, &Blocks::default());
}

/// A folded function's copy of the flag before an element's index belongs
/// to the constant after it, whose index unoptimized code stages in cells
/// (oracle lift653).
#[test]
fn a_staged_index_is_no_folded_value() {
    check_with(probes::STAGED_INDEX_FOLDS, &Blocks::default());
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
    check_with(probes::LOGIC_IDENTITIES, &Blocks::default());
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
    check(probes::ABSORBING_CONSTANTS);
}

#[test]
fn chars_bytes_and_times_convert_without_code() {
    check_with(probes::CHAR_BYTE_TIME, &Blocks::default());
}

#[test]
fn a_time_and_a_dint_convert_the_one_loaded_first() {
    check_with(probes::TIMED_OPERANDS, &Blocks::default());
}

#[test]
fn word_masks_narrow_to_words() {
    check_with(probes::WORDED, &Blocks::default());
}

#[test]
fn scalings_end_with_the_statement() {
    check_with(probes::ENDED_SCALINGS, &Blocks::default());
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

/// A FOR's step held in a variable after a constant's store, a copy
/// between or not (oracle lift697; the pairwise fuzzer, seed 221's
/// FB20237).
#[test]
fn a_for_step_held_past_a_copy() {
    check_with(probes::HELD_FOR_STEPS, &Blocks::default());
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

/// A copy of the OK flag after the store of a call's result makes the call
/// S5TIME_TO_TIME or TIME_TO_S5TIME; without the flag it stays a call
/// (mega upload FB92, FC291).
#[test]
fn a_flag_copy_after_a_call_result_is_a_time_conversion() {
    let blocks = Blocks {
        fcs: probes::CONVERSION_CALLEES,
        ..Blocks::default()
    };
    check_with(
        probes::CONVERSION_CALLS
            .iter()
            .chain(probes::UNFLAGGED_CONVERSION_CALLS),
        &blocks,
    );
}

/// A word of an ANY the code only moves to and from INT variables is an INT
/// member of a padded view, read and written with no conversion (mega
/// upload FC157); the word it reads as a WORD stays an ARRAY's element.
#[test]
fn a_view_word_moved_as_an_int_is_an_int_member() {
    let case = &probes::TYPED_VIEWS[0];
    let lifted = lift_with(case, case.code, &Blocks::default()).expect("FC157 lifts");
    for line in [
        "    value : INT;",
        "  cnt := tmp_overlay_2.value;",
        "  dbn := tmp_words[2];",
        "  tmp_overlay_2.value := n;",
    ] {
        assert!(
            lifted.lines().any(|text| text == line),
            "{line}
{lifted}"
        );
    }
    assert!(
        !lifted.contains("WORD_TO_INT") && !lifted.contains("INT_TO_WORD"),
        "{lifted}"
    );
}

/// A bare variable the code loads before a composite right operand is a
/// codeless function's argument, written as the round trip through the bit
/// string of its width; a plain one is loaded after it (oracle cc1125a).
#[test]
fn a_variable_loaded_before_a_composite_operand_is_converted() {
    check_with(probes::FUNCTION_FIRST, &Blocks::default());
}

/// The same rule in the pairwise fuzzer's blocks, one row for each of its
/// parts and one where each must keep out: a TIME goes through the DINT,
/// a widening of a variable and, with Scl_CreateDebugInfo, a conversion
/// without code of one are composite right operands, an array element is a
/// variable on the left; a TIME beside a bare variable, a widening of a
/// constant and an element loaded after the right operand are no
/// argument (fz1125s1601, recompiled equal in cfin1125d_r).
#[test]
fn a_variable_loaded_before_a_composite_operand_in_fuzz_blocks() {
    let blocks = Blocks {
        fcs: probes::FUNCTION_FIRST_FUZZ_CALLEES,
        fbs: probes::FUNCTION_FIRST_FUZZ_FBS,
        dbs: probes::FUNCTION_FIRST_FUZZ_DBS,
        ..Blocks::default()
    };
    check_with(probes::FUNCTION_FIRST_FUZZ_CALLEES, &Blocks::default());
    check_with(
        probes::FUNCTION_FIRST_FUZZ
            .iter()
            .chain(probes::FUNCTION_FIRST_FUZZ_KEPT_OUT),
        &blocks,
    );
}

/// The same rule for every kind of right operand: ABS, a REAL function, a
/// call, a shift under its conversion and a conversion without code of a
/// variable are evaluated before a plain variable; a call result loaded
/// before the left one's spill comes back makes both conversions'
/// arguments, through a TIME too; with Scl_SetOKFlag a pair's ABS copies
/// the flag twice and a sum reloads the left one without TAK (oracle
/// ord1126a, recompiled equal in ord1126a_r3n).
#[test]
fn a_variable_loaded_before_any_evaluated_operand_is_converted() {
    let blocks = Blocks {
        fcs: probes::FUNCTION_FIRST_KINDS_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::FUNCTION_FIRST_KINDS_CALLEES, &Blocks::default());
    check_with(probes::FUNCTION_FIRST_KINDS, &blocks);
}

/// The copies of the OK flag and the stagings a conversion without code
/// leaves tell which operands it converts: one copy beside each operand, two
/// after a value for a round trip, through a range check a TIME_OF_DAY and
/// through a WORD mask a DATE (oracle cc1125a; the recompile round
/// cc1125a_n4).
#[test]
fn copies_and_stagings_place_the_conversions_without_code() {
    check_with(probes::CODELESS_COPIES, &Blocks::default());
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

/// An FB's `VAR_OUTPUT` holding a constant across a branch is not kept
/// held when `TAK` brings the constant back from ACCU2 (oracle lift700,
/// lift701; the pairwise fuzzer, seed 236's FB20494).
#[test]
fn a_tak_after_a_branch_drops_a_held_output_constant() {
    check_with(probes::TAK_OUT_CONSTANTS, &Blocks::default());
}

/// `TAR2 LD ..` between an array bounds check and `TAK; T LD ..` keeps
/// the index in ACCU2, and a folded `BYTE` or `CHAR` conversion stored to a
/// variable unfolds from that variable's type (oracle lift702; the pairwise
/// fuzzer, seeds 236 and 238: FB20241, FC20313).
#[test]
fn folded_byte_conversions_and_tar2_element_spills() {
    let blocks = Blocks {
        fcs: probes::FOLDED_BYTE_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_BYTE_CONVERSIONS, &blocks);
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

/// Unoptimized code stages a TIME's TIME_TO_DINT before the negation
/// (the pairwise fuzzer, seed 390's FC20626).
#[test]
fn a_staged_time_negation_is_of_its_dint() {
    let blocks = Blocks {
        fcs: probes::NEGATED_TIME_DINT_CALLEES,
        dbs: probes::NEGATED_TIME_DINT_DBS,
        ..Blocks::default()
    };
    check_with(probes::NEGATED_TIME_DINTS, &blocks);
}

/// A TIME compared with a DINT a copy of the OK flag recasts is compared
/// with DINT_TO_TIME's (oracle lift722, lift722b; the pairwise fuzzer,
/// seed 736's FB20403).
#[test]
fn a_recast_beside_a_compared_time_is_dint_to_time() {
    check_with(probes::COMPARED_TIME_RECASTS, &Blocks::default());
}

/// A swap before a sum or a product of a value held in ACCU1 and a
/// conversion's argument shows the option (oracle lift724, lift724b; the
/// pairwise fuzzer, seed 748's FC20206).
#[test]
fn a_held_swap_shows_debug_info() {
    check_with(probes::HELD_SWAPS, &Blocks::default());
}

/// lift733c: a TEMP holding a BYTE the use widens keeps the widening, so the
/// lifted text prints the variable where the source stored it (the pairwise
/// fuzzer, seed 531's FC20497).
#[test]
fn a_widening_of_a_held_byte_names_the_variable() {
    check_with(probes::HELD_WIDENINGS, &Blocks::default());
}

/// lift734: a store of two conversions without code in a row leaves ACCU1
/// holding the variable (the pairwise fuzzer, seed 399's FB20328).
#[test]
fn a_store_of_two_codeless_conversions_is_held() {
    let blocks = Blocks {
        fcs: probes::HELD_COMPOSED_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::HELD_COMPOSED_STORES, &blocks);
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

/// A DINT staged into a WORD keeps its 32-bit stage when the source names
/// `DINT_TO_WORD`, and narrows at the first word stage when it names
/// `INT_TO_WORD(DINT_TO_INT(..))`; the two are different code, and only the
/// narrowing check's hint tells them apart (oracle lift745f FC16807 against
/// FC16827, the four blocks rc1121zg recompiled differently).
#[test]
fn a_dint_staged_in_a_word_is_the_sources_own_conversion() {
    let blocks = Blocks {
        dbs: probes::NARROWED_WORD_SINKS_DBS,
        ..Blocks::default()
    };
    check_with(probes::NARROWED_WORD_SINKS, &blocks);
    check_with(
        probes::NARROWED_WORD_SINKS_FBS,
        &Blocks {
            fcs: probes::NARROWED_WORD_SINKS_CALLEES,
            ..blocks
        },
    );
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

/// A DINT staged twice before its word stage into a variable is
/// DINT_TO_WORD's, which narrows at the store, `T LD 8; L LD 8; T LD 8; L
/// LD 8; T LW 8; L LW 8; T #rec.mword` (oracle lift745b FC16865, FC16866;
/// the pairwise fuzzer, seed 1471's FC20716); staged once it is
/// `INT_TO_WORD(DINT_TO_INT(..))` (lift745a FC16825, FC16826).
#[test]
fn a_dint_staged_twice_is_dint_to_word() {
    check_with(
        probes::TWICE_STAGED_WORD_SINKS,
        &Blocks {
            fcs: probes::TWICE_STAGED_WORD_SINK_CALLEES,
            ..Blocks::default()
        },
    );
}

/// A DINT staged twice before its word stage and compared with a WORD is
/// DINT_TO_WORD's, `T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L #inwo26; L
/// LW 8; ==I` (oracle lift745b FC16867, FC16868, FC16907, FC16908, round
/// c40); the word staged twice is `INT_TO_WORD(DINT_TO_INT(..))`
/// (FC16887, FC16888).
#[test]
fn a_dint_compared_with_a_word_is_dint_to_word() {
    check(probes::COMPARED_WORD_SINKS);
}

/// The same beside a WORD constant on either side, `T LW 2; L W#16#F0F0;
/// L LW 2; ==I` and `T LW 2; L LW 2; L W#16#F0F0; ==I` (oracle pr1124f
/// FC24400-FC24407, FC24416-FC24423).
#[test]
fn a_dint_compared_with_a_word_constant_is_dint_to_word() {
    check(probes::CONSTANT_COMPARED_WORD_SINKS);
}

/// An INT compared with a WORD constant is staged once more for the
/// INT_TO_WORD the comparison takes, `T LW 2; L LW 2; T LW 2; L LW 2; L
/// W#16#F0F0; ==I` for `INT_TO_WORD(DINT_TO_INT(..)) = W#16#F0F0`, and
/// that staging is no conversion the source left unnamed (oracle pr1124f
/// FC24408-FC24415).
#[test]
fn an_int_compared_with_a_word_constant_is_staged_for_int_to_word() {
    check(probes::CONSTANT_COMPARED_WORD_STAGINGS);
}

/// A DINT staged into a DWORD cell that only ever goes on to the byte mask
/// is that mask's own DINT_TO_BYTE, with no invented link in front of it:
/// `DB20000.gbyte := DINT_TO_BYTE(d - d)` and the source's own
/// `DWORD_TO_BYTE(DINT_TO_DWORD(d - d))` compile to the same bytes, so the
/// mask is the only evidence and the shortest chain is the right text
/// (oracle lift745d FC16935 against FC16945).
#[test]
fn a_dint_going_only_to_a_byte_mask_is_that_masks_conversion() {
    let blocks = Blocks {
        dbs: probes::MASKED_BYTE_SINKS_DBS,
        ..Blocks::default()
    };
    check_with(probes::MASKED_BYTE_SINKS, &blocks);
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

#[test]
fn a_held_zero_identity_folds_away() {
    check_with(probes::ZERO_IDENTITY_FOLDED_FCS, &Blocks::default());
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

/// A TIME made from a DINT takes no code, so at `Scl_SetOKFlag:='y'` the flag
/// copy its function made is all the code keeps of it, and `L T#5MS` is
/// `DINT_TO_TIME(DINT#5)`: `oxt := DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5)`
/// is `..; L T#5MS; +D; SAVE` (oracle lift678 FC14817, seed 1076's FC20216).
/// Without the fold named, the constant belongs to no function and the block
/// is refused `FoldedFunction`.
#[test]
fn a_folded_time_names_its_conversion() {
    check_with(probes::FOLDED_TIME_FCS, &Blocks::default());
}

/// The pair that proves the copy is the function's and not the literal's:
/// FC14817 and FC14816 are one source at `Scl_SetOKFlag:='y'` and `'n'`, and
/// only the first has `CLR; A L 14.2; SAVE` before its `L T#5MS`. Without the
/// option the literal lifts as it stands, `DINT_TO_TIME(ixd) + T#5MS`.
#[test]
fn a_time_literal_without_the_option_keeps_its_spelling() {
    check_with(probes::FOLDED_TIME_WITHOUT_THE_OPTION, &Blocks::default());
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

/// A BYTE widened by its DWORD mask loaded before the WORD it is compared
/// with is the comparison's argument, `L #w; L #b; AD DW#16#FF; TAK; TAK;
/// <>I` for `w <> BYTE_TO_WORD(b)`, so both operands are widened BYTEs and
/// the comparison is the WORD's (oracle fz1120s1191 FB21002).
#[test]
fn a_byte_widened_into_a_comparison_keeps_its_order() {
    let blocks = Blocks {
        fbs: probes::BYTE_WIDENED_INTO_A_COMPARISON_CALLEES,
        dbs: probes::BYTE_WIDENED_INTO_A_COMPARISON_DBS,
        ..Blocks::default()
    };
    check_with(probes::BYTE_WIDENED_INTO_A_COMPARISON, &blocks);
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

/// A comparison's right operand held by a store and brought back by `TAK` is
/// no load, so with the option the conversion is the left operand's (oracle
/// lift800 FB18983, FB19007, FC19047).
#[test]
fn a_held_right_operand_keeps_the_left_conversion() {
    check_with(probes::COMPARED_HELD_RIGHT, &Blocks::default());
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

/// An operand the source converts itself beside a TIME is no
/// DINT_TO_TIME's argument, even with Scl_CreateDebugInfo's `TAK; TAK`
/// (oracle fz1119n135 FB20123, fz1119n151 FC20376, fz1121s951 FC21440).
#[test]
fn a_converted_operand_is_no_time_argument() {
    let blocks = Blocks {
        fcs: probes::CONVERTED_TIME_OPERANDS_CALLEES,
        fbs: probes::CONVERTED_TIME_OPERANDS_CALLEES,
        dbs: probes::CONVERTED_TIME_OPERANDS_DBS,
        ..Blocks::default()
    };
    check_with(probes::CONVERTED_TIME_OPERANDS, &blocks);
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

/// The TIME operand ACCU1 holds from a store is not evaluated for the
/// operation, so it is the source's left operand, and the DINT beside it is
/// DINT_TO_TIME's argument (oracle fz1122s1431 FB21156, fz1121s1031 FC20957).
#[test]
fn a_held_time_operand_is_the_left_one() {
    let blocks = Blocks {
        fcs: probes::HELD_OPERAND_TIMES_CALLEES,
        fbs: probes::HELD_OPERAND_TIMES_FB_CALLEES,
        dbs: probes::HELD_OPERAND_TIMES_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_OPERAND_TIMES, &blocks);
}

/// The same where the DINT is the loaded one: the held TIME stays on the
/// right and the conversion on the left (oracle fz1121s1031 FC20957).
#[test]
fn a_held_time_operand_keeps_the_conversion_left() {
    let blocks = Blocks {
        fcs: probes::HELD_OPERAND_TIMES_OTHER_CALLEES,
        fbs: probes::HELD_OPERAND_TIMES_OTHER_FB_CALLEES,
        dbs: probes::HELD_OPERAND_TIMES_OTHER_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_OPERAND_TIMES_OTHER, &blocks);
}

/// TIME_OF_DAY plus a TIME whose operands the source wrote as conversions
/// without code: `DINT_TO_TOD(ixd) + ixt` is the template's own `+D; ..;
/// MOD; ..; +D` on two plain DINTs, so the pair is read back as the
/// conversions the source wrote — the only thing that chooses the template
/// (oracle lift678 FC14812, FC14814, FC14815). FC14813 has
/// Scl_SetOKFlag's range check in front of the conversion, `PUSH; AD
/// DW#16#80000000; TAK; JP c; L DW#16#5265BFF; <=D; TAK; JC b`, dropped
/// with the other error exits; it names the conversion, which a comparison
/// of two such DINTs does not (lift808 FC25120).
#[test]
fn a_day_arith_reads_the_conversions_the_source_wrote() {
    check(probes::DAY_ARITH_CONVERSIONS);
}

/// Sums and differences of DINT_TO_TIME, DINT_TO_TOD and DINT_TO_DATE, which
/// have no code: the order the operands are loaded in and spilled, a DINT
/// held across a call, the DATE template's word operands, the copies of the
/// OK flag and DINT_TO_TOD's range check staged by unoptimized code (oracle
/// cdur1125a, each block recompiled equal in cdur1125d_r). A constant the
/// compiler folded is no computed operand, `L #a; L L#70000; +D` for `a +
/// ROUND(70000.0)` (lift739 FC16647, FC16648).
#[test]
fn duration_arithmetic_reads_the_conversions_from_the_load_order() {
    let blocks = Blocks {
        fcs: probes::DURATION_ARITH_CALLEES,
        fbs: probes::DURATION_ARITH_FB_CALLEES,
        dbs: probes::DURATION_ARITH_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::DURATION_ARITH
            .iter()
            .chain(probes::DURATION_ARITH_PLAIN),
        &blocks,
    );
}

/// A BOOL's 0 or 1 and a BLOCK_DB's number are each a word, so
/// Scl_SetOKFlag's `AD DW#16#FFFF` over the template is the conversion
/// widened: `on := WORD_TO_DINT(BOOL_TO_WORD(xv))` is `A #xv; JC ..; L
/// W#16#0/1; ..; SAVE; AD DW#16#FFFF; T #on`, and the same source
/// unoptimized stages the template in a word first, which the WORD arm
/// already widens (oracle pr1123u FC23663 against FC23683; FC23661 and
/// FC23681 for the BLOCK_DB).
#[test]
fn a_bool_or_a_block_db_masked_is_its_word_widened() {
    check(probes::BOOL_AND_BLOCKDB_MASKS);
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

/// STRING_TO_CHAR and CHAR_TO_STRING touch the first double word of a
/// STRING, `SRW 8; AW W#16#FF` and `SLW 8; ..; AD DW#16#FF0000FF; OD
/// DW#16#10000; OD`, whatever its capacity and where it lives; the
/// length check Scl_SetOKFlag adds to the first (`SRD 16; AW W#16#FF; L
/// W#16#1; ==I; A flag; = flag`) is taken out (oracle lstr1204).
#[test]
fn string_chars_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_CHARS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_CHARS, &blocks);
}

/// `t := arr[i]` of an FC's ARRAY OF STRING formal (oracle lsta1204) used to
/// lift as `arr[1]`, the index lost with the pointer.
#[test]
fn string_pick_lifts_to_its_functions() {
    check_with(probes::STRING_PICK, &Blocks::default());
}

/// The compiler's STRING copy loop with an element of an ARRAY OF STRING
/// formal at a variable index as one end, `pk := arr[i]` and `arr[i] :=
/// msg` (oracle lsta1204): the loop's pointers are computed again from the
/// formal's and the index offset, and the block was refused.
#[test]
fn string_element_lifts_to_its_functions() {
    check_with(probes::STRING_ELEMENT, &Blocks::default());
}

/// The same copy loop with an element of a global DB's ARRAY OF STRING at a
/// variable index: the offset in bits is the element's address in the DB, and
/// the element is told from the DB's own layout (oracle lsta1204c).
#[test]
fn string_element_of_a_db_lifts_to_its_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_ELEMENT_DB_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_ELEMENT_DB_FCS, &blocks);
}

/// A STRING literal stored into an element of an ARRAY OF STRING at a variable
/// index, and an element copied to an element: the header and the characters
/// are stores through AR1 at their offsets in the element, told from the
/// scalar array of the same DB by the address in AR1 (oracle lstl1204).
#[test]
fn string_literal_into_an_element_lifts_to_its_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_LITERAL_ELEMENT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_LITERAL_ELEMENT_FCS, &blocks);
    check_with(probes::STRING_LITERAL_ELEMENT_FBS, &blocks);
}

/// An FB's own STRING copied to an element of a global DB's ARRAY OF STRING at
/// a variable index, optimized: the static's ANY is the instance register plus
/// its offset (oracle lacc1204 FB7105).
#[test]
fn an_instance_string_into_a_db_element_lifts_to_its_function() {
    let blocks = Blocks {
        dbs: probes::STRING_ELEMENT_INSTANCE_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_ELEMENT_INSTANCE_FBS, &blocks);
}

/// A whole row of STRUCTs in an element of an ARRAY OF STRUCT copied by SFC 20,
/// `DB.stations[2].valves := DB.stations[1].valves`, was refused as a call
/// parameter: the row is a place of its own, whose declared shape is compared
/// on both sides (oracle lblk1204b, mega11 FC152).
#[test]
fn struct_rows_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ROWS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ROWS, &blocks);
}

/// An ARRAY OF STRUCT member of an element of an ARRAY OF STRUCT copied by
/// unrolled double-word moves lifts as one copy of the member
/// (`rows[2].cells := rows[0].cells`), not as separate `DD` moves (oracle
/// lstc1204b FC36x06, FC36x08, FC36x10, VM round lsx1204b).
#[test]
fn struct_array_members_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ARRAY_MEMBERS_DBS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ARRAY_MEMBERS, &blocks);
}

/// A STRUCT with STRING members copied whole by double-word moves lifted
/// as a refusal (`Mixed`): the STRING members are leaves of the copy at their
/// own offsets (oracle lstc1204b, mega11 FC204).
#[test]
fn struct_strings_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_STRINGS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_STRINGS, &blocks);
}

/// A STRING member of an element of an ARRAY OF STRUCT at a computed
/// subscript: the capacity store through AR1 and the SFC 20 name one element
/// (oracle lstd1204, mega11 FB307).
#[test]
fn struct_text_rows_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_TEXT_ROWS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_TEXT_ROWS, &blocks);
}

/// A STRING member of an element of an ARRAY OF STRUCT among an FB's statics:
/// the Max store through AR1 and the SFC 20 name one element (oracle
/// lacc1204 FB7110).
#[test]
fn struct_text_statics_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_TEXT_STATICS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_TEXT_STATICS, &blocks);
}

/// A byte of a STRING read outside a copy, its length, is a byte of an AT view
/// over the STRING the interface does not show (oracle lacc1204).
#[test]
fn a_string_byte_lifts_through_a_view_over_the_string() {
    check_with(probes::STRING_BYTE_VIEW_FCS, &Blocks::default());
    check_with(probes::STRING_BYTE_VIEW_FBS, &Blocks::default());
}

/// `w := hiw OR BYTE_TO_WORD(bb); r := WORD_TO_INT(w)` with optimization,
/// the OK flag and no debug info stores `w` and `r` one after the other and
/// copies the flag twice after them: refused as a folded function before
/// (oracle ltxt1204 FC39101, FC39109, FC39125; mega11 FC93).
#[test]
fn word_or_converted_lifts_with_both_copies() {
    check_with(probes::WORD_OR_CONVERTED, &Blocks::default());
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

/// The OK flag read again right after its assignment in optimized code shows
/// Scl_CreateDebugInfo (oracle lblk1204c FC37009, FC37013); the same sources
/// without it do not reload (FC37023, FC37027, which lift refuses as Eno).
#[test]
fn a_reloaded_ok_flag_shows_debug_info() {
    check_with(probes::OK_FLAG_REREAD, &Blocks::default());
}

/// A whole element of an ARRAY OF STRUCT with a STRING member copied by
/// double-word moves: the DB's STRING projection, which a variable index
/// uses, is a leaf of the copy too (oracle lstc1204b FC36233, FC36234,
/// FC36236 and their option sets; equal in the VM round lsx1204b).
#[test]
fn struct_text_elements_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_TEXT_ELEMENTS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_TEXT_ELEMENTS, &blocks);
}

/// A STRING formal copied to or from a DB STRING, an element of an ARRAY OF
/// STRING and a STRING member of an element of an ARRAY OF STRUCT: the length
/// clip of the compiler is the plain assignment (oracle lstf1204; a coverage
/// table, the family lifted already with the STRING element copies).
#[test]
fn string_formals_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_FORMALS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_FORMALS, &blocks);
}

/// STRING_TO_CHAR and CHAR_TO_STRING of an FB's STRING IN_OUT read and write
/// the double word at the instance byte of its pointer: the STRING's head
/// (oracle lstr1204 FB26057 to FB26223).
#[test]
fn an_fb_in_out_string_head_lifts() {
    check_with(probes::FB_IN_OUT_TEXT_HEAD, &Blocks::default());
}

/// A WHILE and a final RETURN whose epilogue copy keeps the OK flag, and a
/// FOR around calls that only read a STRING static (oracle lift808 FB25442,
/// FB25331).
#[test]
fn loops_before_return_and_around_string_reads_lift() {
    check_with(probes::LOOP_RETURN_FBS, &Blocks::default());
    let fcs: Vec<Case> = super::late::IEC_TEXT_FUNCTIONS.to_vec();
    let blocks = Blocks {
        fcs: &fcs,
        dbs: probes::LOOP_TEXT_CALL_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::LOOP_TEXT_CALL_FBS, &blocks);
}

/// An FC whose result is a DATE_AND_TIME, and a multi-instance called with
/// its caller's own statics as IN_OUT actuals (oracle lift808 FC25223,
/// FB25326).
#[test]
fn a_date_and_time_result_and_instance_actuals_lift() {
    check_with(probes::DT_RESULT_FCS, &Blocks::default());
    let blocks = Blocks {
        fbs: probes::INSTANCE_ACTUAL_FBS,
        ..Blocks::default()
    };
    check_with(probes::INSTANCE_ACTUAL_FBS, &blocks);
}

/// An SFC 20 between two rows of an ARRAY OF STRUCT whose RET_VAL the source
/// reads stays a call, not the assignment of the rows (oracle lstc1204b
/// FC36224, FC36324, FC36424, FC36524: `rd := SFC20(EN := go, ..)`; `IF ENO`).
#[test]
fn a_struct_row_move_whose_result_is_read_stays_a_call() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ROW_RESULT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ROW_RESULT, &blocks);
}

/// A sum or difference of two DINT_TO_TIME's with the right one a DB member
/// or an array element, unoptimized with the OK flag: the copy of the flag
/// after each staged operand is DINT_TO_TIME's, also past the `OPN DB` of
/// the member's load and the index staging of the element's (oracle lstg1204
/// FC39421-FC39493).
#[test]
fn a_staged_time_pair_with_a_db_operand_lifts() {
    let blocks = Blocks {
        dbs: probes::STAGED_TIME_PAIR_DBS,
        ..Blocks::default()
    };
    check_with(probes::STAGED_TIME_PAIR, &blocks);
}

/// Two DINTs compared under the debug marker lift as the DINT_TO_INT pair
/// (the DATE pair is the same code); a DINT beside an INT keeps the marker
/// on the INT, `DINT_TO_INT(d1) = WORD_TO_INT(INT_TO_WORD(i1))`, and with the
/// OK flag is the source's own text (oracle lnar1204 FC39452-FC39524).
#[test]
fn a_marked_pair_of_dints_lifts_and_a_dint_beside_an_int_keeps_the_marker() {
    check(probes::MARKED_PAIR);
    for case in probes::MARKED_PAIR_DATES {
        let text = lift_changed(case, |_| {}).expect("dates");
        assert!(text.contains("DINT_TO_INT("), "FC{}", case.number);
    }
    for (case, op) in probes::MARKED_PAIR_WORDED.iter().zip(["=", "<>"]) {
        let text = lift_changed(case, |_| {}).expect("worded");
        let want = format!("hit := DINT_TO_INT(d1) {op} WORD_TO_INT(INT_TO_WORD(i1));");
        assert!(text.contains(&want), "FC{}: {text}", case.number);
    }
}

/// An unoptimized `WORD_TO_INT(INT_TO_WORD(x))` held in its cell while the
/// right operand's address or member is computed lifts as the written
/// conversion (oracle lrt1205 FC39905, FC39977, FC40097).
#[test]
fn a_round_trip_held_beside_a_sum_lifts() {
    check(probes::HELD_ROUND_TRIP);
}

/// A conversion held while the other operand's code runs lifts as written,
/// the pair `WORD_TO_INT(INT_TO_WORD(x))` of an INT too: the plain variable
/// is loaded after that code (oracle lrt1205 FC40116-FC40150, lq17a
/// FC43000-FC43027).
#[test]
fn a_conversion_held_beside_a_sum_or_an_element_lifts() {
    check(probes::HELD_CAST_SUMS);
    check(probes::HELD_CAST_ELEMENTS);
}

/// A shift right after a constant's store shifts the variable: the compiler
/// keeps ACCU1, so `CHAR_TO_STRING(ch)` is `L B#16#7A; T #ch; SLW 8`, and the
/// literal would fold whole (oracle lchs1205 FC39741, FC39761).
#[test]
fn a_char_stored_then_shifted_lifts_as_its_variable() {
    check(probes::HELD_SHIFTED_FCS);
}
