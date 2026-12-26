//! The actuals of a `UC FC n` that is followed by its parameter list
//! (`P#L 46.0, P#L 8.0, ..`), read the way an engineer reads them: the SCL
//! compiler stages an input in the caller's locals right before the call
//! (`L MW 4; T LW 46`, `A I 1.0; = L 44.2`) and copies an output out right
//! after it (`L LW 8; T MW 6`). The pointer in the list names the cell; the
//! staging names the source or the destination. A cell that is a declared
//! temporary is the actual itself. Where the staging is not found nothing
//! is guessed: the actual is the cell's own address (`LD 42`, `P#L 32.0`).

use sclbench_mc7::{
    Area, BlockKind, CallFormal, DataType, Instr, InstrKind, Interface, Jump, Mnemonic, Operand,
    ParamDescriptor, Section, Width,
};
use std::collections::BTreeMap;

/// A comment for the line of one descriptor: its index in the list.
pub(in crate::project) type Notes = Vec<(usize, String)>;

/// The callee's formals of an FC or SFC, if the project has the block.
pub(in crate::project) trait Formals {
    fn formals(&self, kind: BlockKind, number: u16) -> Option<Vec<CallFormal>>;
}

/// An actual read from the staging: its text, the instruction that holds
/// the operand (a load or a copy, where a DB member's comment can come
/// from) and whether it is shown as an output (`=>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct Actual {
    pub text: String,
    pub at: Option<usize>,
    out: bool,
}

/// The actuals of the `UC` at index `at` for the descriptors of `list`
/// against `formals`: the cell's address where the staging is not found, `None` for an
/// entry that does not point into the caller's locals.
pub(in crate::project) fn actuals_at(
    decoded: &[Instr],
    starts: &[usize],
    at: usize,
    caller: &Interface,
    list: &[ParamDescriptor],
    formals: &[CallFormal],
) -> Vec<Option<Actual>> {
    let temps = caller.locals().unwrap_or_default();
    let flow = Flow { decoded, starts };
    let site = Site {
        flow: &flow,
        at,
        temps: &temps,
    };
    list.iter()
        .zip(formals)
        .map(|(descriptor, formal)| site.actual(descriptor, formal))
        .collect()
}

/// The comments of every instruction of `decoded` (one list per
/// instruction, empty for all but a `UC`/`CC` with a parameter list);
/// `starts` are the network starts, where the staging cannot reach back.
pub(in crate::project) fn staged_actuals(
    decoded: &[Instr],
    starts: &[usize],
    caller: &Interface,
    callees: &dyn Formals,
) -> Vec<Notes> {
    let mut memo: BTreeMap<(String, u16), Option<Vec<CallFormal>>> = BTreeMap::new();
    decoded
        .iter()
        .enumerate()
        .map(|(at, instr)| {
            let InstrKind::BlockCall {
                block: Operand::Block { kind, number },
                parameters: Some(list),
                ..
            } = &instr.kind
            else {
                return Notes::new();
            };
            let formals = memo
                .entry((kind.to_string(), *number))
                .or_insert_with(|| callees.formals(*kind, *number));
            let Some(formals) = formals.as_deref().filter(|f| f.len() == list.len()) else {
                return Notes::new();
            };
            let actuals = actuals_at(decoded, starts, at, caller, list, formals);
            actuals
                .into_iter()
                .zip(formals)
                .enumerate()
                .filter_map(|(index, (actual, formal))| {
                    let actual = actual?;
                    let arrow = if actual.out { "=>" } else { ":=" };
                    Some((index, format!("{} {arrow} {}", formal.name, actual.text)))
                })
                .collect()
        })
        .collect()
}

/// The instructions around the calls, with where a straight run ends.
pub(in crate::project) struct Flow<'a> {
    pub decoded: &'a [Instr],
    pub starts: &'a [usize],
}

impl Flow<'_> {
    /// Whether another path may enter at `at`: a label or a network start.
    pub fn entered(&self, at: usize) -> bool {
        let instr = &self.decoded[at];
        instr.label.is_some() || self.starts.contains(&instr.offset)
    }

    /// Whether `at` leaves the straight run: a jump, a call, or bytes not
    /// read, which may write any cell.
    pub fn breaks(&self, at: usize) -> bool {
        match &self.decoded[at].kind {
            InstrKind::Op {
                operand: Some(Operand::Jump(Jump::Label(_) | Jump::Relative { .. })),
                ..
            }
            | InstrKind::Call(_)
            | InstrKind::BlockCall { .. }
            | InstrKind::Unknown => true,
            InstrKind::Op { .. } => false,
        }
    }

    /// Whether what runs before `at` ends a logic string, so that an `A`
    /// there is the first of its own: `=`, `S`, `R`, `SET`, `CLR`, a block
    /// call (it clears the first-check bit; the SCL compiler starts the next
    /// condition right after one, as the export of a plant shows) or the
    /// start of the run. `L`, `T` and `OPN` leave
    /// the result of the string alone, so the scan looks through them.
    pub fn string_starts_at(&self, at: usize) -> bool {
        for j in (0..at).rev() {
            match &self.decoded[j].kind {
                InstrKind::BlockCall { .. } | InstrKind::Call(_) => return true,
                InstrKind::Op { mnemonic, .. } => match mnemonic {
                    Mnemonic::Opn | Mnemonic::L | Mnemonic::T if self.entered(j) => return true,
                    Mnemonic::Opn | Mnemonic::L | Mnemonic::T => {}
                    m => {
                        return matches!(
                            m,
                            Mnemonic::Assign
                                | Mnemonic::S
                                | Mnemonic::R
                                | Mnemonic::Set
                                | Mnemonic::Clr
                        );
                    }
                },
                InstrKind::Unknown => return false,
            }
        }
        true
    }

    pub fn op(&self, at: usize) -> Option<(Mnemonic, Option<&Operand>)> {
        match &self.decoded.get(at)?.kind {
            InstrKind::Op { mnemonic, operand } => Some((*mnemonic, operand.as_ref())),
            _ => None,
        }
    }
}

/// One `UC` with its list.
struct Site<'a> {
    flow: &'a Flow<'a>,
    at: usize,
    temps: &'a [sclbench_mc7::LocalSlot],
}

/// A cell of the caller's locals a descriptor points at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Cell {
    byte: u16,
    /// A BOOL's bit; `None` for a cell of a byte or more.
    bit: Option<u8>,
}

impl Site<'_> {
    /// The source of an input, the destination of an output, both for an
    /// in/out; the cell's address when the staging is not found. `None` for an entry that
    /// points outside the caller's locals.
    fn actual(&self, descriptor: &ParamDescriptor, formal: &CallFormal) -> Option<Actual> {
        let ParamDescriptor::Pointer {
            area: sclbench_mc7::ParamArea::V | sclbench_mc7::ParamArea::L,
            bit_address,
        } = *descriptor
        else {
            return None;
        };
        let cell = Cell {
            byte: u16::try_from(bit_address / 8).ok()?,
            bit: (formal.ty == DataType::Bool).then_some((bit_address % 8) as u8),
        };
        let found = |text: String, at, out| Some(Actual { text, at, out });
        // RET_VAL is written by the callee as an output is
        let output = matches!(formal.section, Section::Out | Section::Return);
        if let Some(temp) = self.temp(cell) {
            return found(temp, None, output);
        }
        let into = matches!(formal.section, Section::In | Section::InOut)
            .then(|| self.source(cell))
            .flatten();
        let out = matches!(
            formal.section,
            Section::Out | Section::InOut | Section::Return
        )
        .then(|| self.destination(cell))
        .flatten();
        match (into, out) {
            (Some((src, at)), Some((dst, _))) => found(format!("{src} => {dst}"), Some(at), false),
            (Some((src, at)), None) => found(src, Some(at), false),
            (None, Some((dst, at))) => found(dst, Some(at), true),
            (None, None) => match self.copied_temp(cell, formal.ty) {
                Some(temp) => found(temp, None, output),
                None => found(local_address(cell, formal.ty), None, output),
            },
        }
    }

    /// The declared ANY or POINTER temporary the block copied whole into
    /// the pointer's cells right before the call (`L LD 0; T LD 32; L LD
    /// 4; T LD 36; L LW 8; T LW 40` for an ANY: synthetic holdout D, FC245
    /// calling SFC 20 with a temporary ANY), each part by a load from the
    /// same place in it.
    fn copied_temp(&self, cell: Cell, ty: DataType) -> Option<String> {
        let parts: &[(u16, Width)] = match ty {
            DataType::Any => &[(0, Width::Dword), (4, Width::Dword), (8, Width::Word)],
            DataType::Pointer => &[(0, Width::Word), (2, Width::Dword)],
            _ => return None,
        };
        let mut from = None;
        for &(part, width) in parts {
            let source = self.local_copy(cell.byte.checked_add(part)?, width)?;
            let start = source.checked_sub(part)?;
            if from.is_some_and(|f| f != start) {
                return None;
            }
            from = Some(start);
        }
        let start = from?;
        self.temps
            .iter()
            .find(|t| t.byte == start && t.bit.is_none() && t.ty == ty)
            .map(|t| format!("#{}", t.name))
    }

    /// The local byte the last write of `byte` before the call loaded it
    /// from, when that write is `L` of a local of the same width right
    /// before a `T` of it.
    fn local_copy(&self, byte: u16, width: Width) -> Option<u16> {
        let flow = self.flow;
        let target = Cell { byte, bit: None };
        let mut next = self.at;
        while next > 0 && !flow.entered(next) {
            let at = next - 1;
            if flow.breaks(at) {
                return None;
            }
            if let Some((mnemonic, Some(operand))) = flow.op(at)
                && let Some(written) = local_cell(operand).filter(|w| overlaps(*w, target))
            {
                let load = at.checked_sub(1)?;
                return match (mnemonic, written == target, flow.op(load)?) {
                    (Mnemonic::T, true, (Mnemonic::L, Some(loaded)))
                        if operand_width(operand) == Some(width)
                            && operand_width(loaded) == Some(width)
                            && !flow.entered(at) =>
                    {
                        local_cell(loaded).map(|c| c.byte)
                    }
                    _ => None,
                };
            }
            next = at;
        }
        None
    }

    /// The declared temporary that starts at `cell`.
    fn temp(&self, cell: Cell) -> Option<String> {
        self.temps
            .iter()
            .find(|t| t.byte == cell.byte && t.bit.unwrap_or(0) == cell.bit.unwrap_or(0))
            .map(|t| format!("#{}", t.name))
    }

    /// What the block wrote into `cell` last before the call.
    fn source(&self, cell: Cell) -> Option<(String, usize)> {
        let flow = self.flow;
        let mut next = self.at;
        while next > 0 && !flow.entered(next) {
            let at = next - 1;
            if flow.breaks(at) {
                return None;
            }
            if let Some((mnemonic, Some(operand))) = flow.op(at)
                && let Some(written) = local_cell(operand).filter(|w| overlaps(*w, cell))
            {
                return match (mnemonic, written == cell) {
                    (Mnemonic::T, true) => self.loaded_before(at),
                    (Mnemonic::Assign, true) => self.logic_before(at),
                    _ => None,
                };
            }
            next = at;
        }
        None
    }

    /// `L x` right before the `T` at `at`.
    fn loaded_before(&self, at: usize) -> Option<(String, usize)> {
        let load = at.checked_sub(1)?;
        match self.flow.op(load)? {
            (Mnemonic::L, Some(operand)) if local_cell(operand).is_none() => {
                Some((operand.to_string(), load))
            }
            _ => None,
        }
    }

    /// The single condition (or `TRUE`/`FALSE`) the `=` at `at` assigns: a
    /// string of one `A`/`AN`, perhaps `NOT`, that starts a fresh logic
    /// string, so that no `A` before it is part of the result.
    fn logic_before(&self, at: usize) -> Option<(String, usize)> {
        let flow = self.flow;
        let mut j = at.checked_sub(1)?;
        let mut inverted = false;
        if let (Mnemonic::Save, _) = flow.op(j)? {
            j = j.checked_sub(1)?;
        }
        if let (Mnemonic::Not, _) = flow.op(j)? {
            inverted = true;
            j = j.checked_sub(1)?;
        }
        let (mnemonic, operand) = flow.op(j)?;
        let text = match (mnemonic, operand) {
            (Mnemonic::Set, None) => "TRUE".to_owned(),
            (Mnemonic::Clr, None) => "FALSE".to_owned(),
            (Mnemonic::A | Mnemonic::An, Some(operand)) => {
                let negated = mnemonic == Mnemonic::An;
                inverted ^= negated;
                if flow.entered(j) || self.starts_string(j) {
                    operand.to_string()
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let shown = match (inverted, text.as_str()) {
            (true, "TRUE") => "FALSE".to_owned(),
            (true, "FALSE") => "TRUE".to_owned(),
            (true, _) => format!("NOT {text}"),
            (false, _) => text,
        };
        Some((shown, j))
    }

    /// Whether the instruction before `at` ends a logic string, so that
    /// the `A` at `at` is the first of its own.
    fn starts_string(&self, at: usize) -> bool {
        self.flow.string_starts_at(at)
    }

    /// Where the block copies `cell` right after the call.
    fn destination(&self, cell: Cell) -> Option<(String, usize)> {
        let flow = self.flow;
        let mut at = self.at + 1;
        while at < flow.decoded.len() && !flow.entered(at) && !flow.breaks(at) {
            if let Some((mnemonic, Some(operand))) = flow.op(at)
                && let Some(read) = local_cell(operand).filter(|r| overlaps(*r, cell))
            {
                let reads = matches!(
                    mnemonic,
                    Mnemonic::L | Mnemonic::A | Mnemonic::An | Mnemonic::O | Mnemonic::On
                );
                return match (reads && read == cell, flow.op(at + 1)) {
                    (true, Some((Mnemonic::T | Mnemonic::Assign, Some(to))))
                        if !flow.entered(at + 1) && local_cell(to).is_none() =>
                    {
                        Some((to.to_string(), at + 1))
                    }
                    _ => None,
                };
            }
            at += 1;
        }
        None
    }
}

/// The local cell an operand addresses, when it is one (a declared
/// temporary is named by then, no cell).
fn local_cell(operand: &Operand) -> Option<Cell> {
    match *operand {
        Operand::Local { offset, width }
        | Operand::Cell {
            area: Area::L,
            offset,
            width,
        } => Some(Cell {
            byte: offset,
            bit: (width == Width::Bit).then_some(0),
        }),
        Operand::Bit {
            area: Area::L,
            byte,
            bit,
        } => Some(Cell {
            byte,
            bit: Some(bit),
        }),
        _ => None,
    }
}

/// The width of a local cell operand.
fn operand_width(operand: &Operand) -> Option<Width> {
    match *operand {
        Operand::Local { width, .. } | Operand::Cell { width, .. } => Some(width),
        _ => None,
    }
}

/// The cell itself as STEP 7 writes an address of the caller's locals,
/// where no staging names the actual: `L 44.2` for a BOOL, `LW 46` for a
/// value one load covers, the pointer `P#L 32.0` for the rest (a STRUCT,
/// an ANY), so that the list never reads `?` where its bytes say where.
fn local_address(cell: Cell, ty: DataType) -> String {
    match (cell.bit, ty.load_width()) {
        (Some(bit), _) => Operand::Bit {
            area: Area::L,
            byte: cell.byte,
            bit,
        }
        .to_string(),
        (None, Some(width)) => Operand::Cell {
            area: Area::L,
            offset: cell.byte,
            width,
        }
        .to_string(),
        (None, None) => format!("P#L {}.0", cell.byte),
    }
}

/// Whether two cells share a byte or a bit: a write of another width at
/// the same place is not the staging read here.
fn overlaps(a: Cell, b: Cell) -> bool {
    a.byte == b.byte && (a.bit.is_none() || b.bit.is_none() || a.bit == b.bit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{Constant, ParamArea};

    struct Callee(Vec<CallFormal>);

    impl Formals for Callee {
        fn formals(&self, _: BlockKind, _: u16) -> Option<Vec<CallFormal>> {
            Some(self.0.clone())
        }
    }

    fn formal(name: &str, section: Section, ty: DataType) -> CallFormal {
        CallFormal {
            name: name.into(),
            section,
            ty,
            shape: None,
        }
    }

    pub fn op(mnemonic: Mnemonic, operand: Option<Operand>) -> InstrKind {
        InstrKind::Op { mnemonic, operand }
    }

    fn cell(area: Area, width: Width, offset: u16) -> Option<Operand> {
        Some(Operand::Cell {
            area,
            width,
            offset,
        })
    }

    fn bit(area: Area, byte: u16, bit: u8) -> Option<Operand> {
        Some(Operand::Bit { area, byte, bit })
    }

    fn call(entries: &[(u32, u32)]) -> InstrKind {
        InstrKind::BlockCall {
            conditional: false,
            block: Operand::Block {
                kind: BlockKind::Fc,
                number: 7,
            },
            parameters: Some(
                entries
                    .iter()
                    .map(|&(byte, bit)| ParamDescriptor::Pointer {
                        area: ParamArea::V,
                        bit_address: byte * 8 + bit,
                    })
                    .collect(),
            ),
        }
    }

    /// The notes of the one call in `kinds`, one instruction per 2 bytes.
    fn notes_of(kinds: Vec<InstrKind>, formals: Vec<CallFormal>) -> Vec<String> {
        let decoded = kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| Instr {
                offset: i * 2,
                bytes: Vec::new(),
                label: None,
                kind,
            })
            .collect::<Vec<_>>();
        let notes = staged_actuals(&decoded, &[0], &Interface::default(), &Callee(formals));
        notes.into_iter().flatten().map(|(_, text)| text).collect()
    }

    #[test]
    fn an_input_is_the_value_staged_before_the_call_an_output_the_copy_after_it() {
        let word = Some(Operand::Const(Constant::Word(0)));
        let kinds = vec![
            op(Mnemonic::L, cell(Area::M, Width::Word, 4)),
            op(Mnemonic::T, cell(Area::L, Width::Word, 46)),
            op(Mnemonic::A, bit(Area::I, 0, 1)),
            op(Mnemonic::Assign, bit(Area::L, 44, 2)),
            op(Mnemonic::L, word),
            op(Mnemonic::T, cell(Area::L, Width::Word, 48)),
            call(&[(46, 0), (44, 2), (48, 0), (8, 0), (10, 0)]),
            op(Mnemonic::L, cell(Area::L, Width::Word, 8)),
            op(Mnemonic::T, cell(Area::M, Width::Word, 6)),
            op(Mnemonic::L, cell(Area::L, Width::Word, 10)),
            op(Mnemonic::L, cell(Area::M, Width::Word, 8)),
        ];
        let formals = vec![
            formal("a", Section::In, DataType::Int),
            formal("b", Section::In, DataType::Bool),
            formal("c", Section::In, DataType::Word),
            formal("r", Section::Out, DataType::Int),
            formal("s", Section::Out, DataType::Int),
        ];
        assert_eq!(
            notes_of(kinds, formals),
            [
                "a := MW 4",
                "b := I 0.1",
                "c := W#16#0",
                "r => MW 6",
                // read by a comparison, not copied: no destination, the cell
                "s => LW 10"
            ]
        );
    }

    #[test]
    fn a_staging_that_is_not_a_plain_copy_shows_the_cell() {
        // `A I 0.1; A I 0.2; = L 44.2` is a conjunction, not `I 0.1`; a jump
        // between the staging and the call may skip it; `L MW 4; ITD; T LD 8`
        // converts.
        let and = vec![
            op(Mnemonic::Assign, bit(Area::M, 0, 0)),
            op(Mnemonic::A, bit(Area::I, 0, 1)),
            op(Mnemonic::A, bit(Area::I, 0, 2)),
            op(Mnemonic::Assign, bit(Area::L, 44, 2)),
            call(&[(44, 2)]),
        ];
        let b = formal("b", Section::In, DataType::Bool);
        assert_eq!(notes_of(and, vec![b.clone()]), ["b := L 44.2"]);
        let jumped = vec![
            op(Mnemonic::L, cell(Area::M, Width::Word, 4)),
            op(Mnemonic::T, cell(Area::L, Width::Word, 46)),
            op(
                Mnemonic::Jc,
                Some(Operand::Jump(Jump::Label("M001".into()))),
            ),
            call(&[(46, 0)]),
        ];
        let a = formal("a", Section::In, DataType::Int);
        assert_eq!(notes_of(jumped, vec![a.clone()]), ["a := LW 46"]);
        let converted = vec![
            op(Mnemonic::L, cell(Area::M, Width::Word, 4)),
            op(Mnemonic::Itd, None),
            op(Mnemonic::T, cell(Area::L, Width::Dword, 46)),
            call(&[(46, 0)]),
        ];
        assert_eq!(notes_of(converted, vec![a]), ["a := LW 46"]);
    }

    /// An ANY or POINTER whose cells are a whole copy of a temporary of
    /// that type is that temporary (the SCL compiler passes a temporary
    /// ANY so); a copy of a part, from two places or of another width is
    /// the cell's pointer. Cells no staging names: their address.
    #[test]
    fn an_actual_without_a_staging_is_a_copied_temporary_or_the_cell() {
        let moved = |from: u16, to: u16, width: Width| {
            [
                op(Mnemonic::L, cell(Area::L, width, from)),
                op(Mnemonic::T, cell(Area::L, width, to)),
            ]
        };
        let any = |parts: [(u16, u16, Width); 3]| -> Vec<InstrKind> {
            parts
                .into_iter()
                .flat_map(|(f, t, w)| moved(f, t, w))
                .collect()
        };
        let whole = any([
            (0, 32, Width::Dword),
            (4, 36, Width::Dword),
            (8, 40, Width::Word),
        ]);
        let rows: [(Vec<InstrKind>, DataType, Section, u32, &str); 8] = [
            (whole.clone(), DataType::Any, Section::In, 32 * 8, "#T_ANY"),
            (
                any([
                    (0, 32, Width::Dword),
                    (4, 36, Width::Dword),
                    (18, 40, Width::Word),
                ]),
                DataType::Any,
                Section::In,
                32 * 8,
                "P#L 32.0",
            ),
            (
                any([
                    (0, 32, Width::Dword),
                    (4, 36, Width::Dword),
                    (8, 40, Width::Dword),
                ]),
                DataType::Any,
                Section::In,
                32 * 8,
                "P#L 32.0",
            ),
            (
                whole.clone(),
                DataType::Struct,
                Section::InOut,
                32 * 8,
                "P#L 32.0",
            ),
            (
                [moved(12, 46, Width::Word), moved(14, 48, Width::Dword)].concat(),
                DataType::Pointer,
                Section::In,
                46 * 8,
                "#T_PTR",
            ),
            (
                whole.clone(),
                DataType::DInt,
                Section::Return,
                42 * 8,
                "LD 42",
            ),
            (whole.clone(), DataType::Int, Section::Out, 26 * 8, "#T_INT"),
            (whole, DataType::Bool, Section::Out, 50 * 8 + 3, "L 50.3"),
        ];
        let slot = |name: &str, ty, byte, end| sclbench_mc7::LocalSlot {
            name: name.into(),
            ty,
            byte,
            bit: None,
            end,
        };
        let temps = [
            slot("T_ANY", DataType::Any, 0, 10),
            slot("T_PTR", DataType::Pointer, 12, 18),
            slot("T_ANY2", DataType::Any, 18, 28),
            slot("T_INT", DataType::Int, 26, 28),
        ];
        for (mut kinds, ty, section, bit_address, expected) in rows {
            kinds.push(call(&[]));
            let decoded = kinds
                .into_iter()
                .enumerate()
                .map(|(i, kind)| Instr {
                    offset: i * 2,
                    bytes: Vec::new(),
                    label: None,
                    kind,
                })
                .collect::<Vec<_>>();
            let flow = Flow {
                decoded: &decoded,
                starts: &[0],
            };
            let site = Site {
                flow: &flow,
                at: decoded.len() - 1,
                temps: &temps,
            };
            let descriptor = ParamDescriptor::Pointer {
                area: ParamArea::V,
                bit_address,
            };
            let formal = formal("p", section, ty);
            let got = site.actual(&descriptor, &formal).map(|a| a.text);
            assert_eq!(got.as_deref(), Some(expected), "{ty:?} at {bit_address}");
        }
    }

    #[test]
    fn a_bit_staged_by_set_or_a_negated_condition_reads_as_such() {
        let kinds = vec![
            op(Mnemonic::Assign, bit(Area::M, 0, 0)),
            op(Mnemonic::An, bit(Area::I, 0, 1)),
            op(Mnemonic::Assign, bit(Area::L, 44, 2)),
            op(Mnemonic::Set, None),
            op(Mnemonic::Save, None),
            op(Mnemonic::Assign, bit(Area::L, 44, 3)),
            call(&[(44, 2), (44, 3)]),
        ];
        let b = formal("b", Section::In, DataType::Bool);
        assert_eq!(
            notes_of(kinds, vec![b.clone(), b]),
            ["b := NOT I 0.1", "b := TRUE"]
        );
    }

    #[test]
    fn a_condition_right_after_another_call_starts_its_own_string() {
        // UC FC 7 (); A DBX 0.5; = L 40.3; UC FC 7 (P#L 40.3): the first
        // call ends the string before, as an `=` does
        let first = InstrKind::BlockCall {
            conditional: false,
            block: Operand::Block {
                kind: BlockKind::Fc,
                number: 8,
            },
            parameters: None,
        };
        let staged = |before: Vec<InstrKind>| {
            let mut kinds = before;
            kinds.extend([
                op(
                    Mnemonic::A,
                    Some(Operand::Bit {
                        area: Area::Db,
                        byte: 0,
                        bit: 5,
                    }),
                ),
                op(Mnemonic::Assign, bit(Area::L, 40, 3)),
                call(&[(40, 3)]),
            ]);
            notes_of(kinds, vec![formal("e", Section::In, DataType::Bool)])
        };
        assert_eq!(staged(vec![first]), ["e := DBX 0.5"]);
        // a transfer between leaves the string running: `A M 0.0` is part of
        // the result, so nothing is claimed
        let running = vec![
            op(Mnemonic::A, bit(Area::M, 0, 0)),
            op(Mnemonic::L, cell(Area::M, Width::Word, 4)),
            op(Mnemonic::T, cell(Area::M, Width::Word, 6)),
        ];
        assert_eq!(staged(running), ["e := L 40.3"]);
    }

    #[test]
    fn the_actual_keeps_the_instruction_that_holds_its_operand() {
        // OPN DB 53; A DBX 6.0; = L 6.2; L DBW 8; T LW 10; UC; L LW 12; T MW 4
        let decoded = [
            op(Mnemonic::Opn, None),
            op(
                Mnemonic::A,
                Some(Operand::Bit {
                    area: Area::Db,
                    byte: 6,
                    bit: 0,
                }),
            ),
            op(Mnemonic::Assign, bit(Area::L, 6, 2)),
            op(Mnemonic::L, cell(Area::Db, Width::Word, 8)),
            op(Mnemonic::T, cell(Area::L, Width::Word, 10)),
            call(&[(6, 2), (10, 0), (12, 0)]),
            op(Mnemonic::L, cell(Area::L, Width::Word, 12)),
            op(Mnemonic::T, cell(Area::M, Width::Word, 4)),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Instr {
            offset: i * 2,
            bytes: Vec::new(),
            label: None,
            kind,
        })
        .collect::<Vec<_>>();
        let InstrKind::BlockCall {
            parameters: Some(list),
            ..
        } = &decoded[5].kind
        else {
            unreachable!("built above as a call")
        };
        let formals = [
            formal("b", Section::In, DataType::Bool),
            formal("w", Section::In, DataType::Int),
            formal("r", Section::Out, DataType::Int),
        ];
        let got = actuals_at(&decoded, &[0], 5, &Interface::default(), list, &formals)
            .into_iter()
            .map(|a| a.map(|a| (a.text, a.at)))
            .collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                Some(("DBX 6.0".to_owned(), Some(1))),
                Some(("DBW 8".to_owned(), Some(3))),
                Some(("MW 4".to_owned(), Some(7))),
            ]
        );
    }
}
