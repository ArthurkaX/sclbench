//! The signs a call leaves: a loaded actual, a stage it never passed.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::copies::passes;
use super::super::local_offset;
use super::super::{constant, is};
use super::signs::Temps;
use super::words::BIT_LOGIC;
use sclbench_mc7::{Constant, Instr, InstrKind, Operand, Width, mn};

/// A word read with `L` or a BOOL's with `A`.
fn read_of(instruction: &Instr) -> bool {
    (is(instruction, mn!("L")) || is(instruction, mn!("A"))) && constant(instruction).is_none()
}

pub(super) fn loaded_call(instructions: &[Instr]) -> Option<usize> {
    let direct = instructions
        .windows(2)
        .position(|pair| (is(&pair[0], mn!("L")) || read_of(&pair[0])) && is(&pair[1], mn!("UC")));
    let saved = instructions.windows(3).position(|window| {
        read_of(&window[0]) && is(&window[1], mn!("TAR2")) && is(&window[2], mn!("UC"))
    });
    // A value held across the call spilled after the actual's load, `L
    // #tmpdi10; TAR2 LD 28; TAK; T LD 32; TAK; UC FC 20004` in an FB, `L
    // #rec.mdint; TAK; T LD 46; TAK; UC` in an FC, where the code without
    // the option spills ACCU1, `TAR2 LD 28; T LD 32; UC` (oracle cdur1125a
    // FB31006, FB31017, FB31126, FC31176 against the same recompiled
    // without the option in cdur1125c_r).
    // A sum's spill, reloaded without TAK, is written with the actual
    // first: `L #rec.mdint; T LD 46; TAK; T LD 46; TAK; UC` (FC31176).
    let spilled = (0..instructions.len()).find(|&at| {
        let mut next = at + 1;
        next += usize::from(instructions.get(next).is_some_and(|i| is(i, mn!("TAR2"))));
        let first = instructions.get(next).filter(|i| is(i, mn!("T")));
        next += usize::from(first.is_some());
        read_of(&instructions[at])
            && matches!(instructions.get(next..next + 4), Some([there, hold, back, call])
                if is(there, mn!("TAK"))
                    && is(hold, mn!("T"))
                    && local_offset(hold).is_some()
                    && first.is_none_or(|first| first.operand() == hold.operand())
                    && is(back, mn!("TAK"))
                    && is(call, mn!("UC")))
    });
    direct.into_iter().chain(saved).chain(spilled).min()
}

pub(super) fn unpassed_stage(instructions: &[Instr], temps: &Temps) -> Option<usize> {
    (0..instructions.len().saturating_sub(2)).find(|&at| {
        let window = &instructions[at..at + 3];
        let InstrKind::BlockCall { parameters, .. } = &window[2].kind else {
            return false;
        };
        // The operand an expression holds across the call is no stage: `L
        // #inch16; T LW 40; UC FC 20001 {..}; L LW 40; L LW 42; -I` for
        // `kidx := CHAR_TO_INT(inch16) - FC20001(..)`, opt=n debug=n (oracle
        // fz1126s1681 FC20482); the call's own list does not name it, the
        // expression reads it back right after.
        let held = instructions
            .get(at + 3)
            .is_some_and(|next| is(next, mn!("L")) && next.operand() == window[1].operand());
        if held {
            return false;
        }
        let (Some(offset), Some(width)) = (local_offset(&window[1]), local_width(&window[1]))
        else {
            return false;
        };
        // An empty list passes no actual at all, so a store before it is
        // not a stage the call leaves out: the list was not decoded (oracle
        // lift653 FC1659's `L 0; T LW 26; L #ra; T LD 28; UC FC 1600` over
        // `70 0B 00 02`).
        let passes_any = parameters.as_ref().is_some_and(|list| !list.is_empty());
        is(&window[0], mn!("L"))
            && constant(&window[0]).is_none()
            && is(&window[1], mn!("T"))
            && is(&window[2], mn!("UC"))
            && passes_any
            && !passes(parameters, offset)
            // A store into a declared TEMP is a statement's own
            // assignment, `tmpti17 := inti4`; only a cell past the TEMPs is
            // a stage of the call's actual.
            && !temps.holds(offset, width)
            // A cell copied onto itself is a conversion's staging without
            // the option, not an actual's: `L LD 22; T LD 22; UC FC 20004`
            // for `DINT_TO_TIME(a MOD b) + DINT_TO_TIME(FC20004(..))`
            // unoptimized (the pairwise fuzzer, seed 1641's FC21278, debug=n).
            && window[0].operand() != window[1].operand()
    })
}

/// A call's returned temp loaded and dropped at the end of the block, `UC
/// SFC 20 {..P#L 0.0..}; L #rd; A L 28.1; SAVE; BE` for a statement `rd :=
/// SFC20(..)` that is the block's last: the option reloads the result for
/// the monitor, the code without it goes from the call to `A L 28.1`
/// (oracle lblk1204b FC32105, FC32145, lstc1204b FC36205, FC36220, FC36221,
/// FC36405, FC36420, FC36421 against their twins FC32125, FC32165 ...
/// compiled with the option off). A value the next statement uses
/// (`SAVE; L 7; +I`, lift570 FC13334, debug=n) is a function result, not
/// this: only the end of the block shows the load dead.
pub(super) fn dead_result_load(instructions: &[Instr]) -> Option<usize> {
    instructions
        .windows(5)
        .position(|window| {
            let [call, load, logic, save, end] = window else {
                return false;
            };
            let InstrKind::BlockCall { parameters, .. } = &call.kind else {
                return false;
            };
            is(call, mn!("UC"))
                && is(load, mn!("L"))
                && constant(load).is_none()
                && local_offset(load).is_some_and(|offset| passes(parameters, offset))
                && is(logic, mn!("A"))
                && is(save, mn!("SAVE"))
                && is(end, mn!("BE"))
        })
        .map(|at| at + 1)
}

/// The status word's BR tested right after a flag copy, `SAVE; CLR; A BR;
/// JCN` for `IF ENO THEN` after `r := SQRT(x)`, `SAVE; A BR; JCN` after
/// `r := ABS(x)`, with optimization: the option reads BR as a statement,
/// the code without it jumps on the saved bit, `SAVE; JCN` (oracle lblk1204f
/// FC37300-FC37311 against their twins FC37312.. without the option; 25
/// optimized blocks of the older runs have the option and none without).
/// Unoptimized code has it either way, so only optimized code tells it.
pub(super) fn cleared_branch_test(instructions: &[Instr]) -> Option<usize> {
    let reads_br = |instruction: &Instr| {
        is(instruction, mn!("A"))
            && matches!(
                instruction.operand(),
                Some(Operand::Status(sclbench_mc7::Status::Br))
            )
    };
    let flag_copy = (0..instructions.len()).find(|&at| {
        let [save, rest @ ..] = &instructions[at..] else {
            return false;
        };
        let skip = usize::from(rest.first().is_some_and(|next| is(next, mn!("CLR"))));
        is(save, mn!("SAVE")) && rest.get(skip).is_some_and(reads_br)
    });
    flag_copy.or_else(|| br_after_store(instructions, reads_br))
}

/// `L 1; T #o; A BR; JCN` for `o := 1; IF ENO THEN`: BR read straight after
/// a store of a block with no call before it, which has nothing to set BR
/// (oracle lblk1204h FC37524-FC37526, optimized, debug y). The three blocks
/// of the older runs that read BR after a store without the option all
/// have a call before it (lblk1204b FC32131, lblk1204g FC37408, FC37420).
fn br_after_store(instructions: &[Instr], reads_br: impl Fn(&Instr) -> bool) -> Option<usize> {
    let at = instructions
        .windows(2)
        .position(|pair| is(&pair[0], mn!("T")) && reads_br(&pair[1]))?;
    let calls = instructions[..at].iter().any(|i| {
        matches!(i.kind, InstrKind::BlockCall { .. }) || is(i, mn!("UC")) || is(i, mn!("CC"))
    });
    (!calls).then_some(at)
}

pub(super) fn local_width(instruction: &Instr) -> Option<Width> {
    match instruction.operand()? {
        Operand::Local { width, .. } | Operand::Cell { width, .. } => Some(*width),
        _ => None,
    }
}

pub(super) fn dead_copy_in(instructions: &[Instr]) -> Option<usize> {
    instructions.windows(3).position(|window| {
        let [load, store, call] = window else {
            return false;
        };
        let InstrKind::BlockCall { parameters, .. } = &call.kind else {
            return false;
        };
        // The variable is passed by its own address, so the copy is not the
        // call's input.
        let (Some(source), Some(cell)) = (local_offset(load), local_offset(store)) else {
            return false;
        };
        // A narrower store is a conversion's whose check is taken out, `L
        // #d; PUSH; AD DW#16#FFFF8000; ..; TAK; T LW 34; ..; UC FC 20001`
        // for `FC20001(a := DINT_TO_INT(d), o := d, ..)` either way (the
        // pairwise fuzzer, seed 21's FC20055).
        is(load, mn!("L"))
            && is(store, mn!("T"))
            && is(call, mn!("UC"))
            && local_width(load) == local_width(store)
            && source != cell
            && passes(parameters, source)
            && passes(parameters, cell)
    })
}

pub(super) fn loaded_any(instructions: &[Instr]) -> Option<usize> {
    let any_header = |instruction: &Instr| {
        is(instruction, mn!("L"))
            && matches!(constant(instruction), Some(Constant::Dword(value)) if value >> 24 == 0x10)
    };
    instructions.windows(3).position(|window| {
        read_of(&window[0]) && any_header(&window[1]) && is(&window[2], mn!("T"))
    })
}

pub(super) fn held_swap(instructions: &[Instr]) -> Option<usize> {
    // the bit instructions alone: the RLO-setting rest of BIT_LOGIC has no
    // evidence between a store and its held swap
    let bit_logic = &BIT_LOGIC[..7];
    (0..instructions.len()).find(|&at| {
        let [store, rest @ ..] = &instructions[at..] else {
            return false;
        };
        let between = rest
            .iter()
            .take_while(|instruction| bit_logic.iter().any(|&m| is(instruction, m)))
            .count();
        let [load, swap, operation, ..] = &rest[between..] else {
            return false;
        };
        is(store, mn!("T"))
            && is(load, mn!("L"))
            && constant(load).is_none()
            && is(swap, mn!("TAK"))
            && (is(operation, mn!("+I")) || is(operation, mn!("*I")))
            && rest[..between + 3]
                .iter()
                .all(|instruction| instruction.label.is_none())
    })
}

/// The two loads are adjacent in the compiled code: the checks' stripping
/// leaves two loads side by side where the OK flag's copy stood between
/// them, `L DB20000.DBD 4; CLR; A L 30.1; SAVE; L DBD 4; T LD 32` for
/// `DINT_TO_TIME(gdint) + DINT_TO_TIME(FC20004(a := gdint))` without the
/// option (fz1125s1601 FB20148). A first load the store's next
/// instruction takes back from ACCU2 is no dead reload either: `L DB20000.DBD
/// 4; L DBD 4; T LD 38; TAK; T LD 42` is a left operand and a call's actual
/// (FC20610, `Scl_CreateDebugInfo:='n'`).
pub(super) fn doubled(instructions: &[Instr]) -> Option<usize> {
    let adjacent =
        |first: &Instr, second: &Instr| first.offset + first.bytes.len() == second.offset;
    (0..instructions.len().saturating_sub(2)).find(|&at| {
        let window = &instructions[at..];
        is(&window[0], mn!("L"))
            && constant(&window[0]).is_none()
            && is(&window[1], mn!("L"))
            && window[1].operand() == window[0].operand()
            && adjacent(&window[0], &window[1])
            && (is(&window[2], mn!("L"))
                || (is(&window[2], mn!("T"))
                    && !window.get(3).is_some_and(|next| is(next, mn!("TAK")))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::signs::*;
    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{
        Area, Instr, InstrKind, Interface, Mnemonic, Operand, ParamArea, ParamDescriptor, Width,
    };

    use sclbench_mc7::{BlockKind, ParameterRef, ParameterSection};

    /// A declared TEMP assigned before a call the TEMP is no argument of is
    /// the statement's own store, not a stage of the call's actual: fz1120s1191
    /// FC20545's `L #inti4; T #tmpti17; UC FC 20001 {P#L 20.0, P#L 4.0, ..}`
    /// for `tmpti17 := inti4`, compiled with `Scl_CreateDebugInfo:='n'`.
    /// LD 14 is `tmpti17`'s own cell, where a stage of FC 20001's INT in/out
    /// would have taken L 14 too. An empty list passes nothing at all, so a
    /// store before it is no stage either (oracle lift653 FC1659's
    /// `T LD 28; UC FC 1600` leaves all three of the call's in/outs unstaged).
    #[test]
    fn a_store_into_a_declared_temp_before_a_call_is_no_stage() {
        let temps = Temps::of(&Interface::from_ssbpart(&FC20545_SSB));
        let list = |passed: &[u32]| {
            Some(
                passed
                    .iter()
                    .map(|&bit_address| ParamDescriptor::Pointer {
                        area: ParamArea::V,
                        bit_address,
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let store_into_temp = stage(14, list(&[160, 32, 240, 0, 208]));
        assert_eq!(unpassed_stage(&store_into_temp, &temps), None);
        // the same three instructions over a cell past the TEMPs are the
        // sign (oracle lift536 FC13101: `L #tv; T LW 16; UC FC 13100`)
        let stage_past_the_temps = stage(30, list(&[80, 96, 48, 0, 32]));
        assert_eq!(unpassed_stage(&stage_past_the_temps, &temps), Some(0));
        // and a call whose list names no cell passes no actual
        let unsent = stage(30, list(&[]));
        assert_eq!(unpassed_stage(&unsent, &temps), None);
        // A cell copied onto itself is a conversion's staging in
        // unoptimized code, `L LD 30; T LD 30; UC ..` (seed 1641's
        // FC21278, without the option).
        let mut restaged = stage(30, list(&[80, 96, 48, 0, 32]));
        restaged[0] = op(0, mn!("L"), restaged[1].operand().cloned());
        assert_eq!(unpassed_stage(&restaged, &temps), None);
    }

    /// A reload of the same cell is a sign only where the two loads stood side
    /// by side in the compiled code; where the stripped OK flag's copy stood
    /// between them it is not (fz1125s1601 FB20148: `L DBD 4; CLR; A L 30.1;
    /// SAVE; L DBD 4; T LD 32`, `Scl_CreateDebugInfo:='n'`). The same with a
    /// TAK after the store is a left operand and an actual (FC20610).
    #[test]
    fn doubled_reload_needs_adjacent_loads() {
        let cell = Some(local(30));
        let rows: [(&[(usize, &str)], bool); 4] = [
            (&[(0, "L"), (2, "L"), (4, "T")], true),
            (&[(0, "L"), (6, "L"), (8, "T")], false),
            (&[(0, "L"), (2, "L"), (4, "T"), (6, "TAK")], false),
            (&[(0, "L"), (2, "L"), (4, "L")], true),
        ];
        for (shape, want) in rows {
            let code: Vec<Instr> = shape
                .iter()
                .map(|&(offset, name)| {
                    let mnemonic = match name {
                        "L" => mn!("L"),
                        "T" => mn!("T"),
                        _ => mn!("TAK"),
                    };
                    op(
                        offset,
                        mnemonic,
                        if name == "TAK" { None } else { cell.clone() },
                    )
                })
                .collect();
            assert_eq!(doubled(&code).is_some(), want, "{shape:?}");
        }
    }

    /// `L` a formal, `T` LD `offset`, `UC FC 20001` with `parameters`.
    fn stage(offset: u16, parameters: Option<Vec<ParamDescriptor>>) -> Vec<Instr> {
        vec![
            op(
                0,
                mn!("L"),
                Some(Operand::Parameter(ParameterRef::FcSlot {
                    slot: 3,
                    section: ParameterSection::In,
                })),
            ),
            op(
                2,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset,
                }),
            ),
            Instr {
                offset: 6,
                bytes: vec![0xfb, 0x83],
                label: None,
                kind: InstrKind::BlockCall {
                    conditional: false,
                    block: Operand::Block {
                        kind: BlockKind::Fc,
                        number: 20001,
                    },
                    parameters,
                },
            },
        ]
    }
    /// `UC SFC 20 {.., P#L 0.0, ..}; L #rd; A L 28.1; SAVE; BE` is the
    /// option's reload of the result (oracle lblk1204b FC32105); without
    /// the load, or with the block going on, it is not.
    #[test]
    fn a_result_loaded_and_dropped_at_the_end_is_a_debug_sign() {
        let call = |parameters| Instr {
            offset: 0,
            bytes: vec![0xfb, 0x83],
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Sfc,
                    number: 20,
                },
                parameters,
            },
        };
        let pointer = |bit_address| ParamDescriptor::Pointer {
            area: ParamArea::L,
            bit_address,
        };
        let flag = Some(Operand::Bit {
            area: Area::L,
            byte: 28,
            bit: 1,
        });
        let tail = |load: Option<u16>, end: Mnemonic| {
            let mut code = vec![call(Some(vec![pointer(240), pointer(0)]))];
            if let Some(offset) = load {
                code.push(op(2, mn!("L"), Some(local(offset))));
            }
            code.push(op(4, mn!("A"), flag.clone()));
            code.push(op(6, mn!("SAVE"), None));
            code.push(op(8, end, None));
            code
        };
        assert_eq!(dead_result_load(&tail(Some(0), mn!("BE"))), Some(1));
        assert_eq!(dead_result_load(&tail(None, mn!("BE"))), None);
        // a load of a cell the call does not pass
        assert_eq!(dead_result_load(&tail(Some(8), mn!("BE"))), None);
        // the value used after the flag copy (lift570 FC13334, debug=n)
        assert_eq!(dead_result_load(&tail(Some(0), mn!("+I"))), None);
    }
    /// A cell the expression holds across the call and loads again right
    /// after it is no stage (oracle fz1126s1681 FC20482, debug=n).
    #[test]
    fn an_operand_held_across_a_call_is_no_stage() {
        let temps = Temps::of(&Interface::from_ssbpart(&FC20545_SSB));
        let mut code = stage(40, Some(vec![]));
        assert_eq!(unpassed_stage(&code, &temps), None); // empty list: no stage anyway
        let list = Some(vec![ParamDescriptor::Pointer {
            area: ParamArea::V,
            bit_address: 8,
        }]);
        code = stage(40, list);
        assert_eq!(unpassed_stage(&code, &temps), Some(0));
        let cell = code[1].operand().cloned();
        code.push(op(12, mn!("L"), cell));
        assert_eq!(unpassed_stage(&code, &temps), None);
    }
    /// `SAVE; CLR; A BR; JCN` is the option's, `SAVE; JCN` is not (oracle
    /// lblk1204f FC37300 against FC37312).
    #[test]
    fn a_cleared_branch_test_is_a_debug_sign() {
        let br = Some(Operand::Status(sclbench_mc7::Status::Br));
        let kept = vec![
            op(0, mn!("SAVE"), None),
            op(2, mn!("CLR"), None),
            op(4, mn!("A"), br),
            op(6, mn!("JCN"), None),
        ];
        assert_eq!(cleared_branch_test(&kept), Some(0));
        // without the clear, `SAVE; A BR; JCN` (FC37302, ABS)
        let direct = vec![
            op(0, mn!("SAVE"), None),
            op(2, mn!("A"), Some(Operand::Status(sclbench_mc7::Status::Br))),
            op(4, mn!("JCN"), None),
        ];
        assert_eq!(cleared_branch_test(&direct), Some(0));
        let plain = vec![op(0, mn!("SAVE"), None), op(2, mn!("JCN"), None)];
        assert_eq!(cleared_branch_test(&plain), None);
        // `L 1; T #o; A BR; JCN` (FC37524); after a call the BR is its own
        let store = |call: bool| {
            let mut code = vec![op(0, mn!("L"), None)];
            if call {
                code.push(op(2, mn!("UC"), None));
            }
            code.push(op(4, mn!("T"), None));
            code.push(op(
                6,
                mn!("A"),
                Some(Operand::Status(sclbench_mc7::Status::Br)),
            ));
            code
        };
        assert_eq!(cleared_branch_test(&store(false)), Some(1));
        assert_eq!(cleared_branch_test(&store(true)), None);
    }
}
