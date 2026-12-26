//! Conversions without code.
//!
//! Masks, narrowings and widenings, time and date arithmetic, and where the
//! copies and stagings place a conversion.

use super::super::super::*;

/// The range check of a DINT narrowed to INT shows the INT between:
/// `INT_TO_WORD(DINT_TO_INT(d))` checks the range where `DINT_TO_WORD(d)`
/// masks (oracle lift530: FC13044, in a condition FC13048; FC13045
/// DINT_TO_WORD, FC13046 in an arithmetic, FC13047 REAL_TO_INT and
/// DINT_TO_INT(ROUND()) beside it; found on fuzzed lift528 FB13027).
#[test]
fn narrowing_check_shows_the_int() {
    check_with(probes::NARROWED_INT, &Blocks::default());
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

/// CHAR and BYTE through masks of BYTE_TO_CHAR and BYTE_TO_WORD (oracle
/// lift672 FC14410-FC14423; seed 70's FC20104).
#[test]
fn char_masks_lift_to_their_conversions() {
    check_with(probes::CHAR_MASKS, &Blocks::default());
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
    check_with(
        probes::INT_CHAR_MASKS.into_iter().flatten(),
        &Blocks::default(),
    );
    check_with(probes::INT_CHAR_MASK_FBS, &Blocks::default());
}

/// A mask's INT a wider instruction reads is the CHAR's CHAR_TO_INT that is
/// no code, so the mask is INT_TO_CHAR; a variable holding it stays the
/// holder, `t := CHAR_TO_INT(INT_TO_CHAR(i)); FC := INT_TO_DINT(t)` (oracle
/// lift742 FC16724-FC16726; seed 865's FC20417).
#[test]
fn a_mask_read_by_a_wider_type_is_the_char() {
    check_with(probes::MASKED_OPERANDS, &Blocks::default());
}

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

/// The STRING[1] the code builds is the literal; with the conversion's copy
/// of the flag before it, CHAR_TO_STRING of the character (oracle lq25a
/// FC50000-FC50024, lchs1205 FC39722-FC39772).
#[test]
fn a_char_string_with_a_copy_of_the_flag_is_the_conversion() {
    check_with(probes::CHAR_TO_STRING_CONSTANTS, &Blocks::default());
}

#[test]
fn masked_narrowings_are_checks() {
    check(probes::MASKED_NARROWING_FCS);
}

/// Without `Scl_OptimizeObjectCode` an `ITD` right before its `DTR` is
/// INT_TO_REAL; the two functions go through a scratch cell (oracle lift503).
#[test]
fn unoptimized_int_to_real_lifts_as_one_function() {
    check(probes::INT_TO_REAL);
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

/// Unoptimized code stages both operands of a difference of conversions
/// without code (oracle lift694; the pairwise fuzzer, seed 183's FC20042).
#[test]
fn staged_operands_are_converted_both() {
    check_with(probes::STAGED_TIME_DIFFERENCES, &Blocks::default());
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
    check_with(probes::HELD_CHARS.into_iter().flatten(), &blocks);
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

/// A constant a variable holds, converted by a mask, is that variable
/// (oracle lift681; the pairwise fuzzer found it, seed 90's FC20197).
#[test]
fn a_held_constant_under_a_mask_is_the_variable() {
    check_with(probes::HELD_MASKS, &Blocks::default());
}

/// A sum a variable holds is that plain variable beside INT_TO_REAL
/// (oracle lift652; the pairwise fuzzer found it, seed 32's FC20060).
#[test]
fn a_held_sum_keeps_the_conversion_beside_it() {
    check_with(probes::HELD_COMPARED_CONVERSIONS, &Blocks::default());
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

/// A comparison's right operand held by a store and brought back by `TAK` is
/// no load, so with the option the conversion is the left operand's (oracle
/// lift800 FB18983, FB19007, FC19047).
#[test]
fn a_held_right_operand_keeps_the_left_conversion() {
    check_with(probes::COMPARED_HELD_RIGHT, &Blocks::default());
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
            .into_iter()
            .flatten()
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
