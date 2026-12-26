use super::super::*;

#[test]
fn slice_probes_lift_to_their_sources() {
    check(probes::SLICE);
}

/// The earlier probes (oracle run lift1) that the slice covers. Where the
/// lifted text differs from the source, the lifted text recompiles to the
/// original bytes (lift gate run liftgate1).
#[test]
fn earlier_probes_lift_to_equivalent_sources() {
    check(probes::RECOMPILED);
}

/// The held-out set (oracle run lift3h), written apart from the slice and
/// first run once the rules were fixed: all three lifted without a change.
/// FC 1740's ELSE IF is now lifted as the ELSIF it compiles to as well
/// (liftgate63).
#[test]
fn held_out_probes_lift_to_their_sources() {
    check(probes::HELD_OUT);
}

/// BOOL logic (oracle runs lift4 and lift1 FC 1705): A/AN/O/X, NOT,
/// spills, comparisons, BOOL `=` by its bracket template. Every lifted text
/// recompiles to the original code (lift gate run liftgate3).
#[test]
fn bool_probes_lift_to_equivalent_sources() {
    check(probes::BOOL);
}

/// The BOOL held-out set (oracle run lift4h): 14 of 18 recompiled equal on
/// the first run; `<>` (FC 1783) and `=` over a spilled operand (FC 1784,
/// 1797) made the `=` rule a bracket template recognised at `)`.
#[test]
fn bool_held_out_probes_lift_to_equivalent_sources() {
    check(probes::BOOL_HELD_OUT);
}

/// A BOOL `<>` of a variable and a comparison checks the spilled
/// comparison in the source's order, on either side (oracle lift593
/// FC13621-FC13625, recompiled equal as liftgate5393).
#[test]
fn a_compared_equality_keeps_its_operands() {
    check(probes::COMPARED_EQUALITIES);
}

/// An operand widened to REAL after a composite other operand of a
/// comparison is an implicit widening; a conversion function runs first
/// (oracle lift600 FB13736-FB13747, lift601 FB13748-FB13762). Only the
/// part of a chain computed after the other operand is implicit.
#[test]
fn an_operand_widened_last_is_implicit() {
    check_with(probes::WIDENED_LASTS, &Blocks::default());
}

/// BOOL `<>` and `=` of two absolute bits read each bit twice through the
/// DB opened once; a DB is the same by its number (oracle lift602
/// FC13765-FC13774).
#[test]
fn an_absolute_equality_keeps_its_operands() {
    check_with(probes::ABSOLUTE_EQUALITIES, &Blocks::default());
}

/// A bit string constant stored into an INT member of a global DB is the
/// DB's absolute word: SCL folds `WORD_TO_INT(W#16#1)` to `L 1` (oracle
/// lift609 FC13847-FC13854).
#[test]
fn a_bit_string_into_a_db_number_is_absolute() {
    let blocks = Blocks {
        dbs: probes::ABSOLUTE_LITERALS_DBS,
        ..Blocks::default()
    };
    check_with(probes::ABSOLUTE_LITERALS, &blocks);
}

/// WORD_TO_INT of a global DB's absolute word has no code but the copy of
/// the OK flag, after the store or after the load inside an expression;
/// with an INT declared there it is that word read absolutely (oracle
/// lift612 FC13874-FC13876).
#[test]
fn a_copied_db_number_is_its_absolute_word() {
    let blocks = Blocks {
        dbs: probes::ABSOLUTE_READS_DBS,
        ..Blocks::default()
    };
    check_with(probes::ABSOLUTE_READS, &blocks);
}

/// A DB number a variable holds, opened by that variable: `OPN DB [LW 8]`
/// after `L #dbp; T #dnum; T LW 8` is `WORD_TO_BLOCK_DB(dnum)`, not the
/// formal itself (the mega project's FC156, recompiled).
#[test]
fn a_staged_block_db_number_is_the_variable_that_holds_it() {
    check_with(probes::MEGA_RECOMPILE_FCS, &Blocks::default());
}

/// A STRUCT assigned a STRUCT of one declared type, an element of an ARRAY OF
/// STRUCT at a computed index on one side, is the block move `dst := src`
/// with no staged result read (the mega upload's FB105).
#[test]
fn a_struct_element_copy_is_one_assignment() {
    let blocks = Blocks {
        fcs: probes::MEGA_COPY_CALLEES,
        sfbs: probes::SFB_BLOCKS,
        sfcs: probes::ANY_BLOCKS,
        dbs: probes::MEGA_COPY_DBS,
        ..Blocks::default()
    };
    check_with(probes::MEGA_COPY_FBS, &blocks);
}

/// A row of a multi-dimensional scalar ARRAY is one block move into an ARRAY
/// of the row's type (FC288), and a SHR with the OK flag keeps its count
/// check's `TAR1` before the shift (FC91): the mega upload.
#[test]
fn a_row_copy_and_a_checked_shift_lift() {
    check_with(probes::MEGA_DATA_FCS, &Blocks::default());
}

/// The mega upload's control-flow blocks: a backward GOTO under an IF (FC164),
/// the CASE of GOTOs (FC208), a RETURN as the last statement (FC210) and an
/// IF with ELSE before EXIT under `Scl_CreateDebugInfo` (FC431).
#[test]
fn mega_control_flow_blocks() {
    let blocks = Blocks {
        dbs: probes::MEGA_GAPS_DBS,
        ..Blocks::default()
    };
    check_with(probes::MEGA_CONTROL, &blocks);
}

/// FC208 of the same project as the oracle run mega11 compiled it from its
/// source, with the table of the labels of the source (`Lb1`, `Lb2` and `Fin`
/// are A002, A001 and A000 there): the GOTOs go to them by name.
#[test]
fn mega_case_of_gotos_with_named_labels() {
    let case = probes::MEGA_CONTROL
        .iter()
        .find(|case| case.number == 208)
        .expect("the table has FC208");
    let labels = [(1752, "A002"), (1764, "A001"), (1772, "A000")];
    let text = lift_labeled(case, &labels).expect("lifts");
    let tail = "  CASE IN0 OF\n    1: GOTO A002;\n    2: GOTO A001;\n  ELSE\n    GOTO A000;\n  END_CASE;\n  \
                A002:\n  OUT5 := 1;\n  GOTO A000;\n  A001:\n  OUT5 := 2;\n  A000:\n  ;\nEND_FUNCTION\n";
    assert!(text.ends_with(tail), "{text}");
}

/// A conversion to BOOL in an OR chain keeps the RLO of the terms before it
/// between the shift and the test (the mega upload's FC149).
#[test]
fn conversions_to_bool_in_an_or_chain() {
    let blocks = Blocks {
        dbs: probes::MEGA_GAPS_DBS,
        ..Blocks::default()
    };
    check_with(probes::MEGA_GAPS, &blocks);
}

/// A TIMER, a COUNTER and a block type are formals the declaration names, and
/// a call passes the number of a timer or counter actual, `pTmr := T59` is
/// `P#7.3` (the mega upload's FC217, FC279, FC280).
#[test]
fn timer_counter_and_block_formals_are_declared() {
    let blocks = Blocks {
        fcs: probes::MEGA_UPLOAD_OBJECTS_CALLEES,
        dbs: probes::MEGA_UPLOAD_OBJECTS_DBS,
        ..Blocks::default()
    };
    check_with(probes::MEGA_UPLOAD_OBJECTS, &blocks);
}

/// An index converted twice without code is a round trip through the other
/// type of its width, so the copies after the store are the held value's and
/// the DB member before it is the source's own, not an absolute read (oracle
/// lift611 FC13869, pr1123c FC23127-FC23132).
/// A converted operand of a comparison is the source's own conversion: with
/// no store between the load and the copy, the copy is the conversion's, so
/// both operands of `INT_TO_WORD(a[n].st) <> INT_TO_WORD(b[n].st)` print
/// converted (oracle lift611 FC13870), where the conversions on the index
/// stay the store's (FC13869).
#[test]
fn a_converted_operand_of_a_comparison_is_the_sources_own() {
    let blocks = Blocks {
        dbs: probes::ROUND_TRIP_INDEX_DBS,
        ..Blocks::default()
    };
    check_with(probes::ROUND_TRIP_INDEX, &blocks);
}

#[test]
fn a_round_trip_index_keeps_its_member() {
    let blocks = Blocks {
        dbs: probes::ROUND_TRIP_INDEX_DBS,
        ..Blocks::default()
    };
    check_with(probes::ROUND_TRIP_INDEX, &blocks);
}

/// A function SCL folds on a constant beside a TIME divides its DINT: the
/// constant it folded to is the INT under a widening, which `short` reads
/// like the plain constant it is (oracle pr1123f FC23147); without the fold
/// FC23148 divides the TIME as before, and a TIME the code computed itself
/// keeps its quotient (probe FC2893).
#[test]
fn a_folded_constant_beside_a_time_divides_its_dint() {
    check_with(probes::FOLDED_CONSTANT_DIVISOR, &Blocks::default());
}

/// An INT literal beside a TIME is widened by SCL, `L 2; ITD`, which no
/// `INT_TO_DINT(2)` is (the compiler folds it to `L L#2`): `t / 2` and `t *
/// 3` (oracle megaupl2 FC250, FC251).
#[test]
fn an_int_literal_beside_a_time_is_widened_by_scl() {
    let blocks = Blocks {
        fcs: probes::TIME_LITERAL_FACTORS,
        ..Blocks::default()
    };
    check_with(probes::TIME_LITERAL_FACTORS, &blocks);
}

/// An index the code takes from ACCU1 right after a store recast by
/// INT_TO_WORD is the INT stored, not WORD_TO_INT of the word (oracle
/// lift610 FC13864).
#[test]
fn an_index_after_a_recast_store_is_the_int() {
    let blocks = Blocks {
        dbs: probes::REUSED_INDEXES_DBS,
        ..Blocks::default()
    };
    check_with(probes::REUSED_INDEXES, &blocks);
}

/// A second copy of the flag after that store, which no constant takes,
/// is WORD_TO_INT of the word ACCU1 holds, the index the code takes from
/// it; a member's offset added before `LAR1` is no constant of the
/// statement (oracle lift610 FC13863, FC13865, FC13866).
#[test]
fn a_second_copy_after_a_recast_store_converts_the_word() {
    let blocks = Blocks {
        dbs: probes::REUSED_INDEXES_DBS,
        ..Blocks::default()
    };
    check_with(probes::REUSED_CONVERSIONS, &blocks);
}

/// The RLO spilled for the first operand of an AND or an OR is the
/// variable that holds it, also when that variable was just set to a
/// constant (oracle lift606 FB13813-FB13824).
#[test]
fn a_spilled_constant_is_its_holder() {
    check_with(probes::SPILLED_HOLDERS, &Blocks::default());
}

/// A real FB passed `Reset := FALSE` lifted as an output that
/// held FALSE from its own `CLR; = #out` earlier: same value, other code.
#[test]
fn a_reset_constant_is_not_its_holder() {
    let blocks = Blocks {
        fcs: probes::RESET_CONSTANTS_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::RESET_CONSTANTS_CALLEES, &Blocks::default());
    check_with(probes::RESET_CONSTANTS, &blocks);
}

#[test]
fn numeric_probes_lift_to_equivalent_sources() {
    check(probes::NUM);
}

#[test]
fn numeric_held_out_probes_lift_to_equivalent_sources() {
    check(probes::NUM_HELD_OUT);
}

/// Loops (oracle runs lift2 and lift6): WHILE, WHILE TRUE, REPEAT, FOR with
/// a constant or spilled end value and a constant step, EXIT, CONTINUE and
/// RETURN, through the compiler's threaded jumps and the dead `JU`s it
/// leaves. Every lifted text recompiles to the original code (lift gate
/// run liftgate8).
#[test]
fn loop_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::LOOP_DBS,
        ..Blocks::default()
    };
    check_with(probes::LOOP.into_iter().flatten(), &blocks);
}

/// The loop held-out set (oracle run lift7h): 17 of 18 lifted on the first
/// run; FC 1872 (CONTINUE and EXIT in the branches of an IF whose end is
/// the increment) made a jump followed by dead blocks a statement of its
/// own and the IF's end the last block its THEN's jump leads to.
#[test]
fn loop_held_out_probes_lift_to_equivalent_sources() {
    check(probes::LOOP_HELD_OUT);
}

/// CASE (oracle runs lift8 and lift2 FC 1712): values, lists, ranges,
/// negative labels, an expression as selector, no ELSE, nested CASE, CASE
/// in loops with EXIT and CONTINUE threaded straight from its `JC`s, a
/// DINT selector as DINT_TO_INT (FC 1904). Every lifted text recompiles
/// to the original code (lift gate runs liftgate8, liftgate18).
#[test]
fn case_probes_lift_to_equivalent_sources() {
    check(probes::CASE);
}

/// The CASE held-out set (oracle run lift9h): 10 of 11 lifted on the first
/// run; FC 1918 (a CASE in another CASE's ELSE) made a later arm the one
/// that reads the selector back from the scratch word the first test
/// wrote, not any test of the same selector.
#[test]
fn case_held_out_probes_lift_to_equivalent_sources() {
    check(probes::CASE_HELD_OUT);
}

/// DINT_TO_INT without an instruction in a comparison (oracle run lift21):
/// `==I` takes a DINT as `+I` does, a CASE spills the selector into a
/// word, in IF, WHILE, REPEAT, FOR bounds and BOOL assignments. Every
/// lifted text recompiles to the original code (lift gate liftgate18).
#[test]
fn narrow_probes_lift_to_equivalent_sources() {
    check(probes::NARROW);
}

/// The held-out set of DINT_TO_INT comparisons (oracle run lift22h): 12 of
/// 12 lifted on the first run and recompile to the original code (lift
/// gate liftgate18h).
#[test]
fn narrow_held_out_probes_lift_to_equivalent_sources() {
    check(probes::NARROW_HELD_OUT);
}

/// Calls of FCs (oracle run lift10): results in assignments, expressions,
/// conditions and other calls' arguments, temporaries passed by address,
/// outputs and in/outs copied out of the scratch area, a call in a FOR.
/// Every lifted text recompiles to the original code (lift gate run
/// liftgate9).
#[test]
fn call_probes_lift_to_equivalent_sources() {
    check(probes::CALL);
}

/// The call held-out set (oracle run lift11h): REAL and BOOL results,
/// functions without parameters, in/outs, calls in WHILE, CASE and ELSE.
/// 15 of 19 lifted to their sources on the first run; FC 1962 (`WHILE i <
/// FC1952()`) and FC 1964, 1965, 1967 (`n + FC1952()`) made a result in
/// the scratch area no spill: the calls run first, the expression reads
/// the results in its own order.
#[test]
fn call_held_out_probes_lift_to_equivalent_sources() {
    check(probes::CALL_HELD_OUT);
}

/// Temporary ARRAYs (oracle run lift12): constant and variable subscripts,
/// lower bounds 0 and 1, INT, DINT, REAL and BOOL elements, two
/// dimensions, elements in conditions, loops and calls. Every lifted text
/// recompiles to the original code (lift gate run liftgate11).
#[test]
fn array_probes_lift_to_equivalent_sources() {
    check(probes::ARRAY);
}

/// The array held-out set (oracle run lift13h): three dimensions, an
/// element as a subscript (`a[a[i]]`), computed subscripts (`a[i MOD 5 +
/// 1]`), elements in loops, conditions and CASE arms, REAL, DINT and BOOL
/// elements. All 17 lifted on the first run and recompile to the original
/// code (liftgate11).
#[test]
fn array_held_out_probes_lift_to_equivalent_sources() {
    check(probes::ARRAY_HELD_OUT);
}

/// FBs (oracle run lift14): formals and statics in the instance, reached
/// relative to AR2; static ARRAYs whose pointer adds the instance's
/// address (`TAR2; +D`); a call of an FC with AR2 kept across it. The
/// lifted texts recompile to the original code (liftgate14c; FB 1704, with
/// initial values, liftgate15).
#[test]
fn fb_probes_lift_to_equivalent_sources() {
    check_fbs(probes::FB, probes::FB_CALLEES);
}

/// The FB held-out set (oracle run lift15h, FB 1740 recompiled as lift15h2
/// with its output `any` renamed: with that name the compiler made no
/// block), written before any FB rule was tried on it: 15
/// of 16 lifted on the first run, FB 1736 after a call's result could be
/// assigned before its in/outs are copied back.
#[test]
fn fb_held_out_probes_lift_to_equivalent_sources() {
    check_fbs(probes::FB_HELD_OUT, probes::FB_HELD_OUT_CALLEES);
}

/// FBs with initial values (oracle runs lift16, lift16b): scalars of IN,
/// OUT and VAR, a zero one not marked in the record, ARRAYs as their runs
/// (`1, 3(0)`, `2(1.5), 2(-1.0)`, a partial `1, 2` of five). The lifted
/// texts recompile to the original code (liftgate15).
#[test]
fn init_probes_lift_to_equivalent_sources() {
    check_fbs(probes::INIT, &[]);
}

/// The held-out set of initial values (oracle run lift17h, FB 1782
/// recompiled as lift17h2 with its input `en` renamed), written before the
/// rule was tried on it: all nine lifted on the first run.
#[test]
fn init_held_out_probes_lift_to_equivalent_sources() {
    check_fbs(probes::INIT_HELD_OUT, &[]);
}

/// Calls of multi-instances (oracle run lift18): `u1 : FB 1790` and `v1 :
/// FB 1791`, inputs and in/outs as the call's arguments, outputs read as
/// `u1.q` before and after a call, calls in IF and FOR, one instance's
/// output as another's input. The lifted texts recompile to the original
/// code (liftgate16).
#[test]
fn multi_instance_probes_lift_to_equivalent_sources() {
    check_multi(probes::MULTI, probes::MULTI_CALLEES);
}

/// The held-out set of multi-instance calls (oracle run lift19h, FB
/// 1814-1825 calling FB 1810-1813), written before the rules were tried on
/// it. On the first run ten of sixteen lifted; refused were an instance
/// with a BOOL as its last formal (its size counted without that byte),
/// a BOOL in/out's copy whose RLO the code goes on using (`= #flg; = #g`),
/// a callee with an initial value and a nested multi-instance. All lift
/// since and recompile to the original code (liftgate16).
#[test]
fn multi_instance_held_out_probes_lift_to_equivalent_sources() {
    check_multi(probes::MULTI_HELD_OUT, probes::MULTI_HELD_OUT_CALLEES);
}

fn check_multi(cases: &[Case], callees: &[Case]) {
    for case in callees.iter().chain(cases) {
        match lift_fb_calling(case, case.code, &[], callees) {
            Ok(text) => assert_eq!(text, case.source, "FB {}", case.number),
            Err(error) => panic!("FB {}: {error}", case.number),
        }
    }
}

/// The blocks of oracle run lift20 calling FB 1830 and 1831 with their
/// instance DBs 1830-1832, and FB 1799 of lift18 calling FB 1790 with DB
/// 1790. The instance's members are `DB1830.q`; the code opens the DB
/// with `OPN DB 1830` before an access and moves it into the DI register
/// around the call. The rules come from these bytes; every lifted text
/// recompiles to the original code (lift gate liftgate17c).
#[test]
fn global_instance_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::GLOBAL_CALLEES,
        dbs: probes::GLOBAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::GLOBAL_CALLEES.iter().chain(probes::GLOBAL), &blocks);
}

#[test]
fn data_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::DATA_DBS,
        ..Blocks::default()
    };
    check_with(probes::DATA, &blocks);
}

/// Lift gate liftgate19: 10 of 10 on the first run.
#[test]
fn data_held_out_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::DATA_DBS,
        ..Blocks::default()
    };
    check_with(probes::DATA_HELD_OUT, &blocks);
}

/// Calls of FCs with a result, outputs and in/outs inside expressions,
/// conditions and loops, members of a data DB among the arguments (lift
/// gate liftgate20).
#[test]
fn data_call_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DATA_CALLEES,
        dbs: probes::DATA_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::DATA_CALLEES.iter().chain(probes::DATA_CALLS),
        &blocks,
    );
}

/// Members of STRUCTs, nested too, and ARRAY elements in a data DB, one and
/// two dimensions, BOOL packed (lift gate liftgate21; FC 2131's element at
/// a computed address since lift42, liftgate39); the held-out set calls FCs that write a DB directly
/// (liftgate22h: 13 of 13 on the first run).
#[test]
fn aggregate_member_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::AGGREGATE_HELD_OUT_CALLEES,
        dbs: probes::AGGREGATE_DBS,
        ..Blocks::default()
    };
    check_with(probes::AGGREGATE, &blocks);
    check_with(
        probes::AGGREGATE_HELD_OUT_CALLEES
            .iter()
            .chain(probes::AGGREGATE_HELD_OUT),
        &blocks,
    );
}

/// BYTE, WORD and DWORD: literals, word logic, NOT, comparisons, the
/// conversions without an instruction and those by a mask, formals and an
/// FB's initial values (lift gate liftgate23, 13 equal); shifts, rotations
/// and the conversions between a BOOL and a bit string, the templates of
/// BYTEs and WORDs among them (liftgate24).
#[test]
fn bit_string_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::BITS,
        ..Blocks::default()
    };
    check_with(probes::BITS, &blocks);
    check_with(probes::BITS_FB, &blocks);
    check_with(probes::SHIFT, &blocks);
}

/// The held-out lift31h and lift31h2 (liftgate25: 10 of 12 equal on the
/// first run; FC 2220 and 2227 put a spilled left operand of OR on the
/// right) and word logic over spills, lift32 (liftgate26, 23 equal with
/// the held-out sets).
#[test]
fn spilled_bit_string_probes_lift_to_equivalent_sources() {
    let blocks = Blocks::default();
    check_with(probes::SHIFT_HELD_OUT, &blocks);
    check_with(probes::SPILL, &blocks);
}

/// Shifts by a variable count, BYTE masks widened to WORD and DINT, and a
/// spilled INT widened as it is loaded back, lift186 and lift188
/// (liftgate180), and the held-out lift187h (3 of 3 equal on the first run,
/// liftgate181).
#[test]
fn shift_count_probes_lift_to_their_sources() {
    let blocks = Blocks::default();
    check_with(probes::SHIFT_COUNT, &blocks);
    check_with(probes::SHIFT_COUNT_HELD_OUT, &blocks);
}

/// STRUCTs and ARRAYs OF STRUCT held by value: members as variables, their
/// initial values in the declaration, lift33 (liftgate27, liftgate28) and
/// the held-out lift34h (11 of 11 equal on the first run, liftgate28). A
/// member is not what ACCU1 holds after `T`: FB 2271's `t.b := i * 2`.
#[test]
fn struct_probes_lift_to_their_sources() {
    let blocks = Blocks {
        fcs: probes::STRUCT_HELD_OUT,
        ..Blocks::default()
    };
    check_with(probes::STRUCT, &blocks);
    check_with(probes::STRUCT_HELD_OUT, &blocks);
}

/// ARRAYs of BYTE, WORD and DWORD, pointers whose constant the compiler
/// folded from lower bounds, constant subscripts and the offset in a
/// STRUCT (lift35, lift36; liftgate29 30 equal), the held-out lift37h (6 of
/// 8 equal on the first run, liftgate30) and the conversions its refusals
/// asked for (lift38, liftgate31). A two-dimensional ARRAY OF BOOL in L
/// (FC 2329) waited for the rows' layout (lift144, liftgate152).
#[test]
fn array_probes_lift_to_their_sources() {
    let blocks = Blocks::default();
    check_with(probes::INDEX, &blocks);
    check_with(probes::INDEX_HELD_OUT, &blocks);
    check_with(probes::CONVERT, &blocks);
}

/// A **DINT** subscript of a global DB's `ARRAY..OF STRUCT` element. An
/// INT subscript is widened with `ITD`, and the sum's term is the load
/// before it; a DINT one is loaded as it stands, so the load is the term —
/// an arm `sum` lacked, which refused every DINT index with
/// `ArrayIndex` (oracle pr1124e FC23004, FC23014 against FC23001, FC23013,
/// the same accesses with an INT index; `night/done/task-t6f-12.md`). The
/// lower bounds `1` and `-2` are the constants the compiler folds beside
/// it, so the DBs come with the cases.
#[test]
fn a_dint_subscript_of_a_db_array_lifts() {
    let blocks = Blocks {
        dbs: probes::DINT_INDEX_DBS,
        ..Blocks::default()
    };
    check_with(probes::DINT_INDEX_FCS, &blocks);
}

/// STRUCT formals of FCs: the callee binds AR1 to the actual (`L P##s;
/// LAR1; L W [AR1,P#0.0]; .. OPN DB; L D [AR1,P#2.0]; LAR1`), the caller
/// stages a pointer to a temp, a DB member or a static (lift39, a UDT in
/// lift39b; liftgate32, liftgate33 9 equal), the held-out lift40h (8 of 8
/// equal on the first run, liftgate34). An ARRAY in a formal STRUCT (FC
/// 2388) adds its subscript to AR1 (liftgate125).
#[test]
fn struct_formal_probes_lift_to_their_sources() {
    let blocks = Blocks {
        fcs: probes::FORMAL_CALLEES,
        dbs: probes::FORMAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::FORMAL_CALLEES.iter().chain(probes::FORMAL), &blocks);
    let held = Blocks {
        fcs: probes::FORMAL_HELD_OUT_CALLEES,
        dbs: probes::FORMAL_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::FORMAL_HELD_OUT_CALLEES
            .iter()
            .chain(probes::FORMAL_HELD_OUT),
        &held,
    );
}

/// ARRAY elements of global data DBs at computed addresses: `DBW
/// [AR1,P#0.0]` with the element's bit address in the DB (lift42), a BOOL
/// element beside a composite operand in the order of the source (lift43);
/// lift gate liftgate38 21 equal, the held-out lift44h 8 of 8 on the first
/// run (liftgate40).
#[test]
fn db_array_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::DB_ARRAY_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::DB_ARRAY
            .iter()
            .chain(probes::DB_ARRAY_LOGIC)
            .chain(probes::DB_ARRAY_HELD_OUT),
        &blocks,
    );
}

/// The members of an ARRAY OF STRUCT's elements, a STRUCT's size apart, in
/// a DB (lift45) and in L or the instance (lift45b): liftgate41 36 equal,
/// the held-out lift46h 6 of 6 on the first run (liftgate42). Nested
/// subscripts, `tabs[k].arr[i]`, `sx.rr[i].aa` (lift47): liftgate43 17
/// equal with lift45; the held-out lift48h 6 of 6 on the first run (liftgate44). A
/// two-dimensional static ARRAY OF STRUCT lifts since lift351/lift354.
#[test]
fn struct_array_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ARRAY_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::STRUCT_ARRAY
            .iter()
            .chain(probes::STRUCT_ARRAY_HELD_OUT)
            .chain(probes::NESTED)
            .chain(probes::NESTED_HELD_OUT),
        &blocks,
    );
}

/// Blocks reaching a global DB uploaded without its declaration text: its
/// members by their positional paths, which a source declaring the same
/// names compiles to the same code.
#[test]
fn positional_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::POSITIONAL_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::POSITIONAL.iter().chain(probes::POSITIONAL_HELD_OUT),
        &blocks,
    );
}

/// The STRUCT, ARRAY and ARRAY OF STRUCT members of instances (oracle run
/// lift51c): an instance takes the variables of the FB's own instance,
/// moved to where it starts. A pointer to an element has the instance's
/// start as its displacement, `DIW [AR1,P#4.0]` for `u2.qa[k]` with `u2`
/// at DI 4, `DBW [AR1,P#0.0]` for `DB2520.arr[i]`. Lift gate liftgate47.
#[test]
fn instance_aggregate_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::INSTANCE_CALLEES,
        dbs: probes::INSTANCE_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::INSTANCE_CALLEES.iter().chain(probes::INSTANCE),
        &blocks,
    );
}

/// The held-out set lift52h: five of five lifted on the first run
/// (liftgate48).
#[test]
fn instance_aggregate_held_out_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::INSTANCE_HELD_OUT_CALLEES,
        dbs: probes::INSTANCE_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::INSTANCE_HELD_OUT_CALLEES
            .iter()
            .chain(probes::INSTANCE_HELD_OUT),
        &blocks,
    );
}

/// M, I, Q and the periphery by absolute address, `M1.0`, `MW2`,
/// `PIW256`, lift56 (liftgate49, 3 equal), and the held-out lift57h (2 of 4
/// equal on the first run, liftgate50; FC 2573, refused for its
/// BYTE_TO_INT, equal once lift58 showed the conversion, liftgate52). Two
/// addresses that overlap, MD60 and M61.0, are two variables over the
/// same bytes (lift57h, liftgate267). An address stored is loaded again,
/// and the inputs may be written: lift59 (liftgate53).
#[test]
fn absolute_probes_lift_to_equivalent_sources() {
    check_with(probes::ABSOLUTE, &Blocks::default());
    check_with(probes::ABSOLUTE_HELD_OUT, &Blocks::default());
    check_with(probes::ABSOLUTE_WIDENED, &Blocks::default());
    check_with(probes::ABSOLUTE_STORED, &Blocks::default());
    check_with(probes::ABSOLUTE_REFUSED, &Blocks::default());
}

/// BYTE_TO_INT, BYTE_TO_DINT and WORD_TO_DINT by the mask that clears the
/// bit string above its width, INT_TO_DWORD by the one that clears the
/// INT's sign extension, DWORD_TO_INT without code: lift58 (liftgate51, 10
/// equal).
#[test]
fn widening_probes_lift_to_their_sources() {
    check_with(probes::WIDENING, &Blocks::default());
}

/// The arrays of two global DBs in one statement: an FC opens the second
/// in DI, `OPN DI 2601; L DIW [AR1,P#0.0]`, an FB in DB again; lift60
/// (liftgate54, 6 equal), the held-out lift61h 7 of 8 on the first run
/// (liftgate55: FB 2610 put `acc > 100` before the element beside it). An
/// element beside a comparison, lift62: liftgate56 16 equal with lift61h.
#[test]
fn two_db_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::TWO_DBS_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::TWO_DBS
            .iter()
            .chain(probes::TWO_DBS_HELD_OUT)
            .chain(probes::COMPARED),
        &blocks,
    );
}

/// A call's outputs copied into array elements by a constant index, BOOL,
/// INT and REAL, in the statics, a STRUCT, an ARRAY OF STRUCT and a DB:
/// lift65 (liftgate57, 7 equal), the held-out lift66h 8 of 8 on the first
/// run (liftgate57). An element by a variable index, whose pointer the
/// compiler computes before the call, and a temporary's element, passed
/// by its address, are refused.
#[test]
fn out_element_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::OUT_ELEMENT_CALLEES,
        dbs: probes::OUT_ELEMENT_DBS,
        ..Blocks::default()
    };
    check_with(probes::OUT_ELEMENT_CALLEES, &Blocks::default());
    check_with(
        probes::OUT_ELEMENT
            .iter()
            .chain(probes::OUT_ELEMENT_HELD_OUT),
        &blocks,
    );
}

#[test]
fn element_actual_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ELEMENT_ACTUAL_CALLEES,
        dbs: probes::ELEMENT_ACTUAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::ELEMENT_ACTUAL_CALLEES, &Blocks::default());
    check_with(
        probes::ELEMENT_ACTUAL
            .iter()
            .chain(probes::ELEMENT_ACTUAL_HELD_OUT),
        &blocks,
    );
}

/// Empty THEN and ELSE branches (`;`), ELSIF chains against IFs nested in
/// an ELSE, an element beside a condition and an FC's outputs loaded again
/// after a store: lift75, lift77, lift78, lift79, lift81 (liftgate60, 61,
/// 62, 64); the held-out lift76h 2 of 8 on the first run (liftgate59),
/// lift80h 8 of 10 (liftgate62: an ELSIF with ELSE in the chain lifted as
/// nested IFs).
#[test]
fn empty_branch_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::EMPTY_BRANCH_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::EMPTY_BRANCH
            .into_iter()
            .flatten()
            .chain(probes::EMPTY_BRANCH_HELD_OUT),
        &blocks,
    );
}

#[test]
fn time_probes_lift_to_equivalent_sources() {
    // FC 2879 calls FC 2866, FB 2878 holds an instance of FB 2877.
    let blocks = Blocks {
        fcs: probes::TIME,
        fbs: probes::TIME,
        ..Blocks::default()
    };
    check_with(probes::TIME, &blocks);
    // FB 2897 holds an instance of FB 2891.
    let held = Blocks {
        fbs: probes::TIME_HELD_OUT,
        ..Blocks::default()
    };
    check_with(probes::TIME_HELD_OUT, &held);
}

#[test]
fn block_db_probes_lift_to_equivalent_sources() {
    // FC 2939 calls FC 2930, FB 2942 and FB 2966 hold an instance of FB 2941.
    let blocks = Blocks {
        fcs: probes::BLOCK_DB,
        fbs: probes::BLOCK_DB,
        dbs: probes::BLOCK_DB_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::BLOCK_DB.iter().chain(probes::BLOCK_DB_HELD_OUT),
        &blocks,
    );
}

#[test]
fn real_bits_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::REAL_BITS,
        fbs: probes::REAL_BITS,
        dbs: probes::REAL_BITS_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::REAL_BITS.iter().chain(probes::REAL_BITS_HELD_OUT),
        &blocks,
    );
}

#[test]
fn absolute_db_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ABSOLUTE_DB,
        fbs: probes::ABSOLUTE_DB,
        dbs: probes::ABSOLUTE_DB_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::ABSOLUTE_DB
            .iter()
            .chain(probes::ABSOLUTE_DB_HELD_OUT),
        &blocks,
    );
}

#[test]
fn absolute_memory_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ABSOLUTE_MEMORY,
        fbs: probes::ABSOLUTE_MEMORY,
        ..Blocks::default()
    };
    check_with(
        probes::ABSOLUTE_MEMORY
            .iter()
            .chain(probes::ABSOLUTE_MEMORY_HELD_OUT),
        &blocks,
    );
}

#[test]
fn formal_element_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::FORMAL_ELEMENT,
        fbs: probes::FORMAL_ELEMENT,
        dbs: probes::FORMAL_ELEMENT_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::FORMAL_ELEMENT
            .iter()
            .chain(probes::FORMAL_ELEMENT_HELD_OUT),
        &blocks,
    );
}

/// Calls of FCs inside a chain of terms: an FB spills the RLO of the
/// terms before the call between `TAR2 LD n` and `UC`, `a <> 1 AND f(..)
/// < 15.0` is `..; <>I; ..; TAR2 LD 6; = L 0.2; UC FC 3180 ..; <R; A L
/// 0.2` (lift107 FB 3182), and a BOOL result is the right operand, `c AND
/// f(x := a)` (FB 3186). Lift gate liftgate97 (lift107) 10 equal; the
/// held-out lift108h 9 of 9 equal on the first run (liftgate98).
#[test]
fn call_chain_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::CALL_CHAIN,
        fbs: probes::CALL_CHAIN,
        ..Blocks::default()
    };
    check_with(probes::CALL_CHAIN, &blocks);
    let held = Blocks {
        fcs: probes::CALL_CHAIN_HELD_OUT,
        fbs: probes::CALL_CHAIN_HELD_OUT,
        ..Blocks::default()
    };
    check_with(probes::CALL_CHAIN_HELD_OUT, &held);
}

/// ABS of INT and DINT is a template, `L W#16#0; >=I; TAK; JC m; NEGI; m:`
/// (oracle lift109 FC 3200), with the RLO of the terms before it spilled
/// inside it in a chain (lift110h FC 3212); of REAL the instruction `ABS`
/// (FC 3202). CASE of an expression keeps the selector in the word written
/// last before the first test (lift111, lift110h FC 3216). Lift gate
/// liftgate99 (lift109) 10 equal, liftgate102 (lift111) 6; the held-out
/// lift110h 4 of 6 equal on the first run (liftgate100: FC 3212 and FC
/// 3216 refused), 6 of 6 after (liftgate101).
#[test]
fn abs_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ABS,
        fbs: probes::ABS,
        dbs: probes::ABS_DBS,
        ..Blocks::default()
    };
    check_with(probes::ABS, &blocks);
    let held = Blocks {
        fcs: probes::ABS_HELD_OUT,
        fbs: probes::ABS_HELD_OUT,
        dbs: probes::ABS_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::ABS_HELD_OUT, &held);
}

/// LIMIT, MAX, MIN and SEL, written inline by the compiler (oracle mega11).
#[test]
fn choice_probes_lift_to_their_sources() {
    check_with(probes::CHOICE, &Blocks::default());
}

#[test]
fn for_by_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::FOR_BY,
        fbs: probes::FOR_BY,
        dbs: probes::FOR_BY_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOR_BY, &blocks);
    let held = Blocks {
        fcs: probes::FOR_BY_HELD_OUT,
        fbs: probes::FOR_BY_HELD_OUT,
        dbs: probes::FOR_BY_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOR_BY_HELD_OUT, &held);
}

/// A call in a `FOR`'s `BY` or `TO`: SCL evaluates the header's expressions
/// before the loop, so the call's result is pending across the loop's own
/// counter setup (`L #n; L 1; T #i`), which is no statement of the source.
/// Oracle pr1123o (FC23501 `BY FC(x := s)`, FC23502 the plain `BY s`
/// control, FC23503 the call on the `TO` bound), and lift113 FC3246.
#[test]
fn a_call_in_a_for_header_lifts_into_the_header() {
    check(probes::FOR_HEADER_CALL_FCS);
}

/// Addresses computed before a call that may change their index: lift115,
/// lift116h and lift117 (liftgate109, 113, 115); the held-out lift116h 9 of
/// 11 on the first run (liftgate112: an element read after the call, FB
/// 3297 and FC 3301, was refused), lift118h 11 of 11 (liftgate114).
#[test]
fn stale_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::STALE,
        fbs: probes::STALE,
        dbs: probes::STALE_DBS,
        ..Blocks::default()
    };
    check_with(probes::STALE, &blocks);
    let held = Blocks {
        fcs: probes::STALE_HELD_OUT,
        fbs: probes::STALE_HELD_OUT,
        dbs: probes::STALE_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::STALE_HELD_OUT, &held);
}

/// AT views: the interface keeps no trace of them, the code reaches into
/// the variable they overlay (lift119, lift120; liftgate117 12 equal), the
/// held-out lift121h 6 of 6 equal on the first run (liftgate118). An FC
/// formal's view is reached through the formal's pointer
/// (`views_over_fc_formals_lift`).
#[test]
fn view_probes_lift_to_equivalent_sources() {
    let blocks = Blocks::default();
    check_with(probes::VIEW, &blocks);
    check_with(probes::VIEW_HELD_OUT, &blocks);
}

/// AT views over ARRAYs of scalars, which keep the ARRAY's dimensions and
/// split each element in one more: our probes lift183 with the held-out
/// lift184h, 3 of 3 that compiled on the first run (liftgate178).
#[test]
fn array_view_probes_lift_to_equivalent_sources() {
    check_with(probes::ARRAY_VIEW, &Blocks::default());
    check_with(probes::ARRAY_VIEW_HELD_OUT, &Blocks::default());
}

/// Calls of SFCs, by the record and declaration text of the SFC as copied
/// from the Standard Library, and call inputs an INT, DINT, DWORD or
/// widened value takes without code.
#[test]
fn sfc_probes_lift_to_equivalent_sources() {
    for cases in [probes::SFC, probes::SFC_HELD_OUT] {
        let blocks = Blocks {
            fcs: cases,
            sfcs: probes::SFC_BLOCKS,
            ..Blocks::default()
        };
        check_with(cases, &blocks);
    }
}

/// BCD conversions, `BTI`, `ITB`, `BTD`, `DTB` (lift126; liftgate124,
/// FC 3411's ARRAY IN_OUT liftgate128), the held-out lift127h 3 of 3 equal
/// on the first run (liftgate124).
#[test]
fn bcd_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::BCD,
        fbs: probes::BCD,
        dbs: probes::BCD_DBS,
        ..Blocks::default()
    };
    check_with(probes::BCD, &blocks);
    let held = Blocks {
        fcs: probes::BCD_HELD_OUT,
        fbs: probes::BCD_HELD_OUT,
        dbs: probes::BCD_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::BCD_HELD_OUT, &held);
}

/// ARRAY formals of FCs and IN_OUT STRUCTs and ARRAYs of FBs through their
/// pointers, and calls passing ARRAYs and STRUCTs to FCs, multi-instances
/// and instance DBs (lift128, lift130; liftgate125, liftgate126; lift102's
/// IN_OUT ARRAYs liftgate128), the held-out lift129h 4 of 4 equal on the
/// first run (liftgate127).
#[test]
fn array_formal_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ARRAY_FORMAL,
        fbs: probes::ARRAY_FORMAL,
        dbs: probes::ARRAY_FORMAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::ARRAY_FORMAL, &blocks);
    let held = Blocks {
        fcs: probes::ARRAY_FORMAL_HELD_OUT,
        fbs: probes::ARRAY_FORMAL_HELD_OUT,
        dbs: probes::ARRAY_FORMAL_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::ARRAY_FORMAL_HELD_OUT, &held);
}

/// ANY formals and temporaries: ANYs built to what the header and address
/// name, copied from ANY formals and temporaries and passed to FCs, SFC
/// 20, multi-instances and instance DBs (lift131, lift133, lift134, lift136;
/// liftgate129..131, liftgate133), the held-out lift135h 6 of 6 equal on
/// the first run (liftgate132). STRUCTs in STRUCTs of L and the instance
/// (lift137, liftgate134), the held-out lift138h 5 of 5 equal on the first
/// run (liftgate135).
#[test]
fn any_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY,
        fbs: probes::ANY,
        dbs: probes::ANY_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY, &blocks);
    let held = Blocks {
        fcs: probes::ANY_HELD_OUT,
        fbs: probes::ANY_HELD_OUT,
        dbs: probes::ANY_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_HELD_OUT, &held);
    for table in [probes::ANY_NESTED, probes::ANY_NESTED_HELD_OUT] {
        let nested = Blocks {
            fcs: table,
            fbs: table,
            sfcs: probes::ANY_BLOCKS,
            ..Blocks::default()
        };
        check_with(table, &nested);
    }
}

/// AT views of the mega project over a DATE_AND_TIME, an ANY formal and a
/// STRUCT formal.
#[test]
fn mega_view_probes_lift_to_their_sources() {
    check_with(probes::MEGA_VIEWS, &Blocks::default());
}

/// ANYs built through an AT view lift: its first byte through a view of
/// bytes (FC 3475, since lift257 FC4003, liftgate261 equal), and a STRUCT
/// view (FC 3474), whose `ptr` DWORD at byte 6 is a padded overlay's
/// `value` (the case of mega11 FC157, read there).
#[test]
fn anys_built_through_views_lift() {
    let blocks = Blocks {
        fcs: probes::ANY,
        fbs: probes::ANY,
        dbs: probes::ANY_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    for number in [3474, 3475] {
        let case = probes::ANY_REFUSED
            .iter()
            .find(|case| case.number == number)
            .expect("the probe is in the table");
        assert!(lift_with(case, case.code, &blocks).is_ok(), "FC {number}");
    }
}

/// Absolute I/Q/M actuals in ANY descriptors (oracle lift290, lift400; gate liftgate401).
#[test]
fn absolute_any_probes_lift_to_equivalent_sources() {
    check_fbs(probes::ABSOLUTE_ANY_CALLERS, probes::ABSOLUTE_ANY_CALLEES);
}

#[test]
fn dint_divisions_by_zero_type_their_left_constant() {
    check_with(probes::DINT_DIVISIONS, &Blocks::default());
}

#[test]
fn implicit_int_widening_before_dtr_is_int_to_real() {
    check_with(probes::INT_TO_REAL_FUSE, &Blocks::default());
}
