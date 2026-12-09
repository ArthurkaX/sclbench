//! The writes into the callee's instance before an FB call and the
//! copy-back after it, and the arguments they make in the callee's
//! declaration order.
use std::collections::BTreeMap;

use super::{Cell, Frame, copy::Copy, local_cell, op, same_place};
use crate::{
    blocks::Blocks,
    frames::actuals::{composite_pointer, pointer_or_any, scalar_width, typed},
    instr::*,
    interface::{CallFormal, DataType, Interface, Section},
};

/// The values moved between the caller's actuals and the instance cells:
/// accumulator 1 and the RLO as the frame runs, and per cell its actual.
#[derive(Default)]
pub(super) struct Transfers {
    accu: Option<Operand>,
    rlo: Option<Operand>,
    from: Option<Cell>,
    ar2: Option<u32>,
    pub(super) cells: BTreeMap<Cell, Operand>,
}

impl Transfers {
    /// The writes before the call: an actual loaded, then stored into the
    /// instance. `None` for an instruction they do not contain; the
    /// `LAR2 P#DBX 0.0` before the call ends them that way.
    pub(super) fn write(&mut self, instruction: &Instr, frame: &mut Frame) -> Option<()> {
        let (mnemonic, operand) = op(instruction)?;
        match (mnemonic, operand) {
            (mn!("OPN"), operand) if frame.opens(operand) => {}
            (mn!("LAR2"), Some(cell)) if local_cell(cell) => self.ar2 = Some(0),
            (
                mn!("+AR2"),
                Some(Operand::Pointer {
                    area: None,
                    byte,
                    bit,
                }),
            ) => {
                let bits = byte.checked_mul(8)?.checked_add(u32::from(*bit))?;
                self.ar2 = Some(self.ar2.unwrap_or(0).checked_add(bits)?);
            }
            (mn!("TAR2"), None) => {
                let bits = self.ar2?;
                self.accu = Some(Operand::Pointer {
                    area: Some(Area::Di),
                    byte: bits / 8,
                    bit: (bits % 8) as u8,
                });
            }
            (mn!("L"), Some(source)) => self.accu = Some(frame.actual(source)?),
            (mn!("A"), Some(source)) => self.rlo = Some(frame.actual(source)?),
            (mn!("SET"), None) => self.rlo = Some(Operand::Const(Constant::Bool(true))),
            (mn!("CLR"), None) => self.rlo = Some(Operand::Const(Constant::Bool(false))),
            (mn!("T"), Some(target)) => {
                let cell = frame.instance_cell(target)?;
                self.cells.insert(cell, self.accu.take()?);
            }
            (mn!("="), Some(target)) => {
                let cell = frame.instance_cell(target)?;
                self.cells.insert(cell, self.rlo.take()?);
            }
            _ => return None,
        }
        Some(())
    }

    /// The copy-back after the call: an instance cell read, then stored into
    /// the actual. `None` likewise; the closing `CDB` ends it.
    pub(super) fn read(&mut self, instruction: &Instr, frame: &mut Frame) -> Option<()> {
        let (mnemonic, operand) = op(instruction)?;
        match (mnemonic, operand) {
            (mn!("OPN"), operand) if frame.opens(operand) => {}
            (mn!("L") | mn!("A"), Some(source)) => self.from = Some(frame.instance_cell(source)?),
            // A copy-back into the open instance has no run.
            (mn!("T") | mn!("="), Some(target)) if frame.instance_cell(target).is_none() => {
                let actual = frame.actual(target)?;
                self.cells.insert(self.from.take()?, actual);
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
    Some(
        formals
            .iter()
            .filter_map(|formal| {
                let actual = actuals.remove(formal.name.as_str())?;
                Some(Argument {
                    formal: formal.name.clone(),
                    actual,
                })
            })
            .collect(),
    )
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
        let actual = match (formal.section, formal.ty) {
            (Section::InOut, ty) if ty.is_composite() => {
                composite_pointer(formal, cell, caller, blocks)
            }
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
