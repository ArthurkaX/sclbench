//! Families of control flow: where the parser's templates tell statements
//! apart by their jumps.

use super::super::*;

/// With `Scl_CreateDebugInfo` an empty THEN before ELSE jumps right where
/// the IFs end at a loop's end, `ELSIF b THEN ; ELSE` (oracle lift619
/// FB941, FB943, FB945, FB946), while a CONTINUE goes to the step's own
/// label past a `CLR` where they end (FB942, FB944, FB947); the option
/// shows by a kept reload read after the body was parsed (FB941-FB945)
/// or by a cleared head (FB946, FB947).
#[test]
fn an_empty_then_is_no_continue_with_debug_info() {
    check_with(probes::EMPTY_THENS, &Blocks::default());
}

/// A REPEAT's CONTINUE goes to its UNTIL test, where the IFs last in the
/// body end too, with no `CLR` between under `Scl_CreateDebugInfo`:
/// `IF b THEN CONTINUE; END_IF; ..` last in an IF, not an empty THEN
/// before ELSE (the pairwise fuzzer, seed 20's FC20022, seed 503's
/// FC20146 in an ELSIF).
#[test]
fn a_repeat_continue_goes_where_the_ifs_end() {
    let blocks = Blocks {
        dbs: probes::REPEAT_CONTINUES_DBS,
        ..Blocks::default()
    };
    check_with(probes::REPEAT_CONTINUES, &blocks);
}

/// A FOR's CONTINUE takes the step's label at the first CONTINUE: the
/// labels after the loop are counted with it, and an IF folded to TRUE
/// with an ELSE is told from an IF FALSE by them (the pairwise fuzzer,
/// seed 27's FC20033, seed 1031's FC21074).
#[test]
fn a_for_continue_takes_the_step_label() {
    for (number, labels) in CONTINUE_LABELS {
        let case = probes::CONTINUE_LABELS
            .iter()
            .find(|case| case.number == *number)
            .expect("the table names probes of its family");
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, case.source, "block {number}"),
            Err(error) => panic!("block {number}: {error}"),
        }
    }
}

/// The labels of [`probes::CONTINUE_LABELS`] by offset, as their network
/// tables store them.
const CONTINUE_LABELS: &[(u16, &[(usize, &str)])] = &[
    (
        20033,
        &[
            (0x0012, "A7d0"),
            (0x0034, "A7d2"),
            (0x008a, "A7d3"),
            (0x00aa, "A7d1"),
            (0x00bc, "A7d4"),
            (0x00ea, "A7d6"),
            (0x010a, "A7d8"),
            (0x014a, "A7d9"),
            (0x0156, "A7da"),
            (0x017a, "A7db"),
            (0x01d4, "A7dd"),
            (0x0212, "A7de"),
        ],
    ),
    (
        21074,
        &[
            (0x0008, "A7d0"),
            (0x003c, "A7d3"),
            (0x0048, "A7d4"),
            (0x005a, "A7d5"),
            (0x0066, "A7d6"),
            (0x0088, "A7d7"),
            (0x009c, "A7d2"),
            (0x00a0, "A7d1"),
            (0x00d2, "A7d9"),
            (0x00fa, "A7da"),
            (0x0142, "A7db"),
            (0x015e, "A7dd"),
            (0x017a, "A7de"),
            (0x018c, "A7dc"),
            (0x0194, "A7e0"),
            (0x01b4, "A7e3"),
            (0x01e2, "A7e4"),
            (0x01f4, "A7e5"),
            (0x0210, "A7e2"),
            (0x024a, "A7e8"),
            (0x025c, "A7e7"),
            (0x029c, "A7ea"),
            (0x02bc, "A7eb"),
            (0x02d8, "A7e9"),
            (0x02ea, "A7ec"),
            (0x02fc, "A7ee"),
            (0x0322, "A7f1"),
            (0x032e, "A7f2"),
            (0x0340, "A7f3"),
            (0x0352, "A7f4"),
            (0x0368, "A7f0"),
            (0x037e, "A7ed"),
            (0x03a6, "A7f7"),
            (0x03ce, "A7f8"),
            (0x03d6, "A7f5"),
        ],
    ),
];

/// `CONTINUE; EXIT;` last in a WHILE's body is the code of `IF FALSE
/// THEN EXIT; END_IF` there; the labels after the loop tell them, the IF
/// taking one and the WHILE's CONTINUE none (oracle pr1123v FC23800,
/// FC23801; FC23802 and FC23803 the IFs of a CONTINUE).
#[test]
fn a_continue_and_a_dead_exit_are_told_by_the_labels_after_the_loop() {
    for (number, labels) in CONTINUE_EXITS {
        let case = probes::CONTINUE_EXITS
            .iter()
            .find(|case| case.number == *number)
            .expect("the table names probes of its family");
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, case.source, "block {number}"),
            Err(error) => panic!("block {number}: {error}"),
        }
    }
}

/// The labels of [`probes::CONTINUE_EXITS`] by offset.
const CONTINUE_EXITS: &[(u16, &[(usize, &str)])] = &[
    (
        23800,
        &[
            (0x0008, "A7d0"),
            (0x0030, "A7d1"),
            (0x0050, "A7d2"),
            (0x0062, "A7d3"),
        ],
    ),
    (
        23801,
        &[
            (0x0008, "A7d0"),
            (0x0030, "A7d1"),
            (0x0050, "A7d3"),
            (0x0062, "A7d4"),
        ],
    ),
    (
        23802,
        &[
            (0x0008, "A7d0"),
            (0x0030, "A7d1"),
            (0x0050, "A7d3"),
            (0x0062, "A7d4"),
        ],
    ),
    (
        23803,
        &[
            (0x0008, "A7d0"),
            (0x0034, "A7d1"),
            (0x0054, "A7d3"),
            (0x0066, "A7d4"),
        ],
    ),
];

/// EXIT in a THEN and EXIT as the ELSE: the THEN's dead `JU end` lies
/// between two jumps out of the loop, `JU exit; JU end; other: JU exit`,
/// which is no folded `IF FALSE THEN CONTINUE` (oracle lift513: WHILE
/// FC12901, with `Scl_CreateDebugInfo` FC12902, unoptimized FC12903, FOR
/// FC12904, a lone IF FC12905, REPEAT FC12907; FC12906 and FC12908 the
/// shapes beside it).
#[test]
fn exit_then_and_exit_else_fold_nothing() {
    let blocks = Blocks {
        fcs: probes::LOOP_EXIT_ELSE,
        ..Blocks::default()
    };
    check_with(probes::LOOP_EXIT_ELSE, &blocks);
}

/// The last branch of an ELSIF chain without ELSE that ends in an IF with
/// CONTINUE or EXIT: its JCN goes on to the loop's head past the chain's
/// end, as in a chain whose branch is that jump alone (oracle lift514:
/// WHILE FC12909, EXIT FC12912; lift504 FB11700 in a FOR's WHILE).
/// Written ELSE IF (FC12910) the nested IF's JCN stays at the latch,
/// which is no `ELSE ;`. FC12911, the chain in a FOR, has every jump at
/// the increment and is lifted as ELSE IF, which gives the same code
/// (recompiled as lift515).
#[test]
fn elsif_ending_in_a_nested_jump() {
    check_with(probes::ELSIF_CONTINUE, &Blocks::default());
}

/// A WHILE ending a loop's body with another WHILE after an IF with
/// ELSIF: the inner WHILE's exit goes straight to the outer head, so the
/// outer latch `JU` back to where the IF's THEN jumps is dead; it is the
/// latch, not the IF's end (oracle lift586 FC13472-FB13477; lift492
/// FB11418, refused before, and lift477 FC11057, lifted as a WHILE).
#[test]
fn a_dead_latch_after_an_if_is_no_end_of_it() {
    check_with(probes::NESTED_WHILE_ENDS, &Blocks::default());
}

/// A folded `IF FALSE THEN RETURN` (or EXIT) as a CASE arm's body: in the
/// last arm without ELSE the tests' `JC` goes past the dead code to the end
/// (oracle lift516 FC12917, in a WHILE FC12920), in the middle FC12918,
/// before an ELSE FC12919; after the CASE (FC12921) the arms' jumps stay
/// at its `JU`. The folded condition is lifted as FALSE.
#[test]
fn folded_if_as_a_case_arm() {
    check_with(probes::CASE_FOLDED_ARM, &Blocks::default());
}

/// A CASE with ELSE in a folded `IF TRUE THEN .. ELSE .. END_IF`: the arms
/// jump to the `JU` that skips the dead ELSE, which a CASE's end fences, so
/// the CASE ends there and the dead code is an IF FALSE after it (oracle
/// lift517 FC12922 in a FOR, FC12925 at the top; FC12923, written that way,
/// gives the same code). In a WHILE (FC12924) the dead code before the
/// latch is refused as unreachable.
#[test]
fn case_ends_at_a_folded_if_true() {
    check_with(probes::CASE_FOLDED_IF, &Blocks::default());
}

/// A folded `IF TRUE THEN .. ELSIF ..` in a CASE arm: the jumps out of the
/// dead ELSIF go on to the CASE's end, where an IF FALSE or an `ELSE IF`
/// stops them at the arm's `JU` (oracle lift522 FC12942; FC12943, FC12944
/// stop; at the top and in a FOR the IF FALSE stays, the same code).
#[test]
fn folded_if_true_with_elsif() {
    check_with(probes::FOLDED_IF_TRUE, &Blocks::default());
}

/// `A; IF FALSE THEN B; END_IF` and `IF TRUE THEN A; ELSE B; END_IF` are
/// the same code, told apart by the numbers of the compiler's labels: the
/// IF TRUE takes its ELSE's label before A and the end's after it, which
/// names the `JU`'s target (oracle lift522 FC12945, FC12946, in a FOR
/// FC12948); written as IF FALSE the target is the IF's own label
/// (FC12947), named so over the label of the IF inside it. A loop in A has
/// its head one further than the labels before it take (lift685 FC15000).
#[test]
fn folded_if_true_is_told_by_the_label_numbers() {
    for (family, number, labels, body) in FOLDED_IF_TRUE_LABELS {
        let case = family
            .iter()
            .find(|case| case.number == *number)
            .expect("the table names probes of its family");
        let head = case.source.find("BEGIN\n").expect("a probe has a body");
        let expected = format!("{}BEGIN\n{body}", &case.source[..head]);
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, expected, "block {number}"),
            Err(error) => panic!("block {number}: {error}"),
        }
    }
}

/// Probes by family and number with their labels by offset and the body
/// lifted.
type LabeledBodies = &'static [(
    &'static [Case],
    u16,
    &'static [(usize, &'static str)],
    &'static str,
)];

const FOLDED_IF_TRUE_LABELS: LabeledBodies = &[
    (
        probes::HELD_CONDITIONS,
        15000,
        &[(0x000a, "A7d1"), (0x004e, "A7d3")],
        "  IF TRUE THEN
    WHILE kn < 8 DO
      kn := kn + 1;
      kr := 100.0;
    END_WHILE;
  ELSE
    kr := ka - kr;
  END_IF;
END_FUNCTION
",
    ),
    (
        probes::FOLDED_IF_TRUE,
        12945,
        &[(0x003c, "A7d3"), (0x004e, "A7d2"), (0x005c, "A7d1")],
        "  IF TRUE THEN
    x := x + 1;
  ELSIF d THEN
    IF e THEN
      x := x + 2;
    ELSE
      x := x + 3;
    END_IF;
  ELSE
    x := x + 4;
  END_IF;
  x := x + 9;
END_FUNCTION
",
    ),
    (
        probes::FOLDED_IF_TRUE,
        12946,
        &[(0x0034, "A7d2"), (0x0042, "A7d1")],
        "  IF TRUE THEN
    x := x + 1;
  ELSIF e THEN
    x := x + 2;
  ELSE
    x := x + 3;
  END_IF;
  x := x + 9;
END_FUNCTION
",
    ),
    (
        probes::FOLDED_IF_TRUE,
        12947,
        &[(0x0034, "A7d1"), (0x0042, "A7d0")],
        "  x := x + 1;
  IF FALSE THEN
    IF e THEN
      x := x + 2;
    ELSE
      x := x + 3;
    END_IF;
  END_IF;
  x := x + 9;
END_FUNCTION
",
    ),
    (
        probes::FOLDED_IF_TRUE,
        12948,
        &[
            (0x0010, "A7d0"),
            (0x0052, "A7d5"),
            (0x0064, "A7d4"),
            (0x0072, "A7d3"),
            (0x0092, "A7d1"),
        ],
        "  FOR i := 1 TO 4 DO
    IF TRUE THEN
      x := x + 1;
    ELSIF d THEN
      IF e THEN
        x := x + 2;
      ELSE
        x := x + 3;
      END_IF;
    ELSE
      x := x + 4;
    END_IF;
    x := x + 5;
  END_FOR;
  x := x + 9;
END_FUNCTION
",
    ),
];

/// A folded IF FALSE last in an IF, both ending at one address, is after
/// that IF when the label there is the one the folded IF takes after it,
/// inside when it is the IF's own (oracle lift683 FC14950, FC14953, both
/// written after the IF; lift737 FC16578 written inside).
#[test]
fn folded_if_after_an_if_is_told_by_the_label_numbers() {
    for (family, number, labels, body) in FOLDED_AFTER_LABELS {
        let case = family
            .iter()
            .find(|case| case.number == *number)
            .expect("the table names probes of its family");
        let head = case.source.find("BEGIN\n").expect("a probe has a body");
        let expected = format!("{}BEGIN\n{body}", &case.source[..head]);
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, expected, "block {number}"),
            Err(error) => panic!("block {number}: {error}"),
        }
    }
}

const FOLDED_AFTER_LABELS: LabeledBodies = &[
    (
        probes::IFS_BEFORE_FOLDED,
        14950,
        &[(0x001e, "A7d0"), (0x0034, "A7d2"), (0x004a, "A7d3")],
        "  IF ka THEN\n    kx := 1;\n  ELSIF kb THEN\n    kx := 2;\n  ELSE\n    kx := 3;\n  END_IF;\n  IF FALSE THEN\n    RETURN;\n  END_IF;\n  kx := 4;\nEND_FUNCTION\n",
    ),
    (
        probes::IFS_BEFORE_FOLDED,
        14953,
        &[(0x0026, "A7d1")],
        "  IF ka THEN\n    kx := 1;\n  END_IF;\n  IF FALSE THEN\n    RETURN;\n  END_IF;\n  kx := 4;\nEND_FUNCTION\n",
    ),
    (
        probes::FOLDED_AFTER_RETURN,
        16578,
        &[(0x0028, "A7d0")],
        "  IF ca THEN\n    IF cb THEN\n      RETURN;\n    END_IF;\n    IF FALSE THEN\n      RETURN;\n    END_IF;\n  END_IF;\n  yo := 1;\nEND_FUNCTION\n",
    ),
];

/// Where a statement before an IF is one no rule counts (a FOR by 3), the
/// label at the IF's end numbers what follows: FB20053's IF is A7d9, its
/// end A7db, so the IF after it is A7da and a folded IF FALSE ending there
/// is after the IF, not inside (the pairwise fuzzer, seed 40's FB20053).
#[test]
fn an_if_end_label_numbers_the_statements_after_it() {
    let blocks = Blocks {
        fcs: probes::FOLDS_AFTER_ANCHORED_CALLEES,
        dbs: probes::FOLDS_AFTER_ANCHORED_DBS,
        ..Blocks::default()
    };
    let labels: &[(usize, &str)] = &[
        (0x002e, "A7d0"),
        (0x006a, "A7d1"),
        (0x0072, "A7d2"),
        (0x0090, "A7d4"),
        (0x0098, "A7d5"),
        (0x00aa, "A7d3"),
        (0x010c, "A7d6"),
        (0x012c, "A7d8"),
        (0x013e, "A7d7"),
        (0x0172, "A7d9"),
        (0x01b6, "A7db"),
        (0x01e8, "A7dd"),
        (0x022a, "A7dc"),
    ];
    verdict(
        probes::FOLDS_AFTER_ANCHORED
            .iter()
            .map(|case| (case, lift_labeled_with(case, case.code, labels, &blocks))),
    );
}

/// A folded IF TRUE's dead ELSE before a folded IF FALSE with ELSIF or
/// ELSE jumps to the second IF's test, which a THEN of an IF FALSE with
/// ELSE does not: the two IFs are lifted apart (oracle lift524; FC12953
/// written as one IF FALSE, FC12957 without ELSIF; recompiled as lift525).
#[test]
fn folded_else_before_a_folded_elsif() {
    check_with(probes::FOLDED_ELSE, &Blocks::default());
}

/// lift729: the dead `JU` of a folded ELSIF FALSE is inside the ELSE whose
/// IF it ends (the pairwise fuzzer, seed 377's FC20114).
#[test]
fn folded_elsif_ending_an_else() {
    check_with(probes::FOLDED_ELSIF_ENDS, &Blocks::default());
}

/// lift730: a folded IF FALSE after an inner IF ends the THEN when the THEN's
/// own `JU` is dead past it (the pairwise fuzzer, seed 563's FC20521).
#[test]
fn folded_if_after_an_inner_if_ends_the_then() {
    check_with(probes::FOLDED_AFTER_INNER_IF, &Blocks::default());
}

/// lift731: a folded EXIT in a REPEAT of a CASE's last arm is inside the arm
/// (the pairwise fuzzer, seed 713's FC20104).
#[test]
fn folded_exit_in_a_last_arm_repeat() {
    check_with(probes::FOLDED_EXIT_LAST_ARM, &Blocks::default());
}

/// lift735: a folded IF TRUE with a dead ELSIF and no ELSE at the end of a
/// WHILE's body (the pairwise fuzzer, seed 307's FC20520).
#[test]
fn dead_elsif_after_a_folded_true_in_a_while() {
    check_with(probes::DEAD_ELSIF_IN_WHILE, &Blocks::default());
}

/// lift735, lift740: a folded IF FALSE around an IF and a folded IF TRUE
/// with a chain of dead ELSIFs at the end of a loop's body.
#[test]
fn folded_ifs_at_the_end_of_a_loop() {
    check_with(probes::FOLDED_IFS_IN_LOOPS, &Blocks::default());
}

/// lift746: a dead ELSIF's bare `JCN` inside a THEN, an ELSE or a CASE arm
/// reads the RLO of the code before the folded IF's `JU`.
#[test]
fn bare_dead_elsif_reads_the_rlo_before_the_jump() {
    check_with(probes::DEAD_ELSIF_RLO, &Blocks::default());
}

/// lift752b: a THEN ending in a loop leaves its own `JU` dead before the
/// folded ELSIF's, and the enclosing IF does not end at it (the pairwise
/// fuzzer, seed 887's FB20556, cut down one piece at a time).
#[test]
fn a_loop_ending_the_then_before_a_dead_elsif() {
    let blocks = Blocks {
        fbs: probes::FUNCTION_RELOAD_CALL_FB,
        ..Blocks::default()
    };
    check_with(probes::PAIRED_DEAD_JUMPS.into_iter().flatten(), &blocks);
}

/// fz1121s1071: a folded `JU` past where an IF's forward JCN goes, ending a
/// WHILE whose head is that target, is not the IF's folded ELSIF (the
/// pairwise fuzzer, seed 1099's FC21124).
#[test]
fn folded_jump_past_a_forward_jcn_is_after_the_if() {
    let blocks = Blocks {
        fcs: probes::FORWARD_JCN_ELSE_CALLEES,
        fbs: probes::FORWARD_JCN_ELSE_FB_CALLEES,
        dbs: probes::FORWARD_JCN_ELSE_DBS,
        ..Blocks::default()
    };
    check_with(probes::FORWARD_JCN_ELSE, &blocks);
}

/// fz1120s1271, fz1119n439: an IF without ELSE ends at the folded `JU` of an
/// IF FALSE right after it when that IF has an ELSE where the JCN lands, and
/// not when a jump of its THEN goes on past that `JU` (the pairwise fuzzer,
/// seed 1271's FB20646 and seed 439's FB20264, refused as Jumps before).
#[test]
fn a_folded_if_after_a_then_ends_it() {
    let blocks = Blocks {
        fcs: probes::FOLDED_IF_ENDS_A_THEN_CALLEES,
        fbs: probes::FOLDED_IF_ENDS_A_THEN_FB_CALLEES,
        dbs: probes::FOLDED_IF_ENDS_A_THEN_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_IF_ENDS_A_THEN, &blocks);
}

/// lift744: a folded IF TRUE's `JU` before a dead ELSIF whose condition
/// the RLO holds is a block of its own (the pairwise fuzzer, seed 861's
/// FB20261).
#[test]
fn folded_jump_before_a_bare_jcn() {
    check_with(probes::BARE_DEAD_ELSIF, &Blocks::default());
}

/// pr1122b: a condition folded to TRUE leaves no test, and the branch's
/// dead ELSE follows its `JU` and ends in a `JU` the compiler threads on
/// (oracle lift748 FC17437, FC17445, FC17453 and pr1122b FC23121-FC23126).
#[test]
fn a_condition_folded_to_true_keeps_its_dead_else() {
    check_with(probes::ELSIF_TRUE, &Blocks::default());
}

/// lift737: a folded IF FALSE right after an IF ending in RETURN at the end
/// of a THEN without ELSE is inside it (the pairwise fuzzer, seed 837's
/// FC20579).
#[test]
fn folded_if_after_a_return_in_a_then() {
    check_with(probes::FOLDED_AFTER_RETURN, &Blocks::default());
}

/// lift732: an FB's output holding a constant is the selector of every range
/// test of a CASE (the pairwise fuzzer, seed 478's FB20288).
#[test]
fn held_constant_selector_in_every_case_test() {
    check_with(probes::CASE_HELD_SELECTOR, &Blocks::default());
}

/// An IF FALSE after an IF whose ELSE ends in a WHILE: the WHILE's exit
/// stops at the live `JU` over the dead THEN, which inside the ELSE it is
/// threaded past (oracle lift631; found by the pairwise fuzzer, seed 15).
#[test]
fn folded_if_after_an_else_ending_in_a_loop() {
    check_with(probes::FOLDED_AFTER_ELSE, &Blocks::default());
}

/// A CASE's last arm jumps to its ELSE, and the compiler threads that
/// jump on through the ELSE's first jump when the ELSE leaves the CASE
/// otherwise (EXIT, CONTINUE, RETURN, a folded IF): the emitter does not
/// fence the ELSE (oracle lift527, recompiled as liftgate5263; found on a
/// fuzzed block of lift526).
#[test]
fn case_else_jumps_are_threaded() {
    check_with(probes::CASE_ELSE_EXIT, &Blocks::default());
}

/// A folded `IF FALSE THEN EXIT` in a WHILE, the only arm of a CASE
/// without ELSE: the dead `JU` of the EXIT is not the arm's end (oracle
/// lift638 FC1381-FC1387; the pairwise fuzzer found it, seed 22's FB20005).
#[test]
fn a_folded_exit_does_not_end_a_case_arm() {
    check_with(probes::FOLDED_CASE_EXITS, &Blocks::default());
}

/// The last arm of a CASE with an empty ELSE jumps right after it: an IF
/// ending the arm has no `ELSE ;` of its own, which adds a `JU` (oracle
/// lift520: FC12936, in an IF FC12939; FC12937 has both, FC12938 no ELSE,
/// FC12940 the IF in a middle arm).
#[test]
fn case_arm_ends_in_an_if() {
    check_with(probes::CASE_ARM_END, &Blocks::default());
}

/// A THEN whose nested IFs jump to where an ELSE would start has none: its
/// last `JU` is the GOTO, EXIT or CONTINUE of the innermost IF (oracle
/// lift518; FC12930 has a real ELSE, its nested JCN goes to the end). The
/// label `A000` comes by target offset, as the tests decode without the
/// network table.
#[test]
fn then_falling_into_the_next_statement() {
    for (case, label) in
        probes::THEN_FALLS_IN
            .iter()
            .zip([Some(106), Some(70), None, None, None, Some(128)])
    {
        let labels: Vec<(usize, &str)> = label.map(|offset| (offset, "A000")).into_iter().collect();
        match lift_labeled(case, &labels) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}

/// An ELSIF a stored label table tells from `ELSE IF`, lifted with the table
/// the network table holds: the harness passed no labels at all, so a block
/// whose source form depends on them lifted otherwise here than through
/// `project lift` (fz1121s919 FC21052: `ELSE IF inbo1` here, `ELSIF inbo1`
/// there). The table comes from the same place `project lift` reads it, so a
/// case is no longer lifted with a different input than the project path gives
/// the lifter.
#[test]
fn an_elsif_is_told_by_the_stored_labels() {
    for case in probes::ELSIF_STORED_LABELS {
        let labels = probes::ELSIF_STORED_LABELS_LABELS
            .iter()
            .find(|(number, _)| *number == case.number)
            .map_or(&[][..], |(_, labels)| *labels);
        assert!(!labels.is_empty(), "block {} has no labels", case.number);
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}

/// ELSIF and `ELSE IF` with the same code, told apart by the numbers of the
/// compiler's labels: the end of an ELSIF chain is named by its last
/// branch's label, taken after the end's and the THEN's (oracle lift604,
/// lift605). Without the labels both lift as `ELSE IF`.
#[test]
fn elsif_is_told_by_the_label_numbers() {
    for case in probes::NUMBERED_ELSIFS {
        let labels = NUMBERED_ELSIF_LABELS
            .iter()
            .find(|(number, _)| *number == case.number)
            .map_or(&[][..], |(_, labels)| *labels);
        assert!(!labels.is_empty(), "block {} has no labels", case.number);
        match lift_labeled(case, labels) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}

/// The compiler's labels of NUMBERED_ELSIFS by offset: the tables decode
/// without the network table that stores them (`project stl --offsets`).
const NUMBERED_ELSIF_LABELS: &[(u16, &[(usize, &str)])] = &[
    (13785, &[(0x001c, "A7d0"), (0x002e, "A7d1")]),
    (
        13786,
        &[(0x001c, "A7d0"), (0x0032, "A7d2"), (0x0044, "A7d1")],
    ),
    (
        13787,
        &[(0x0020, "A7d1"), (0x002c, "A7d0"), (0x003e, "A7d3")],
    ),
    (
        13788,
        &[(0x0020, "A7d1"), (0x002c, "A7d0"), (0x003e, "A7d2")],
    ),
    (
        13789,
        &[(0x001c, "A7d0"), (0x0036, "A7d3"), (0x003e, "A7d2")],
    ),
    (13791, &[(0x0024, "A7d1"), (0x0036, "A7d0")]),
    (13792, &[(0x001c, "A7d0"), (0x002e, "A7d2")]),
    (13793, &[(0x001c, "A7d0"), (0x002e, "A7d1")]),
    (
        13794,
        &[
            (0x0024, "A7d1"),
            (0x0036, "A7d2"),
            (0x003a, "A7d0"),
            (0x0042, "A7d4"),
        ],
    ),
    (
        13795,
        &[
            (0x0024, "A7d1"),
            (0x0036, "A7d3"),
            (0x003a, "A7d0"),
            (0x0042, "A7d4"),
        ],
    ),
    (
        13796,
        &[(0x001c, "A7d0"), (0x0032, "A7d2"), (0x0044, "A7d3")],
    ),
    (13797, &[(0x0024, "A7d0"), (0x0036, "A7d2")]),
    (13798, &[(0x0024, "A7d0"), (0x0036, "A7d3")]),
    (
        13799,
        &[
            (0x0024, "A7d1"),
            (0x0036, "A7d2"),
            (0x003a, "A7d0"),
            (0x004c, "A7d4"),
        ],
    ),
    (
        13800,
        &[
            (0x0024, "A7d1"),
            (0x0036, "A7d2"),
            (0x003a, "A7d0"),
            (0x004c, "A7d5"),
        ],
    ),
    (
        13801,
        &[
            (0x0028, "A7d2"),
            (0x0034, "A7d1"),
            (0x0046, "A7d3"),
            (0x004a, "A7d0"),
            (0x0052, "A7d5"),
        ],
    ),
    (
        13802,
        &[
            (0x0028, "A7d2"),
            (0x0034, "A7d1"),
            (0x0046, "A7d4"),
            (0x004a, "A7d0"),
            (0x0052, "A7d5"),
        ],
    ),
    (
        13803,
        &[
            (0x0028, "A7d2"),
            (0x0034, "A7d3"),
            (0x0046, "A7d4"),
            (0x004e, "A7d1"),
            (0x0052, "A7d0"),
            (0x0064, "A7d6"),
        ],
    ),
    (
        13805,
        &[(0x0010, "A7d1"), (0x0030, "A7d0"), (0x0042, "A7d3")],
    ),
    (
        13806,
        &[(0x0010, "A7d1"), (0x0030, "A7d0"), (0x0042, "A7d4")],
    ),
    (
        13807,
        &[(0x0018, "A7d1"), (0x0040, "A7d0"), (0x0052, "A7d3")],
    ),
    (
        13808,
        &[(0x0018, "A7d1"), (0x0040, "A7d0"), (0x0052, "A7d4")],
    ),
    (
        13809,
        &[
            (0x0008, "A7d0"),
            (0x0026, "A7d3"),
            (0x0032, "A7d2"),
            (0x0044, "A7d4"),
            (0x0050, "A7d1"),
        ],
    ),
    (
        13810,
        &[
            (0x0008, "A7d0"),
            (0x0026, "A7d3"),
            (0x0032, "A7d2"),
            (0x0044, "A7d5"),
            (0x0050, "A7d1"),
        ],
    ),
    (
        13811,
        &[
            (0x001c, "A7d0"),
            (0x002e, "A7d2"),
            (0x0044, "A7d3"),
            (0x0056, "A7d4"),
        ],
    ),
    (
        13812,
        &[
            (0x001c, "A7d0"),
            (0x002e, "A7d2"),
            (0x0044, "A7d3"),
            (0x0056, "A7d5"),
        ],
    ),
];

/// Two IFs folded to FALSE in a row: the first one's ELSE ends at the
/// second's `JU` over its dead THEN, which `cfg::blocks` cuts off as a
/// block of its own (oracle lift649b, lift650; the pairwise fuzzer found
/// it, seed 29's FC20046).
#[test]
fn an_else_ends_at_the_next_folded_if() {
    check_with(probes::THREADED_FOLDED_IFS, &Blocks::default());
}

/// An IF or ELSIF folded to FALSE at the end of a loop's body: its dead
/// `JU` and the JCN before it go back to the head, past the dead latch
/// (oracle lift653; the pairwise fuzzer found it, seed 38's FC20011).
#[test]
fn a_folded_branch_ends_a_loop_body() {
    check_with(probes::FOLDED_LOOP_ELSIF, &Blocks::default());
}

/// A CASE selector kept in the accumulators past another statement is
/// the variable that holds it on this path (oracle lift653; the pairwise
/// fuzzer found it, seed 38's FB20043).
#[test]
fn a_case_selector_is_held_past_a_statement() {
    check_with(probes::KEPT_CASE_SELECTOR, &Blocks::default());
}

/// Unoptimized code loads an element staged for its conversion where the
/// source has it (oracle lift653; the pairwise fuzzer found it, seed 37's
/// FB20014).
#[test]
fn a_staged_element_keeps_its_place() {
    check_with(probes::STAGED_ELEMENT_ORDER, &Blocks::default());
}

#[test]
fn repeat_exits_stay_with_debug_info() {
    check_with(probes::REPEAT_EXITS, &Blocks::default());
}

/// An IF nested in an ELSE, or an ELSIF chain without ELSE, ends where
/// its `JU`s stop at an IF folded to FALSE after it (oracle lift683
/// FC14950-FC14963; the pairwise fuzzer, seed 87's FC20023).
#[test]
fn ifs_end_before_a_folded_if() {
    check_with(probes::IFS_BEFORE_FOLDED, &Blocks::default());
}

/// Without Scl_CreateDebugInfo the ends of the IFs last in a THEN stop at
/// the `JU` of an IF folded to FALSE right after, the outer JCN goes past
/// it (oracle lift694; the pairwise fuzzer, seed 188's FC20233).
#[test]
fn nested_ends_stop_at_a_folded_if() {
    check_with(probes::NESTED_ENDS_BEFORE_FOLDED, &Blocks::default());
}

/// A jump on a constant a variable holds tests that variable (oracle
/// lift685 FC15006-FC15011; the pairwise fuzzer, seed 111's FB20352).
#[test]
fn a_jump_tests_the_variable_holding_a_constant() {
    check_with(probes::HELD_CONDITIONS, &Blocks::default());
}

/// Code behind a loop's `JU` and a dead `JU` goes on from the state the
/// loop body left (oracle lift686 FB15021; the pairwise fuzzer, seed
/// 110's FB20315).
#[test]
fn an_else_after_dead_jumps_goes_on_from_the_then() {
    check_with(probes::LINEAR_AFTER_DEAD_JUMPS, &Blocks::default());
}

/// Behind two dead `JU`s, a FOR's threaded `JU end` and a folded ELSIF's,
/// the dead code goes on from the state the FOR's increment left: an
/// index without its `L #kidx` (the pairwise fuzzer, seed 990's FC21576).
#[test]
fn dead_code_after_two_dead_jumps_goes_on_from_the_loop() {
    let blocks = Blocks {
        fbs: probes::DEAD_JUMP_CHAIN_CALL_FB,
        dbs: probes::DEAD_JUMP_CHAIN_DBS,
        ..Blocks::default()
    };
    check_with(probes::DEAD_JUMP_CHAINS, &blocks);
}

/// A dead `JU` right after a loop nested inside a THEN is a folded
/// `IF TRUE .. ELSE ..` inside the THEN, not the outer IF's folded ELSIF
/// (oracle lift698 FC15549-FC15564; the pairwise fuzzer, seed 224's FC20377).
#[test]
fn folded_if_true_after_a_nested_loop() {
    check_with(probes::FOLDED_NESTED_LOOP, &Blocks::default());
}

/// A FOR's step takes no label, constant or not: a `FOR BY 2` numbers the
/// labels after it exactly as a `FOR BY 1` does, so the folded IF FALSE
/// written after the loop's own IF is placed after it, not inside its ELSE
/// (oracle fz1119n295 FC20597, fz1120s1231 FC20088).
#[test]
fn a_for_step_takes_no_label() {
    let blocks = Blocks {
        fcs: probes::FOR_BY_LABELS_CALLEES,
        dbs: probes::FOR_BY_LABELS_DBS,
        ..Blocks::default()
    };
    // The test decodes without the network table, which names the compiler's
    // labels; these are FC20597's, by the offset of the block they name.
    let labels: &[(usize, &str)] = &[
        (0x0064, "A7d0"),
        (0x0082, "A7d2"),
        (0x008c, "A7d3"),
        (0x009e, "A7d1"),
        (0x00d4, "A7d5"),
        (0x0100, "A7d6"),
        (0x019a, "A7d7"),
        (0x01b6, "A7d9"),
        (0x01d0, "A7d8"),
        (0x01d8, "A7da"),
        (0x01fc, "A7dc"),
        (0x020c, "A7de"),
        (0x0222, "A7df"),
        (0x0234, "A7db"),
        (0x0264, "A7e0"),
        (0x028a, "A7e2"),
        (0x02da, "A7e1"),
    ];
    verdict(
        probes::FOR_BY_LABELS
            .iter()
            .map(|case| (case, lift_labeled_with(case, case.code, labels, &blocks))),
    );
}

/// A REPEAT whose body EXITs takes a label of its own at its end, between
/// its head's and its body's first: seed 903's FC20604 heads A7d0, its
/// `IF .. EXIT` jumps to A7d2 and its body starts at A7d1, where a REPEAT
/// without EXIT takes only the head's and its test's. The count stopped at
/// any EXITing REPEAT, so a folded IF FALSE written after one stayed inside
/// the IF before it (FC20604, and seed 919's FC21052).
#[test]
fn a_repeat_with_an_exit_takes_two_labels() {
    let blocks = Blocks {
        fcs: probes::REPEAT_WITH_EXIT_TAKES_TWO_LABELS_CALLEES,
        dbs: probes::REPEAT_WITH_EXIT_TAKES_TWO_LABELS_DBS,
        ..Blocks::default()
    };
    let labels: &[(usize, &str)] = &[
        (0x0018, "A7d0"),
        (0x0032, "A7d2"),
        (0x008e, "A7d1"),
        (0x0114, "A7d3"),
        (0x016a, "A7d4"),
        (0x0172, "A7d5"),
        (0x0190, "A7d7"),
        (0x01a0, "A7d8"),
        (0x01c0, "A7d6"),
        (0x01dc, "A7d9"),
        (0x0222, "A7da"),
        (0x0294, "A7dc"),
        (0x02d4, "A7dd"),
        (0x02f4, "A7db"),
        (0x0352, "A7df"),
        (0x0380, "A7e0"),
        (0x03de, "A7e1"),
        (0x040e, "A7e3"),
        (0x0482, "A7e5"),
        (0x0514, "A7e4"),
    ];
    let cases = probes::REPEAT_WITH_EXIT_TAKES_TWO_LABELS;
    verdict(
        cases
            .iter()
            .map(|case| (case, lift_labeled_with(case, case.code, labels, &blocks))),
    );
}

/// A live `JU` over dead code is a folded IF's own only where that folded
/// code ends (or at the THEN's end, when the folded IF is its last
/// statement). FC20908's `JCN A7df; ..; JU A7e0` skips one dead block and
/// lands on the CASE's end, past the folded code ending before the ELSE at
/// A7df; read as a fold, everything after it went inside an IF that never
/// runs, and the block was refused `Structure` at its ELSE.
#[test]
fn a_jump_lands_on_the_fold_it_skips() {
    let blocks = Blocks {
        fcs: probes::JUMP_LANDS_ON_THE_FOLD_CALLEES,
        fbs: probes::JUMP_LANDS_ON_THE_FOLD_FB_CALLEES,
        dbs: probes::JUMP_LANDS_ON_THE_FOLD_DBS,
        ..Blocks::default()
    };
    let labels: &[(usize, &str)] = &[
        (0x001e, "A7d1"),
        (0x004a, "A7d0"),
        (0x0078, "A7d7"),
        (0x00ae, "A7d8"),
        (0x00c0, "A7d9"),
        (0x00dc, "A7da"),
        (0x00e8, "A7d6"),
        (0x0100, "A7dc"),
        (0x0134, "A7dd"),
        (0x013c, "A7db"),
        (0x014e, "A7df"),
        (0x0160, "A7e0"),
        (0x0184, "A7e1"),
        (0x0192, "A7e2"),
        (0x01ba, "A7e3"),
        (0x0222, "A7e4"),
        (0x0230, "A7e6"),
        (0x024c, "A7e8"),
        (0x02b2, "A7e7"),
        (0x02c8, "A7ea"),
        (0x02da, "A7e5"),
        (0x02e2, "A7eb"),
        (0x02fc, "A7ed"),
        (0x0334, "A7ec"),
        (0x0382, "A7f1"),
        (0x03ce, "A7f0"),
        (0x03f0, "A7ee"),
        (0x0428, "A7f3"),
    ];
    verdict(
        probes::JUMP_LANDS_ON_THE_FOLD
            .iter()
            .map(|case| (case, lift_labeled_with(case, case.code, labels, &blocks))),
    );
}

/// A `WHILE TRUE` takes two labels like a live-condition one, so the
/// statements after it start at `head+2`: run pr1124g's twelve blocks, each
/// one loop and two `IF`s of one label each, with the loop's own `CONTINUE`
/// and `EXIT` in every form the probe asked (`structure/numbered.rs`'s test
/// carries the label numbers themselves — no corpus block numbers a
/// statement after a `WHILE TRUE`).
#[test]
fn a_while_true_takes_two_labels() {
    check_with(probes::A_WHILE_TRUE_TAKES_TWO_LABELS, &Blocks::default());
}

/// A THEN ending in a WHILE before an empty ELSE: the loop's exit is
/// threaded past the ELSE's `JU`, which is a block of its own (oracle
/// lift804 FB1102, FB1104, FB1105; refused as Jumps before).
#[test]
fn empty_else_after_a_while_in_the_then() {
    check_with(probes::EMPTY_ELSE_AFTER_WHILE, &Blocks::default());
}

/// A WHILE whose body starts with `IF f THEN CONTINUE; END_IF` and ends with
/// the increment after other statements is no FOR: a FOR's CONTINUE goes to
/// its increment, a block of its own (oracle lift808 FB25462; lifted as a
/// FOR with an empty THEN before).
#[test]
fn while_continue_is_no_for() {
    check_with(probes::WHILE_CONTINUE_LONG_LATCH, &Blocks::default());
}

/// A whole element of an ARRAY OF STRUCT nested in an ARRAY OF STRUCT is a
/// record of its own, `buf[i] := DB.rec[r].steps[i]` (oracle lacc1204
/// FB7101, FB7102, FC7103, FC7104; refused as ArrayIndex before).
#[test]
fn a_whole_element_of_a_nested_array_of_struct() {
    let blocks = Blocks {
        dbs: probes::NESTED_WHOLE_ELEMENT_DBS,
        ..Blocks::default()
    };
    check_with(probes::NESTED_WHOLE_ELEMENT, &blocks);
}

/// An IF in a REPEAT whose THEN ends in EXIT, RETURN or GOTO, with
/// statements after it before the UNTIL: the latch is no ELSE of the IF
/// (oracle lcase1204b, recompiled equal in round lcb1204r; lift808 FB25433).
#[test]
fn a_jump_out_of_a_then_before_until_is_no_else() {
    check_with(probes::REPEAT_IF_JUMP, &Blocks::default());
}

/// An S5 timer whose number is an INT, `S_ODT(T_NO := idx, ..)`: the number
/// is spilled to a scratch word and the timer instructions address `T [LW 6]`
/// (oracle mega11 FC224; refused as an unknown instruction before).
#[test]
fn timer_number_from_an_int() {
    check_with(probes::TIMER_NUMBER_SPILLED, &Blocks::default());
}

/// A timer's TV and a counter's PV are checked as BCD numbers under
/// `Scl_SetOKFlag`: the check is no statement and the call's S is its own
/// RLO (oracle ltim1204; refused as `Mixed` before).
#[test]
fn timer_and_counter_values_checked_as_bcd() {
    check_with(probes::TIMER_BCD_CHECKS, &Blocks::default());
}

/// An SFB called through an instance DB of the program, `SFB4.DB9301(..)`,
/// from an FC and an FB (oracle ltim1204b; refused as `InstanceCall`
/// before: the DB was no instance of an SFB).
#[test]
fn an_sfb_called_through_its_instance_db() {
    let blocks = Blocks {
        sfbs: probes::SFB_BLOCKS,
        dbs: probes::SFB_INSTANCE_DB_DBS,
        ..Blocks::default()
    };
    check_with(probes::SFB_INSTANCE_DB_FCS, &blocks);
    check_with(probes::SFB_INSTANCE_DB_FBS, &blocks);
}

/// A GOTO loop whose IF's THEN holds statements and ends in the GOTO, no dead
/// `JU` behind it, is no WHILE TRUE with an EXIT: the header holds statements
/// and its `JCN` goes right past the latch (oracle lgoto1204 FC33016-FC33031).
/// Also with an IF .. ELSE before the GOTO (debug info keeps its `JU` on the
/// GOTO's own) and dead statements after it (FC33056-FC33071).
#[test]
fn a_goto_loop_whose_then_holds_statements() {
    assert_eq!(probes::GOTO_THEN_LOOP.len(), 32);
    for case in probes::GOTO_THEN_LOOP {
        // The label's offset: the unoptimized code is two bytes longer
        // before it.
        let offset = if case.source.contains("OptimizeObjectCode:='n'") {
            10
        } else {
            8
        };
        match lift_labeled(case, &[(offset, "A000")]) {
            Ok(text) => assert_eq!(text, case.source, "block {}", case.number),
            Err(error) => panic!("block {}: {error}", case.number),
        }
    }
}

/// A GOTO loop whose IF holds a CASE and ends in the GOTO: the arms jump to
/// the `JU` of the GOTO itself, the header's `JCN` goes past it, so the
/// loop is no WHILE TRUE (oracle lift808 FC25432, probes lgoto1204).
#[test]
fn a_goto_loop_whose_then_ends_in_a_shared_end_label() {
    check_with(probes::GOTO_LOOP_SHARED_END, &Blocks::default());
}

/// An ELSIF chain in a WHILE whose last branch ends in an IF with CONTINUE
/// and has an empty ELSE: the dead `JU` of the THEN before the latch is its
/// `ELSE ;` (oracle lift515 FC12914; FC12913 has none).
#[test]
fn an_empty_else_before_the_latch() {
    check_with(probes::ELSIF_EMPTY_ELSE, &Blocks::default());
}

/// A THEN's `JU` threaded past the `JU` of a folded IF FALSE whose dead THEN
/// ends in a `JU` to the end of its ELSIF chain: the folded IF starts after
/// the earlier IF, not inside its ELSE (oracle fz1125s1601 FB21113; a folded
/// IF without chain, whose dead THEN falls on, is lift729 FC16484).
#[test]
fn a_folded_if_with_an_elsif_chain_after_an_if() {
    let blocks = Blocks {
        fcs: probes::FOLDED_IF_ELSIF_CALLEES,
        dbs: probes::FOLDED_IF_ELSIF_DBS,
        ..Blocks::default()
    };
    check_with(probes::FOLDED_IF_ELSIF, &blocks);
}
