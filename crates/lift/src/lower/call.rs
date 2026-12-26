//! Calls: an FC's parameter list, and the wrappers around the call of
//! an instance and the saves of AR2 fused into one call step.

use crate::{
    error::{Reason, Unsupported},
    frame::{Aggregate, BlockType, Frame, InstanceId, Passing},
    machine::{
        BitCell, Built, CallSite, Callee, Callees, Cell, DbRegister, Function, Kind, Located,
        Param, Pass, Step,
    },
    shape::struct_bytes,
};
use sclbench_mc7::{
    Constant, DataType, InstanceBlock, Instr, InstrKind, Operand, ParamArea, ParamDescriptor,
    Section, TypeShape, Width, mn,
};
use std::sync::Arc;

/// The calls of instances: the steps of each become one call of the
/// instance; any other `UC FB`, `+AR2` or `CDB` is refused.
pub(super) fn fuse_instance_calls(
    steps: Vec<Located>,
    frame: &Frame<'_>,
) -> Result<Vec<Located>, Unsupported> {
    let mut fused = Vec::with_capacity(steps.len());
    let mut rest = steps.as_slice();
    while let Some(first) = rest.first() {
        if let Some(call) = instance_call(rest, frame)? {
            fused.push(Located {
                offset: first.offset,
                step: Step::Call(Box::new(CallSite {
                    callee: call.callee,
                    params: Vec::new(),
                    converts: false,
                })),
            });
            rest = &rest[call.len..];
            continue;
        }
        match first.step {
            Step::ShiftAr2(_)
            | Step::MoveAr2(_)
            | Step::CallInstance { .. }
            | Step::InstanceDbBase => {
                return Err(Unsupported::at(first.offset, Reason::Ar2Save));
            }
            Step::SwapDb { .. } => {
                return Err(Unsupported::at(first.offset, Reason::OpenDb));
            }
            _ => {}
        }
        fused.push(first.clone());
        rest = &rest[1..];
    }
    Ok(fused)
}

/// The call of an instance and how many steps it takes.
struct InstanceCall {
    len: usize,
    callee: Callee,
}

/// The steps of a call wrapper: how many, the FB, and its instance there
/// if the frame has one.
struct Wrapper {
    len: usize,
    block: InstanceBlock,
    instance: Option<InstanceId>,
}

/// The call of an instance that starts `steps`.
///
/// A multi-instance's call moves AR2 to the instance and back around `UC
/// FB n`: `+AR2 P#4.0; UC FB 1790; +AR2 P#8188.0` for `u1 : FB 1790` at DI
/// 4 (oracle lift18 FB 1792; the second offset is -4.0 in 16 bits).
///
/// An instance DB's call points AR2 at the DB's start and swaps the DB
/// into the DI register around `UC FB n`, `LAR2 P#DBX 0.0; CDB; UC FB
/// 1830; CDB`, with the DB open before the `CDB`: by the last access to it
/// or by an `OPN DB 1830` of its own (oracle lift20 FB 1832, FB 1833).
/// An FC may open it in DI instead (lift245 FC 3972).
fn instance_call(
    steps: &[Located],
    frame: &Frame<'_>,
) -> Result<Option<InstanceCall>, Unsupported> {
    let Some(Wrapper {
        len,
        block,
        instance,
    }) = wrapper(steps, frame)
    else {
        return Ok(None);
    };
    let instance = instance.ok_or_else(|| {
        let call = steps
            .iter()
            .find(|located| matches!(located.step, Step::CallInstance { .. }))
            .map_or(steps[0].offset, |located| located.offset);
        Unsupported::at(
            call,
            Reason::InstanceCall {
                block: block.number,
            },
        )
    })?;
    Ok(Some(InstanceCall {
        len,
        callee: Callee::Instance(instance),
    }))
}

/// The call wrapper that starts `steps`, by the steps around the `UC FB n`:
/// the ways a multi-instance and an instance DB are reached (`instance_call`).
fn wrapper(steps: &[Located], frame: &Frame<'_>) -> Option<Wrapper> {
    let window = steps
        .iter()
        .take(5)
        .map(|located| &located.step)
        .collect::<Vec<_>>();
    let global =
        |block: &InstanceBlock, db: &Option<u16>| db.and_then(|db| frame.global(*block, db));
    match window.as_slice() {
        [
            Step::ShiftAr2(there),
            Step::CallInstance { block, .. },
            Step::ShiftAr2(back),
            ..,
        ] if there.wrapping_add(*back) == 0 => Some(Wrapper {
            len: 3,
            block: *block,
            instance: frame.embedded(*block, u32::from(*there)),
        }),
        // A multi-instance past `+AR2`'s reach: AR2 is saved before and
        // restored after, which `fuse_ar2_saves` folds in (oracle lift271
        // FB 4052).
        [Step::MoveAr2(there), Step::CallInstance { block, .. }, ..] => Some(Wrapper {
            len: 2,
            block: *block,
            instance: frame.embedded(*block, *there),
        }),
        [
            Step::InstanceDbBase,
            Step::OpenDb {
                register: DbRegister::Db,
                ..
            },
            Step::SwapDb { db },
            Step::CallInstance { block, .. },
            Step::SwapDb { .. },
        ] => Some(Wrapper {
            len: 5,
            block: *block,
            instance: global(block, db),
        }),
        [
            Step::InstanceDbBase,
            Step::SwapDb { db },
            Step::CallInstance { block, .. },
            Step::SwapDb { .. },
            ..,
        ] => Some(Wrapper {
            len: 4,
            block: *block,
            instance: global(block, db),
        }),
        // An FC's last access to DBs may open the instance DB in DI
        // itself, `LAR2 P#DBX 0.0; OPN DI 3971; UC FB 3970` (oracle
        // lift245 FC 3972): DI is not the FC's to keep. It may open it
        // there before it writes the inputs, `OPN DI 3975; = DIX 0.0; ..;
        // LAR2 P#DBX 0.0; UC FB 3974` (lift246 FC 3976).
        [
            Step::InstanceDbBase,
            Step::OpenDb {
                register: DbRegister::Di,
                number,
            },
            Step::CallInstance { block, .. },
            ..,
        ] if frame.block == BlockType::Fc => Some(Wrapper {
            len: 3,
            block: *block,
            instance: global(block, &Some(*number)),
        }),
        [
            Step::InstanceDbBase,
            Step::CallInstance {
                block,
                di: Some(number),
            },
            ..,
        ] => Some(Wrapper {
            len: 2,
            block: *block,
            instance: global(block, &Some(*number)),
        }),
        _ => None,
    }
}

/// A store of a part of an ANY or of an IN_OUT STRUCT's pointer the
/// code builds at run time in a formal of an instance it calls, to the
/// operand `qualified`.
pub(super) fn built_part(
    instruction: &Instr,
    qualified: Option<Operand>,
    frame: &Frame<'_>,
    callees: Callees<'_>,
) -> Option<Step> {
    if instruction.mnemonic() != Some(mn!("T")) {
        return None;
    }
    let part = frame.reference_part(&qualified?)?;
    let built = match frame.is_any(part.var) {
        true => Built::Any,
        false => {
            let (bytes, shape) = reference_shape(frame, callees, part.var)?;
            Built::Struct { bytes, shape }
        }
    };
    Some(Step::BuildReference {
        var: part.var,
        byte: part.byte,
        built,
    })
}

/// The bytes and the declared shape of the IN_OUT STRUCT whose pointer a
/// called instance keeps in `var`, from its FB's interface. The shape goes
/// with the built pointer, so the caller does not rebuild it from names.
fn reference_shape(
    frame: &Frame<'_>,
    callees: Callees<'_>,
    var: usize,
) -> Option<(u16, Arc<TypeShape>)> {
    let block = frame.block_of(frame.instance_of(var)?);
    let formal = frame.formal(var)?;
    let iface = callees.interface(block.kind, block.number)?;
    let declaration = iface
        .declarations()
        .iter()
        .find(|declaration| declaration.section == Section::InOut && declaration.name == formal)?;
    let shape = declaration.shape.as_ref()?;
    Some((struct_bytes(shape)?, Arc::new(shape.clone())))
}

/// The bits `TAR2; + L#n; LAR2` at the start of `instructions` move AR2
/// by: how the compiler reaches a multi-instance past P#4095.7 before its
/// call, `TAR2 LD 6; TAR2; + L#144000; LAR2; UC FB 4050; LAR2 LD 6`
/// (oracle lift271 FB 4052).
pub(super) fn far_ar2_move(instructions: &[Instr]) -> Option<u32> {
    let [tar2, plus, lar2, ..] = instructions else {
        return None;
    };
    let bare = |instruction: &Instr, mnemonic| {
        instruction.mnemonic() == Some(mnemonic) && instruction.operand().is_none()
    };
    if !bare(tar2, mn!("TAR2")) || !bare(lar2, mn!("LAR2")) || plus.mnemonic() != Some(mn!("+")) {
        return None;
    }
    match plus.operand()? {
        Operand::Const(Constant::Dint(bits)) => u32::try_from(*bits).ok().filter(|&bits| bits > 0),
        _ => None,
    }
}

/// An FB keeps AR2 across a call in a scratch double word, `TAR2 LD n;
/// UC FC ..; LAR2 LD n` (oracle lift14 FB 1712), and so around the call
/// of an instance DB (lift20 FB 1832); the three steps become the call. An
/// FB's call of an FC or an instance DB without them, or one of them
/// elsewhere, is refused: the compiler writes neither. An FC does not keep
/// AR2 (lift20 FC 1830). Between the save and the call the compiler may
/// spill the pointer of an element an output goes to ([`may_precede_call`]);
/// those steps stay before the call.
pub(super) fn fuse_ar2_saves(
    steps: Vec<Located>,
    frame: &Frame<'_>,
) -> Result<Vec<Located>, Unsupported> {
    let saves = |site: &CallSite| match site.callee {
        Callee::Fc(_) => true,
        Callee::Instance(instance) => frame.loads_ar2(instance),
    };
    let mut fused = Vec::with_capacity(steps.len());
    let mut rest = steps.as_slice();
    while let Some(first) = rest.first() {
        let saved = match (frame.block, rest) {
            (
                BlockType::Fb,
                [
                    Located {
                        step: Step::SaveAr2(save),
                        ..
                    },
                    tail @ ..,
                ],
            ) => {
                let between = tail
                    .iter()
                    .take_while(|located| may_precede_call(&located.step, *save))
                    .count();
                match &tail[between..] {
                    [
                        call @ Located {
                            step: Step::Call(site),
                            ..
                        },
                        Located {
                            step: Step::RestoreAr2(restore),
                            ..
                        },
                        ..,
                    ] if save == restore && saves(site) => Some((between, call)),
                    _ => None,
                }
            }
            _ => None,
        };
        match (saved, &first.step) {
            (Some((between, call)), _) => {
                // A jump to the save lands on the first step kept.
                for (kept, located) in rest[1..=between].iter().chain([call]).enumerate() {
                    fused.push(Located {
                        offset: if kept == 0 {
                            first.offset
                        } else {
                            located.offset
                        },
                        step: located.step.clone(),
                    });
                }
                rest = &rest[between + 3..];
            }
            (None, Step::SaveAr2(_) | Step::RestoreAr2(_)) => {
                return Err(Unsupported::at(first.offset, Reason::Ar2Save));
            }
            (None, Step::Call(site)) if frame.block == BlockType::Fb && saves(site) => {
                return Err(Unsupported::at(first.offset, Reason::Ar2Save));
            }
            (None, _) => {
                fused.push(first.clone());
                rest = &rest[1..];
            }
        }
    }
    Ok(fused)
}

/// Whether a step may stand between `TAR2 LD n` and a call: the compiler
/// spills there the pointer of an element a call's output goes to,
/// computed before the call, to a scratch double word other than AR2's
/// (oracle lift65 FB 2636: `TAR2 LD 4; TAK; T LD 8; TAK; UC FC 2630`).
/// Whether a pointer is there is the executor's to see. A call inside a
/// chain of terms comes after the RLO of the terms before it is spilled
/// to a scratch bit, `a <> 1 AND f(..) < 15.0` is `L #a; L 1; <>I; ..;
/// TAR2 LD 6; = L 0.2; UC FC 3180 ..; <R; A L 0.2` (lift107 FB 3182), as
/// an FC spills it right before the call (FC 3189). So is an operand left
/// of the call, of any width, `TAR2 LD 26; TAK; T LW 30; TAK; UC FC ..`
/// for `(n MOD 2) + FC(..)` (the pairwise fuzzer, seed 28's FB20046).
fn may_precede_call(step: &Step, save: u16) -> bool {
    let outside = |offset: u16| !(save..save.saturating_add(4)).contains(&offset);
    match *step {
        Step::Swap => true,
        Step::Transfer(Cell::Scratch { offset, width }) => {
            let size = match width {
                Width::Bit | Width::Byte => 1,
                Width::Word => 2,
                Width::Dword => 4,
            };
            offset.saturating_add(size) <= save || offset >= save.saturating_add(4)
        }
        Step::Assign(BitCell::Scratch { byte, .. }) => outside(byte),
        _ => false,
    }
}

/// The bit address of the cell a call's list passes for the callee's
/// RET_VAL, the first output in the list's order (`call`).
pub(super) fn return_slot(instruction: &Instr, callees: Callees<'_>) -> Option<u32> {
    let InstrKind::BlockCall {
        block: Operand::Block { kind, number },
        parameters: Some(list),
        ..
    } = &instruction.kind
    else {
        return None;
    };
    let iface = callees.interface(*kind, *number)?;
    let at = iface
        .declarations()
        .iter()
        .filter(|declaration| declaration.section.is_formal())
        .position(|declaration| declaration.section == Section::Return)?;
    match list.get(at)? {
        ParamDescriptor::Pointer {
            area: ParamArea::V,
            bit_address,
        } => Some(*bit_address),
        _ => None,
    }
}

/// The call of `function`: each entry of the list is a V pointer to the
/// actual of the callee's formal in that slot, in the order of the
/// callee's record, where RET_VAL is the first output (oracle lift10 FC
/// 1932: `UC FC 1930 {P#L 12.0, P#L 14.0, P#L 16.0}` for inputs `x`, `y`
/// and the result; lift15h FC 2021 has `x`, RET_VAL, output `neg`, in/out
/// `acc`). An FC without formals has no list. An SFC's is the same (oracle
/// lift122 FC 3387: `UC SFC 49` with IOID, LADDR, RET_VAL, AREA, ..).
pub(super) fn call(
    function: Function,
    list: Option<&[ParamDescriptor]>,
    frame: &Frame<'_>,
    callees: Callees<'_>,
) -> Result<CallSite, Reason> {
    let callee = Reason::Callee {
        block: function.number,
    };
    let kind = function.kind.block_kind();
    let iface = callees
        .interface(kind, function.number)
        .ok_or(callee.clone())?;
    let formals = iface
        .declarations()
        .iter()
        .filter(|declaration| declaration.section.is_formal())
        .collect::<Vec<_>>();
    if matches!(list, Some([])) && !formals.is_empty() {
        return Err(Reason::CallListEmpty {
            block: function.number,
        });
    }
    let list = list.unwrap_or_default();
    if list.len() != formals.len() {
        return Err(Reason::CallParameter);
    }
    let params = formals
        .into_iter()
        .zip(list)
        .map(|(formal, descriptor)| {
            let pass = match Kind::of(formal.ty) {
                // A DB's number, `dbp := DB2940` (oracle lift91 FC 2939).
                Some(Kind::BlockDb) => match *descriptor {
                    ParamDescriptor::Number(number) => Pass::Db(number),
                    ParamDescriptor::Pointer { .. } => return Err(Reason::CallParameter),
                },
                Some(kind) => Pass::Value {
                    kind,
                    place: frame.place(descriptor, kind).ok_or(Reason::CallParameter)?,
                },
                None if matches!(formal.ty, DataType::Timer | DataType::Counter) => {
                    let ParamDescriptor::Number(number) = *descriptor else {
                        return Err(Reason::CallParameter);
                    };
                    let prefix = if formal.ty == DataType::Timer {
                        "T"
                    } else {
                        "C"
                    };
                    Pass::Object { prefix, number }
                }
                None if formal.ty == DataType::Pointer => Pass::Pointer {
                    scratch: frame.pointer(descriptor).ok_or(Reason::CallParameter)?,
                },
                None if Passing::of(BlockType::Fc, formal) == Passing::DbPointer => {
                    Pass::Reference {
                        scratch: frame.pointer(descriptor).ok_or(Reason::CallParameter)?,
                        aggregate: Aggregate::of_declaration(formal)
                            .ok_or(Reason::CallParameter)?,
                        shape: formal.shape.clone().map(Arc::new),
                    }
                }
                None if formal.ty == DataType::Any => Pass::Any {
                    scratch: frame.pointer(descriptor).ok_or(Reason::CallParameter)?,
                },
                None => return Err(callee.clone()),
            };
            Ok(Param {
                formal: formal.name.clone(),
                section: formal.section,
                pass,
            })
        })
        .collect::<Result<Vec<_>, Reason>>()?;
    Ok(CallSite {
        callee: Callee::Fc(function),
        params,
        converts: false,
    })
}
