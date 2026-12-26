//! STL call frames of an FB with its instance DB, folded over the typed
//! instructions (catalog/calls.md 6, oracle run cat_call3, FC/FB 500-620):
//!
//! ```text
//! BLD 3, = L R.0, CDB, OPN DI inst, TAR2 LD n, writes into the instance,
//! LAR2 P#DBX 0.0, UC FB n, LAR2 LD n, copy-back, CDB, BLD 4
//! ```
//!
//! (an SFB with its instance opens with `BLD 9` and closes with `BLD 10`,
//! oracle run cat_call_sfb1),
//! and of a multi-instance in the caller's own instance (oracle run
//! cat_call_b14, FB 858-863 calling `inst : FB 400`):
//!
//! ```text
//! BLD 14, = L R.0, L DINO, T LW s, CDB, OPN DI [LW s], TAR2 LD n,
//! writes into DIX [AR2,P#..], +AR2 P#start, UC FB n, LAR2 LD n,
//! copy-back, CDB, BLD 15
//! ```
//!
//! The writes and the copy-back are evaluated by two small machines over the
//! instance cells; each cell is then the callee's formal at that offset. A
//! frame the machines do not understand stays as its instructions.
mod copy;
mod transfers;

use std::collections::BTreeMap;

use copy::{Copy, CopyContext, CopyDirection};
use transfers::{Callee, Transfers, arguments};

use crate::{
    Mnemonic,
    blocks::Blocks,
    flow::local_dword,
    frames::{
        AR2_STEP_BITS, Ar2Kind, Ar2Run, Landings, actuals::scalar_width, ar2_kind, ar2_run, bld,
        memory_offset, written::WrittenFormals,
    },
    instr::*,
    interface::{DataType, FormalSpec, InstanceAccess, Interface},
};

pub(crate) fn fold_fb_frames(
    instructions: Vec<Instr>,
    caller: &Interface,
    blocks: &Blocks,
    written: &WrittenFormals,
    landings: &Landings,
) -> Vec<Instr> {
    let mut out = Vec::with_capacity(instructions.len());
    let mut at = 0;
    while let Some(first) = instructions.get(at) {
        let rest = &instructions[at..];
        let folded = bld(first)
            .and_then(Opening::of)
            .is_some()
            .then(|| fold(rest, caller, blocks, written))
            .flatten()
            .filter(|(_, used)| !landings.inside(&rest[..*used]));
        match folded {
            Some((call, used)) => {
                out.push(call);
                at += used;
            }
            None => {
                out.push(first.clone());
                at += 1;
            }
        }
    }
    out
}

fn op(instruction: &Instr) -> Option<(Mnemonic, Option<&Operand>)> {
    match &instruction.kind {
        InstrKind::Op { mnemonic, operand } => Some((*mnemonic, operand.as_ref())),
        _ => None,
    }
}

/// The frame at the start of `rest` as one `CALL FB n , DB inst` or
/// `CALL #inst`, and how many instructions it spans.
fn fold(
    rest: &[Instr],
    caller: &Interface,
    blocks: &Blocks,
    written: &WrittenFormals,
) -> Option<(Instr, usize)> {
    let Prelude {
        opening,
        instance,
        reopen,
        len,
        late_tar2,
        saved_ar2,
        saved_rlo,
    } = prelude(rest, caller)?;
    // The writes end at the instruction that enters the instance, the one
    // before the call: a multi-instance enters by `+AR2 P#start`, which
    // the writes also use to stage an address (oracle cat_call_io2 FB 1140),
    // so the call bounds them, not the first instruction they refuse.
    let site = called_fb_span(rest, len, &instance, opening.callee())?;
    let start = site.start;
    let number = site.number;
    let copy_ctx = CopyContext {
        kind: opening.callee(),
        number,
        start,
        caller,
        blocks,
    };
    let mut copies = Vec::new();
    let (writes_end, saved_ar2) = if late_tar2 {
        let last = site.entry.checked_sub(1)?;
        match op(rest.get(last)?) {
            Some((mn!("TAR2"), Some(cell))) if local_dword(Some(cell)).is_some() => {
                (last, local_dword(Some(cell))?)
            }
            _ => return None,
        }
    } else {
        (site.entry, saved_ar2?)
    };
    let mut frame = Frame {
        instance: instance.clone(),
        reopen,
        di: Di::Instance,
        caller,
        saved_ar2,
        saved_rlo,
        pointer_temps: Vec::new(),
        transfer_scratch: Vec::new(),
    };
    if !frame.prelude_cells_disjoint() {
        return None;
    }
    let leave = rest.get(site.uc + 1)?;
    match op(leave)? {
        (mn!("LAR2"), Some(cell)) if frame.loads_saved_ar2(cell) => {}
        _ => return None,
    }
    let writes = parse_in_writes(&rest[len..writes_end], &mut frame, copy_ctx, &mut copies)?;
    if frame.di != Di::Instance {
        return None;
    }
    let (copy_back, close_rel) =
        parse_out_reads(&rest[site.uc + 2..], &mut frame, copy_ctx, &mut copies)?;
    let close = site.uc + 2 + close_rel;
    if frame.di != Di::Instance {
        return None;
    }
    if !matches!(op(rest.get(close)?), Some((mn!("CDB"), None)))
        || bld(rest.get(close + 1)?) != Some(opening.closing())
    {
        return None;
    }
    if writes.pending() || copy_back.pending() {
        return None;
    }
    frame.transfer_scratch_unread(&rest[..close])?;
    frame.open_word_unread(&rest[close + 2..])?;
    let write_order = writes
        .write_order
        .iter()
        .map(|&cell| rebased_cell(cell, start))
        .collect::<Option<Vec<_>>>()?;
    let read_order = copy_back
        .read_order
        .iter()
        .map(|&cell| rebased_cell(cell, start))
        .collect::<Option<Vec<_>>>()?;
    let writes = rebased(writes.cells, start)?;
    let reads = rebased(copy_back.cells, start)?;
    let missing = missing_fb(rest[0].offset, opening.callee(), number, blocks, written);
    let args = arguments(
        writes,
        &reads,
        copies,
        (&write_order, &read_order),
        Callee {
            kind: opening.callee(),
            number,
            missing: missing.as_ref(),
        },
        caller,
        blocks,
    )?;
    build_fb_call(
        rest,
        close,
        opening.callee(),
        number,
        &instance,
        start,
        caller,
        args,
    )
}

struct CallSite {
    /// The first instruction that establishes the callee's instance offset.
    entry: usize,
    /// The `UC`/`CC` block call.
    uc: usize,
    /// The instance's byte offset in the caller's instance.
    start: u16,
    number: u16,
}

fn called_fb_span(
    rest: &[Instr],
    len: usize,
    instance: &Instance,
    callee: BlockKind,
) -> Option<CallSite> {
    let called = |instruction: &Instr| {
        matches!(
            instruction.kind,
            InstrKind::BlockCall {
                block: Operand::Block {
                    kind: BlockKind::Fb | BlockKind::Sfb,
                    ..
                },
                ..
            }
        )
    };
    let uc = len + rest[len..].iter().position(called)?;
    let call = rest.get(uc)?;
    let leave = rest.get(uc + 1)?;
    let number = called_fb(callee, call, leave)?;
    let (entry, start) = match instance {
        Instance::Db(_) | Instance::Formal(_) => {
            let entry = uc.checked_sub(1)?;
            (entry, instance_start(instance, rest.get(entry)?)?)
        }
        Instance::Multi => {
            let mut entry = uc;
            while entry > len && is_ar2_step(&rest[entry - 1]) {
                entry -= 1;
            }
            if entry == uc {
                return None;
            }
            let Ar2Run::Steps { count, bits } = ar2_run(&rest[entry..uc], Ar2Kind::FarStart) else {
                return None;
            };
            if count != uc - entry || bits % 8 != 0 {
                return None;
            }
            (entry, u16::try_from(bits / 8).ok()?)
        }
    };
    Some(CallSite {
        entry,
        uc,
        start,
        number,
    })
}

fn is_ar2_step(instruction: &Instr) -> bool {
    matches!(
        instruction.kind,
        InstrKind::Op {
            mnemonic: mn!("+AR2"),
            operand: Some(Operand::Pointer { area: None, .. }),
        }
    )
}

#[allow(clippy::too_many_arguments)]
fn build_fb_call(
    rest: &[Instr],
    close: usize,
    callee: BlockKind,
    number: u16,
    instance: &Instance,
    start: u16,
    caller: &Interface,
    args: Vec<Argument>,
) -> Option<(Instr, usize)> {
    let form = match args.is_empty() {
        true => CallForm::Bare,
        false => CallForm::Parameters,
    };
    let target = match instance {
        Instance::Db(db) => CallTarget::Instance {
            kind: callee,
            number,
            db: *db,
        },
        Instance::Formal(name) => CallTarget::Formal {
            kind: callee,
            number,
            name: name.clone(),
        },
        Instance::Multi => {
            CallTarget::Local(caller.multi_instance(start, callee, number)?.to_owned())
        }
    };
    let call = Call { target, args, form };
    let spanned = &rest[..close + 2];
    let bytes = spanned
        .iter()
        .flat_map(|instruction| instruction.bytes.iter().copied())
        .collect();
    Some((Instr::call(rest[0].offset, bytes, call), spanned.len()))
}

/// The interface of an FB the project does not hold, or changed after the
/// caller was written, laid out from the formals the caller's written CALL
/// records name (oracle probes s1fc: FB deleted on a copy, STEP 7 still prints
/// the call with its formals; s1fci/s1fcj: the same for a changed stamp). A
/// composite formal has a layout the record does not give: no interface.
fn missing_fb(
    opening: usize,
    kind: BlockKind,
    number: u16,
    blocks: &Blocks,
    written: &WrittenFormals,
) -> Option<Interface> {
    if kind != BlockKind::Fb {
        return None;
    }
    let formals = match blocks.interface(kind, number) {
        None => written.of_block(opening, kind, number)?,
        Some(interface) => written.record_wins(opening, kind, number, interface)?,
    };
    if formals.iter().any(|formal| formal.ty.is_composite()) {
        return None;
    }
    Some(Interface::from_formals(formals.into_iter().map(|formal| {
        FormalSpec {
            name: formal.name,
            section: formal.section,
            ty: formal.ty,
        }
    })))
}

/// Where the callee's instance is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Instance {
    /// Its own DB, opened as `OPN DI inst`, cells at their offsets.
    Db(u16),
    /// Its own DB, opened through a declared `BLOCK_DB` formal of the
    /// caller (`OPN DI [LW s]`), cells at their offsets.
    Formal(String),
    /// A multi-instance in the caller's instance, reopened through the DB
    /// number saved from `DINO`, cells `[AR2,P#..]` from the caller's base.
    Multi,
}

impl Instance {
    fn own_db(&self) -> bool {
        matches!(self, Instance::Db(_) | Instance::Formal(_))
    }
}

/// The `BLD` a frame opens with, which says what it calls: an FB with its
/// own instance DB (3, closed by 4), an SFB with its own (9 and 10, `UC SFB`;
/// oracle cat_call_sfb1), a multi-instance FB (14 and 15) or SFB (16 and 17;
/// oracle sfbinst1 FB 1670, `CALL #t` of `t : SFB 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opening {
    Fb,
    Sfb,
    MultiFb,
    MultiSfb,
}

impl Opening {
    fn of(bld: i16) -> Option<Self> {
        match bld {
            3 => Some(Opening::Fb),
            9 => Some(Opening::Sfb),
            14 => Some(Opening::MultiFb),
            16 => Some(Opening::MultiSfb),
            _ => None,
        }
    }

    fn closing(self) -> i16 {
        match self {
            Opening::Fb => 4,
            Opening::Sfb => 10,
            Opening::MultiFb => 15,
            Opening::MultiSfb => 17,
        }
    }

    fn callee(self) -> BlockKind {
        match self {
            Opening::Fb | Opening::MultiFb => BlockKind::Fb,
            Opening::Sfb | Opening::MultiSfb => BlockKind::Sfb,
        }
    }
}

/// The frame up to its writes: the instance, the `OPN DI` that reaches it,
/// and how many instructions that takes.
struct Prelude {
    opening: Opening,
    instance: Instance,
    reopen: Operand,
    len: usize,
    late_tar2: bool,
    /// The local cell the prelude's `TAR2` saved AR2 to; for a late save it
    /// is read just before the call.
    saved_ar2: Option<u16>,
    /// The local byte of the prelude's saved RLO bit, where there is one.
    saved_rlo: Option<(u16, u16)>,
}

/// `BLD 3, = L R.0, CDB, OPN DI inst, TAR2 LD n` (`BLD 9` for an SFB) or
/// `BLD 14, = L R.0, L DINO, T LW s, CDB, OPN DI [LW s], TAR2 LD n`.
fn parse_in_writes(
    slice: &[Instr],
    frame: &mut Frame<'_>,
    copy_ctx: CopyContext<'_>,
    copies: &mut Vec<Copy>,
) -> Option<Transfers> {
    let mut writes = Transfers::default();
    let mut at = 0;
    while at < slice.len() {
        if bld(&slice[at]) == Some(11) {
            if !writes.ar2_restored() {
                return None;
            }
            let (copy, used) = Copy::parse(&slice[at..], frame, CopyDirection::In, copy_ctx)?;
            let bits = copy
                .bits
                .checked_add(u16::try_from(u32::from(copy_ctx.start) * 8).ok()?)?;
            writes.write_order.push(Cell {
                bits,
                width: Width::Byte,
            });
            copies.push(copy);
            at += used;
        } else if let Some(used) = writes.in_out_member(&slice[at..], frame) {
            at += used;
        } else if starts_far_temp_pointer(&slice[at..]) {
            // Q23 §2C: a TEMP source stages both pointer cells under the
            // same far destination run without a base restore.
            return None;
        } else if starts_far_pointer(&slice[at..]) {
            at += writes.far_pointer(&slice[at..], frame)?;
        } else {
            match ar2_run(&slice[at..], ar2_kind(&slice[at..])) {
                Ar2Run::Steps { count, bits } => {
                    writes.add_ar2(bits)?;
                    at += count;
                }
                Ar2Run::Refused => return None,
                Ar2Run::None => {
                    writes.write(&slice[at], frame)?;
                    at += 1;
                }
            }
        }
    }
    if !writes.ar2_restored() {
        return None;
    }
    Some(writes)
}

/// Q23 §2C: a pointer to a caller TEMP actual at a far destination. The
/// DB number and area pointer are stored under one shifted AR2 with no
/// restore between them; this reader does not fold that shape.
fn starts_far_temp_pointer(slice: &[Instr]) -> bool {
    let Some((mn!("L"), Some(Operand::Const(_)))) = op(&slice[0]) else {
        return false;
    };
    let Ar2Run::Steps { count, .. } = ar2_run(slice.get(1..).unwrap_or_default(), Ar2Kind::Memory)
    else {
        return false;
    };
    let at = 1 + count;
    let Some((
        mn!("T"),
        Some(Operand::RegisterIndirect {
            area: Some(Area::Di),
            width: Width::Word,
            register: AddressRegister::Ar2,
            ..
        }),
    )) = slice.get(at).and_then(op)
    else {
        return false;
    };
    let Some((mn!("L"), Some(source))) = slice.get(at + 1).and_then(op) else {
        return false;
    };
    if !matches!(source, Operand::Const(_) | Operand::Pointer { .. }) {
        return false;
    }
    matches!(
        slice.get(at + 2).and_then(op),
        Some((
            mn!("T"),
            Some(Operand::RegisterIndirect {
                area: Some(Area::Di),
                width: Width::Dword,
                register: AddressRegister::Ar2,
                ..
            })
        ))
    )
}

fn starts_far_pointer(slice: &[Instr]) -> bool {
    matches!(
        op(&slice[0]),
        Some((mn!("L"), Some(Operand::Register(Register::Dbno))))
    ) && matches!(
        ar2_run(slice.get(1..).unwrap_or_default(), Ar2Kind::Memory),
        Ar2Run::Steps { .. }
    )
}

fn parse_out_reads(
    slice: &[Instr],
    frame: &mut Frame<'_>,
    copy_ctx: CopyContext<'_>,
    copies: &mut Vec<Copy>,
) -> Option<(Transfers, usize)> {
    let mut copy_back = Transfers::default();
    let mut close = 0;
    while close < slice.len() {
        if bld(&slice[close]) == Some(11) {
            if !copy_back.ar2_restored() {
                return None;
            }
            let (copy, used) = Copy::parse(&slice[close..], frame, CopyDirection::Out, copy_ctx)?;
            let bits = copy
                .bits
                .checked_add(u16::try_from(u32::from(copy_ctx.start) * 8).ok()?)?;
            copy_back.read_order.push(Cell {
                bits,
                width: Width::Byte,
            });
            copies.push(copy);
            close += used;
        } else if matches!(
            ar2_run(&slice[close..], Ar2Kind::Memory),
            Ar2Run::Steps { .. } | Ar2Run::Refused
        ) {
            match ar2_run(&slice[close..], Ar2Kind::Memory) {
                Ar2Run::Steps { count, bits } => {
                    copy_back.add_ar2(bits)?;
                    close += count;
                }
                _ => return None,
            }
        } else if copy_back.read(&slice[close], frame).is_some() {
            close += 1;
        } else {
            break;
        }
    }
    if !copy_back.ar2_restored() {
        return None;
    }
    Some((copy_back, close))
}

fn prelude(rest: &[Instr], caller: &Interface) -> Option<Prelude> {
    let opening = Opening::of(bld(rest.first()?)?)?;
    let saves = |save: &Instr| {
        matches!(
            op(save),
            Some((mn!("="), Some(Operand::Bit { area: Area::L, .. })))
        )
    };
    let swaps = |cdb: &Instr| matches!(op(cdb), Some((mn!("CDB"), None)));
    let saved = |tar2: &Instr| match op(tar2)? {
        (mn!("TAR2"), Some(cell)) => local_dword(Some(cell)),
        _ => None,
    };
    match (opening, rest) {
        (Opening::Fb | Opening::Sfb, [_, save, cdb, open, tar2, ..])
            if saves(save) && swaps(cdb) =>
        {
            if let (
                mn!("OPN"),
                Some(
                    reopen @ &Operand::Block {
                        kind: BlockKind::Di,
                        number,
                    },
                ),
            ) = op(open)?
            {
                return Some(Prelude {
                    opening,
                    instance: Instance::Db(number),
                    reopen: reopen.clone(),
                    len: 5,
                    late_tar2: false,
                    saved_ar2: Some(saved(tar2)?),
                    saved_rlo: Some(local_bit(save)?),
                });
            }
            formal_prelude(opening, save, &rest[3..], caller)
        }
        (Opening::Fb | Opening::Sfb, [_, cdb, open, ..]) if swaps(cdb) => {
            let (
                mn!("OPN"),
                Some(
                    reopen @ &Operand::Block {
                        kind: BlockKind::Di,
                        number,
                    },
                ),
            ) = op(open)?
            else {
                return None;
            };
            Some(Prelude {
                opening,
                instance: Instance::Db(number),
                reopen: reopen.clone(),
                len: 3,
                late_tar2: true,
                saved_ar2: None,
                saved_rlo: None,
            })
        }
        (Opening::MultiFb | Opening::MultiSfb, [_, save, dino, stash, cdb, open, tar2, ..]) => {
            let loads = matches!(
                op(dino)?,
                (mn!("L"), Some(Operand::Register(Register::Dino)))
            );
            let (mn!("T"), Some(stashed)) = op(stash)? else {
                return None;
            };
            let (
                mn!("OPN"),
                Some(
                    reopen @ Operand::MemoryIndirect {
                        target: IndirectTarget::Block(BlockKind::Di),
                        via,
                    },
                ),
            ) = op(open)?
            else {
                return None;
            };
            let stashes = local_word(stashed).is_some()
                && local_word(via) == local_word(stashed)
                && same_place(stashed, via);
            (saves(save) && loads && stashes && swaps(cdb)).then_some(())?;
            Some(Prelude {
                opening,
                instance: Instance::Multi,
                reopen: reopen.clone(),
                len: 7,
                late_tar2: false,
                saved_ar2: Some(saved(tar2)?),
                saved_rlo: Some(local_bit(save)?),
            })
        }
        _ => None,
    }
}

/// The AR2-mode FB/SFB frame that opens the callee's instance through a
/// declared `BLOCK_DB` formal of the caller (Q25 §1–§5): after the opening
/// `CDB`, an optional far save and `+AR2 P#4090.0` run, `L DBW [AR2,rem]`,
/// the restore when far, `T LW s`, `OPN DI [LW s]`, then `TAR2 LD save`.
/// Only an FB caller that reaches its instance through AR2 has these bytes.
fn formal_prelude(
    opening: Opening,
    save: &Instr,
    after_cdb: &[Instr],
    caller: &Interface,
) -> Option<Prelude> {
    if caller.instance_access != Some(InstanceAccess::Ar2Relative) {
        return None;
    }
    let (
        mn!("="),
        Some(Operand::Bit {
            area: Area::L,
            byte: rlo_byte,
            bit: 0,
        }),
    ) = op(save)?
    else {
        return None;
    };
    let saved = |tar2: &Instr| match op(tar2)? {
        (mn!("TAR2"), Some(cell)) => local_dword(Some(cell)),
        _ => None,
    };
    let mut at = 0usize;
    let mut far_save = None;
    let mut steps = 0u32;
    if let Some(cell) = saved(after_cdb.get(at)?) {
        far_save = Some(cell);
        at += 1;
        let Ar2Run::Steps { count, bits } = ar2_run(after_cdb.get(at..)?, Ar2Kind::Memory) else {
            return None;
        };
        let count = u32::try_from(count).ok()?;
        if bits != count.checked_mul(AR2_STEP_BITS)? {
            return None;
        }
        steps = count;
        at += usize::try_from(count).ok()?;
    }
    let (
        mn!("L"),
        Some(
            load @ Operand::RegisterIndirect {
                area: Some(Area::Db),
                width: Width::Word,
                register: AddressRegister::Ar2,
                byte,
                bit,
            },
        ),
    ) = op(after_cdb.get(at)?)?
    else {
        return None;
    };
    let rem_bits = u32::from(*byte)
        .checked_mul(8)?
        .checked_add(u32::from(*bit))?;
    at += 1;
    if steps > 0 {
        let (mn!("LAR2"), Some(cell)) = op(after_cdb.get(at)?)? else {
            return None;
        };
        if local_dword(Some(cell)) != far_save {
            return None;
        }
        if rem_bits >= AR2_STEP_BITS {
            return None;
        }
        memory_offset(load, steps * AR2_STEP_BITS)?;
        at += 1;
    }
    let (mn!("T"), Some(stashed)) = op(after_cdb.get(at)?)? else {
        return None;
    };
    let word = local_word(stashed)?;
    at += 1;
    let (
        mn!("OPN"),
        Some(
            reopen @ Operand::MemoryIndirect {
                target: IndirectTarget::Block(BlockKind::Di),
                via,
            },
        ),
    ) = op(after_cdb.get(at)?)?
    else {
        return None;
    };
    if local_word(via) != Some(word) || !same_place(stashed, via) {
        return None;
    }
    at += 1;
    let save_off = saved(after_cdb.get(at)?)?;
    at += 1;
    if far_save.is_some() && far_save != Some(save_off) {
        return None;
    }
    if save_off.checked_add(4)? != *rlo_byte || word != rlo_byte.checked_add(1)? {
        return None;
    }
    let formal_bits = steps.checked_mul(AR2_STEP_BITS)?.checked_add(rem_bits)?;
    let formal = caller_block_db_formal(caller, formal_bits)?;
    Some(Prelude {
        opening,
        instance: Instance::Formal(formal),
        reopen: reopen.clone(),
        len: 3 + at,
        late_tar2: false,
        saved_ar2: Some(save_off),
        saved_rlo: Some(local_bit(save)?),
    })
}

/// The declared `BLOCK_DB` formal of `caller` whose instance word starts
/// exactly at bit offset `bits`.
pub(crate) fn caller_block_db_formal(caller: &Interface, bits: u32) -> Option<String> {
    if !bits.is_multiple_of(8) {
        return None;
    }
    let byte = u16::try_from(bits / 8).ok()?;
    let mut found = caller.instance().into_iter().filter(|slot| {
        slot.byte == byte
            && slot.bit.is_none()
            && slot.ty == DataType::BlockDb
            && slot.end.checked_sub(slot.byte) == Some(2)
            && caller.declarations().iter().any(|declaration| {
                declaration.name == slot.name
                    && declaration.section.is_formal()
                    && declaration.ty == DataType::BlockDb
            })
    });
    let only = found.next()?;
    found.next().is_none().then_some(only.name)
}

/// `LAR2 P#DBX 0.0` before an FB with its own instance, `+AR2 P#54.0`
/// before a multi-instance: the byte the callee's instance starts at.
fn instance_start(instance: &Instance, enter: &Instr) -> Option<u16> {
    match (instance, op(enter)?) {
        (
            Instance::Db(_) | Instance::Formal(_),
            (
                mn!("LAR2"),
                Some(Operand::Pointer {
                    area: Some(Area::Db),
                    byte: 0,
                    bit: 0,
                }),
            ),
        ) => Some(0),
        (
            Instance::Multi,
            (
                mn!("+AR2"),
                Some(&Operand::Pointer {
                    area: None,
                    byte,
                    bit: 0,
                }),
            ),
        ) => u16::try_from(byte).ok(),
        _ => None,
    }
}

/// `UC FB n, LAR2 LD n` (`UC SFB n`): the block called.
fn called_fb(callee: BlockKind, call: &Instr, leave: &Instr) -> Option<u16> {
    let leaves = matches!(op(leave)?, (mn!("LAR2"), Some(_)));
    let InstrKind::BlockCall {
        conditional: false,
        block: Operand::Block { kind, number },
        parameters: None,
    } = call.kind
    else {
        return None;
    };
    (leaves && kind == callee).then_some(number)
}

/// The cells counted from the start of the callee's instance.
fn rebased_cell(cell: Cell, start: u16) -> Option<Cell> {
    let start = start.checked_mul(8)?;
    Some(Cell {
        bits: cell.bits.checked_sub(start)?,
        ..cell
    })
}

fn rebased(cells: BTreeMap<Cell, Operand>, start: u16) -> Option<BTreeMap<Cell, Operand>> {
    cells
        .into_iter()
        .map(|(cell, value)| Some((rebased_cell(cell, start)?, value)))
        .collect()
}

fn overlaps((start, end): (u16, u16), (other, other_end): (u16, u16)) -> bool {
    start < other_end && other < end
}

fn width_bits(width: Width) -> u32 {
    match width {
        Width::Bit => 1,
        Width::Byte => 8,
        Width::Word => 16,
        Width::Dword => 32,
    }
}

/// The local bits a directly addressed L cell covers.
fn direct_local_bits(operand: &Operand) -> Option<(u32, u32)> {
    match operand {
        Operand::Local { width, offset }
        | Operand::Cell {
            area: Area::L,
            width,
            offset,
        } => {
            let from = u32::from(*offset) * 8;
            Some((from, from.checked_add(width_bits(*width))?))
        }
        Operand::LocalName { offset } => {
            let from = u32::from(*offset) * 8;
            Some((from, from.checked_add(8)?))
        }
        Operand::Bit {
            area: Area::L,
            byte,
            bit,
        } => {
            let from = u32::from(*byte) * 8 + u32::from(*bit);
            Some((from, from.checked_add(1)?))
        }
        _ => None,
    }
}

fn collect_local_reads(operand: &Operand, skip_direct: bool, out: &mut Vec<(u32, u32)>) {
    if let Some(range) = direct_local_bits(operand) {
        if !skip_direct {
            out.push(range);
        }
        return;
    }
    match operand {
        Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. }
        | Operand::PointerTo(inner) => collect_local_reads(inner, false, out),
        Operand::MemoryIndirect { via, .. } | Operand::Any { pointer: via, .. } => {
            collect_local_reads(via, false, out)
        }
        _ => {}
    }
}

/// The direct local cell a write instruction stores into.
pub(crate) fn instruction_local_write(instruction: &Instr) -> Option<(u32, u32)> {
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return None;
    };
    let writes = matches!(
        *mnemonic,
        mn!("T") | mn!("=") | mn!("S") | mn!("R") | mn!("TAR2")
    );
    if !writes {
        return None;
    }
    direct_local_bits(operand.as_ref()?)
}

pub(crate) fn instruction_local_reads(instruction: &Instr, out: &mut Vec<(u32, u32)>) {
    match &instruction.kind {
        InstrKind::Op { mnemonic, operand } => {
            let Some(operand) = operand else {
                return;
            };
            let writes = matches!(
                *mnemonic,
                mn!("T") | mn!("=") | mn!("S") | mn!("R") | mn!("TAR2")
            );
            collect_local_reads(operand, writes, out);
        }
        InstrKind::BlockCall { block, .. } => collect_local_reads(block, false, out),
        InstrKind::Call(call) => {
            for argument in &call.args {
                collect_local_reads(&argument.actual, false, out);
            }
        }
        InstrKind::Unknown => {}
    }
}

fn local_bit(instruction: &Instr) -> Option<(u16, u16)> {
    match op(instruction)? {
        (
            mn!("="),
            Some(Operand::Bit {
                area: Area::L,
                byte,
                ..
            }),
        ) => Some((*byte, byte.checked_add(1)?)),
        _ => None,
    }
}

fn operand_width(operand: &Operand, caller: &Interface) -> Option<Width> {
    match operand {
        Operand::Local { width, .. }
        | Operand::Cell { width, .. }
        | Operand::RegisterIndirect { width, .. } => Some(*width),
        Operand::Bit { .. } => Some(Width::Bit),
        Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. }
        | Operand::PointerTo(inner) => operand_width(inner, caller),
        Operand::MemoryIndirect {
            target: IndirectTarget::Area(_, width),
            ..
        } => Some(*width),
        Operand::MemoryIndirect {
            target: IndirectTarget::TimerCounter(_),
            ..
        }
        | Operand::TimerCounter { .. } => Some(Width::Word),
        Operand::DbPath { address, .. } => Some(address.width),
        Operand::Parameter(ParameterRef::FcSlot { slot, .. }) => caller
            .declarations()
            .get(*slot)
            .and_then(|declaration| scalar_width(declaration.ty)),
        Operand::Parameter(ParameterRef::CallFormal { index }) => caller
            .call_formals()
            .get(*index)
            .and_then(|formal| scalar_width(formal.ty)),
        _ => None,
    }
}

fn local_word(operand: &Operand) -> Option<u16> {
    match *operand {
        Operand::Local {
            width: Width::Word,
            offset,
        }
        | Operand::Cell {
            area: Area::L,
            width: Width::Word,
            offset,
        } => Some(offset),
        _ => None,
    }
}

/// What DI holds as the frame runs: the callee's instance, or the DB an
/// actual parameter names (`OPN DI 1, A DIX 2.3, OPN DI 200` passes
/// `DB1.DBX 2.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Di {
    Instance,
    Db(u16),
}

struct Frame<'a> {
    instance: Instance,
    reopen: Operand,
    di: Di,
    caller: &'a Interface,
    /// The local cell the prelude's `TAR2` saved AR2 to; every `LAR2 LD`
    /// in the writes and before a copy must load this cell.
    saved_ar2: u16,
    /// The local byte of the prelude's saved RLO bit.
    saved_rlo: Option<(u16, u16)>,
    /// Far pointer temporary DWORDs already allocated in this frame.
    pointer_temps: Vec<(u16, u16)>,
    /// The new transfer's word scratch cell, its byte range and the code
    /// offset after its last instruction.
    transfer_scratch: Vec<(u16, u16, usize)>,
}

impl Frame<'_> {
    /// `OPN DI k` inside the frame, or the prelude's `OPN DI` back to the
    /// instance. The instance's own number while DI holds the instance opens
    /// it as an actual's DB: an output into the instance itself is copied
    /// back as `A DIX 4.0, OPN DI 71, = DIX 4.0, OPN DI 71` (oracle run
    /// cat_call_sfb1 FC 784, PUT with `DONE := DB71.DBX 4.0`).
    fn opens(&mut self, operand: Option<&Operand>) -> bool {
        self.di = match operand {
            Some(operand) if *operand == self.reopen && self.di != Di::Instance => Di::Instance,
            Some(&Operand::Block {
                kind: BlockKind::Di,
                number,
            }) => Di::Db(number),
            _ => return false,
        };
        true
    }

    /// A cell of the callee's instance while DI holds it, counted from
    /// the start of the DB (from the start of the caller's for a
    /// multi-instance, see `rebased`). `ar2` is the bit offset added by
    /// preceding `+AR2 P#...` instructions for a multi-instance split.
    fn instance_cell(&self, operand: &Operand, ar2: u32) -> Option<Cell> {
        if self.di != Di::Instance {
            return None;
        }
        match (&self.instance, operand) {
            (
                Instance::Db(_) | Instance::Formal(_),
                &Operand::Bit {
                    area: Area::Di,
                    byte,
                    bit,
                },
            ) if ar2 == 0 => Cell::at(byte, bit, Width::Bit),
            (
                Instance::Db(_) | Instance::Formal(_),
                &Operand::Cell {
                    area: Area::Di,
                    width,
                    offset,
                },
            ) if ar2 == 0 => Cell::at(offset, 0, width),
            (
                Instance::Multi,
                &Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    width,
                    register: AddressRegister::Ar2,
                    byte,
                    bit,
                },
            ) => {
                let bits = u32::from(byte)
                    .checked_mul(8)?
                    .checked_add(u32::from(bit))?
                    .checked_add(ar2)?;
                let byte = u16::try_from(bits / 8).ok()?;
                Cell::at(byte, (bits % 8) as u8, width)
            }
            _ => None,
        }
    }

    /// The caller's actual in an access the frame makes: a DI access while
    /// another DB is open through DI is that DB's, and one while the
    /// instance is open is the source's own `DIX 4.5`, which STEP 7 reads
    /// after `OPN DI` (oracle cat_call_b12 FC 712; no run reads the
    /// caller's instance so around a multi-instance); after the prelude's
    /// `CDB`, with the caller's own instance open in DI (every accepted
    /// prelude contains one), the caller's own instance is in DB, so `DBNO`
    /// is that instance number for its own instance DB and for a
    /// multi-instance too (oracle cat_call_io2, FB 1140). Without that CDB
    /// prelude a frame is not accepted. An FB caller reaches its formals and
    /// statics as `DBX [AR2,P#..]` (oracle cat_call3 FB 600, `#in_b`). A
    /// direct DB access has no evidence and is not read.
    fn actual(&self, operand: &Operand) -> Option<Operand> {
        match (self.di, operand) {
            (_, Operand::Register(Register::Dbno)) => {
                (self.di == Di::Instance).then_some(Operand::Register(Register::Dino))
            }
            (
                Di::Instance,
                Operand::Bit { area: Area::Di, .. } | Operand::Cell { area: Area::Di, .. },
            ) => self.instance.own_db().then(|| operand.clone()),
            (
                Di::Db(db),
                &Operand::Bit {
                    area: Area::Di,
                    byte,
                    bit,
                },
            ) => Some(qualified(
                db,
                Operand::Bit {
                    area: Area::Db,
                    byte,
                    bit,
                },
            )),
            (
                Di::Db(db),
                &Operand::Cell {
                    area: Area::Di,
                    width,
                    offset,
                },
            ) => Some(qualified(
                db,
                Operand::Cell {
                    area: Area::Db,
                    width,
                    offset,
                },
            )),
            (
                _,
                Operand::Bit { area: Area::Db, .. }
                | Operand::Cell { area: Area::Db, .. }
                | Operand::RegisterIndirect { .. }
                | Operand::MemoryIndirect { .. },
            ) => self.caller_instance(operand),
            _ => Some(operand.clone()),
        }
    }

    fn loads_saved_ar2(&self, cell: &Operand) -> bool {
        local_dword(Some(cell)) == Some(self.saved_ar2)
    }

    /// The prelude's own saved cells must not overlap one another.
    fn prelude_cells_disjoint(&self) -> bool {
        let ranges = self.saved_ranges();
        ranges
            .iter()
            .enumerate()
            .all(|(index, range)| !ranges[..index].iter().any(|other| overlaps(*other, *range)))
    }

    fn is_multi(&self) -> bool {
        self.instance == Instance::Multi
    }

    /// A near multi-instance scalar operand may not start above 4090.0
    /// without a `+AR2` run.
    fn near_scalar_above_step(&self, operand: &Operand) -> bool {
        self.is_multi()
            && matches!(
                operand,
                Operand::RegisterIndirect {
                    area: Some(_),
                    register: AddressRegister::Ar2,
                    byte,
                    bit,
                    ..
                } if u32::from(*byte) * 8 + u32::from(*bit) > AR2_STEP_BITS
            )
    }

    /// The local ranges the prelude saved AR2 and the instance DB number to.
    fn saved_ranges(&self) -> Vec<(u16, u16)> {
        let mut ranges = vec![(self.saved_ar2, self.saved_ar2.saturating_add(4))];
        if let Some(rlo) = self.saved_rlo {
            ranges.push(rlo);
        }
        if let Operand::MemoryIndirect { via, .. } = &self.reopen
            && let Some(offset) = local_word(via)
        {
            ranges.push((offset, offset.saturating_add(2)));
        }
        ranges
    }

    fn pointer_temp_available(&self, offset: u16) -> bool {
        let Some(end) = offset.checked_add(4) else {
            return false;
        };
        let range = (offset, end);
        !self
            .saved_ranges()
            .into_iter()
            .chain(self.pointer_temps.iter().copied())
            .any(|saved| overlaps(saved, range))
    }

    fn reserve_pointer_temp(&mut self, offset: u16) -> Option<()> {
        self.pointer_temp_available(offset).then_some(())?;
        self.pointer_temps.push((offset, offset.checked_add(4)?));
        Some(())
    }

    /// A word scratch cell of an in/out member transfer must stay clear of
    /// the prelude saves and the far pointer temporaries.
    fn word_temp_available(&self, offset: u16) -> bool {
        let Some(end) = offset.checked_add(2) else {
            return false;
        };
        let range = (offset, end);
        !self
            .saved_ranges()
            .into_iter()
            .chain(self.pointer_temps.iter().copied())
            .any(|used| overlaps(used, range))
    }

    fn record_transfer_scratch(&mut self, offset: u16, after: usize) -> Option<()> {
        let end = offset.checked_add(2)?;
        self.transfer_scratch.push((offset, end, after));
        Some(())
    }

    /// A transfer scratch word may not be read again before a new store
    /// covers it: that would leave its value depending on an earlier
    /// parameter access rather than a definition.
    fn transfer_scratch_unread(&self, instructions: &[Instr]) -> Option<()> {
        for &(start, end, after) in &self.transfer_scratch {
            let low = u32::from(start) * 8;
            let high = u32::from(end) * 8;
            for instruction in instructions {
                if instruction.offset < after {
                    continue;
                }
                let mut reads = Vec::new();
                instruction_local_reads(instruction, &mut reads);
                if reads.iter().any(|&(from, to)| from < high && low < to) {
                    return None;
                }
                if instruction_local_write(instruction)
                    .is_some_and(|(from, to)| from <= low && high <= to)
                {
                    break;
                }
            }
        }
        Some(())
    }

    /// The `LW s` cell of a formal-DB open is freed at the closing `BLD`;
    /// later code may not read it before a new store covers it.
    fn open_word_unread(&self, instructions: &[Instr]) -> Option<()> {
        let Operand::MemoryIndirect { via, .. } = &self.reopen else {
            return Some(());
        };
        let Some(offset) = local_word(via) else {
            return Some(());
        };
        let low = u32::from(offset) * 8;
        let high = low.checked_add(16)?;
        for instruction in instructions {
            let mut reads = Vec::new();
            instruction_local_reads(instruction, &mut reads);
            if reads.iter().any(|&(from, to)| from < high && low < to) {
                return None;
            }
            if instruction_local_write(instruction)
                .is_some_and(|(from, to)| from <= low && high <= to)
            {
                break;
            }
        }
        Some(())
    }

    /// A copy-back store into the prelude's live saved cells or a far
    /// pointer's temporary is refused.
    fn writes_live_saved(&self, operand: &Operand) -> bool {
        let width_bytes = |width: Width| match width {
            Width::Bit | Width::Byte => 1,
            Width::Word => 2,
            Width::Dword => 4,
        };
        let (start, size) = match *operand {
            Operand::Local { width, offset } => (offset, width_bytes(width)),
            Operand::Cell {
                area: Area::L,
                width,
                offset,
            } => (offset, width_bytes(width)),
            Operand::Bit {
                area: Area::L,
                byte,
                ..
            } => (byte, 1),
            _ => return false,
        };
        let Some(end) = start.checked_add(size) else {
            return true;
        };
        let range = (start, end);
        self.saved_ranges()
            .into_iter()
            .chain(self.pointer_temps.iter().copied())
            .any(|saved| overlaps(saved, range))
    }

    /// A copy's local scratch ranges must stay clear of the prelude saves,
    /// far pointer temporaries, and each other.
    fn copy_scratch_disjoint(&self, ranges: &[(u16, u16)]) -> Option<()> {
        for (index, &range) in ranges.iter().enumerate() {
            if ranges[..index]
                .iter()
                .copied()
                .any(|other| overlaps(other, range))
                || self
                    .saved_ranges()
                    .into_iter()
                    .chain(self.pointer_temps.iter().copied())
                    .any(|used| overlaps(used, range))
            {
                return None;
            }
        }
        Some(())
    }

    fn caller_instance(&self, operand: &Operand) -> Option<Operand> {
        let Operand::RegisterIndirect {
            area: Some(Area::Db),
            width,
            register: AddressRegister::Ar2,
            byte,
            bit,
        } = *operand
        else {
            return None;
        };
        // `caller_instance_bare_call_and_unknown_cells` folds the frame even
        // when no symbol exists; the address is enough for this access model.
        if self.caller.instance_access != Some(InstanceAccess::Ar2Relative) {
            return None;
        }
        Some(Operand::RegisterIndirect {
            area: Some(Area::Di),
            width,
            register: AddressRegister::Ar2,
            byte,
            bit,
        })
    }
}

fn qualified(db: u16, inner: Operand) -> Operand {
    Operand::Qualified {
        db,
        inner: Box::new(inner),
    }
}

/// A cell of the callee's instance: its bit offset and the access width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Cell {
    bits: u16,
    width: Width,
}

impl Cell {
    fn at(byte: u16, bit: u8, width: Width) -> Option<Self> {
        let bits = byte.checked_mul(8)?.checked_add(u16::from(bit))?;
        Some(Cell { bits, width })
    }
}

/// Whether a write's source and a copy-back's destination are one place.
/// The opcode groups guess a positional name from the instruction (`L` an
/// input, `T` an in/out: `IN17` and `IO17` for the same slot, oracle
/// cat_call3 FC 517), so the address decides, and the copy-back's guess,
/// which can be written, stands.
fn same_place(written: &Operand, read: &Operand) -> bool {
    match (written, read) {
        (
            Operand::Local { width, offset, .. },
            Operand::Local {
                width: read_width,
                offset: read_offset,
                ..
            },
        ) => width == read_width && offset == read_offset,
        (
            Operand::Parameter(ParameterRef::FcSlot { slot, .. }),
            Operand::Parameter(ParameterRef::FcSlot {
                slot: read_slot, ..
            }),
        ) => slot == read_slot,
        _ => written == read,
    }
}

#[cfg(test)]
mod copy_frame_tests;
#[cfg(test)]
mod formal_tests;
#[cfg(test)]
mod tests;
