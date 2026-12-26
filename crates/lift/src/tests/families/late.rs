use super::super::*;

/// STRING leaves inside by-value STRUCTs (oracle lift362 FC8402 and
/// lift363 FC8501), with layout/capacity verified by the generated table.
#[test]
fn struct_string_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::STRUCT_STRING,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_STRING, &blocks);
}

/// Blocks compiled with `Scl_SetOKFlag` and `Scl_MonitorArrayLimits`:
/// their checks taken out and the options kept as the pragma (lift139,
/// lift140, lift141, lift141b; liftgate145-147), the held-out lift142h
/// and lift142k 4 of 6 equal on the first run (liftgate143, liftgate144;
/// FC 3540 and FB 3549 widen an INT without a function).

#[test]
fn ok_flag_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::OK_FLAG,
        fbs: probes::OK_FLAG,
        dbs: probes::OK_FLAG_DBS,
        ..Blocks::default()
    };
    check_with(probes::OK_FLAG, &blocks);
    let held = Blocks {
        fcs: probes::OK_FLAG_HELD_OUT,
        fbs: probes::OK_FLAG_HELD_OUT,
        ..Blocks::default()
    };
    check_with(probes::OK_FLAG_HELD_OUT, &held);
}

/// ARRAYs OF BOOL of two and three dimensions, each row filling whole
/// bytes, in DBs, FB statics and FC temporaries, with and without the
/// bounds checks (lift143, lift144, lift144b; liftgate148-150), the
/// held-out lift145 5 of 5 equal on the first run (liftgate151), and
/// lift70h's FBs, refused before (liftgate153).
#[test]
fn bool_array_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::BOOL_ARRAYS,
        fbs: probes::BOOL_ARRAYS,
        dbs: probes::BOOL_ARRAYS_DBS,
        ..Blocks::default()
    };
    check_with(probes::BOOL_ARRAYS, &blocks);
    let held = Blocks {
        fcs: probes::BOOL_ARRAYS_HELD_OUT,
        fbs: probes::BOOL_ARRAYS_HELD_OUT,
        dbs: probes::BOOL_ARRAYS_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::BOOL_ARRAYS_HELD_OUT, &held);
    let earlier = Blocks {
        fcs: probes::BOOL_ARRAYS_EARLIER,
        fbs: probes::BOOL_ARRAYS_EARLIER,
        dbs: probes::BOOL_ARRAYS_EARLIER_DBS,
        ..Blocks::default()
    };
    check_with(probes::BOOL_ARRAYS_EARLIER, &earlier);
}

/// The REAL functions, our probes lift146 and lift148 with the held-out
/// lift147h, and lift94 FC 3010 and lift140 FC 3529, which stopped at
/// SQRT before.
#[test]
fn math_probes_lift_to_equivalent_sources() {
    check_with(probes::MATH, &Blocks::default());
    check_with(probes::MATH_HELD_OUT, &Blocks::default());
    let earlier = Blocks {
        dbs: probes::MATH_EARLIER_DBS,
        ..Blocks::default()
    };
    check_with(probes::MATH_EARLIER, &earlier);
}

/// ARRAYs OF STRUCT as formals and actuals, our probes lift152 and lift154
/// with the held-out lift153h.
#[test]
fn struct_array_formal_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::STRUCT_ARRAY_FORMAL,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ARRAY_FORMAL, &blocks);
    let held = Blocks {
        fcs: probes::STRUCT_ARRAY_FORMAL_HELD_OUT,
        dbs: probes::STRUCT_ARRAY_FORMAL_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ARRAY_FORMAL_HELD_OUT, &held);
}

/// Multi-instances of SFBs, our probes lift155 with the held-out lift156h.
#[test]
fn sfb_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        sfbs: probes::SFB_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::SFB.iter().chain(probes::SFB_HELD_OUT), &blocks);
}

/// The IEC FCs 6 and 8 the DATE_AND_TIME probes call, as their callers see
/// them: the formals of their records, `IN : DATE_AND_TIME` and a DATE or
/// TIME_OF_DAY result, without the library's temporaries and code.
const IEC_DATE_AND_TIME: &[Case] = &[
    Case {
        number: 6,
        code: "",
        ssb: "01 00 00 04 00 00 00 0e 01 09 06",
        declarations: "VAR_INPUT\n  IN : DATE_AND_TIME;\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : DATE;\nEND_VAR\n",
        source: "",
    },
    Case {
        number: 8,
        code: "",
        ssb: "01 00 00 04 00 00 00 0e 01 0a 06",
        declarations: "VAR_INPUT\n  IN : DATE_AND_TIME;\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : TIME_OF_DAY;\nEND_VAR\n",
        source: "",
    },
];

/// DATE_AND_TIME, our probes lift157, lift158b and lift159 with the
/// held-out lift160h, 4 of 4 on the first run (liftgate167).
#[test]
fn date_and_time_probes_lift_to_equivalent_sources() {
    let fcs: Vec<Case> = [
        IEC_DATE_AND_TIME,
        probes::DATE_AND_TIME,
        probes::DATE_AND_TIME_HELD_OUT,
    ]
    .concat();
    let blocks = Blocks {
        fcs: &fcs,
        fbs: probes::DATE_AND_TIME,
        sfcs: probes::DATE_AND_TIME_BLOCKS,
        dbs: probes::DATE_AND_TIME_DBS,
        ..Blocks::default()
    };
    check_with(probes::DATE_AND_TIME, &blocks);
    let held = Blocks {
        fbs: probes::DATE_AND_TIME_HELD_OUT,
        dbs: probes::DATE_AND_TIME_HELD_OUT_DBS,
        ..blocks
    };
    check_with(probes::DATE_AND_TIME_HELD_OUT, &held);
}

/// BOOL `=` and `<>` of two elements at computed addresses, the second
/// pointer kept from AR1 (`TAR1 LD n`), our probes lift161 with the
/// held-out lift162h, 2 of 2 on the first run (liftgate168).
#[test]
fn ar1_spill_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::AR1_SPILL_DBS,
        ..Blocks::default()
    };
    check_with(probes::AR1_SPILL, &blocks);
    let held = Blocks {
        dbs: probes::AR1_SPILL_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::AR1_SPILL_HELD_OUT, &held);
}

/// CASE over BYTE_TO_INT and CHAR_TO_INT: the selector's byte kept in a
/// scratch word, our probes lift163 with the held-out lift164h, 4 of 4 on
/// the first run (liftgate169).
#[test]
fn case_byte_probes_lift_to_equivalent_sources() {
    check_with(probes::CASE_BYTE, &Blocks::default());
    let held = Blocks {
        dbs: probes::CASE_BYTE_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::CASE_BYTE_HELD_OUT, &held);
}

/// ANYs to DATE_AND_TIMEs and to STRUCTs holding them, our probes lift165
/// with the held-out lift166h, 3 of 3 on the first run (liftgate170).
#[test]
fn any_date_and_time_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY_DATE_AND_TIME,
        dbs: probes::ANY_DATE_AND_TIME_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_DATE_AND_TIME, &blocks);
    let held = Blocks {
        fcs: probes::ANY_DATE_AND_TIME_HELD_OUT,
        dbs: probes::ANY_DATE_AND_TIME_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_DATE_AND_TIME_HELD_OUT, &held);
}

/// A CASE or IF last in an ELSIF branch before the ELSE, inside a THEN:
/// its end is a live `JU` to the outer END_IF. Our probes lift167 with the
/// held-out lift168h, 3 of 3 on the first run (liftgate172; a fourth did
/// not compile), and lift169h, which read the FC's return value as
/// RET_VAL on the first run and passed once it took the FC's name
/// (liftgate173).
#[test]
fn case_in_elsif_probes_lift_to_equivalent_sources() {
    check_with(probes::CASE_IN_ELSIF, &Blocks::default());
    check_with(probes::CASE_IN_ELSIF_HELD_OUT, &Blocks::default());
}

/// An IF whose THEN ends with an IF/ELSIF or CASE and has an ELSE, last in
/// the THEN of another IF: the inner end's live `JU` to the outer END_IF is
/// neither the ELSE of the IF around nor its end. Our probes lift170 with
/// the held-out lift171h, 4 of 4 on the first run (liftgate174).
#[test]
fn relay_in_then_probes_lift_to_equivalent_sources() {
    check_with(probes::RELAY_IN_THEN, &Blocks::default());
    check_with(probes::RELAY_IN_THEN_HELD_OUT, &Blocks::default());
}

/// A CASE whose last arm is empty and has no ELSE, `JC end; JU end`, with
/// empty arms before it too. Our probes lift172 with the held-out
/// lift173h, 4 of 4 on the first run (liftgate175).
#[test]
fn case_empty_last_probes_lift_to_equivalent_sources() {
    check_with(probes::CASE_EMPTY_LAST, &Blocks::default());
    check_with(probes::CASE_EMPTY_LAST_HELD_OUT, &Blocks::default());
}

/// IFs and CASEs nested in CASE arms and ELSEs whose ends lead to the same
/// place; the shapes sol suggested in t903 for `lands` and `joined_end`.
#[test]
fn nested_ends_probes_lift_to_equivalent_sources() {
    check_with(probes::NESTED_ENDS, &Blocks::default());
}

/// Whole STRUCTs, ARRAY OF STRUCT elements and DATE_AND_TIMEs copied as
/// double words and a word tail, by name or through AR1: our probes lift174,
/// lift176 and lift178 with the held-out lift177h (3 of 4 on the first run;
/// FC 3714's element with a DATE_AND_TIME member was what lift178 then
/// probed), lift179h (2 of 2 that compiled; an ARRAY named `q` reads as
/// `Q[...]` and FB 3723 was not written) and lift182h (1 of 1), liftgate177.
#[test]
fn whole_copy_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::WHOLE_COPY_DBS,
        ..Blocks::default()
    };
    check_with(probes::WHOLE_COPY, &blocks);
    let held = Blocks {
        dbs: probes::WHOLE_COPY_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::WHOLE_COPY_HELD_OUT, &held);
}

/// STRINGs held by value: declarations, initial values, constant assignments
/// and copies by SFC 20 with the target's capacity stored before the call,
/// our probes lift189 and lift191 to lift193 (liftgate182) and FB 3601 of
/// lift150, an earlier probe (liftgate184); the held-out lift194h 4 of 4 on
/// the first run (liftgate183). SFC 20 is the one of the `any` family.
#[test]
fn text_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::TEXT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT, &blocks);
    let held = Blocks {
        dbs: probes::TEXT_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_HELD_OUT, &held);
}

/// STRINGs copied by the compiler's own loop, the smaller of the target's
/// capacity and the source's length stored as the length, then double
/// words and bytes: through the pointers of FC formals and FB IN_OUTs, and
/// by value in L, the instance and DBs (a DB read through DI while DB holds
/// a formal's), our probes lift189, lift191, lift196 and FC 3600 of lift150
/// (liftgate185 to liftgate187); the held-out lift195h 3 of 5 on the first
/// run (the instance and DB holders came after, liftgate187) and lift197h 3
/// of 3 (liftgate188). SFC 20 is the one of the `any` family.
#[test]
fn text_loop_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        dbs: probes::TEXT_LOOP_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_LOOP, &blocks);
    let held = Blocks {
        dbs: probes::TEXT_LOOP_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_LOOP_HELD_OUT, &held);
}

/// An IEC FC comparing two STRINGs, as its callers see it: `S1` and `S2`
/// STRING[254] and a BOOL result, the record of our FC 3799 declared so
/// (oracle lift203), without the library's temporaries and code.
const fn text_comparison(number: u16) -> Case {
    Case {
        number,
        code: "",
        ssb: "01 00 00 08 00 00 00 13 01 fe 13 01 fe 01 06 00",
        declarations: "VAR_INPUT\n  S1 : STRING[254];\n  S2 : STRING[254];\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : BOOL;\nEND_VAR\n",
        source: "",
    }
}

/// The IEC FCs of STRING comparisons: 10 is =, 29 <>, 24 <, 15 >, 19 <=
/// and 13 >= (oracle lift198 FB 3783).
const IEC_TEXT_COMPARISONS: &[Case] = &[
    text_comparison(10),
    text_comparison(13),
    text_comparison(15),
    text_comparison(19),
    text_comparison(24),
    text_comparison(29),
];

/// The IEC FCs of STRING functions by their interfaces alone, each SSB
/// that of a stub of ours with the same formals (oracle lift207 FC 3811,
/// FC 3812, FC 3814, lift209 FC 3813, FC 3815): 2 joins two STRINGs, 11
/// finds the second in the first, 20 takes the first L characters, 21 is
/// the length, 26 takes L characters from the Pth.
pub(super) const IEC_TEXT_FUNCTIONS: &[Case] = &[
    Case {
        number: 2,
        code: "",
        ssb: "01 00 00 09 00 00 00 13 01 fe 13 01 fe 13 06 fe",
        declarations: "VAR_INPUT\n  IN1 : STRING[254];\n  IN2 : STRING[254];\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : STRING[254];\nEND_VAR\n",
        source: "",
    },
    Case {
        number: 11,
        code: "",
        ssb: "01 00 00 08 00 00 00 13 01 fe 13 01 fe 05 06 00",
        declarations: "VAR_INPUT\n  IN1 : STRING[254];\n  IN2 : STRING[254];\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : INT;\nEND_VAR\n",
        source: "",
    },
    Case {
        number: 20,
        code: "",
        ssb: "01 00 00 08 00 00 00 13 01 fe 05 01 13 06 fe 00",
        declarations: "VAR_INPUT\n  IN : STRING[254];\n  L : INT;\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : STRING[254];\nEND_VAR\n",
        source: "",
    },
    Case {
        number: 21,
        code: "",
        ssb: "01 00 00 05 00 00 00 13 01 fe 05 06",
        declarations: "VAR_INPUT\n  S : STRING[254];\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : INT;\nEND_VAR\n",
        source: "",
    },
    Case {
        number: 26,
        code: "",
        ssb: "01 00 00 0a 00 00 00 13 01 fe 05 01 05 01 13 06 fe 00",
        declarations: "VAR_INPUT\n  IN : STRING[254];\n  L : INT;\n  P : INT;\nEND_VAR\nVAR_OUTPUT\n  RET_VAL : STRING[254];\nEND_VAR\n",
        source: "",
    },
];

/// STRING comparisons, which compile as calls of the IEC FCs 10, 29, 24, 15,
/// 19 and 13 with a pointer to each side, lift as those calls; STRING
/// actuals of FC calls are pointers to the variable, or to a constant the
/// caller builds in scratch (`s = 'ab'`, oracle lift198 FB 3783). Our
/// probes lift189, lift191, lift198-lift200 and lift205 (liftgate189,
/// liftgate190, liftgate193); the held-out lift201h 2 of 2 on the first run
/// (liftgate191), its FC 3796 compiled once `t1` was renamed (lift204h, a
/// timer's name) and equal on the first run (liftgate192).
#[test]
fn text_call_probes_lift_to_equivalent_sources() {
    let fcs: Vec<Case> = [
        IEC_TEXT_COMPARISONS,
        probes::TEXT_CALL_CALLEES,
        probes::TEXT_CALL,
    ]
    .concat();
    let blocks = Blocks {
        fcs: &fcs,
        fbs: probes::TEXT_CALL,
        dbs: probes::TEXT_CALL_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_CALL, &blocks);
    let fcs: Vec<Case> = [IEC_TEXT_COMPARISONS, probes::TEXT_CALL_HELD_OUT].concat();
    let held = Blocks {
        fcs: &fcs,
        dbs: probes::TEXT_CALL_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_CALL_HELD_OUT, &held);
}

/// STRING results: an FC returning a STRING takes a pointer to the
/// variable assigned (oracle lift206 FB 3805), or to an anonymous
/// STRING[254] the caller makes empty in scratch when the result goes to a
/// DB, a comparison or another call (lift208 FB 3818, FB 3820, FB 3821);
/// an FC's own STRING result is written through RET_VAL's pointer (lift207
/// FC 3811). Our probes lift206-lift209 (liftgate195, liftgate197); the
/// held-out lift210h 4 of 5 on the first run (liftgate194: FB 3828, a
/// result into a DB, came after, liftgate198), lift211h 3 of 3 on the
/// first run, and its FC 3832, which SCL refuses (an FC's STRING input
/// passed on to an FC), rewritten as lift212h FC 3836 and equal on the
/// first run (liftgate199).
#[test]
fn text_function_probes_lift_to_equivalent_sources() {
    let fcs: Vec<Case> = [
        IEC_TEXT_COMPARISONS,
        IEC_TEXT_FUNCTIONS,
        probes::TEXT_FUNCTION,
    ]
    .concat();
    let blocks = Blocks {
        fcs: &fcs,
        fbs: probes::TEXT_FUNCTION,
        dbs: probes::TEXT_FUNCTION_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_FUNCTION, &blocks);
    let fcs: Vec<Case> = [
        IEC_TEXT_COMPARISONS,
        IEC_TEXT_FUNCTIONS,
        probes::TEXT_FUNCTION_HELD_OUT,
    ]
    .concat();
    let held = Blocks {
        fcs: &fcs,
        fbs: probes::TEXT_FUNCTION_HELD_OUT,
        dbs: probes::TEXT_FUNCTION_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TEXT_FUNCTION_HELD_OUT, &held);
}

/// ANYs to elements by variable subscripts: the code computes the element's
/// bit address, ORs the area into it, `OD DW#16#84000000` for a DB and
/// `OD DW#16#87000000` for L, and builds the ANY in scratch around it,
/// the header and the DB number as constants, `L DINO` for the instance
/// with the array's offset added after the instance's address, `+ L#32`
/// (oracle lift213 FC 3839, FC 3840, FB 3841). The element is the array
/// whose element the header names and whose subscripts the address
/// solves; a whole STRUCT element is its bytes (FC 3839). Probes lift213
/// equal and held-out lift214h 4 of 4 on the first run (liftgate200).
#[test]
fn indexed_any_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY_INDEXED,
        fbs: probes::ANY_INDEXED,
        dbs: probes::ANY_INDEXED_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_INDEXED, &blocks);
    let held = Blocks {
        fcs: probes::ANY_INDEXED_HELD_OUT,
        fbs: probes::ANY_INDEXED_HELD_OUT,
        dbs: probes::ANY_INDEXED_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_INDEXED_HELD_OUT, &held);
}

/// ANYs to whole STRUCT elements of ARRAYs OF STRUCT by constant
/// subscripts, built from constants like any other, `DB3847.keys[2]` as
/// `L DW#16#10020002; ..; L DW#16#84000010` (oracle lift215 FC 3849): the
/// element of the projection of the element's first member, whose step
/// is the header's bytes. Probes lift215 equal and held-out lift216h 3 of
/// 3 on the first run (liftgate202).
#[test]
fn struct_item_any_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY_STRUCT_ITEM,
        fbs: probes::ANY_STRUCT_ITEM,
        dbs: probes::ANY_STRUCT_ITEM_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_STRUCT_ITEM, &blocks);
    let held = Blocks {
        fcs: probes::ANY_STRUCT_ITEM_HELD_OUT,
        fbs: probes::ANY_STRUCT_ITEM_HELD_OUT,
        dbs: probes::ANY_STRUCT_ITEM_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_STRUCT_ITEM_HELD_OUT, &held);
}

/// Blocks compiled with `Scl_CreateDebugInfo` keep the option, which the
/// code shows by how it scales a subscript, and their optimized pairs do
/// not (`checks::debug_info`). The held-out blocks call the same FC 3859
/// and read the same DB 3858, compiled again in their own runs.
#[test]
fn debug_info_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DEBUG_INFO,
        fbs: probes::DEBUG_INFO,
        dbs: probes::DEBUG_INFO_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_INFO, &blocks);
    check_with(probes::DEBUG_INFO_HELD_OUT, &blocks);
    for (case, debug) in [(3874, false), (3875, true), (3876, false), (3877, true)] {
        let case = probes::DEBUG_INFO
            .iter()
            .find(|probe| probe.number == case)
            .expect("probe");
        assert_eq!(
            case.source.contains("Scl_CreateDebugInfo:='y'"),
            debug,
            "block {}",
            case.number
        );
    }
}

/// Blocks compiled with `Scl_CreateDebugInfo` that pass ANYs: the loads
/// the option adds before an ANY's header and a call, constant subscripts
/// written `c + 0`, ANYs to nested STRUCTs and to a single-element ARRAY.
/// Every caller keeps the option but the optimized pair. The held-out blocks call the same FC 3884,
/// compiled again in their own run.
#[test]
fn debug_any_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DEBUG_ANY,
        dbs: probes::DEBUG_ANY_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_ANY, &blocks);
    let held = Blocks {
        fcs: probes::DEBUG_ANY,
        fbs: probes::DEBUG_ANY_HELD_OUT,
        dbs: probes::DEBUG_ANY_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_ANY_HELD_OUT, &held);
    // The callee FC 3884 compiles to the same code with the option and
    // without, and does not show it; FC 3900 is FC 3899 optimized.
    for case in probes::DEBUG_ANY.iter().chain(probes::DEBUG_ANY_HELD_OUT) {
        assert_eq!(
            case.source.contains("Scl_CreateDebugInfo:='y'"),
            ![3884, 3900].contains(&case.number),
            "block {}",
            case.number
        );
    }
}

/// ANYs to an FC's own elementary formals, outputs and IN_OUTs, name the
/// formals: the compiler passes their pointers, `L P##dout`, with DB
/// number 0 (`Frame::any_formal`). The held-out blocks call the same
/// FC 3906, compiled again in their own run.
#[test]
fn any_formal_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY_FORMAL,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_FORMAL, &blocks);
    check_with(probes::ANY_FORMAL_HELD_OUT, &blocks);
}

/// AT views over an ANY temporary are ARRAYs of its BYTEs and WORDs,
/// `tmp_words[1]` for the count (`Frame::add_views`); the copy's last
/// WORD, `T LW 8`, asks for none. FC 3914 carries the debug pragma by
/// its doubled reload, `L #res; L #res; T #RET_VAL`.
#[test]
fn any_view_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_VIEW, &blocks);
    check_with(probes::ANY_VIEW_HELD_OUT, &blocks);
    for case in probes::ANY_VIEW.iter().chain(probes::ANY_VIEW_HELD_OUT) {
        assert_eq!(
            case.source.contains("Scl_CreateDebugInfo:='y'"),
            case.number == 3914,
            "block {}",
            case.number
        );
    }
}

/// ANYs to whole ARRAYs OF STRUCT name the array, `src := DB3915.grid`:
/// their headers count all the bytes (`array_bytes`), 1-D, 2-D, with a
/// nested STRUCT, in a temporary and in an FB's static (held out
/// lift231h, liftgate230 4 of 4; FC 3471 of lift133 is in `ANY`).
#[test]
fn any_array_struct_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY,
        dbs: probes::ANY_AOS_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_AOS_HELD_OUT, &blocks);
}

/// A STRUCT formal of an FC passed an element of an ARRAY OF STRUCT, or a
/// STRUCT member of one, by a pointer staged at run time:
/// `FC3920(ex := DB3919.units[i].enc)` (lift232, liftgate231 3 of 3);
/// held out lift232h with INPUT and IN_OUT formals, temporaries and an
/// FB's statics, whose constant subscript has no area ORed in (FB 3927,
/// refused on the first run; liftgate232 4 of 4).
#[test]
fn struct_element_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::STRUCT_ELEMENT,
        dbs: probes::STRUCT_ELEMENT_DBS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ELEMENT, &blocks);
    let held = Blocks {
        fcs: probes::STRUCT_ELEMENT_HELD_OUT,
        fbs: probes::STRUCT_ELEMENT_HELD_OUT,
        dbs: probes::STRUCT_ELEMENT_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ELEMENT_HELD_OUT, &held);
    // `DB3928.drives[i].stat[j]` and `single.enc`, a STRUCT where its
    // enclosing one starts (lift233h, refused on the first run; liftgate235
    // 4 of 4).
    let nested = Blocks {
        fcs: probes::STRUCT_NESTED_HELD_OUT,
        dbs: probes::STRUCT_NESTED_HELD_OUT_DBS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_NESTED_HELD_OUT, &nested);
    // `cell := own[i MOD 4]` in an FB's loop: the call writes the FB's own
    // ARRAY OF STRUCT (lift234h, LoopState on the first run; liftgate237
    // 4 of 4).
    let looped = Blocks {
        fcs: probes::STRUCT_LOOP_HELD_OUT,
        fbs: probes::STRUCT_LOOP_HELD_OUT,
        dbs: probes::STRUCT_LOOP_HELD_OUT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_LOOP_HELD_OUT, &looped);
}

/// Multi-dimensional ARRAY OF STRUCT declarations and indexed element/member
/// access in FB statics, FC temporaries and a global DB (lift354/355).
#[test]
fn multidimensional_struct_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::MULTIDIM_STRUCT,
        fbs: probes::MULTIDIM_STRUCT,
        dbs: probes::MULTIDIM_STRUCT_DBS,
        ..Blocks::default()
    };
    check_with(probes::MULTIDIM_STRUCT, &blocks);
}

/// With `Scl_CreateDebugInfo` a call's outputs are read right after it,
/// `L #sz; A #pr`; the BOOL's `A` goes before the chains are read
/// (`checks::dead_reads`; lift235, liftgate238 3 of 3).
#[test]
fn debug_reads_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DEBUG_READS,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_READS, &blocks);
    // `CASE FC3939(..) OF` with a range reads the result again for each
    // test; in an FB the reads follow `LAR2` (lift235h, CallOrder on the
    // first run, then a missing pragma; liftgate240 3 of 3).
    let held = Blocks {
        fcs: probes::DEBUG_READS_HELD_OUT,
        fbs: probes::DEBUG_READS_HELD_OUT,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_READS_HELD_OUT, &held);
    for case in probes::DEBUG_READS
        .iter()
        .chain(probes::DEBUG_READS_HELD_OUT)
    {
        assert_eq!(
            case.source.contains("Scl_CreateDebugInfo:='y'"),
            matches!(case.number, 3938 | 3941),
            "block {}",
            case.number
        );
    }
}

/// `DB3942.conf[kind].temps[k]` and `DB3945.cur := DB3945.recs[i]`
/// (lift236, lift237; liftgate241 2 of 2, liftgate242 2 of 2).
#[test]
fn db_structs_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DB_STRUCTS,
        fbs: probes::DB_STRUCTS,
        dbs: probes::DB_STRUCTS_DBS,
        ..Blocks::default()
    };
    check_with(probes::DB_STRUCTS, &blocks);
}

/// REPEAT over an FB's own ARRAY, a CASE with a list, a range and an
/// ELSIF inside, DINT MOD (held out lift238h; liftgate243 2 of 2).
#[test]
fn mixed_fb_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::MIXED_FB_HELD_OUT,
        ..Blocks::default()
    };
    check_with(probes::MIXED_FB_HELD_OUT, &blocks);
}

/// `part := LEFT(IN := pre, L := 4)`, CONCAT and LEN over an FB's static
/// STRINGs; with the option a call's result is reloaded before the next
/// load, `L #len1; L #len1; L #num` (held out lift240h; DIFF on the first
/// run, then liftgate245 2 of 2).
#[test]
fn string_funcs_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::STRING_FUNCS_CALLEES,
        fbs: probes::STRING_FUNCS_HELD_OUT,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_FUNCS_HELD_OUT, &blocks);
    for case in probes::STRING_FUNCS_HELD_OUT {
        assert_eq!(
            case.source.contains("Scl_CreateDebugInfo:='y'"),
            case.number == 3956,
            "block {}",
            case.number
        );
    }
}

/// `tmr(IN := run, PT := T#5S)` of a TON, `(raw AND W#16#0FF0) OR
/// SHL(..)`, SQRT, SIN, EXP and a WHILE left by EXIT (held out lift241h;
/// liftgate246 2 of 2).
#[test]
fn timer_fb_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::TIMER_FB_HELD_OUT,
        sfbs: probes::SFB_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::TIMER_FB_HELD_OUT, &blocks);
}

/// Two instances of FB 3959 and a CTU, `filt2(inp := filt.outp, ..)`,
/// ROUND and TRUNC into an IN_OUT STRUCT (held out lift242h; liftgate247
/// 3 of 3).
#[test]
fn multi_fb_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::MULTI_FB_HELD_OUT,
        sfbs: probes::SFB_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::MULTI_FB_HELD_OUT, &blocks);
}

/// `WORD_TO_BLOCK_DB(dbn).DW[pos] = W#16#5` with the OK flag: the copy of
/// the flag after the number's store has no `CLR` (lift243; LogicChain on
/// the first run, then liftgate248 2 of 2).
#[test]
fn ok_block_db_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::OK_BLOCK_DB,
        dbs: probes::OK_BLOCK_DB_DBS,
        ..Blocks::default()
    };
    check_with(probes::OK_BLOCK_DB, &blocks);
}

/// `FC3965(act := M100.0, cnt := own2)`: a bit memory address passed
/// straight to an IN_OUT is `P#M 100.0` in the list (lift244;
/// CallParameter on the first run, then liftgate249 3 of 3).
#[test]
fn memory_actual_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::MEMORY_ACTUAL,
        ..Blocks::default()
    };
    check_with(probes::MEMORY_ACTUAL, &blocks);
}

/// `FB3970.DB3971()` as an FC's last access to DBs: the DB is opened in
/// DI, `LAR2 P#DBX 0.0; OPN DI 3971; UC FB 3970`, with no `CDB` (lift245;
/// Ar2Save on the first run, then liftgate250 4 of 4).
#[test]
fn fc_instance_di_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::FC_INSTANCE_DI,
        fbs: probes::FC_INSTANCE_DI_FBS,
        dbs: probes::FC_INSTANCE_DI_DBS,
        ..Blocks::default()
    };
    check_with(probes::FC_INSTANCE_DI, &blocks);
    check_with(probes::FC_INSTANCE_DI_FBS, &blocks);
}

/// `FB3974.DB3975(go := pid.run, ..)` in an FC whose DB register holds a
/// STRUCT formal's DB: DI is opened before the inputs are written, `OPN
/// DI 3975; = DIX 0.0; ..; LAR2 P#DBX 0.0; UC FB 3974` (lift246; Ar2Save
/// on the first run, then liftgate251 3 of 3).
#[test]
fn fc_instance_early_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::FC_INSTANCE_EARLY,
        fbs: probes::FC_INSTANCE_EARLY_FBS,
        dbs: probes::FC_INSTANCE_EARLY_DBS,
        ..Blocks::default()
    };
    check_with(probes::FC_INSTANCE_EARLY, &blocks);
}

/// `WORD_TO_DWORD(DWORD_TO_WORD(FC3981(..)))` is `L LD 6; AD DW#16#FFFF`
/// (lift248; Mixed on the first run, then liftgate253 5 of 5).
#[test]
fn dword_mask_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DWORD_MASK,
        ..Blocks::default()
    };
    check_with(probes::DWORD_MASK, &blocks);
}

/// `words AT flags : ARRAY[1..8] OF DWORD` over `ARRAY[0..255] OF BOOL`:
/// the bound comes from the index the code subtracts, `L L#1; -D; L
/// L#32; *D`, or is 0 under constant subscripts (lift250-252;
/// UndeclaredLocal on the first run, then liftgate255 8 of 8).
#[test]
fn wider_view_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::WIDER_VIEW,
        ..Blocks::default()
    };
    check_with(probes::WIDER_VIEW, &blocks);
}

/// S5 timers: `bcd := S_ODT(T_NO := T10, S := start, TV := T#10S, R :=
/// rst, BI := bin, Q := q)` is `A #start; L S5T#10S; SD T 10; A #rst; R T
/// 10; LC T 10; T #bcd; L T 10; T #bin; A T 10; = #q`, BI and Q optional
/// (lift249, lift253; Instruction on the first run, then liftgate257 5 of
/// 5).
#[test]
fn s5_timer_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fbs: probes::S5_TIMERS,
        ..Blocks::default()
    };
    check_with(probes::S5_TIMERS, &blocks);
}

/// S5 counters, S_CU, S_CD and S_CUD, with the timers of the same block
/// (megaupl2 FC220), and a TIMER and a COUNTER formal as the operand
/// (FC107): `CU C 30; A #rst; L #pv; S C 30; A #rst; R C 30; LC C 30; T
/// #cnt; L C 30; T #cv; A C 30; = #qc`; refused (Instruction) before.
#[test]
fn s5_counter_probes_lift_to_equivalent_sources() {
    check_with(probes::S5_COUNTERS, &Blocks::default());
}

/// An FC's ANY formal copied into an ANY temporary (lift256) and an AT
/// view of bytes over an ANY temporary (lift257 FC4003, refused before,
/// then liftgate260 equal).
#[test]
fn any_byte_view_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::ANY_BYTE_VIEW,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::ANY_BYTE_VIEW, &blocks);
}

/// A BYTE and a BOOL bit in the same absolute M byte are two variables
/// (lift259 FC4011, liftgate262); a store into one changes the others it
/// overlaps, in straight code and in a loop (lift261 FC4020-4023,
/// liftgate265).
#[test]
fn absolute_alias_probes_lift_to_equivalent_sources() {
    check_with(probes::ABSOLUTE_ALIAS, &Blocks::default());
}

/// DWORD AT views over byte and boolean arrays and padded STRUCT views at a
/// byte offset inside them, in TEMP and STAT (oracle lift262, lift265,
/// lift267, lift269, lift270; recompiled equal in liftgate279).
#[test]
fn wider_byte_probes_lift_to_equivalent_sources() {
    check_with(probes::WIDER_BYTE, &Blocks::default());
}

/// Array indexing, whole-array copies and ANY cases from the second
/// synthetic investigation round (lift271-lift279).
#[test]
fn large_fb_probes_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::LARGE_FB_FCS,
        fbs: probes::LARGE_FB_FBS,
        sfcs: probes::LARGE_FB_SFCS,
        dbs: probes::LARGE_FB_DBS,
        ..Blocks::default()
    };
    check_with(probes::LARGE_FB_FCS, &blocks);
    check_with(probes::LARGE_FB_FBS, &blocks);
}

/// POINTER formals with element and DB-member actuals (oracle lift329,
/// lift330, lift332), absolute DB addresses as POINTER (lift334) and as
/// ANY actuals (lift333); gates liftgate4329…liftgate4334.
#[test]
fn pointer_formal_probes_lift_to_equivalent_sources() {
    for (fcs, dbs) in [
        (probes::POINTER_FORMAL_FCS, probes::POINTER_FORMAL_DBS),
        (
            probes::POINTER_DB_ABSOLUTE_FCS,
            probes::POINTER_DB_ABSOLUTE_DBS,
        ),
        (probes::ANY_DB_ABSOLUTE_FCS, probes::ANY_DB_ABSOLUTE_DBS),
    ] {
        let blocks = Blocks {
            fcs,
            dbs,
            ..Blocks::default()
        };
        check_with(fcs, &blocks);
    }
    let callers = Blocks {
        fcs: probes::POINTER_PLACE_FCS,
        ..Blocks::default()
    };
    check_with(&probes::POINTER_PLACE_FBS[..2], &callers);
    check_with(&probes::POINTER_PLACE_FBS[3..], &callers);
    let inout_caller = Blocks {
        fcs: probes::POINTER_FORMAL_FCS,
        ..Blocks::default()
    };
    check_with(&probes::POINTER_PLACE_FBS[2..3], &inout_caller);
}

/// Oracle lift367–lift373, payload and element rows recompiled by gates4670/4672–4680.
#[test]
fn array_string_probes_lift_to_equivalent_sources() {
    let fcs = [IEC_TEXT_COMPARISONS, probes::ARRAY_STRING].concat();
    let blocks = Blocks {
        fcs: &fcs,
        sfcs: probes::ANY_BLOCKS,
        dbs: probes::ARRAY_STRING_DBS,
        ..Blocks::default()
    };
    check_with(probes::ARRAY_STRING, &blocks);
}

#[test]
fn array_string_copy_rejects_partial_any_and_wrong_loop_offset() {
    let blocks = Blocks {
        fcs: probes::ARRAY_STRING,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    // lift375 FC8944: either ANY count must cover all 512 bytes.
    let large = probes::ARRAY_STRING
        .iter()
        .find(|case| case.number == 8944)
        .unwrap();
    let header = "38 07 10 02 02 00";
    assert_eq!(large.code.matches(header).count(), 2);
    for mutated in [
        large.code.replacen(header, "38 07 10 02 01 ff", 1),
        large.code.replacen(header, "38 07 10 02 02 01", 1),
    ] {
        assert!(lift_with(large, &mutated, &blocks).is_err());
    }
    // lift373 FC8933: the loop's +L#80 must match header P#10.0.
    let formal = probes::ARRAY_STRING
        .iter()
        .find(|case| case.number == 8933)
        .unwrap();
    let offset = "60 05 00 00 00 50";
    assert_eq!(formal.code.matches(offset).count(), 1);
    let mutated = formal.code.replacen(offset, "60 05 00 00 00 58", 1);
    assert!(lift_with(formal, &mutated, &blocks).is_err());
}

/// Oracle lift376, lift378, lift379 and lift382: aggregate formals,
/// coincident nested STRUCTs, DATE_AND_TIME and indexed array rows.
#[test]
fn typed_aggregate_actuals_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::TYPED_ACTUAL,
        dbs: probes::TYPED_ACTUAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::TYPED_ACTUAL, &blocks);
}

/// A same-size but different formal shape must not select an INT STRUCT
/// (lift376 FC9128 dynamic and lift382 FC9704 constant).
#[test]
fn aggregate_actual_rejects_a_wrong_formal_shape() {
    let callee = probes::TYPED_ACTUAL
        .iter()
        .find(|case| case.number == 9701)
        .unwrap();
    let cases = [(9128, 9129), (9704, 9701)];
    for (caller_number, callee_number) in cases {
        let caller = probes::TYPED_ACTUAL
            .iter()
            .find(|case| case.number == caller_number)
            .unwrap();
        let mut different = callee.clone();
        different.number = callee_number;
        different.ssb = "01 00 00 07 00 00 00 11 01 01 04 01 05 06";
        different.declarations = "VAR_INPUT\n arg : STRUCT value : WORD; END_STRUCT;\nEND_VAR\nVAR_OUTPUT\n RET_VAL : INT;\nEND_VAR\n";
        let callees = [different];
        let blocks = Blocks {
            fcs: &callees,
            ..Blocks::default()
        };
        let failure = lift_with(caller, caller.code, &blocks).unwrap_err();
        assert_eq!(failure.reason, Reason::CallParameter, "FC{caller_number}");
    }
}

/// Oracle lift383 and lift384: rows of WORD, DINT, DWORD arrays in
/// temporaries, FB statics and DBs, and DATE_AND_TIME in FB statics.
#[test]
fn typed_rows_cover_local_static_and_global_storage() {
    let blocks = Blocks {
        fcs: probes::TYPED_ROW_FCS,
        fbs: probes::TYPED_ROW_FBS,
        dbs: probes::TYPED_ROW_DBS,
        ..Blocks::default()
    };
    check_with(probes::TYPED_ROW_FCS, &blocks);
    check_with(probes::TYPED_ROW_FBS, &blocks);
}

/// Oracle lift386: an ANY carries no type, so `items[idx, 2].item` and
/// the element whose first member it is name the same two bytes; the
/// element is lifted for both and recompiles to the same code.
#[test]
fn typed_any_takes_the_outermost_coincident_struct() {
    let blocks = Blocks {
        fcs: probes::TYPED_ANY_FCS,
        ..Blocks::default()
    };
    check_with(probes::TYPED_ANY_FCS, &blocks);
}

/// Oracle lift385: equal-size nested STRUCTs passed to FB multi-instance
/// and a single instance DB, with the member selected by formal shape.
#[test]
fn typed_fb_actuals_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::TYPED_FB_ACTUAL_FCS,
        fbs: probes::TYPED_FB_ACTUAL_FBS,
        dbs: probes::TYPED_FB_ACTUAL_DBS,
        ..Blocks::default()
    };
    check_with(probes::TYPED_FB_ACTUAL_FCS, &blocks);
    check_with(probes::TYPED_FB_ACTUAL_FBS, &blocks);
}

/// Oracles lift387, lift388: an element of an ARRAY OF STRUCT nested in a
/// STRUCT (TEMP, STAT) or held by an instance DB, and the STRUCT that is
/// its first member, have one size; each goes to the FC or FB formal of
/// its own shape, by a constant and a dynamic subscript.
#[test]
fn typed_nested_actuals_follow_the_declared_shape() {
    let blocks = Blocks {
        fcs: probes::TYPED_NESTED_FCS,
        fbs: probes::TYPED_NESTED_FBS,
        dbs: probes::TYPED_NESTED_DBS,
        ..Blocks::default()
    };
    check_with(probes::TYPED_NESTED_FCS, &blocks);
    check_with(probes::TYPED_NESTED_FBS, &blocks);
}

/// Oracle lift389: DATE_AND_TIME as a family, arrays of it in a DB, in
/// TEMP and STRUCT formals, with ANY to elements and rows, and whole and
/// dynamic element copies through an IN_OUT ARRAY OF DATE_AND_TIME.
#[test]
fn date_and_time_family_lifts_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::DATE_TIME_FCS,
        fbs: probes::DATE_TIME_FBS,
        dbs: probes::DATE_TIME_DBS,
        ..Blocks::default()
    };
    check_with(probes::DATE_TIME_FCS, &blocks);
    check_with(probes::DATE_TIME_FBS, &blocks);
}

/// Oracles lift376, lift379, lift381: `Scl_CreateDebugInfo` reads a BOOL
/// actual before the call or its ANY header and after the call; lift386
/// FC9804: an optimized index into `ARRAY[1..3, 1..1]` folds the constant
/// subscript with the lower bound, no sign of the option.
#[test]
fn debug_info_told_by_bool_reads_and_folded_indexes() {
    let blocks = Blocks {
        fcs: probes::DEBUG_TOLD_FCS,
        ..Blocks::default()
    };
    check_with(probes::DEBUG_TOLD_FCS, &blocks);
}

/// Oracle lift390 and lift391: a call reads its inputs from and copies
/// its outputs into members of an ARRAY OF STRUCT element through
/// pointers computed before it in the source's order of the arguments.
#[test]
fn pointed_call_arguments_keep_the_source_order() {
    let blocks = Blocks {
        fcs: probes::POINTED_CALL_ARGS_FCS,
        fbs: probes::POINTED_CALL_ARGS_FBS,
        ..Blocks::default()
    };
    check_with(probes::POINTED_CALL_ARGS_FBS, &blocks);
}

/// Whole ARRAY members of ARRAY OF STRUCT elements in an IN_OUT STRUCT,
/// `rec.arr[idx].mm := tm` and back, moved in double words and words
/// through the element's pointer (oracle lift395c, lift396b, lift397).
#[test]
fn member_arrays_copy_through_element_pointers() {
    let blocks = Blocks {
        fbs: probes::MEMBER_ARRAY_COPY_FBS,
        ..Blocks::default()
    };
    check_with(probes::MEMBER_ARRAY_COPY_FBS, &blocks);
}

/// An FB whose formal changed to a WORD member no longer matches the
/// lift385 multi-instance declaration embedding it.
#[test]
fn typed_fb_actual_rejects_a_changed_embedded_interface() {
    let caller = probes::TYPED_FB_ACTUAL_FBS
        .iter()
        .find(|case| case.number == 9741)
        .unwrap();
    let mut callee = probes::TYPED_FB_ACTUAL_FBS
        .iter()
        .find(|case| case.number == 9740)
        .unwrap()
        .clone();
    callee.ssb = "01 00 00 05 00 00 00 11 03 01 04 03";
    callee.declarations = "VAR_IN_OUT\n arg : STRUCT value : WORD; END_STRUCT;\nEND_VAR\n";
    let callees = [callee];
    let blocks = Blocks {
        fbs: &callees,
        ..Blocks::default()
    };
    let failure = lift_with(caller, caller.code, &blocks).unwrap_err();
    assert!(matches!(
        failure.reason,
        Reason::DeclarationType { .. } | Reason::CallParameter
    ));
}

/// The single instance DB of lift385 FC 9743 is checked against the FB,
/// not against the caller: with both changed to a WORD member, only the
/// argument's shape tells the same-size INT member apart, and refuses it.
#[test]
fn typed_fb_actual_rejects_a_wrong_formal_shape() {
    let caller = probes::TYPED_FB_ACTUAL_FCS
        .iter()
        .find(|case| case.number == 9743)
        .unwrap();
    let mut callee = probes::TYPED_FB_ACTUAL_FBS
        .iter()
        .find(|case| case.number == 9740)
        .unwrap()
        .clone();
    callee.ssb = "01 00 00 05 00 00 00 11 03 01 04 03";
    callee.declarations = "VAR_IN_OUT\n arg : STRUCT value : WORD; END_STRUCT;\nEND_VAR\n";
    let db = DbCase {
        ssb: "0a 0c 26 05 00 00 00 11 03 01 04 03",
        ..probes::TYPED_FB_ACTUAL_DBS[0]
    };
    let (callees, dbs) = ([callee], [db]);
    let blocks = Blocks {
        fbs: &callees,
        dbs: &dbs,
        ..Blocks::default()
    };
    let failure = lift_with(caller, caller.code, &blocks).unwrap_err();
    assert!(
        matches!(failure.reason, Reason::CallParameter),
        "{failure:?}"
    );
}

/// GOTO to a label of the source where no template explains the jump:
/// out of a nested IF to a statement further on, and a loop written as
/// `head: IF c THEN ...; GOTO head; ELSE ...; END_IF` (oracle lift398,
/// lift400). The tests decode without the block's network table, so the
/// label names it stores come by target offset here.
#[test]
fn gotos_go_to_labels_of_the_source() {
    for (case, offset) in probes::GOTO_LABEL_FBS.iter().zip([0x52, 0x5a, 0x5a]) {
        let labels = [(offset, "A000")];
        match lift_labeled(case, &labels) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}

/// `EN :=` on the standard functions of one REAL, a condition or TRUE,
/// with the OK flag (oracle lcall1204 FC31001: the overflow exits inside
/// the guard) and without it (FB31003: no flag copies, so the SAVE of a
/// store's RLO is the EN).
#[test]
fn en_on_standard_functions_lifts() {
    let fc = Case {
        number: 31001,
        code: "68 1d 68 2c 41 61 00 06 fb 80 00 02 41 60 00 00 fb 80 00 02 68 2c 68 1c fb 80 00 02 ff b8 00 12 fb c3 00 04 60 14 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 68 1c 00 61 00 06 68 2c 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1c 00 60 00 00 68 2c ff b8 00 14 fb c3 00 04 fb c3 00 04 60 07 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 68 1c 00 61 00 06 68 2c 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1d 68 2c fb c3 00 04 60 13 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 68 1c 00 61 00 06 68 2c 7e 67 00 02 68 1c fb 80 00 02 68 2c 68 1c fb 80 00 02 ff b8 00 12 fb c3 00 04 60 1b ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 68 1c 00 61 00 06 68 2c 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1c 00 60 00 00 68 2c ff b8 00 12 fb c3 00 04 60 10 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 06 68 1c 00 61 00 06 68 2c 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1c fb 80 00 02 68 2c 68 1c fb 80 00 02 ff b8 00 0a fb c3 00 04 60 02 00 61 00 06 68 2c 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 01 01 08 01 01 05 08 05 00",
        declarations: "VAR_INPUT\n  b_in : BOOL;\n  r_in : REAL;\nEND_VAR\nVAR_TEMP\n  b_tmp : BOOL;\n  r_tmp : REAL;\nEND_VAR\n",
        source: "FUNCTION FC31001 : VOID",
    };
    let text = lift_with(&fc, fc.code, &Blocks::default()).expect("FC lifts");
    for call in [
        "SQRT(EN := b_in, IN := r_in)",
        "SQR(EN := b_tmp, IN := r_in)",
        "LN(EN := TRUE, IN := r_in)",
        "EXP(EN := b_in, IN := r_in)",
        "SIN(EN := b_tmp, IN := r_in)",
        "ABS(EN := b_in, IN := r_in)",
    ] {
        assert!(text.contains(call), "{call}: {text}");
    }
    let fb = Case {
        number: 31003,
        code: "68 1d 68 2c 41 61 00 06 79 58 00 00 79 da 00 30 41 60 00 00 68 2c ff b8 00 07 be 5b 00 10 60 14 7e 67 00 08 7e 63 00 08 be 5f 00 40 68 1c 79 58 00 00 68 2c ff b8 00 08 be 5b 00 10 68 2e 60 07 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1c 00 60 00 00 68 2c ff b8 00 07 be 5b 00 10 60 13 7e 67 00 08 7e 63 00 08 be 5f 00 40 68 1d 68 2c be 5b 00 10 60 1b 7e 67 00 02 79 58 00 30 68 2c ff b8 00 07 be 5b 00 10 60 10 7e 67 00 08 7e 63 00 08 be 5f 00 40 68 1c 79 58 00 00 68 2c ff b8 00 07 be 5b 00 10 60 02 7e 67 00 08 7e 63 00 08 7e 67 00 02 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 08 01 01 04 08 04 01 05 08 05 00",
        declarations: "VAR_INPUT\n  b_in : BOOL;\n  r_in : REAL;\nEND_VAR\nVAR\n  b_stat : BOOL;\n  r_stat : REAL;\nEND_VAR\nVAR_TEMP\n  b_tmp : BOOL;\n  r_tmp : REAL;\nEND_VAR\n",
        source: "FUNCTION_BLOCK FB31003",
    };
    let text = lift_with(&fb, fb.code, &Blocks::default()).expect("FB lifts");
    for call in [
        "SQRT(EN := b_stat, IN := r_in)",
        "SQR(EN := b_in, IN := r_in)",
        "LN(EN := b_tmp, IN := r_in)",
        "EXP(EN := TRUE, IN := r_in)",
        "ABS(EN := b_in, IN := r_in)",
    ] {
        assert!(text.contains(call), "{call}: {text}");
    }
}

/// The same blocks as an upload has them, without stored label names: the
/// GOTOs land on labels named by their offset, which the compiler numbers
/// A000 again (a real upload's FB, lifted with `GOTO A000` offline).
#[test]
fn gotos_of_an_upload_name_their_labels_by_offset() {
    for (case, offset) in probes::GOTO_LABEL_FBS.iter().zip([0x52, 0x5a, 0x5a]) {
        let expected = case.source.replace("A000", &format!("label_{offset:04x}"));
        match lift_labeled(case, &[]) {
            Ok(text) => assert_eq!(text, expected, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}

/// Whole STRUCT copies out of and into `ARRAY OF STRUCT` AT views over a
/// DWORD, which the interface does not keep, and STRUCT members of the
/// elements of an IN_OUT ARRAY OF STRUCT through the element's pointer
/// (oracle lift403d, lift403e, lift403f).
#[test]
fn struct_views_and_element_structs_copy_whole() {
    let blocks = Blocks {
        fbs: probes::STRUCT_VIEW_FBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_VIEW_FBS, &blocks);
}

/// ANYs to whole elements of an ARRAY OF STRUCT whose first member is an
/// ARRAY, `DB9947.buf[k - 41]` of another FB's instance DB, beside an ANY
/// to a 2-D BYTE array of a DB (oracle lift410g).
#[test]
fn any_names_whole_elements_with_array_members() {
    let blocks = Blocks {
        fcs: probes::INSTANCE_ANY_CALLEES,
        fbs: probes::INSTANCE_ANY_CALLEES,
        dbs: probes::INSTANCE_ANY_DBS,
        ..Blocks::default()
    };
    check_with(probes::INSTANCE_ANY_FBS, &blocks);
}

/// EXIT in the THEN of an IF in the ELSE of an IF that ends where the loop
/// goes on: the dead `JU` after the EXIT is not the end of the outer ELSE
/// (oracle lift411, lift412, lift413).
#[test]
fn exit_in_a_then_inside_an_else_ending_the_loop_body() {
    check_with(probes::EXIT_IN_ELSE_FBS, &Blocks::default());
}

/// Whole BOOL and BYTE arrays copy their bytes, the last odd one by a byte
/// move, in the instance, in L and through an element's pointer; a CHAR
/// array its words (oracle lift415b, lift396b FB9904-FB9906).
#[test]
fn bool_and_byte_arrays_copy_their_bytes() {
    let blocks = Blocks {
        fbs: probes::BYTE_ARRAY_COPY_FBS,
        ..Blocks::default()
    };
    check_with(probes::BYTE_ARRAY_COPY_FBS, &blocks);
}

/// An ARRAY member spanning the whole element of a 1-D or 2-D ARRAY OF
/// STRUCT copies to and from an ARRAY as a record of its own, by constant
/// and variable subscripts (oracle lift416, lift417, lift396b FB9908).
#[test]
fn array_members_spanning_elements_copy_whole() {
    let blocks = Blocks {
        fbs: probes::ELEMENT_ARRAY_MEMBER_FBS,
        ..Blocks::default()
    };
    check_with(probes::ELEMENT_ARRAY_MEMBER_FBS, &blocks);
}

/// A whole copy between two AT views by variable subscripts, neither of
/// a declared type: both views take the lifter's STRUCT of the moves
/// (oracle lift418, lift407 FB9997).
#[test]
fn copies_between_views_take_the_moves_struct() {
    let blocks = Blocks {
        fbs: probes::VIEW_TO_VIEW_FBS,
        ..Blocks::default()
    };
    check_with(probes::VIEW_TO_VIEW_FBS, &blocks);
}

/// AT views over scalar and ARRAY formals of FCs, IN, OUT and IN_OUT,
/// BOOL, BYTE and WORD elements, by constant and variable subscripts,
/// reached through the formal's pointer, and callers passing temporaries,
/// DB members, formals and constants to them (oracle lift419-lift422,
/// lift120 FC 3363).
#[test]
fn views_over_fc_formals_lift() {
    let blocks = Blocks {
        fcs: probes::FORMAL_VIEW_FCS,
        ..Blocks::default()
    };
    check_with(probes::FORMAL_VIEW_FCS, &blocks);
    check_with(probes::FORMAL_VIEW_CALLERS, &blocks);
}

/// An AT view over an FB's scalar IN_OUT is reached through the pointer
/// the instance would keep at the IN_OUT's byte for a STRUCT, `L DIW
/// [AR2,P#4.0]; T LW 2; TAK; OPN DB [LW 2]; L DID [AR2,P#6.0]; LAR1`,
/// though it holds the WORD itself there and `w := W#16#2` is `T DIW 4`:
/// BOOL and BYTE views, constant and variable subscripts (oracle lift422
/// FB10008, FB10009, lift423 FB10013).
#[test]
fn views_over_fb_in_outs_lift() {
    check_with(probes::FORMAL_VIEW_FBS, &Blocks::default());
}

/// An equality of a bit string and a number of its width converts the
/// operand loaded first: SCL evaluates a function operand before the
/// other one, `w <> INT_TO_WORD(n)` is `L #n; L #w; TAK; <>I` (oracle
/// lift432, from the statement fuzzer's lift430 FC10129). A constant the
/// statement before left in ACCU1 is first and takes no conversion, as SCL
/// folds a constant's: `W#16#F0 <> INT_TO_WORD(n)` after `.. L W#16#F0;
/// ==I` is `L #n; <>I` (oracle lift808 FC25321).
#[test]
fn equalities_convert_the_operand_loaded_first() {
    let blocks = Blocks {
        fcs: probes::COMPARE_ORDER_FCS,
        ..Blocks::default()
    };
    check_with(probes::COMPARE_ORDER_FCS, &blocks);
}

/// Any conversion without code in a comparison is on the operand loaded
/// first, the comparison of the other one's type: `w = DINT_TO_WORD(d)` is
/// `L #d; L #w; TAK; ==I`, `TIME_TO_DINT(t) = d` `L #t; L #d; ==D`
/// (oracle lift679; the pairwise fuzzer, seeds 83 and 85).
#[test]
fn comparisons_convert_the_operand_loaded_first() {
    let cases: Vec<_> = probes::CONVERTED_COMPARISONS
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    check(&cases);
}

/// The other operand of such a comparison spilled: a bare element or call
/// result is loaded after the spill comes back, the argument of a
/// conversion before it, `L LW [AR1,P#0.0]; L LW 90; TAK; ==I` for `(w
/// AND v) = INT_TO_WORD(a[i])` (the family matrix, mx1118b).
#[test]
fn a_spill_reloaded_after_an_element_converts_the_element() {
    check(probes::RELOADED_OPERANDS);
}

/// Operands in the order the code evaluates them through a widening or a
/// conversion without code: an element widened after a composite operand
/// is the implicit left one, a spill widened as it comes back the left
/// one, a composite number before a composite TIME its factor, a
/// composite BYTE before a CHAR compared as BYTE, and Scl_CreateDebugInfo's
/// `TAK; TAK` after a variable a conversion's argument (the family matrix,
/// mx1118b).
#[test]
fn widenings_keep_the_order_the_code_evaluates() {
    check(probes::WIDENED_ORDERS);
}

/// Both operands of one type converted by one function without code:
/// Scl_CreateDebugInfo's `TAK; TAK` after the right one shows it,
/// `INT_TO_WORD(x) = INT_TO_WORD(y)`, `DINT_TO_TIME(x) - DINT_TO_TIME(y)`
/// (the family matrix, mx1118b).
#[test]
fn a_debug_argument_of_one_type_converts_both_operands() {
    check(probes::BOTH_CONVERTED);
}

/// A constant a variable holds after `T`, used again without a reload,
/// is that variable in arithmetic, which SCL would fold, and in a
/// comparison of two constants; a CASE label against the selector stays
/// a literal (oracle lift438, from the statement fuzzer's lift433,
/// lift434, lift437).
#[test]
fn held_constants_name_their_variable() {
    let blocks = Blocks {
        fcs: probes::HELD_CONSTANT_FCS,
        fbs: probes::HELD_CONSTANT_FBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_CONSTANT_FCS, &blocks);
    check_with(probes::HELD_CONSTANT_FBS, &blocks);
}

/// A conversion at `T` is no code, so ACCU1 holds the variable stored:
/// `n := DINT_TO_INT(d); b := n >= 0` is `L #d; T #n; L 0; >=I` (oracle
/// lift440, lift445, from the statement fuzzer's lift433 FC10183 and
/// lift441 FC10316).
#[test]
fn narrowed_stores_hold_their_variable() {
    let blocks = Blocks {
        fcs: probes::HELD_NARROWED_FCS,
        ..Blocks::default()
    };
    check_with(probes::HELD_NARROWED_FCS, &blocks);
}

/// A function's result after a composite operand of a commutative
/// operation is the left operand when its call ran first: `FC(..) + (a +
/// b)` is `UC ..; L #a; L #b; +I; L LW 4; +I`, `(a + b) + FC(..)` spills
/// the sum before the call, `a + FC(..)` loads `a` after it (oracle
/// lift439, from the statement fuzzer's lift437 FC10271).
#[test]
fn calls_run_first_are_left_operands() {
    let blocks = Blocks {
        fcs: probes::CALL_FIRST_FCS,
        ..Blocks::default()
    };
    check_with(probes::CALL_FIRST_FCS, &blocks);
}

/// An operand read left of a call that then writes it as an IN_OUT or an
/// output is the variable as it was before the call: `n := (n / m) MOD
/// FC(.., io := n)` (oracle lift444, from the statement fuzzer's lift436
/// FC10242, FB10255).
#[test]
fn operands_read_before_a_call_writes_them() {
    let blocks = Blocks {
        fcs: probes::READ_BEFORE_CALL_FCS,
        ..Blocks::default()
    };
    check_with(probes::READ_BEFORE_CALL_FCS, &blocks);
}

#[test]
fn case_bodies_ending_in_loops_join_forward() {
    let blocks = Blocks {
        fcs: probes::CASE_LOOP_FCS,
        ..Blocks::default()
    };
    check_with(probes::CASE_LOOP_FCS, &blocks);
}

#[test]
fn elements_keep_their_side_of_commutative_operations() {
    let blocks = Blocks {
        fcs: probes::ELEMENT_FIRST_FCS,
        ..Blocks::default()
    };
    check_with(probes::ELEMENT_FIRST_FCS, &blocks);
}

#[test]
fn dead_jumps_inside_nested_statements_end_nothing() {
    let blocks = Blocks {
        fcs: probes::DEAD_INNER_JU_FCS,
        ..Blocks::default()
    };
    check_with(probes::DEAD_INNER_JU_FCS, &blocks);
}

#[test]
fn folded_conditions_are_constant_ifs() {
    let blocks = Blocks {
        fcs: probes::FOLDED_IF_FCS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_IF_FCS, &blocks);
}

#[test]
fn byte_masks_convert_dints_and_compare_as_words() {
    let blocks = Blocks {
        fcs: probes::BYTE_MASK_FCS,
        ..Blocks::default()
    };
    check_with(probes::BYTE_MASK_FCS, &blocks);
}

#[test]
fn folded_ifs_in_loops_skip_dead_exits() {
    let blocks = Blocks {
        fcs: probes::FOLDED_LOOP_IF_FCS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_LOOP_IF_FCS, &blocks);
}

#[test]
fn last_case_arms_have_no_jump_to_the_end() {
    let blocks = Blocks {
        fcs: probes::CASE_LAST_EXIT_FCS,
        ..Blocks::default()
    };
    check_with(probes::CASE_LAST_EXIT_FCS, &blocks);
}

#[test]
fn held_constants_name_their_variables_through_conversions() {
    let blocks = Blocks {
        fcs: probes::HELD_CONVERTED_FCS,
        ..Blocks::default()
    };
    check_with(probes::HELD_CONVERTED_FCS, &blocks);
}

#[test]
fn loops_no_jump_enters_are_folded_thens() {
    let blocks = Blocks {
        fcs: probes::FOLDED_LOOP_FCS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_LOOP_FCS, &blocks);
}

#[test]
fn widened_bytes_held_after_t_name_their_variables() {
    let blocks = Blocks {
        fcs: probes::HELD_WIDENED_FCS,
        dbs: probes::HELD_WIDENED_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_WIDENED_FCS, &blocks);
}

#[test]
fn held_constants_converted_whole_name_their_variables() {
    let blocks = Blocks {
        fcs: probes::HELD_FOLDED_FCS,
        dbs: probes::HELD_FOLDED_DBS,
        ..Blocks::default()
    };
    check_with(probes::HELD_FOLDED_FCS, &blocks);
}

#[test]
fn cases_in_thens_threaded_to_the_loop_head() {
    check_with(probes::CASE_IN_LOOPED_THEN_FCS, &Blocks::default());
}

#[test]
fn global_variables_are_loaded_again_after_t() {
    let blocks = Blocks {
        fcs: probes::GLOBAL_NOT_HELD_FCS,
        dbs: probes::GLOBAL_NOT_HELD_DBS,
        ..Blocks::default()
    };
    check_with(probes::GLOBAL_NOT_HELD_FCS, &blocks);
}

#[test]
fn continues_jump_past_the_end_of_their_if() {
    let blocks = Blocks {
        fcs: probes::CONTINUE_PAST_END_FCS,
        dbs: probes::CONTINUE_PAST_END_DBS,
        ..Blocks::default()
    };
    check_with(probes::CONTINUE_PAST_END_FCS, &blocks);
}

/// The TIME of TIME_TO_DINT in a DINT division against the DINT_TO_TIME
/// of a TIME division: loaded before a composite number, or marked by
/// Scl_CreateDebugInfo's `TAK; TAK` after a widened INT, it is the
/// argument (oracle lift684 FC14970-FC14999; the pairwise fuzzer, seeds
/// 105, 106 and 113).
#[test]
fn a_time_divided_is_the_argument_of_its_conversion() {
    check(probes::TIME_ARGUMENTS);
}

/// Two comparison operands that would print as one variable are told apart
/// as arithmetic's are: the code holds the variable once, so unless both
/// ACCUs hold its own load the operand that is no load of it prints as the
/// variable it loads (the pairwise fuzzer, seed 1191's FB21181, `outwo7 :=
/// inwo21; outbo8 := (outwo7 = inwo21) & ..` printing `outwo7 = outwo7`;
/// seed 487's FB20030, seed 503's FB20584, seed 887's FB20409; the
/// arithmetic analogue is oracle lift623 FB1154). A comparison whose code
/// loads both operands and a genuine `v = v` are rows too and stay as they
/// are (`statwo21 := inwo3; IF NOT (inwo3 = statwo21)`, oracle lift428
/// FB10083).
#[test]
fn comparisons_tell_a_held_operand_apart_from_its_variable() {
    let blocks = Blocks {
        fcs: probes::COMPARED_HELD_OPERAND_CALLEES,
        fbs: probes::COMPARED_HELD_OPERAND_FB_CALLEES,
        dbs: probes::COMPARED_HELD_OPERAND_DBS,
        ..Blocks::default()
    };
    check_with(probes::COMPARED_HELD_OPERANDS, &blocks);
    // The kept_reload these rows were recorded for is gone (t4m-4): 20030
    // lifts with no pragma now. 20409 keeps one from subtracted_bound, a WEAK
    // sign this round did not touch. Only the first line can say so — the
    // rest of each text is the block's own body.
    for case in probes::COMPARED_HELD_OPERANDS_FALSE_SIGN {
        let text = lift_with(case, case.code, &blocks)
            .unwrap_or_else(|error| panic!("block {}: {error}", case.number));
        assert_eq!(
            text.lines().next(),
            case.source.lines().next(),
            "block {}",
            case.number
        );
    }
    check_with(probes::COMPARED_HELD_OPERAND_RELOADS, &blocks);
}

/// CHAR_TO_BYTE is no code, so a CHAR stored into a BYTE leaves ACCU1
/// holding the BYTE variable and its next use is the value, not the
/// conversion again (the pairwise fuzzer, seed 1271's FC21544, round mn20d:
/// `tmpby11 := CHAR_TO_BYTE(inch20); tmpby11 := WORD_TO_BYTE(inwo17) OR
/// (tmpby11 OR tmpby11)`; seed 1271's FB20930/FB20421, seed 199's FB20068,
/// seed 1151's FB21243, seed 791's FB20017). A comparison with a CHAR is
/// still one of CHARs, `code := CHAR_TO_BYTE(key); IF key = sep` is `L
/// #key; T #code; L #sep; ==I` (oracle lift88h FB 2894, the TIME_HELD row
/// this rule had turned into `IF code = CHAR_TO_BYTE(sep)`).
#[test]
fn a_char_stored_as_a_byte_is_held_as_that_byte() {
    let blocks = Blocks {
        fcs: probes::CHAR_STORED_AS_BYTE_CALLEES,
        fbs: probes::CHAR_STORED_AS_BYTE_FB_CALLEES,
        dbs: probes::CHAR_STORED_AS_BYTE_DBS,
        ..Blocks::default()
    };
    check_with(probes::CHAR_STORED_AS_BYTE, &blocks);
}

/// A value read back from a call's scratch cell is no evaluated operand:
/// `outre9 := DINT_TO_REAL(tmpdires) + INT_TO_REAL(statin19)` where the
/// `FC20001` above writes `statin19` (the pairwise fuzzer, seed 1117s6's
/// FB20040) keeps `tmpdires` on the left.
#[test]
fn a_call_output_keeps_its_side_of_the_operation() {
    let blocks = Blocks {
        fcs: probes::CALL_OUTPUT_OPERAND_ORDER_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::CALL_OUTPUT_OPERAND_ORDER, &blocks);
}

/// A held constant no `TAK` moved is the literal with Scl_CreateDebugInfo,
/// where the name would be a `L` the code has not: `kv := 5; kr := 5 * ky`
/// is `L 5; T #kv; L #ky; *I` (the probe's FB18759, its n twin FB18760
/// with the same bytes), as `DINT#70000 - ky` (FB18693), `ky * 2.5`
/// (FB18769) and `DINT_TO_DWORD(kys) AND DW#16#F0F0` (FB18903) are. A
/// value a `TAK` put in ACCU1 is the variable (FB18755, FB18635), and a
/// held constant beside another literal keeps its name, which SCL folds
/// otherwise (FB18632, FC18954).
#[test]
fn a_held_constant_no_tak_moved_is_its_literal() {
    check_with(probes::HELD_CONSTANT_LITERAL, &Blocks::default());
    check_with(probes::HELD_CONSTANT_NAMED, &Blocks::default());
}

/// Held constants whose literal would fold away (`0 / x`, `0 OR x`, `0 XOR
/// x`) or fold with another constant in an associative chain (`DW#16#FFFF OR
/// (tmpdw10 OR DW#16#1)`, `tmpdw8 AND (tmpdw8 AND indw15)`) keep their variable
/// name (`lift437 FB10274`, `fz1121s1031 FB21265`, `fz1120s1191 FC21417`,
/// `fz1119n711 FC20089`, `fz1119n551 FB20135`, `fz1121s903 FB20240`).
#[test]
fn a_held_constant_that_would_fold_keeps_its_name() {
    let blocks = Blocks {
        fcs: probes::HELD_CONSTANT_FOLD_CALLEES,
        fbs: probes::HELD_CONSTANT_FOLD_FBS,
        dbs: probes::HELD_CONSTANT_FOLD_DBS,
        ..Blocks::default()
    };
    let fb21265_labels = [(0x0118, "A7d4"), (0x012e, "A7d9")];
    verdict(probes::HELD_CONSTANT_FOLDS.iter().map(|case| {
        let labels = if case.number == 21265 {
            &fb21265_labels[..]
        } else {
            &[]
        };
        (case, lift_labeled_with(case, case.code, labels, &blocks))
    }));
}

/// A constant brought back from ACCU2 by a leading `TAK` before the operator
/// loads its other operand prints as its literal (`fz1119n855 FC20199` with
/// Scl_CreateDebugInfo: `B#16#7F XOR inby5`).
#[test]
fn a_held_constant_from_a_leading_tak_is_its_literal() {
    let blocks = Blocks {
        fcs: probes::LEADING_TAK_CALLEES,
        dbs: probes::LEADING_TAK_DBS,
        ..Blocks::default()
    };
    check_with(probes::LEADING_TAK, &blocks);
}

/// A whole `ARRAY OF STRUCT` assignment is one SFC20 with a status word the
/// source never names, and lifts as the `dst := src` the source wrote; an
/// element copy, a plain STRUCT and a whole DINT array take no SFC20 and keep
/// lifting through their own paths (oracle pr1124d, `night/req/t6d-u8`).
#[test]
fn a_whole_struct_array_assignment_is_its_own_copy() {
    let blocks = Blocks {
        fbs: probes::STRUCT_ARRAY_COPY_FBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ARRAY_COPY_FBS, &blocks);
}

/// A FOR bound the code spilled tests a variable the source named, and the
/// spill holds its value: `n := 4; FOR i := 1 TO n` is compiled with
/// `Scl_OptimizeObjectCode` as a store of `#n` to a scratch word and a test
/// against that word, so the `4` it holds is `n`, not a literal. A literal
/// bound is no spill and no test of one, and stays a literal (oracle
/// pr1124d, `night/req/t6d-u8`).
#[test]
fn a_spilled_for_bound_names_the_variable() {
    let blocks = Blocks {
        fbs: probes::SPILLED_LOOP_BOUNDS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::SPILLED_LOOP_BOUNDS, &blocks);
}

/// Conversions without code beside the code of a checked one: DINT_TO_TOD's
/// range check keeps its round trip, ==D and <>D on a REAL compare its bits
/// and a DINT beside them is DINT_TO_DWORD, a TIME compared by an INT
/// operation is its DINT narrowed, a TIME added to a TIME as a TIME_OF_DAY
/// goes through the DINT (oracle tod1126a, tod1126cn, tod1126dn; the pairwise
/// fuzzer, fz1126s1641; recompiled equal in tod1126a_r, tod1126cn_r,
/// tod1126dn_r).
#[test]
fn conversions_without_code_beside_a_checked_one() {
    check_with(
        probes::CHECKED_TOD.iter().chain(probes::REAL_BITS_COMPARES),
        &Blocks::default(),
    );
    check_with(
        probes::REAL_BITS_BESIDE
            .iter()
            .chain(probes::TIME_IN_INT_COMPARES),
        &Blocks::default(),
    );
    let blocks = Blocks {
        fcs: probes::CHECKED_CODELESS_FUZZ_CALLEES,
        fbs: probes::CHECKED_CODELESS_FUZZ_FBS,
        dbs: probes::CHECKED_CODELESS_FUZZ_DBS,
        ..Blocks::default()
    };
    check_with(probes::CHECKED_CODELESS_FUZZ_CALLEES, &Blocks::default());
    check_with(probes::CHECKED_CODELESS_FUZZ, &blocks);
}

/// `res_dt := FC1(T := dtv_c, D := t)`: an IEC function's DATE_AND_TIME
/// result is written through a pointer to the variable assigned (megaupl2
/// FC 254 and FC 255).
#[test]
fn iec_dt_function_results_lift_to_equivalent_sources() {
    let blocks = Blocks {
        fcs: probes::IEC_DT_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::IEC_DT_CALLERS, &blocks);
}

/// `FC430(EN := enable, ...)` then `IF ENO`, and `FC211(EN := ENO, ...)`:
/// the guard `A en; SAVE; CLR; A en; JCN` and `A BR` (megaupl2 FC 99, FC 282).
#[test]
fn call_en_and_eno_lift_to_their_sources() {
    let blocks = Blocks {
        fcs: probes::CALL_EN_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::CALL_EN_CALLERS, &blocks);
}

/// `FC30400(EN := TRUE, ..)` and `FC30400(EN := FALSE, ..)`, with
/// Scl_SetOKFlag and without: the SAVE of a constant before the call is
/// its EN, not a copy of the flag (oracle en1128a; megaupl2 FC 283).
#[test]
fn constant_call_en_lifts_to_its_source() {
    let blocks = Blocks {
        fcs: probes::CALL_EN_CONSTANT_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::CALL_EN_CONSTANT_CALLERS, &blocks);
}

/// A view of one element over a STRUCT TEMP is a plain STRUCT: as
/// `ARRAY[0..0] OF STRUCT` the copy's scratch cell moves (oracle stv1
/// FC952-FC954; mega upload FC150, FB306).
#[test]
fn one_element_views_lift_as_plain_structs() {
    let blocks = Blocks {
        dbs: probes::ONE_ELEMENT_VIEWS_DBS,
        ..Blocks::default()
    };
    check_with(probes::ONE_ELEMENT_VIEWS, &blocks);
}

/// An FB call through its instance DB with `EN := go` is the guarded call
/// an FC's is: the jump over it carries the EN, the ENO test after the join
/// stays (oracle lblk1204b FC32110.., mega11 FC219: refused as EnoSaved).
#[test]
fn an_instance_call_carries_the_guards_en() {
    let blocks = Blocks {
        fbs: probes::INSTANCE_CALL_EN_CALLEES,
        dbs: probes::INSTANCE_CALL_EN_DBS,
        ..Blocks::default()
    };
    check_with(probes::INSTANCE_CALL_EN, &blocks);
    let guarded = probes::INSTANCE_CALL_EN
        .iter()
        .filter(|case| case.source.contains("EN := go"))
        .count();
    assert_eq!(guarded, 8, "every option combination has its guarded call");
}

/// BYTE_, WORD_ and DWORD_TO_BOOL under Scl_SetOKFlag: the range check
/// before the shift is the conversion's, and `IF ENO` after it reads the
/// flag, which stays refused (oracle lblk1204c, mega11 FC225).
#[test]
fn a_bool_conversion_with_ok_flag_lifts_without_its_range_check() {
    check(probes::BOOL_RANGE);
    check(probes::OK_RETURN);
}

/// The join of an `IF ENO` whose THEN falls into an EN guard is the IF's
/// own block (oracle lblk1204e, mega11 FC219: refused as Jumps).
#[test]
fn an_if_eno_joining_into_an_en_guard_keeps_its_branch() {
    let blocks = Blocks {
        fcs: probes::GUARD_JOIN_FCS,
        fbs: probes::GUARD_JOIN_FBS,
        dbs: probes::GUARD_JOIN_DBS,
        ..Blocks::default()
    };
    check_with(probes::GUARD_JOIN, &blocks);
}

/// The copy after a BOOL conversion's store is the conversion's: the
/// constant of the next statement is no folded conversion (oracle
/// lblk1204d FC37107).
#[test]
fn the_copy_after_a_bool_conversion_folds_no_constant() {
    check(probes::BOOL_THEN);
}

/// `o := REAL_TO_INT(x)` unoptimized without the OK option is `RND; T #o`
/// and lifts as REAL_TO_INT, not DINT_TO_INT(ROUND(x)) (oracle lblk1204h
/// FC37590-FC37592; VM round lbh1204a).
#[test]
fn an_unoptimized_round_stored_in_an_int_is_real_to_int() {
    check(probes::REAL_TO_INT_UNOPTIMIZED);
}

/// A function's DATE_AND_TIME, REAL or TIME result passed on as an ANY,
/// `FC40100(any_target := FC40101(seed_value := x))`, is the nested call:
/// the result lands in a scratch temporary the ANY header and pointer name
/// (oracle lcp1205 FC40110-FC40133; lift808 FC25224 was refused as
/// CallParameter).
#[test]
fn a_call_result_passed_as_an_any_lifts_as_the_nested_call() {
    let blocks = Blocks {
        fcs: probes::CALL_RESULT_ANY_CALLEES,
        ..Blocks::default()
    };
    check_with(probes::CALL_RESULT_ANY, &blocks);
}
