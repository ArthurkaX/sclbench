//! Machine instructions to typed steps: the admitted set, with each
//! operand resolved against the frame.

use crate::{
    checks::{self, FlagHint, FlagHints, PROLOGUE},
    error::{Reason, Unsupported},
    frame::{Absolute, BlockType, Frame, Memory, Pointee},
    machine::{
        At, BitCell, Bits, Callee, Callees, Cell, Chunk, Convert, DbRegister, Element, Function,
        FunctionKind, Literal, Located, Pass, PointerArea, PointerBase, Space, StagedAddress,
        StagedDbNumber, Step, TcTarget, Temporal, Through, TimerKind, Ty,
    },
    select, template,
};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, Constant, DecodedCode, HiddenKind, IndirectTarget,
    InstanceBlock, Instr, InstrKind, Mnemonic, Operand, ParamDescriptor, ParameterRef, Register,
    Status, TimerCounter, Width, mn,
};
use std::collections::{BTreeMap, BTreeSet};

mod any;
mod call;
mod flags;
mod mnemonic;
mod pointer;
mod scan;
mod text;

use any::AnyMove;
use call::{call, fuse_ar2_saves, fuse_instance_calls};
use flags::{
    absolute_words, apply_flag_hints, checked_values, held_conversions, kept_constant_logic,
    narrow, recast, unfold_constants, unowned_logic_copies,
};
use mnemonic::{bare, jump, logic, shift, word_logic};
pub(crate) use pointer::{FormalReach, PointerFrom};
use pointer::{Kept, Registers, Spill, Staged, Target, binding, formal_element, formal_reaches};
use scan::Scan;

/// Unoptimized code without Scl_SetOKFlag stores `REAL_TO_INT(x)` as `RND; T
/// #i`, which is no other source's text: `DINT_TO_INT(ROUND(x))` recompiled
/// with a different body and LOCDATALEN (VM round lbh1204a; oracle lblk1204h
/// FC37590-FC37592, no other run holds `RND; T` into an INT with opt=n,
/// ok=n). A ROUND stored in a DINT stays as it is.
fn round_stored_in_int(steps: &mut [Located], frame: &Frame<'_>) {
    for at in 1..steps.len() {
        let stored = matches!(
            steps[at].step,
            Step::Transfer(Cell::Var(var)) if frame.ty(var) == sclbench_mc7::DataType::Int
        );
        if stored && steps[at - 1].step == Step::Convert(Convert::Round) {
            steps[at - 1].step = Step::Convert(Convert::RealToInt);
        }
    }
}

/// The steps of the code. Bytes the scan hid inside a call are not lifted
/// yet; end markers are not code.
pub(crate) fn steps(
    code: &DecodedCode,
    frame: &Frame<'_>,
    callees: Callees<'_>,
    hints: &FlagHints,
    unoptimized: bool,
) -> Result<Vec<Located>, Unsupported> {
    if let Some(hidden) = code
        .hidden
        .iter()
        .find(|hidden| hidden.kind != HiddenKind::EndMarker)
    {
        return Err(Unsupported::at(hidden.offset, Reason::HiddenCallBytes));
    }
    if unoptimized
        && let Some(offset) = checks::restaged_return(&code.instructions, hints, |call| {
            call::return_slot(call, callees)
        })
    {
        return Err(Unsupported::at(offset, Reason::StagedConversion));
    }
    let landing_offsets = landings(&code.instructions);
    let scan = Scan {
        code: &code.instructions,
        frame,
        callees,
        open: open_dbs(&code.instructions),
    };
    let lowered = scan.lowered()?;
    let mut steps = fuse_instance_calls(
        select::fuse(checked_values(template::fuse(lowered), frame)?),
        frame,
    )
    .and_then(|steps| fuse_ar2_saves(steps, frame))?;
    apply_flag_hints(&mut steps, hints);
    if unoptimized {
        round_stored_in_int(&mut steps, frame);
    }
    conversion_calls(&mut steps, hints)?;
    kept_constant_logic(&mut steps, hints);
    unowned_logic_copies(&steps, hints, frame)?;
    if !hints.is_empty()
        && let Some(offset) = swapped_sum(&steps)
    {
        return Err(Unsupported::at(offset, Reason::SwappedSum));
    }
    // Narrowed before recast: a value narrowed and staged is recast as
    // the INT it became, `PUSH; AD DW#16#FFFF8000; ..; TAK; T LW 2; SAVE;
    // L LW 2; T LW 2; SAVE; L LW 2; T DB1240.DBW 0` for `DB1240.gword :=
    // INT_TO_WORD(DINT_TO_INT(ind))` in unoptimized code, where recast
    // took the DINT for its own and refused the block (oracle lift632
    // FC1245; a variable stores without the staging, FC1241).
    let steps = recast(
        narrow(
            held_conversions(unfold_constants(steps, hints, frame)?, hints, frame)?,
            hints,
        ),
        hints,
        frame,
    );
    let steps = absolute_words(steps, hints, frame);
    Ok(swapped_times(
        fuse_int_to_real(steps, &landing_offsets, unoptimized),
        frame,
    ))
}

/// Marks the call whose result's load a copy of the flag follows as a
/// conversion ([`FlagHint::ConversionCall`]); the load comes right after the
/// call, or the copy is another's and the block is refused.
fn conversion_calls(steps: &mut [Located], hints: &FlagHints) -> Result<(), Unsupported> {
    for at in 0..steps.len() {
        if hints.get(&steps[at].offset) != Some(&FlagHint::ConversionCall) {
            continue;
        }
        match at.checked_sub(1).map(|before| &mut steps[before].step) {
            Some(Step::Call(site)) if matches!(site.callee, Callee::Fc(_)) => site.converts = true,
            _ => {
                return Err(Unsupported::at(
                    steps[at].offset,
                    Reason::ConversionCallShape,
                ));
            }
        }
    }
    Ok(())
}

/// The step that stages the pointer `staged` shows, where the frame names
/// its actual or its place.
fn staged_pointer(staged: &Staged, frame: &Frame<'_>) -> Option<Step> {
    let (actual, pointer) = (staged.actual(frame), staged.place(frame));
    if actual.is_none() && pointer.is_none() {
        return None;
    }
    let db_number = match staged.target {
        Target::Caller { .. } | Target::Memory { .. } | Target::Formal { .. } => {
            StagedDbNumber::Constant(0)
        }
        Target::Db { number, .. } => StagedDbNumber::Constant(number),
        Target::Instance { .. } => StagedDbNumber::Instance,
    };
    let address = match staged.target {
        Target::Caller { byte } => StagedAddress::Constant(0x8700_0000 | (u32::from(byte) * 8)),
        Target::Db { byte, .. } => StagedAddress::Constant(0x8400_0000 | (u32::from(byte) * 8)),
        Target::Instance { byte } => StagedAddress::InstanceOffset(byte),
        Target::Formal { .. } => StagedAddress::Constant(0),
        Target::Memory { area, byte, bit } => {
            let area = match area {
                Memory::I => 0x8100_0000,
                Memory::Q => 0x8200_0000,
                Memory::M => 0x8300_0000,
                Memory::Pi => 0x8100_0000,
                Memory::Pq => 0x8200_0000,
            };
            StagedAddress::Constant(area | (u32::from(byte) * 8) | u32::from(bit))
        }
    };
    Some(Step::StagePointer {
        scratch: staged.scratch,
        actual,
        pointer,
        db_number,
        address,
    })
}

/// Scl_CreateDebugInfo swaps the accumulators back and forth after a
/// TIME variable that TIME_TO_DINT converts as the right operand of a
/// computed DINT: `(d - DINT#1) - TIME_TO_DINT(t)` is `L #d; L L#1; -D;
/// L #t; TAK; TAK; -D`, without the option `L #t; -D` like
/// `TIME_TO_DINT(DINT_TO_TIME(d - 1) - t)` (oracle lift675 FC14490,
/// FC14491; the pairwise fuzzer, seed 76's FB20061). The pair is that
/// conversion. After any other variable it marks the argument of a
/// conversion without code ([`Step::Argument`]).
fn swapped_times(steps: Vec<Located>, frame: &Frame<'_>) -> Vec<Located> {
    let time = |step: &Step| {
        matches!(step, Step::Load(Cell::Var(var))
            if frame.value_ty(*var) == Some(Ty::Time(Temporal::Time)))
    };
    let mut kept: Vec<Located> = Vec::with_capacity(steps.len());
    for located in steps {
        let swapped = located.step == Step::Swap
            && kept.len() >= 2
            && kept[kept.len() - 1].step == Step::Swap
            && time(&kept[kept.len() - 2].step);
        if let Some(last) = kept.last_mut().filter(|_| swapped) {
            last.step = Step::Convert(Convert::TimeToDInt);
            continue;
        }
        // A widened INT the same: `TIME_TO_DINT(kt) / INT_TO_DINT(ki)` is
        // `L #kt; L #ki; ITD; TAK; TAK; /D`, `kt / ki` has no `TAK`s
        // (oracle lift684 FC14998, FC14999).
        let argument = located.step == Step::Swap
            && kept.len() >= 2
            && kept[kept.len() - 1].step == Step::Swap
            && matches!(
                kept[kept.len() - 2].step,
                Step::Load(Cell::Var(_))
                    | Step::Widen(Convert::IntToDInt)
                    | Step::Convert(Convert::IntToDInt)
                    // A BYTE widened by a DWORD mask, `L #tmpwo13; L
                    // #statby19; AD DW#16#FF; TAK; TAK; <>I` for `tmpwo13
                    // <> BYTE_TO_WORD(statby19)` (oracle fz1120s1191
                    // FB21002): the mask is the widening, and the value it
                    // widened is the conversion's argument like an INT
                    // widened by ITD.
                    | Step::Mask { width: Width::Dword, .. }
            );
        // ROUND's or TRUNC's value of a variable likewise after a variable,
        // `L #a; L #r; RND; TAK; TAK; -D` for `DINT_TO_TOD(a) -
        // DINT_TO_TOD(ROUND(r))`, where `a - ROUND(r)` is `L #r; RND; L
        // #a; TAK; -D` (oracle cdur1125a FC31192, recompiled in
        // cdur1125a_r). After a computed left operand the pair is the plain
        // difference's, `L #r; TRUNC; L #s; TRUNC; TAK; TAK; -D` for
        // `TRUNC(r) - TRUNC(s)` (the pairwise fuzzer, seed n46's FC20036).
        let rounded = located.step == Step::Swap
            && kept.len() >= 4
            && kept[kept.len() - 1].step == Step::Swap
            && matches!(
                kept[kept.len() - 2].step,
                Step::Convert(Convert::Round | Convert::Trunc)
            )
            && matches!(kept[kept.len() - 3].step, Step::Load(Cell::Var(_)))
            && matches!(kept[kept.len() - 4].step, Step::Load(Cell::Var(_)));
        if let Some(last) = kept.last_mut().filter(|_| argument || rounded) {
            last.step = Step::Argument;
            continue;
        }
        // A third `TAK` is the operands' swap before the pair, which marks
        // the operands as the operation takes them: `L #b; L #a; TAK; TAK;
        // TAK; ==D` for `DINT_TO_TIME(a) = DINT_TO_TIME(b)` after a call,
        // where `a = b` is `L #b; L #a; TAK; ==D` (the pairwise fuzzer,
        // seed 1641's FC21127 with Scl_CreateDebugInfo, and its lift
        // without the conversions recompiled).
        if located.step == Step::Swap
            && let Some(last) = kept.last_mut().filter(|last| last.step == Step::Argument)
        {
            last.step = Step::Swap;
            kept.push(Located {
                offset: located.offset,
                step: Step::Argument,
            });
            continue;
        }
        kept.push(located);
    }
    kept
}

/// Without `Scl_OptimizeObjectCode` every function's result goes through
/// a scratch cell, `DINT_TO_REAL(INT_TO_DINT(i))` and `DINT_TO_REAL(i)`
/// alike `L #i; ITD; T LD 2; L LD 2; DTR`, so an `ITD` right before its
/// `DTR` is the one function INT_TO_REAL, `L #i; ITD; DTR` (oracle
/// lift503 FC11670-FC11676). With the option all three are `ITD; DTR`
/// (FC11677-FC11679) and only Scl_SetOKFlag's SAVE tells INT_TO_DINT
/// apart (lift572 FC13342), so an implicit widening before `DTR` is
/// INT_TO_REAL there too.
fn fuse_int_to_real(
    steps: Vec<Located>,
    landings: &BTreeSet<usize>,
    unoptimized: bool,
) -> Vec<Located> {
    let mut fused: Vec<Located> = Vec::with_capacity(steps.len());
    for located in steps {
        // Scl_SetOKFlag tells an implicit widening by the missing SAVE,
        // which INT_TO_REAL lacks as well: its SAVE follows the cell, L
        // #i; ITD; DTR; T LD 2; A L 0.1; SAVE (oracle lift506 FC11776).
        // Optimized code tells INT_TO_DINT by its SAVE, `L #i; ITD; SAVE;
        // DTR` for `DINT_TO_REAL(INT_TO_DINT(i))`; an implicit widening
        // before DTR is the code of INT_TO_REAL(i) and of DINT_TO_REAL(i)
        // alike, `L #i; ITD; DTR` (oracle lift572 FC13341-FC13345), lifted
        // as the one function.
        let widened = match fused.last().map(|located| &located.step) {
            Some(Step::Widen(Convert::IntToDInt)) => true,
            Some(Step::Convert(Convert::IntToDInt)) => unoptimized,
            _ => false,
        };
        if widened
            && located.step == Step::Convert(Convert::DIntToReal)
            && !landings.contains(&located.offset)
            && let Some(last) = fused.last_mut()
        {
            last.step = Step::Convert(Convert::IntToReal);
            continue;
        }
        fused.push(located);
    }
    fused
}

/// A formal-relative place is safe to fold only when the immediately
/// following call consumes its descriptor as a POINTER actual.
fn pointer_call_uses(
    instruction: &Instr,
    frame: &Frame<'_>,
    callees: Callees<'_>,
    scratch: u16,
) -> bool {
    let sclbench_mc7::InstrKind::BlockCall {
        conditional: false,
        block:
            Operand::Block {
                kind: kind @ (BlockKind::Fc | BlockKind::Sfc),
                number,
            },
        parameters,
    } = &instruction.kind
    else {
        return false;
    };
    let Some(kind) = FunctionKind::of(*kind) else {
        return false;
    };
    call(
        Function {
            kind,
            number: *number,
        },
        parameters.as_deref(),
        frame,
        callees,
    )
    .is_ok_and(|site| {
        let pointer = site.params.iter().any(
            |param| matches!(param.pass.clone(), Pass::Pointer { scratch: found } if found == scratch),
        );
        let other_use = site.params.iter().any(|param| {
            matches!(
                param.pass.clone(),
                Pass::Reference { scratch: found, .. } | Pass::Any { scratch: found }
                    if found == scratch
            )
        });
        pointer && !other_use
    })
}

/// FBs save AR2 immediately after copying a formal descriptor, then restore
/// it after the call. Keep that save as an instruction while checking the
/// call that consumes the descriptor.
fn formal_pointer_call_uses(
    following: &[Instr],
    frame: &Frame<'_>,
    callees: Callees<'_>,
    scratch: u16,
) -> bool {
    let call = if frame.block == BlockType::Fb
        && following.first().is_some_and(|instruction| {
            matches!(
                instruction.kind,
                sclbench_mc7::InstrKind::Op {
                    mnemonic: mn!("TAR2"),
                    operand: Some(Operand::Local {
                        width: sclbench_mc7::Width::Dword,
                        ..
                    })
                }
            )
        }) {
        following.get(1)
    } else {
        following.first()
    };
    call.is_some_and(|instruction| pointer_call_uses(instruction, frame, callees, scratch))
}

/// Whether a jump from outside the `len` instructions from `at` lands
/// inside them after the first: folded into one step, it would lose its
/// landing.
fn entered(instructions: &[Instr], at: usize, len: usize) -> bool {
    let inside = |offset: usize| {
        instructions[at + 1..at + len]
            .iter()
            .any(|instruction| instruction.offset == offset)
    };
    instructions
        .iter()
        .enumerate()
        .filter(|&(index, _)| !(at..at + len).contains(&index))
        .filter_map(|(_, instruction)| instruction.jump_target())
        .filter_map(|target| usize::try_from(target).ok())
        .any(inside)
}

/// The offsets the code jumps to.
fn landings(instructions: &[Instr]) -> BTreeSet<usize> {
    instructions
        .iter()
        .filter_map(Instr::jump_target)
        .filter_map(|target| usize::try_from(target).ok())
        .collect()
}

/// The step of one instruction; `ar1` is where AR1 points into a pointer
/// formal's actual, where the code shows it.
fn lower(
    instruction: &Instr,
    open: DbRegisters,
    ar1: Option<Pointee>,
    frame: &Frame<'_>,
    callees: Callees<'_>,
) -> Result<Located, Unsupported> {
    let step = match call_step(instruction, open, frame, callees)? {
        Some(step) => step,
        None => single_step(instruction, open, ar1, frame)?,
    };
    Ok(Located {
        offset: instruction.offset,
        step,
    })
}

/// The step an operand's instruction is, without a block call.
fn single_step(
    instruction: &Instr,
    open: DbRegisters,
    ar1: Option<Pointee>,
    frame: &Frame<'_>,
) -> Result<Step, Unsupported> {
    let unsupported = || unsupported(instruction);
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return Err(unsupported());
    };
    let (mnemonic, operand) = (*mnemonic, operand);
    let step = match operand {
        // The actual's address, which an element's pointer adds.
        None if mnemonic == mn!("TAR1")
            && let Some(Pointee::Actual(formal)) = ar1 =>
        {
            Some(Step::Base(PointerBase::Formal(formal)))
        }
        None => bare(mnemonic, open.db.and_then(Open::number)),
        Some(Operand::Jump(_)) => jump(mnemonic, instruction.jump_target()),
        Some(operand) => with_operand(mnemonic, operand, open, ar1, frame).map_err(|reason| {
            reason.map_or_else(unsupported, |r| Unsupported::at(instruction.offset, r))
        })?,
    };
    step.ok_or_else(unsupported)
}

/// The step a block call is, or `None` where the instruction calls no
/// block: an FC's or SFC's call with its actuals, or an FB's or SFB's
/// through its instance, with the DB the DI register holds in an FC.
fn call_step(
    instruction: &Instr,
    open: DbRegisters,
    frame: &Frame<'_>,
    callees: Callees<'_>,
) -> Result<Option<Step>, Unsupported> {
    match &instruction.kind {
        InstrKind::BlockCall {
            conditional: false,
            block:
                Operand::Block {
                    kind: kind @ (BlockKind::Fc | BlockKind::Sfc),
                    number,
                },
            parameters,
        } => {
            let function = Function {
                kind: FunctionKind::of(*kind).ok_or_else(|| {
                    Unsupported::at(instruction.offset, Reason::Callee { block: *number })
                })?,
                number: *number,
            };
            let site = call(function, parameters.as_deref(), frame, callees)
                .map_err(|reason| Unsupported::at(instruction.offset, reason))?;
            Ok(Some(Step::Call(Box::new(site))))
        }
        InstrKind::BlockCall {
            conditional: false,
            block:
                Operand::Block {
                    kind: kind @ (BlockKind::Fb | BlockKind::Sfb),
                    number,
                },
            parameters: None,
        } => Ok(Some(Step::CallInstance {
            block: InstanceBlock {
                kind: *kind,
                number: *number,
            },
            di: (frame.block == BlockType::Fc)
                .then(|| open.di.and_then(Open::number))
                .flatten(),
        })),
        _ => Ok(None),
    }
}

/// An instruction outside the set, named by its text.
fn unsupported(instruction: &Instr) -> Unsupported {
    Unsupported::at(
        instruction.offset,
        Reason::Instruction {
            text: instruction.text(),
        },
    )
}

/// What the code shows the frame of the storage it reaches.
pub(crate) struct CodeFacts<'c> {
    /// The DBs it names.
    pub(crate) dbs: BTreeSet<u16>,
    /// The absolute addresses of I, Q, M and the periphery it names.
    pub(crate) absolutes: BTreeSet<Absolute>,
    /// The operands of its instructions, in the order of the code.
    pub(crate) operands: Vec<&'c Operand>,
    /// The FCs and SFCs it calls with a list, and the list.
    pub(crate) calls: Vec<(BlockKind, u16, &'c [ParamDescriptor])>,
    /// The lower bounds the index of an element through AR1 subtracts,
    /// by the element's displacement and width.
    pub(crate) lowers: BTreeMap<(u16, Width), BTreeSet<i32>>,
    /// The displacements of BOOLs reached as the members of an ARRAY OF
    /// STRUCT AT view.
    pub(crate) members: BTreeSet<u16>,
    /// The widths it reaches into formals through their pointers, by
    /// where it takes each pointer from.
    pub(crate) formal_reaches: BTreeMap<PointerFrom, BTreeSet<FormalReach>>,
    /// The operands of each load a transfer takes right after it, `L a; T
    /// b` as `(a, b)`.
    pub(crate) moves: Vec<(&'c Operand, &'c Operand)>,
}

impl<'c> CodeFacts<'c> {
    pub(crate) fn of(code: &'c DecodedCode) -> Self {
        let operands = operands(code);
        CodeFacts {
            dbs: data_blocks(code),
            absolutes: operands.iter().copied().filter_map(Absolute::of).collect(),
            operands,
            lowers: index_lowers(&code.instructions),
            members: member_reaches(&code.instructions),
            formal_reaches: formal_reaches(&code.instructions),
            moves: moves(&code.instructions),
            calls: code
                .instructions
                .iter()
                .filter_map(|instruction| match &instruction.kind {
                    InstrKind::BlockCall {
                        block:
                            Operand::Block {
                                kind: kind @ (BlockKind::Fc | BlockKind::Sfc),
                                number,
                            },
                        parameters: Some(list),
                        ..
                    } => Some((*kind, *number, list.as_slice())),
                    _ => None,
                })
                .collect(),
        }
    }
}

/// The lower bound each element through AR1 subtracts from its index
/// before scaling it: `ITD; L L#1; -D; L L#32; *D; ..; LAR1; ..; T LD
/// [AR1,P#174.0]` for `words[idx]` of `ARRAY[1..8] OF DWORD` (oracle
/// lift251 FB 3990), 0 where nothing is subtracted (`L #idx; L 1; -I;
/// ITD; L L#32; *D`, FB 3991). An access with no `*D` before it keeps
/// none.
fn index_lowers(instructions: &[Instr]) -> BTreeMap<(u16, Width), BTreeSet<i32>> {
    let mut lowers = BTreeMap::<(u16, Width), BTreeSet<i32>>::new();
    for access in scaled_accesses(instructions) {
        let lower = match access
            .scale
            .checked_sub(3)
            .map(|k| &instructions[k..access.scale])
        {
            Some([constant, step, factor]) if dint(factor).is_some() => {
                match (dint(constant), op(step)) {
                    (Some(value), Some((mn!("-D"), None))) => value,
                    (Some(value), Some((mn!("+D"), None))) => value.wrapping_neg(),
                    _ => 0,
                }
            }
            _ => 0,
        };
        lowers
            .entry((access.byte, access.width))
            .or_default()
            .insert(lower);
    }
    lowers
}

/// The displacements of the BOOLs through AR1 whose every index adds a
/// negative lower bound before a step of whole bytes and multiplies no
/// step of 1 after it: the members of an ARRAY OF STRUCT AT view under
/// Scl_CreateDebugInfo, `ITD; L L#-1; +D; L L#16; *D; L L#7; +D` for
/// `sv[i].b7` of `sv AT sw : ARRAY[1..6] OF STRUCT b0 : BOOL; ..; b15 :
/// BOOL; END_STRUCT` (oracle lift614 FB961-FB963). With the option a BOOL
/// ARRAY's bit is multiplied by 1, `L L#7; +D; L L#1; *D` (lift613
/// FB951), and without it the bound is subtracted, `L L#1; -D`, for
/// either declaration (lift614 FB972).
fn member_reaches(instructions: &[Instr]) -> BTreeSet<u16> {
    let mut forms = BTreeMap::<u16, BTreeSet<bool>>::new();
    for access in scaled_accesses(instructions).filter(|access| access.width == Width::Bit) {
        let member = match access
            .scale
            .checked_sub(3)
            .map(|k| &instructions[k..access.scale])
        {
            Some([bound, add, step]) => {
                dint(bound).is_some_and(|bound| bound < 0)
                    && matches!(op(add), Some((mn!("+D"), None)))
                    && dint(step).is_some_and(|step| step > 1 && step % 8 == 0)
            }
            _ => false,
        };
        forms.entry(access.byte).or_default().insert(member);
    }
    forms
        .into_iter()
        .filter(|(_, forms)| !forms.contains(&false))
        .map(|(byte, _)| byte)
        .collect()
}

/// An access through AR1 at a displacement of whole bytes, and the last
/// `*D` among the ten instructions before it, where its index scales.
struct ScaledAccess {
    byte: u16,
    width: Width,
    scale: usize,
}

fn scaled_accesses(instructions: &[Instr]) -> impl Iterator<Item = ScaledAccess> + '_ {
    instructions
        .iter()
        .enumerate()
        .filter_map(|(at, instruction)| {
            let Some((
                _,
                Some(Operand::RegisterIndirect {
                    register: AddressRegister::Ar1,
                    width,
                    byte,
                    bit: 0,
                    ..
                }),
            )) = op(instruction)
            else {
                return None;
            };
            let scale = (at.saturating_sub(10)..at)
                .rev()
                .find(|&k| matches!(op(&instructions[k]), Some((mn!("*D"), None))))?;
            Some(ScaledAccess {
                byte: *byte,
                width: *width,
                scale,
            })
        })
}

fn moves(instructions: &[Instr]) -> Vec<(&Operand, &Operand)> {
    instructions
        .windows(2)
        .filter_map(|pair| match (op(&pair[0]), op(&pair[1])) {
            (Some((mn!("L"), Some(from))), Some((mn!("T"), Some(to)))) => Some((from, to)),
            _ => None,
        })
        .collect()
}

fn op(instruction: &Instr) -> Option<(Mnemonic, Option<&Operand>)> {
    match &instruction.kind {
        InstrKind::Op { mnemonic, operand } => Some((*mnemonic, operand.as_ref())),
        _ => None,
    }
}

fn dint(instruction: &Instr) -> Option<i32> {
    match op(instruction) {
        Some((mn!("L"), Some(Operand::Const(Constant::Dint(value))))) => Some(*value),
        _ => None,
    }
}

/// The prologue `SET; SAVE; = L n.1` as its two first steps: BR and the
/// OK flag are TRUE on entry, which the source leaves unsaid, so storing
/// the flag is no statement (oracle lift140 FC 3527 reads it, `f :=
/// OK`).
fn prologue(instructions: &[Instr], frame: &Frame<'_>) -> Option<[Located; 2]> {
    let flag = checks::flag(instructions)?;
    let [set, save, ..] = instructions else {
        return None;
    };
    frame.names_flag(flag).then_some([
        Located {
            offset: set.offset,
            step: Step::Set,
        },
        Located {
            offset: save.offset,
            step: Step::Save,
        },
    ])
}

/// The DBs the code names: an `OPN DB n` or an `OPN DI n`, or a pointer
/// it stages or stores.
fn data_blocks(code: &DecodedCode) -> BTreeSet<u16> {
    let staged = (0..code.instructions.len())
        .filter_map(|at| Staged::of(&code.instructions[at..]))
        .filter_map(|staged| match staged.target {
            Target::Db { number, .. } => Some(number),
            Target::Caller { .. } | Target::Instance { .. } | Target::Memory { .. } => None,
            Target::Formal { .. } => None,
        })
        .chain((0..code.instructions.len()).filter_map(|at| Kept::db(&code.instructions[at..])))
        .chain((0..code.instructions.len()).filter_map(|at| AnyMove::db(&code.instructions[at..])))
        .chain(
            (0..code.instructions.len())
                .filter_map(|at| AnyMove::indexed_db(&code.instructions[at..])),
        );
    code.instructions
        .iter()
        .filter_map(|instruction| match &instruction.kind {
            InstrKind::Op {
                mnemonic: mn!("OPN"),
                operand:
                    Some(Operand::Block {
                        kind: BlockKind::Db | BlockKind::Di,
                        number,
                    }),
            } => Some(*number),
            _ => None,
        })
        .chain(staged)
        .collect()
}

/// The operands of the code's instructions.
fn operands(code: &DecodedCode) -> Vec<&Operand> {
    code.instructions
        .iter()
        .filter_map(|instruction| match &instruction.kind {
            InstrKind::Op {
                operand: Some(operand),
                ..
            } => Some(operand),
            _ => None,
        })
        .collect()
}

/// The DB and DI registers as far as the code shows them: what each
/// holds, `None` when unknown.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DbRegisters {
    db: Option<Open>,
    di: Option<Open>,
}

/// What a register holds: DB `n`, or the DB a value names, which the
/// execution tracks ([`Step::OpenVia`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    Number(u16),
    Value,
}

impl Open {
    fn number(self) -> Option<u16> {
        match self {
            Open::Number(number) => Some(number),
            Open::Value => None,
        }
    }
}

impl DbRegisters {
    /// The number of the DB the DB register (or the DI register) holds.
    pub(crate) fn number(self, di: bool) -> Option<u16> {
        if di { self.di } else { self.db }?.number()
    }

    fn after(self, instruction: &Instr) -> Self {
        match &instruction.kind {
            InstrKind::Op {
                mnemonic: mn!("CDB"),
                operand: None,
            } => DbRegisters {
                db: self.di,
                di: self.db,
            },
            InstrKind::Op {
                mnemonic: mn!("OPN"),
                operand: Some(operand),
            } if let Some((kind, open)) = opened(operand) => match kind {
                BlockKind::Db => DbRegisters {
                    db: Some(open),
                    ..self
                },
                // An FC reaches a second DB through the DI register: `OPN
                // DI 2071; T DIW 0` (oracle lift23 FC 2078).
                BlockKind::Di => DbRegisters {
                    di: Some(open),
                    ..self
                },
                _ => DbRegisters::default(),
            },
            InstrKind::Op {
                mnemonic: mn!("OPN"),
                ..
            } => DbRegisters::default(),
            // The block stack keeps both registers across a call: after
            // `UC FB 1830; CDB` the compiler reads the instance DB without
            // opening it (oracle lift20 FB 1832, FC 1830). No other
            // operation the lifter admits changes them; one that does
            // needs its own rule above.
            InstrKind::Op { .. } | InstrKind::BlockCall { .. } => self,
            _ => DbRegisters::default(),
        }
    }
}

/// The register an `OPN` opens and what it holds after: `OPN DB 1830`,
/// `OPN DI 2071`, or by a value: `OPN #dbp`, `OPN DI #dbp`, `OPN DB [LW
/// 2]`.
fn opened(operand: &Operand) -> Option<(BlockKind, Open)> {
    match operand {
        Operand::Block { kind, number } => Some((*kind, Open::Number(*number))),
        Operand::Parameter(_) => Some((BlockKind::Db, Open::Value)),
        Operand::InRegister { kind, .. } => Some((*kind, Open::Value)),
        Operand::MemoryIndirect {
            target: IndirectTarget::Block(kind),
            ..
        } => Some((*kind, Open::Value)),
        _ => None,
    }
}

/// The DBs the DB and DI registers hold before each instruction, where
/// the code shows them. The registers are carried along the code in order, past a
/// conditional jump too (the path falling through keeps them), and are
/// unknown at a jump target, which may have other predecessors: the
/// compiler opens the DB again after a join (oracle lift20 FB 1837, 1838).
/// Unknown only refuses an access, it never lifts a wrong one.
fn open_dbs(instructions: &[Instr]) -> Vec<DbRegisters> {
    let landings = landings(instructions);
    let mut registers = DbRegisters::default();
    instructions
        .iter()
        .map(|instruction| {
            if landings.contains(&instruction.offset) {
                registers = DbRegisters::default();
            }
            let before = registers;
            registers = registers.after(instruction);
            before
        })
        .collect()
}

/// An access through the DB register, or in an FC the DI register (an
/// FB's holds its instance): the register and the address in it.
#[derive(Debug, Clone, Copy)]
struct InRegister {
    register: DbRegister,
    width: Width,
    byte: u16,
    bit: u8,
    /// Through AR1: `[AR1,P#byte.bit]`.
    indexed: bool,
}

impl InRegister {
    fn of(operand: &Operand, block: BlockType) -> Option<Self> {
        let (area, width, byte, bit, indexed) = match *operand {
            Operand::Cell {
                area,
                width,
                offset,
            } => (area, width, offset, 0, false),
            Operand::Bit { area, byte, bit } => (area, Width::Bit, byte, bit, false),
            Operand::RegisterIndirect {
                area: Some(area),
                register: AddressRegister::Ar1,
                width,
                byte,
                bit,
            } => (area, width, byte, bit, true),
            _ => return None,
        };
        let register = match area {
            Area::Db => DbRegister::Db,
            Area::Di if block == BlockType::Fc => DbRegister::Di,
            _ => return None,
        };
        Some(InRegister {
            register,
            width,
            byte,
            bit,
            indexed,
        })
    }

    fn open(self, open: DbRegisters) -> Option<Open> {
        match self.register {
            DbRegister::Db => open.db,
            DbRegister::Di => open.di,
        }
    }

    fn through(self, space: Space) -> Through {
        Through {
            space,
            width: self.width,
            byte: self.byte,
            bit: self.bit,
            indexed: self.indexed,
        }
    }
}

/// An access through a register qualified with the DB number it holds
/// (`L DBW 4` after `T DB1830.DBW 0` is `L DB1830.DBW 4`, `T DIW 0` after
/// `OPN DI 2071` is `T DB2071.DBW 0`, oracle lift23 FC 2078); an element
/// of an ARRAY in the open DB (lift42 FC 2420) or, in an FC, in the
/// second DB of a statement: `DB2600.a[i] + DB2601.b[j]` reads `OPN DI
/// 2601; L DIW [AR1,P#0.0]` (lift60 FC 2600). Refused when the code does
/// not show the number.
fn qualified(operand: &Operand, open: DbRegisters, block: BlockType) -> Result<Operand, Reason> {
    let Some(address) = InRegister::of(operand, block) else {
        return Ok(operand.clone());
    };
    let inner = match *operand {
        Operand::Cell { width, offset, .. } => Operand::Cell {
            area: Area::Db,
            width,
            offset,
        },
        Operand::Bit { byte, bit, .. } => Operand::Bit {
            area: Area::Db,
            byte,
            bit,
        },
        _ => Operand::RegisterIndirect {
            area: Some(Area::Db),
            register: AddressRegister::Ar1,
            width: address.width,
            byte: address.byte,
            bit: address.bit,
        },
    };
    Ok(Operand::Qualified {
        db: address
            .open(open)
            .and_then(Open::number)
            .ok_or(Reason::OpenDb)?,
        inner: Box::new(inner),
    })
}

/// An access through a register that holds a DB opened by a value, or
/// through AR1 into an area addressed by the address alone, `PIW[i]`
/// (oracle lift100 FC 3090); constant addresses there are the frame's.
fn through(operand: &Operand, open: DbRegisters, block: BlockType) -> Option<Through> {
    if let Operand::RegisterIndirect {
        area: Some(area),
        register: AddressRegister::Ar1,
        width,
        byte,
        bit,
    } = *operand
        && let Some(memory) = Memory::of(area)
    {
        return Some(Through {
            space: Space::Memory(memory),
            width,
            byte,
            bit,
            indexed: true,
        });
    }
    let address = InRegister::of(operand, block)?;
    (address.open(open) == Some(Open::Value))
        .then(|| address.through(Space::Register(address.register)))
}

/// A load, store or logic operation through a register.
fn through_step(mnemonic: Mnemonic, through: Through) -> Option<Step> {
    let bit = through.width == Width::Bit;
    Some(match mnemonic {
        mn!("L") if !bit => Step::Load(Cell::Through(through)),
        mn!("T") if !bit => Step::Transfer(Cell::Through(through)),
        mn!("=") if bit => Step::Assign(BitCell::Through(through)),
        _ if bit => {
            let (op, negate) = logic(mnemonic)?;
            Step::Logic {
                op,
                negate,
                cell: BitCell::Through(through),
            }
        }
        _ => return None,
    })
}

/// `Err(None)`: an instruction outside the set; `Err(Some(reason))`: an
/// admitted operation on an operand the frame does not declare as needed.
fn with_operand(
    mnemonic: Mnemonic,
    operand: &Operand,
    open: DbRegisters,
    ar1: Option<Pointee>,
    frame: &Frame<'_>,
) -> Result<Option<Step>, Option<Reason>> {
    if let Some(through) = through(operand, open, frame.block) {
        return Ok(through_step(mnemonic, through));
    }
    let qualified = &qualified(operand, open, frame.block).map_err(Some)?;
    let absolute = absolute(operand, open, frame.block);
    let step = match (operand_step(mnemonic, qualified, ar1, frame), absolute) {
        (Err(Some(Reason::GlobalData { .. })), Some(through)) => {
            Ok(through_step(mnemonic, through))
        }
        (Ok(Some(step)), Some(through)) => Ok(Some(or_absolute(step, through))),
        (step, _) => step,
    };
    chunked(mnemonic, qualified, ar1, frame, step)
}

/// A word or double word of a whole the code copies chunk by chunk
/// ([`Chunk`]): one no scalar names, or an absolute address in a DB
/// opened by number, which the execution reads or writes as such when no
/// copy takes the chunk.
fn chunked(
    mnemonic: Mnemonic,
    operand: &Operand,
    ar1: Option<Pointee>,
    frame: &Frame<'_>,
    step: Result<Option<Step>, Option<Reason>>,
) -> Result<Option<Step>, Option<Reason>> {
    let absolute = match step {
        Ok(Some(Step::Load(Cell::Through(through)) | Step::Transfer(Cell::Through(through)))) => {
            Some(through)
        }
        Err(Some(_)) if matches!(mnemonic, mn!("L") | mn!("T")) => None,
        _ => return step,
    };
    let Some((home, at, width)) = frame.chunk_at(operand, ar1) else {
        return step;
    };
    let chunk = Cell::Chunk(Chunk {
        home,
        at,
        width,
        absolute,
    });
    Ok(Some(match mnemonic {
        mn!("L") => Step::Load(chunk),
        _ => Step::Transfer(chunk),
    }))
}

/// An element of an ARRAY in a DB opened by number, or the absolute
/// address when the pointer fits no ARRAY there; the execution decides.
fn or_absolute(step: Step, through: Through) -> Step {
    let with = |element: Element| Element {
        absolute: (element.at == At::Pointer).then_some(through),
        ..element
    };
    match step {
        Step::Load(Cell::Element(element)) => Step::Load(Cell::Element(with(element))),
        Step::Transfer(Cell::Element(element)) => Step::Transfer(Cell::Element(with(element))),
        Step::Assign(BitCell::Element(element)) => Step::Assign(BitCell::Element(with(element))),
        Step::Logic {
            op,
            negate,
            cell: BitCell::Element(element),
        } => Step::Logic {
            op,
            negate,
            cell: BitCell::Element(with(element)),
        },
        step => step,
    }
}

/// An address in a DB opened by number that no variable or ARRAY of the
/// DB declares: an absolute access, `DB3040.DX[i, 5]` with a variable
/// subscript (oracle lift96 FC 3031), `DB3040.DW[6]` with a constant one
/// (`L DB3040.DBW 6`, lift98 FC 3070).
fn absolute(operand: &Operand, open: DbRegisters, block: BlockType) -> Option<Through> {
    let address = InRegister::of(operand, block)?;
    Some(address.through(Space::Db(address.open(open)?.number()?)))
}

/// The step of an instruction on an S5 timer or counter (oracle lift249
/// FB 3986, megaupl2 FB72): the start and count instructions by the kind of
/// the operand, the others for both.
fn timer_step(mnemonic: Mnemonic, kind: TimerCounter, target: TcTarget) -> Option<Step> {
    if kind == TimerCounter::Timer
        && let Some(kind) = TimerKind::of(mnemonic)
    {
        return Some(Step::TimerStart { kind, target });
    }
    if let Some((op, negate)) = logic(mnemonic) {
        return Some(Step::TimerBit { op, negate, target });
    }
    match (mnemonic, kind) {
        (mn!("CU"), TimerCounter::Counter) => Some(Step::CounterInput { up: true, target }),
        (mn!("CD"), TimerCounter::Counter) => Some(Step::CounterInput { up: false, target }),
        (mn!("S"), TimerCounter::Counter) => Some(Step::CounterSet(target)),
        (mn!("R"), _) => Some(Step::TimerReset(target)),
        (mn!("L"), _) => Some(Step::TimerLoad { target, bcd: false }),
        (mn!("LC"), _) => Some(Step::TimerLoad { target, bcd: true }),
        _ => None,
    }
}

/// The step of an instruction on an absolute timer or counter, or on a
/// formal of type TIMER or COUNTER (megaupl2 FC107).
fn timer_operand_step(
    mnemonic: Mnemonic,
    operand: &Operand,
    frame: &Frame<'_>,
) -> Option<Option<Step>> {
    let (kind, target) = match *operand {
        Operand::TimerCounter { kind, number } => (kind, TcTarget::Absolute { kind, number }),
        Operand::Parameter(ParameterRef::FcSlot { slot, .. }) => {
            (frame.timer_counter(slot)?, TcTarget::Formal(slot))
        }
        Operand::MemoryIndirect {
            target: IndirectTarget::TimerCounter(kind),
            ref via,
        } => match frame.cell(via)? {
            Cell::Scratch {
                offset,
                width: Width::Word,
            } => (kind, TcTarget::Spilled(offset)),
            _ => return None,
        },
        _ => return None,
    };
    Some(timer_step(mnemonic, kind, target))
}

/// The step of an operand the frame resolves.
fn operand_step(
    mnemonic: Mnemonic,
    operand: &Operand,
    ar1: Option<Pointee>,
    frame: &Frame<'_>,
) -> Result<Option<Step>, Option<Reason>> {
    let access = |operand: &Operand| match *operand {
        Operand::Parameter(_) => Reason::FormalAccess,
        Operand::Qualified { db, .. } => Reason::GlobalData { db },
        _ => Reason::UndeclaredLocal,
    };
    if let Some(step) = timer_operand_step(mnemonic, operand, frame) {
        return step.map(Some).ok_or(None);
    }
    if let Some(step) = constant_step(mnemonic, operand)? {
        return Ok(Some(step));
    }
    let step = match (mnemonic, operand) {
        (mn!("L"), _) => Step::Load(
            frame
                .cell_via(operand, ar1)
                .ok_or_else(|| Some(access(operand)))?,
        ),
        (mn!("LAR1") | mn!("TAR1") | mn!("LAR2") | mn!("TAR2") | mn!("+AR2") | mn!("OPN"), _) => {
            register(mnemonic, operand, frame).ok_or(None)?
        }
        (mn!("T"), _) => Step::Transfer(
            frame
                .cell_via(operand, ar1)
                .ok_or_else(|| Some(access(operand)))?,
        ),
        // BR is read, never stored to: only SAVE writes it.
        (mn!("="), Operand::Status(_)) => return Err(None),
        (mn!("="), _) => Step::Assign(
            frame
                .bit_cell_via(operand, ar1)
                .ok_or_else(|| Some(access(operand)))?,
        ),
        _ => {
            let (op, negate) = logic(mnemonic).ok_or(None)?;
            let cell = frame
                .bit_cell_via(operand, ar1)
                .ok_or_else(|| Some(access(operand)))?;
            Step::Logic { op, negate, cell }
        }
    };
    Ok(Some(step))
}

/// The step an instruction on a constant is; `None` where its operand is no
/// constant: the load of a literal, a mask, an area pointer or a shift, or
/// the status word and the instance's DB number.
fn constant_step(mnemonic: Mnemonic, operand: &Operand) -> Result<Option<Step>, Option<Reason>> {
    let step = match (mnemonic, operand) {
        (mn!("L"), Operand::Const(Constant::S5Time(word))) => {
            Step::LoadConst(Literal::S5Time(*word))
        }
        (mn!("L"), Operand::Const(Constant::Int(value))) => Step::LoadConst(Literal::Int(*value)),
        (mn!("L"), Operand::Const(Constant::Dint(value))) => Step::LoadConst(Literal::DInt(*value)),
        // A NaN or infinity has no SCL literal.
        (mn!("L"), Operand::Const(Constant::Real(bits))) if f32::from_bits(*bits).is_finite() => {
            Step::LoadConst(Literal::Real(*bits))
        }
        (mn!("L"), Operand::Const(Constant::Time(millis))) => {
            Step::LoadConst(Literal::Time(*millis))
        }
        (mn!("L"), Operand::Const(Constant::TimeOfDay(millis))) => {
            Step::LoadConst(Literal::TimeOfDay(*millis))
        }
        (mn!("L"), Operand::Const(Constant::Date(days))) => Step::LoadConst(Literal::Date(*days)),
        (mn!("L"), Operand::Const(constant)) => Step::LoadConst(bit_string(constant).ok_or(None)?),
        (mn!("AW") | mn!("AD"), Operand::Const(constant)) => {
            let Some(Literal::Bits { value, .. }) = bit_string(constant) else {
                return Err(None);
            };
            let (_, width) = word_logic(mnemonic).ok_or(None)?;
            Step::Mask { width, ones: value }
        }
        (mn!("OD"), Operand::Const(Constant::Dword(constant))) => {
            match PointerArea::of(*constant) {
                Some(area) => Step::AreaPointer(area),
                None => Step::OrMask(*constant),
            }
        }
        (mn!("L"), Operand::Register(Register::Dino)) => Step::InstanceDbNumber,
        (mn!("+"), Operand::Const(Constant::Dint(value))) => Step::AddImmediateDInt(*value),
        (
            mn!("SLW") | mn!("SRW") | mn!("SLD") | mn!("SRD") | mn!("RLD") | mn!("RRD"),
            Operand::Const(Constant::Int(count)),
        ) => {
            let count = u8::try_from(*count).map_err(|_| None)?;
            shift(mnemonic, Some(count)).ok_or(None)?
        }
        (mn!("A"), Operand::Status(Status::NotZero)) => Step::AndNotZero,
        _ => return Ok(None),
    };
    Ok(Some(step))
}

/// `OPN` of the DB a value names: a BLOCK_DB formal of an FC, `OPN #dbp`
/// or `OPN DI #dbp`, or a word the code spilled, `OPN DB [LW 2]`: an FB's
/// BLOCK_DB formal (`L DIW [AR2,P#0.0]; T LW 2`, oracle lift91 FB 2941),
/// WORD_TO_BLOCK_DB(w) (`L #w; T LW 2`, FC 2936). An FB's DI register
/// holds its instance.
fn open_via(operand: &Operand, frame: &Frame<'_>) -> Option<Step> {
    let (kind, source) = match operand {
        Operand::Parameter(_) => (BlockKind::Db, operand),
        Operand::InRegister { kind, inner } => (*kind, &**inner),
        Operand::MemoryIndirect {
            target: IndirectTarget::Block(kind),
            via,
        } => (*kind, &**via),
        _ => return None,
    };
    let register = match kind {
        BlockKind::Db => DbRegister::Db,
        BlockKind::Di if frame.block == BlockType::Fc => DbRegister::Di,
        _ => return None,
    };
    // The execution checks the value's type.
    let cell = match frame.cell(source)? {
        cell @ (Cell::Var(_)
        | Cell::Scratch {
            width: Width::Word, ..
        }) => cell,
        _ => return None,
    };
    Some(Step::OpenVia { register, cell })
}

/// A bit string constant: `B#16#A5`, `W#16#FF`, `DW#16#FFFF0000` (oracle
/// lift29 FC 2181).
fn bit_string(constant: &Constant) -> Option<Literal> {
    let (bits, value) = match *constant {
        Constant::Byte(value) => (Bits::Byte, u32::from(value)),
        Constant::Word(value) => (Bits::Word, u32::from(value)),
        Constant::Dword(value) => (Bits::DWord, value),
        _ => return None,
    };
    Some(Literal::Bits { bits, value })
}

/// An operation on an address register or the DB register: AR1 from a
/// scratch double word (an array index) or to one (the compiler keeps the
/// second element's pointer while the first's comes back, `O; TAR1 LD 6;
/// LAR1 LD 2` in `a[i] = b[j]`, oracle lift161 FB 3650), AR2 kept in one
/// around a call, moved to a multi-instance or to an instance DB's start,
/// a DB opened.
fn register(mnemonic: Mnemonic, operand: &Operand, frame: &Frame<'_>) -> Option<Step> {
    let spill = match frame.cell(operand) {
        Some(Cell::Scratch {
            offset,
            width: Width::Dword,
        }) => Some(offset),
        _ => None,
    };
    match (mnemonic, operand) {
        (
            mn!("LAR2"),
            Operand::Pointer {
                area: Some(Area::Db),
                byte: 0,
                bit: 0,
            },
        ) => Some(Step::InstanceDbBase),
        (mn!("LAR1"), _) => Some(Step::LoadAr1 {
            spill: Some(spill?),
        }),
        (mn!("TAR1"), _) => spill.map(Step::StoreAr1),
        (mn!("TAR2"), _) => spill.map(Step::SaveAr2),
        (mn!("LAR2"), _) => spill.map(Step::RestoreAr2),
        (mn!("OPN"), _) if let Some(step) = open_via(operand, frame) => Some(step),
        (mn!("OPN"), Operand::Block { kind, number }) => Some(Step::OpenDb {
            register: match kind {
                BlockKind::Db => DbRegister::Db,
                // An FB's DI register holds its instance; no probe opens
                // another.
                BlockKind::Di if frame.block == BlockType::Fc => DbRegister::Di,
                _ => return None,
            },
            number: *number,
        }),
        (
            mn!("+AR2"),
            Operand::Pointer {
                area: None,
                byte,
                bit,
            },
        ) => {
            let bits = byte.checked_mul(8)?.checked_add(u32::from(*bit))?;
            u16::try_from(bits).ok().map(Step::ShiftAr2)
        }
        _ => None,
    }
}

/// The offset of the swap in a DINT sum of a variable stored just before and
/// one loaded after it, the code swapping them between two flag copies: `T
/// #r; L #a; CLR; A L 48.1; SAVE; TAK; SAVE; +D` for `DINT_TO_TIME(a) +
/// DINT_TO_TIME(r)`, which would lift as `DINT_TO_TIME(a + r)` and
/// recompile without the copies (oracle fz1126s1681 FC21300). Without the
/// copies (no hints) the same steps are a plain sum (lift800 FB18627).
fn swapped_sum(steps: &[Located]) -> Option<usize> {
    use crate::machine::{Arith, Num};
    steps
        .windows(4)
        .find(|w| {
            matches!(w[0].step, Step::Transfer(Cell::Var(_)))
                && matches!(w[1].step, Step::Load(Cell::Var(_)))
                && matches!(w[2].step, Step::Swap)
                && matches!(
                    w[3].step,
                    Step::Arith {
                        op: Arith::Add,
                        ty: Num::DInt
                    }
                )
        })
        .map(|w| w[2].offset)
}

#[cfg(test)]
mod swapped_sum_tests {
    use super::*;

    fn at(offset: usize, step: Step) -> Located {
        Located { offset, step }
    }

    #[test]
    fn swapped_sum_rows() {
        let sum = Step::Arith {
            op: crate::machine::Arith::Add,
            ty: crate::machine::Num::DInt,
        };
        let rows = [
            (
                vec![
                    Step::Transfer(Cell::Var(1)),
                    Step::Load(Cell::Var(2)),
                    Step::Swap,
                    sum.clone(),
                ],
                Some(2),
            ),
            (
                vec![
                    Step::Transfer(Cell::Var(1)),
                    Step::Load(Cell::Var(2)),
                    sum.clone(),
                ],
                None,
            ),
            (
                vec![Step::Load(Cell::Var(2)), Step::Swap, sum.clone()],
                None,
            ),
        ];
        for (steps, want) in rows {
            let located: Vec<Located> = steps
                .into_iter()
                .enumerate()
                .map(|(i, s)| at(i, s))
                .collect();
            assert_eq!(swapped_sum(&located), want);
        }
    }
}
