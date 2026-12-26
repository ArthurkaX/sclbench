//! The writes into the callee's instance before an FB call and the
//! copy-back after it, and the arguments they make in the callee's
//! declaration order.
use std::collections::BTreeMap;

use super::{Cell, Di, Frame, copy::Copy, local_word, op, operand_width, same_place};
use crate::{
    blocks::Blocks,
    datatype::fits_width,
    flow::local_dword,
    frames::{
        AR2_STEP_BITS, Ar2Kind, Ar2Run,
        actuals::{composite_pointer, pointer_or_any, scalar_width, typed},
        ar2_run, memory_offset, shifted_ar2,
    },
    instr::*,
    interface::{CallFormal, DataType, Interface, Section},
};

/// Where the caller's AR2 is in the frame: its own base, shifted by a
/// `+AR2` run, or owed a restore from the saved cell after an access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Ar2State {
    #[default]
    Base,
    Shifted(u32),
    RestoreRequired,
}

/// The values moved between the caller's actuals and the instance cells:
/// accumulator 1 and the RLO as the frame runs, and per cell its actual.
#[derive(Default)]
pub(super) struct Transfers {
    accu: Option<Operand>,
    rlo: Option<Operand>,
    from: Option<(Cell, bool)>,
    ar2: Ar2State,
    pub(super) cells: BTreeMap<Cell, Operand>,
    pub(super) write_order: Vec<Cell>,
    pub(super) read_order: Vec<Cell>,
}

impl Transfers {
    pub(super) fn add_ar2(&mut self, bits: u32) -> Option<()> {
        if self.ar2 != Ar2State::Base {
            return None;
        }
        self.ar2 = Ar2State::Shifted(bits);
        Some(())
    }

    pub(super) fn ar2_restored(&self) -> bool {
        self.ar2 == Ar2State::Base
    }

    fn restore(&mut self, frame: &Frame<'_>, cell: &Operand) -> Option<()> {
        frame.loads_saved_ar2(cell).then_some(())?;
        self.ar2 = Ar2State::Base;
        Some(())
    }

    /// One far pointer actual: `L DBNO`, the destination AR2 run, its temp
    /// save, `T DIW`, base restore, the source run, bare `TAR2`, the same
    /// temp reload, `T DID` two bytes on, and base restore. `None` when the
    /// slice is not exactly that sequence. Everything is checked in locals
    /// and committed only after the last instruction.
    pub(super) fn far_pointer(&mut self, slice: &[Instr], frame: &mut Frame<'_>) -> Option<usize> {
        if self.ar2 != Ar2State::Base
            || self.accu.is_some()
            || self.rlo.is_some()
            || self.from.is_some()
        {
            return None;
        }
        let (mn!("L"), Some(Operand::Register(Register::Dbno))) = op(slice.first()?)? else {
            return None;
        };
        let dbno = Operand::Register(Register::Dino);
        (frame.actual(&Operand::Register(Register::Dbno))? == dbno).then_some(())?;
        let Ar2Run::Steps {
            count: dest_count,
            bits: dest_bits,
        } = ar2_run(slice.get(1..)?, Ar2Kind::Memory)
        else {
            return None;
        };
        if dest_bits % 8 != 0 {
            return None;
        }
        let mut at = 1 + dest_count;
        let (mn!("TAR2"), Some(tmp_operand)) = op(slice.get(at)?)? else {
            return None;
        };
        let tmp = local_dword(Some(tmp_operand))?;
        frame.pointer_temp_available(tmp).then_some(())?;
        at += 1;
        let (
            mn!("T"),
            Some(
                target @ Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    width: Width::Word,
                    register: AddressRegister::Ar2,
                    byte: rem_di,
                    bit: bit_di,
                },
            ),
        ) = op(slice.get(at)?)?
        else {
            return None;
        };
        if *bit_di != 0 {
            return None;
        }
        memory_offset(target, dest_bits)?;
        let cell_db = frame.instance_cell(target, dest_bits)?;
        at += 1;
        let (mn!("LAR2"), Some(base)) = op(slice.get(at)?)? else {
            return None;
        };
        frame.loads_saved_ar2(base).then_some(())?;
        at += 1;
        let Ar2Run::Steps {
            count: src_count,
            bits: src_bits,
        } = ar2_run(slice.get(at..)?, Ar2Kind::FarStart)
        else {
            return None;
        };
        if src_bits % 8 != 0 {
            return None;
        }
        at += src_count;
        matches!(op(slice.get(at)?)?, (mn!("TAR2"), None)).then_some(())?;
        let pointer = Operand::Pointer {
            area: Some(Area::Di),
            byte: src_bits / 8,
            bit: 0,
        };
        at += 1;
        let (mn!("LAR2"), Some(loaded)) = op(slice.get(at)?)? else {
            return None;
        };
        local_dword(Some(loaded)).filter(|offset| *offset == tmp)?;
        at += 1;
        let (
            mn!("T"),
            Some(
                target @ Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    width: Width::Dword,
                    register: AddressRegister::Ar2,
                    byte: rem_did,
                    bit: bit_did,
                },
            ),
        ) = op(slice.get(at)?)?
        else {
            return None;
        };
        if *bit_did != 0 || *rem_did != rem_di.checked_add(2)? {
            return None;
        }
        let cell_ptr = frame.instance_cell(target, dest_bits)?;
        at += 1;
        let (mn!("LAR2"), Some(base)) = op(slice.get(at)?)? else {
            return None;
        };
        frame.loads_saved_ar2(base).then_some(())?;
        at += 1;
        if self.cells.contains_key(&cell_db)
            || self.cells.contains_key(&cell_ptr)
            || cell_db == cell_ptr
        {
            return None;
        }
        frame.reserve_pointer_temp(tmp)?;
        self.cells.insert(cell_db, dbno);
        self.write_order.push(cell_db);
        self.cells.insert(cell_ptr, pointer);
        self.write_order.push(cell_ptr);
        Some(at)
    }

    /// One copy-in of a BOOL member of the caller's own IN_OUT composite
    /// formal into the callee's instance inside a multi-instance frame:
    /// `L DBW [AR2,off]; T LW t; OPN DI [LW t]; L DBD [AR2,off+2]; LAR1;
    /// CDB; A [AR1,m]; CDB; OPN DI [LW saved]; = formal`. `None` when the
    /// slice is not exactly that sequence or one of its guards fails.
    /// Everything is checked in locals and committed only after the last
    /// instruction.
    pub(super) fn in_out_member(
        &mut self,
        slice: &[Instr],
        frame: &mut Frame<'_>,
    ) -> Option<usize> {
        if self.ar2 != Ar2State::Base
            || self.accu.is_some()
            || self.rlo.is_some()
            || self.from.is_some()
            || !frame.is_multi()
            || frame.di != Di::Instance
        {
            return None;
        }
        let (
            mn!("L"),
            Some(Operand::RegisterIndirect {
                area: Some(Area::Db),
                width: Width::Word,
                register: AddressRegister::Ar2,
                byte: off,
                bit: 0,
            }),
        ) = op(slice.first()?)?
        else {
            return None;
        };
        let off = *off;
        let pointer_area = off.checked_add(2)?;
        let near = |byte: u16| u32::from(byte) * 8 <= AR2_STEP_BITS;
        if !near(off) || !near(pointer_area) {
            return None;
        }
        let (mn!("T"), Some(stashed)) = op(slice.get(1)?)? else {
            return None;
        };
        let temp = local_word(stashed)?;
        let (
            mn!("OPN"),
            Some(Operand::MemoryIndirect {
                target: IndirectTarget::Block(BlockKind::Di),
                via,
            }),
        ) = op(slice.get(2)?)?
        else {
            return None;
        };
        if local_word(via) != Some(temp) || !same_place(stashed, via) {
            return None;
        }
        frame.word_temp_available(temp).then_some(())?;
        let (
            mn!("L"),
            Some(Operand::RegisterIndirect {
                area: Some(Area::Db),
                width: Width::Dword,
                register: AddressRegister::Ar2,
                byte: dbd_off,
                bit: 0,
            }),
        ) = op(slice.get(3)?)?
        else {
            return None;
        };
        if *dbd_off != pointer_area {
            return None;
        }
        matches!(op(slice.get(4)?)?, (mn!("LAR1"), None)).then_some(())?;
        matches!(op(slice.get(5)?)?, (mn!("CDB"), None)).then_some(())?;
        let (
            mn!("A"),
            Some(Operand::RegisterIndirect {
                area: None,
                width: Width::Bit,
                register: AddressRegister::Ar1,
                byte: member_byte,
                bit: member_bit,
            }),
        ) = op(slice.get(6)?)?
        else {
            return None;
        };
        if u32::from(*member_byte) * 8 + u32::from(*member_bit) > AR2_STEP_BITS {
            return None;
        }
        matches!(op(slice.get(7)?)?, (mn!("CDB"), None)).then_some(())?;
        let (mn!("OPN"), Some(reopen)) = op(slice.get(8)?)? else {
            return None;
        };
        if *reopen != frame.reopen {
            return None;
        }
        let (mn!("="), Some(target)) = op(slice.get(9)?)? else {
            return None;
        };
        let cell = frame.instance_cell(target, 0)?;
        if cell.width != Width::Bit {
            return None;
        }
        let target_bits = u32::from(cell.bits);
        if target_bits > AR2_STEP_BITS {
            return None;
        }
        let root = caller_in_out_composite(frame.caller, off)?;
        let member =
            frame
                .caller
                .pointee_member_at(&root, *member_byte, *member_bit, |member| {
                    fits_width(member.ty, Width::Bit)
                })?;
        if self.cells.contains_key(&cell) {
            return None;
        }
        let value = Operand::Symbol(member);
        let end = slice
            .get(9)?
            .offset
            .checked_add(slice.get(9)?.bytes.len())?;
        frame.record_transfer_scratch(temp, end)?;
        self.cells.insert(cell, value);
        self.write_order.push(cell);
        Some(10)
    }

    fn pointer_tail(&self, cell: &Cell) -> bool {
        let Some(&previous) = self.write_order.last() else {
            return false;
        };
        previous.width == Width::Word
            && cell.width == Width::Dword
            && previous.bits.checked_add(16) == Some(cell.bits)
    }

    /// The writes before the call: an actual loaded, then stored into the
    /// instance. `None` for an instruction they do not contain; the
    /// `LAR2 P#DBX 0.0` before the call ends them that way.
    pub(super) fn write(&mut self, instruction: &Instr, frame: &mut Frame<'_>) -> Option<()> {
        let (mnemonic, operand) = op(instruction)?;
        if self.ar2 == Ar2State::RestoreRequired {
            let (mn!("LAR2"), Some(cell)) = (mnemonic, operand) else {
                return None;
            };
            self.restore(frame, cell)?;
            return Some(());
        }
        let shifted = match self.ar2 {
            Ar2State::Base => None,
            Ar2State::Shifted(bits) => Some(bits),
            Ar2State::RestoreRequired => unreachable!(),
        };
        match (mnemonic, operand) {
            (mn!("OPN"), operand) if shifted.is_none() && frame.opens(operand) => {}
            (mn!("TAR2"), None) => {
                self.accu.is_none().then_some(())?;
                let bits = shifted?;
                self.accu = Some(Operand::Pointer {
                    area: Some(Area::Di),
                    byte: bits / 8,
                    bit: (bits % 8) as u8,
                });
                self.ar2 = Ar2State::RestoreRequired;
            }
            (mn!("L"), Some(source)) => {
                self.accu.is_none().then_some(())?;
                if shifted.is_none() && frame.near_scalar_above_step(source) {
                    return None;
                }
                let source = shifted_ar2(source, shifted.unwrap_or(0))?;
                self.accu = Some(frame.actual(&source)?);
                if shifted.is_some() {
                    self.ar2 = Ar2State::RestoreRequired;
                }
            }
            (mn!("A"), Some(source)) => {
                self.rlo.is_none().then_some(())?;
                if shifted.is_none() && frame.near_scalar_above_step(source) {
                    return None;
                }
                let source = shifted_ar2(source, shifted.unwrap_or(0))?;
                self.rlo = Some(frame.actual(&source)?);
                if shifted.is_some() {
                    self.ar2 = Ar2State::RestoreRequired;
                }
            }
            (mn!("SET"), None) if shifted.is_none() => {
                self.rlo.is_none().then_some(())?;
                self.rlo = Some(Operand::Const(Constant::Bool(true)));
            }
            (mn!("CLR"), None) if shifted.is_none() => {
                self.rlo.is_none().then_some(())?;
                self.rlo = Some(Operand::Const(Constant::Bool(false)));
            }
            (mn!("T") | mn!("="), Some(target)) => {
                if let Some(bits) = shifted {
                    memory_offset(target, bits)?;
                }
                let cell = frame.instance_cell(target, shifted.unwrap_or(0))?;
                if shifted.is_none()
                    && frame.near_scalar_above_step(target)
                    && !(mnemonic == mn!("T") && self.pointer_tail(&cell))
                {
                    return None;
                }
                if self.cells.contains_key(&cell) {
                    return None;
                }
                let value = match mnemonic {
                    mn!("T") => self.accu.take()?,
                    mn!("=") => self.rlo.take()?,
                    _ => return None,
                };
                self.cells.insert(cell, value);
                self.write_order.push(cell);
                if shifted.is_some() {
                    self.ar2 = Ar2State::RestoreRequired;
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// The copy-back after the call: an instance cell read, then stored into
    /// the actual. `None` likewise; the closing `CDB` ends it.
    pub(super) fn read(&mut self, instruction: &Instr, frame: &mut Frame<'_>) -> Option<()> {
        let (mnemonic, operand) = op(instruction)?;
        if self.ar2 == Ar2State::RestoreRequired {
            let (mn!("LAR2"), Some(cell)) = (mnemonic, operand) else {
                return None;
            };
            self.restore(frame, cell)?;
            return Some(());
        }
        let shifted = match self.ar2 {
            Ar2State::Base => None,
            Ar2State::Shifted(bits) => Some(bits),
            Ar2State::RestoreRequired => unreachable!(),
        };
        match (mnemonic, operand) {
            (mn!("OPN"), operand) if shifted.is_none() && frame.opens(operand) => {}
            (mn!("L") | mn!("A"), Some(source)) => {
                self.from.is_none().then_some(())?;
                if shifted.is_none() && frame.near_scalar_above_step(source) {
                    return None;
                }
                if let Some(bits) = shifted {
                    memory_offset(source, bits)?;
                }
                let cell = frame.instance_cell(source, shifted.unwrap_or(0))?;
                self.from = Some((cell, mnemonic == mn!("L")));
                if shifted.is_some() {
                    self.ar2 = Ar2State::RestoreRequired;
                }
            }
            // A copy-back into the open instance: a far destination run
            // moves the store by its total as well as the read.
            (mn!("T") | mn!("="), Some(target)) => {
                let target = shifted_ar2(target, shifted.unwrap_or(0))?;
                if shifted.is_none() && frame.near_scalar_above_step(&target) {
                    return None;
                }
                if frame.instance_cell(&target, 0).is_some() {
                    return None;
                }
                let actual = frame.actual(&target)?;
                if frame.writes_live_saved(&actual) {
                    return None;
                }
                let (from, from_accu) = self.from.take()?;
                if (mnemonic == mn!("T")) != from_accu
                    || operand_width(&target, frame.caller).is_some_and(|width| width != from.width)
                {
                    return None;
                }
                if self.cells.contains_key(&from) {
                    return None;
                }
                self.cells.insert(from, actual);
                self.read_order.push(from);
                if shifted.is_some() {
                    self.ar2 = Ar2State::RestoreRequired;
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// A value loaded or read that no store took.
    pub(super) fn pending(&self) -> bool {
        self.accu.is_some() || self.rlo.is_some() || self.from.is_some()
    }
}

/// The caller's declared IN_OUT composite formal whose 6-byte pointer starts
/// at `byte` of its instance.
fn caller_in_out_composite(caller: &Interface, byte: u16) -> Option<String> {
    let mut found = caller.instance().into_iter().filter(|slot| {
        slot.byte == byte
            && slot.bit.is_none()
            && slot.end.checked_sub(slot.byte) == Some(6)
            && slot.ty.is_composite()
            && caller.declarations().iter().any(|declaration| {
                declaration.name == slot.name
                    && declaration.section == Section::InOut
                    && declaration.ty.is_composite()
            })
    });
    let only = found.next()?;
    found.next().is_none().then_some(only.name)
}

/// The block a frame calls; `missing` is the interface read from the
/// caller's written CALL records when the project has no such block or its
/// interface changed after the caller was written (`written::record_wins`).
#[derive(Clone, Copy)]
pub(super) struct Callee<'a> {
    pub(super) kind: BlockKind,
    pub(super) number: u16,
    pub(super) missing: Option<&'a Interface>,
}

/// The arguments in the callee's declaration order: an input or in/out
/// from its write, an output or in/out from its copy-back (an in/out has
/// the same actual both ways). Unassigned formals are not written and do
/// not appear; a cell that is no formal of its width fails the frame.
pub(super) fn arguments(
    mut writes: BTreeMap<Cell, Operand>,
    reads: &BTreeMap<Cell, Operand>,
    copies: Vec<Copy>,
    orders: (&[Cell], &[Cell]),
    callee: Callee,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Vec<Argument>> {
    let Callee {
        kind,
        number,
        missing,
    } = callee;
    if writes.is_empty() && reads.is_empty() && copies.is_empty() {
        return Some(Vec::new());
    }
    // An SFB the project does not carry has the formals of the built-in
    // system-function table, as an SFC always does (`frames::fc`).
    let system;
    let callee = match missing.or_else(|| blocks.interface(kind, number)) {
        Some(callee) => callee,
        None if kind == BlockKind::Sfb => {
            system = Interface::system_signature(false, number, usize::MAX)
                .or_else(|| Interface::library_signature(number))?;
            &system
        }
        None => return None,
    };
    let formals = callee.call_formals();
    let check_order = |order: &[Cell]| -> Option<()> {
        let mut last = None;
        for cell in order {
            let Some(name) = callee.fb_formals.get(&cell.bits) else {
                continue;
            };
            let Some(index) = formals.iter().position(|formal| formal.name == *name) else {
                continue;
            };
            if last.is_some_and(|previous| index < previous) {
                return None;
            }
            last = Some(index);
        }
        Some(())
    };
    check_order(orders.0)?;
    check_order(orders.1)?;
    let mut actuals = pointer_or_any_inputs(&mut writes, callee, &formals, caller, blocks)?;
    let formal_at = |cell: &Cell| -> Option<&CallFormal> {
        let name = callee.fb_formals.get(&cell.bits)?;
        let formal = formals.iter().find(|formal| formal.name == *name)?;
        (scalar_width(formal.ty)? == cell.width).then_some(formal)
    };
    for (cell, value) in &writes {
        let formal = formal_at(cell)?;
        if !matches!(formal.section, Section::In | Section::InOut) {
            return None;
        }
        actuals.insert(&formal.name, typed(value.clone(), formal.ty));
    }
    for (cell, actual) in reads {
        let formal = formal_at(cell)?;
        match (formal.section, actuals.get(formal.name.as_str())) {
            (Section::Out, None) => {}
            (Section::InOut, Some(written)) if same_place(written, actual) => {}
            _ => return None,
        }
        actuals.insert(&formal.name, actual.clone());
    }
    for copy in copies {
        let formal = formals.iter().find(|formal| formal.name == copy.formal)?;
        if actuals.insert(&formal.name, copy.actual).is_some() {
            return None;
        }
    }
    let mut args = Vec::new();
    for formal in &formals {
        let Some(actual) = actuals.remove(formal.name.as_str()) else {
            continue;
        };
        let actual = resolve_actual(actual, formal, caller)?;
        args.push(Argument {
            formal: formal.name.clone(),
            actual,
        });
    }
    Some(args)
}

/// A CALL actual cannot remain a register-indirect address. An FB caller
/// reads its own instance through AR2; name that read like the caller's
/// declaration at the exact offset. A `BLOCK_DB` callee formal accepts only
/// a caller formal declared `BLOCK_DB` there (word accesses to a
/// `BLOCK_DB` member otherwise stay raw, see `fits_width`).
fn resolve_actual(mut actual: Operand, formal: &CallFormal, caller: &Interface) -> Option<Operand> {
    if formal.ty == DataType::BlockDb {
        if let Some(name) = caller_block_db_actual(&actual, caller) {
            actual = Operand::Symbol(name);
        }
    } else {
        crate::names::name_operand(&mut actual, caller);
    }
    (!has_register_indirect(&actual)).then_some(actual)
}

fn caller_block_db_actual(operand: &Operand, caller: &Interface) -> Option<String> {
    let Operand::RegisterIndirect {
        area: Some(Area::Di),
        width: Width::Word,
        register: AddressRegister::Ar2,
        byte,
        bit: 0,
    } = *operand
    else {
        return None;
    };
    super::caller_block_db_formal(caller, u32::from(byte) * 8)
}

fn has_register_indirect(operand: &Operand) -> bool {
    match operand {
        Operand::RegisterIndirect { .. } => true,
        Operand::Qualified { inner, .. }
        | Operand::InRegister { inner, .. }
        | Operand::PointerTo(inner) => has_register_indirect(inner),
        Operand::MemoryIndirect { via, .. } | Operand::Any { pointer: via, .. } => {
            has_register_indirect(via)
        }
        _ => false,
    }
}

/// An ANY or POINTER input, or a composite IN_OUT (STRUCT, UDT, ARRAY,
/// DATE_AND_TIME, STRING), is written as its cells, `T DIW` and `T DID` in
/// the order an FC caller stages them (oracle cat_call_fbany, FB 140); they
/// are taken out of the writes and read like that staging. A composite
/// IN_OUT is a 6-byte POINTER in the instance, the DB number word and the
/// area pointer, read like an FC's staged composite (oracle cat_call_io2,
/// FB 1110 called by FC 1130 with DB members, FC 1131 with temporaries, FB
/// 1142 with a multi-instance). A formal written in part fails the frame.
fn pointer_or_any_inputs<'f>(
    writes: &mut BTreeMap<Cell, Operand>,
    callee: &Interface,
    formals: &'f [CallFormal],
    caller: &Interface,
    blocks: &Blocks,
) -> Option<BTreeMap<&'f str, Operand>> {
    let mut actuals = BTreeMap::new();
    for (&start, name) in &callee.fb_formals {
        let Some(formal) = formals.iter().find(|formal| formal.name == *name) else {
            continue;
        };
        if formal.ty == DataType::Any
            && formal.section != Section::Out
            && let Some(actual) = copied_any(writes, start, caller)
        {
            actuals.insert(formal.name.as_str(), actual);
            continue;
        }
        let layout = pointer_or_any_cells(formal);
        let taken: Vec<_> = layout
            .iter()
            .map(|&(offset, width)| {
                let bits = start.checked_add(offset * 8)?;
                writes.remove(&Cell { bits, width })
            })
            .collect();
        match taken.iter().flatten().count() {
            0 => continue,
            n if n < layout.len() || formal.section == Section::Out => return None,
            _ => {}
        }
        let cell = |offset| {
            let at = layout.iter().position(|&(cell, _)| cell == offset)?;
            taken[at].as_ref()
        };
        let tree = callee.formal_type_tree(formal);
        let actual = match (formal.section, formal.ty) {
            (Section::InOut, ty) if ty.is_composite() => composite_pointer(
                formal,
                tree.as_ref(),
                callee.system_table,
                cell,
                caller,
                blocks,
            ),
            (_, ty) => pointer_or_any(ty, cell, caller, blocks),
        };
        actuals.insert(formal.name.as_str(), actual?);
    }
    Some(actuals)
}

/// An ANY actual that is the caller's own ANY temporary is copied whole,
/// two double words and a word from consecutive locals (oracle cat_call_p4
/// FC 792, SFB 13 `RD_1 := #a`: `L LD 0, T DID 12, L LD 4, T DID 16,
/// L LW 8, T DIW 20`). The cells are taken out of the writes.
fn copied_any(
    writes: &mut BTreeMap<Cell, Operand>,
    start: u16,
    caller: &Interface,
) -> Option<Operand> {
    let cell = |offset: u16, width| {
        Some(Cell {
            bits: start.checked_add(offset * 8)?,
            width,
        })
    };
    let cells = [
        cell(0, Width::Dword)?,
        cell(4, Width::Dword)?,
        cell(8, Width::Word)?,
    ];
    let [
        Some(&Operand::Local {
            width: Width::Dword,
            offset,
            ..
        }),
        Some(&Operand::Local {
            width: Width::Dword,
            offset: second,
            ..
        }),
        Some(&Operand::Local {
            width: Width::Word,
            offset: third,
            ..
        }),
    ] = cells.map(|cell| writes.get(&cell))
    else {
        return None;
    };
    let temp = caller
        .temp_at(offset, 0)
        .filter(|temp| temp.ty == DataType::Any && temp.size == 10)?;
    if (second, third) != (offset.checked_add(4)?, offset.checked_add(8)?) {
        return None;
    }
    for cell in &cells {
        writes.remove(cell);
    }
    Some(Operand::Symbol(temp.name.to_owned()))
}

/// The cells of an ANY or POINTER formal by their byte offset in it: ANY
/// the head, count and DB number, then the area pointer; POINTER, and a
/// composite IN_OUT, the DB number and the area pointer.
fn pointer_or_any_cells(formal: &CallFormal) -> &'static [(u16, Width)] {
    match (formal.section, formal.ty) {
        (Section::InOut, ty) if ty.is_composite() => &[(0, Width::Word), (2, Width::Dword)],
        (_, DataType::Any) => &[
            (0, Width::Word),
            (2, Width::Word),
            (4, Width::Word),
            (6, Width::Dword),
        ],
        (_, DataType::Pointer) => &[(0, Width::Word), (2, Width::Dword)],
        _ => &[],
    }
}
