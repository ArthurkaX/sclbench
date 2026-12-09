//! STL call frames of an FC or SFC, folded over the typed instructions
//! (catalog/calls.md 1, oracle runs cat_call*):
//!
//! ```text
//! BLD 1|7, = L R.0, [TAR2 LD n], staging, UC FC|SFC + parameter list,
//! [LAR2 LD n], copy-back, BLD 2|8
//! ```
//!
//! Staging and copy-back are evaluated by two small machines; each parameter
//! descriptor then becomes the actual its formal sees. A frame the machines
//! do not understand stays as its instructions: a CALL with a wrong actual
//! that looks right is worse than the plain STL.
use std::collections::BTreeMap;

use crate::{
    blocks::Blocks,
    frames::written::WrittenFormals,
    frames::{
        Landings,
        actuals::{composite_pointer, numbered_actual, pointer_or_any, scalar_width, typed},
        bld,
    },
    instr::*,
    interface::{CallFormal, DataType, Interface, Section},
    sysif::library_formals,
};

pub(crate) fn fold_fc_frames(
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
        let folded = FrameKind::opened_by(first)
            .and_then(|kind| fold(rest, kind, caller, blocks, written))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Fc,
    Sfc,
}

impl FrameKind {
    fn opened_by(instruction: &Instr) -> Option<Self> {
        match bld(instruction)? {
            1 => Some(FrameKind::Fc),
            7 => Some(FrameKind::Sfc),
            _ => None,
        }
    }

    fn closes(self, instruction: &Instr) -> bool {
        bld(instruction) == Some(self.close())
    }

    fn close(self) -> i16 {
        match self {
            FrameKind::Fc => 2,
            FrameKind::Sfc => 8,
        }
    }

    fn block(self) -> BlockKind {
        match self {
            FrameKind::Fc => BlockKind::Fc,
            FrameKind::Sfc => BlockKind::Sfc,
        }
    }
}

/// The frame at the start of `rest` as one `CALL`, and how many
/// instructions it spans.
fn fold(
    rest: &[Instr],
    kind: FrameKind,
    caller: &Interface,
    blocks: &Blocks,
    written: &WrittenFormals,
) -> Option<(Instr, usize)> {
    let mut staging = Staging::default();
    let call_at = 1 + rest[1..]
        .iter()
        .position(|instruction| staging.step(instruction).is_none())?;
    let InstrKind::BlockCall {
        conditional: false,
        block: Operand::Block {
            kind: block_kind,
            number,
        },
        parameters: Some(descriptors),
    } = &rest[call_at].kind
    else {
        return None;
    };
    if *block_kind != kind.block() {
        return None;
    }
    let mut copy_back = CopyBack::default();
    let close = call_at
        + 1
        + rest[call_at + 1..].iter().position(|instruction| {
            kind.closes(instruction) || copy_back.step(instruction).is_none()
        })?;
    if !kind.closes(&rest[close]) {
        return None;
    }
    // An empty parameter list needs no interface: the callee has no formals.
    // A callee changed after the caller was written (another interface stamp
    // and no compatible formals) is written from the caller's record (oracle
    // probes s1fci/s1fcj, `add`, `typ`, `rentyp`); one whose stamp is equal
    // or unknown that no longer fits the frame falls back to the record too.
    let opening = rest[0].offset;
    let known = formals(kind, opening, *number, blocks, written);
    let unknown = known.is_none();
    let changed = blocks
        .interface(kind.block(), *number)
        .and_then(|interface| written.record_wins(opening, kind.block(), *number, interface));
    let formals = changed
        .or(known)
        .filter(|formals| formals.len() == descriptors.len())
        .or_else(|| written.of_block(opening, kind.block(), *number))
        .or_else(|| (unknown && descriptors.is_empty()).then(Vec::new))?;
    if formals.len() != descriptors.len() {
        return None;
    }
    let args = formals
        .into_iter()
        .zip(descriptors)
        .map(|(formal, descriptor)| {
            let actual = actual(descriptor, &formal, &staging, &copy_back.to, caller, blocks)?;
            Some(Argument {
                formal: formal.name,
                actual,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let form = match (kind, *number, args.is_empty()) {
        (_, _, false) => CallForm::Parameters,
        // SFC 46 (STP) without parameters is written with the statement's
        // semicolon, as STEP 7's generated source has it.
        (FrameKind::Sfc, 46, true) => CallForm::Terminated,
        _ => CallForm::Bare,
    };
    let call = Call {
        target: CallTarget::Block {
            kind: kind.block(),
            number: *number,
        },
        args,
        form,
    };
    let spanned = &rest[..=close];
    let bytes = spanned
        .iter()
        .flat_map(|instruction| instruction.bytes.iter().copied())
        .collect();
    Some((Instr::call(rest[0].offset, bytes, call), spanned.len()))
}

/// The callee's formals from its block in the project; an SFC the project
/// does not carry has those of the built-in system-function table. A
/// project's SFC stub carries its interface record and declaration text
/// (oracle cat_sfcany, SFC 52, which the table does not list).
fn formals(
    kind: FrameKind,
    opening: usize,
    number: u16,
    blocks: &Blocks,
    written: &WrittenFormals,
) -> Option<Vec<CallFormal>> {
    let project = blocks
        .interface(kind.block(), number)
        .map(Interface::call_formals);
    match kind {
        FrameKind::Fc => project.or_else(|| written.of_block(opening, BlockKind::Fc, number)),
        FrameKind::Sfc => project.or_else(|| {
            library_formals(true, number)
                .map(|formals| formals.iter().map(CallFormal::from).collect())
                .or_else(|| written.of_block(opening, BlockKind::Sfc, number))
        }),
    }
}

/// A staging cell: a local byte offset, or a local bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Staged {
    Cell(u16),
    Bit(u16, u8),
}

/// What the prelude puts where: the accumulator and RLO as it runs, the DB
/// it opened, how far an FB caller moved AR2 since it saved it, and the
/// staged cells and bits it wrote.
#[derive(Default)]
struct Staging {
    accu: Option<Operand>,
    rlo: Option<Operand>,
    db: Option<u16>,
    ar2: Option<u32>,
    cells: BTreeMap<Staged, Operand>,
}

impl Staging {
    /// `None` for an instruction a prelude does not contain; the call ends
    /// the prelude that way too.
    fn step(&mut self, instruction: &Instr) -> Option<()> {
        let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
            return None;
        };
        match (*mnemonic, operand) {
            // The FB caller saves AR2 before the staging and restores it
            // before the call.
            (mn!("TAR2") | mn!("LAR2"), Some(Operand::Local { .. })) => self.ar2 = Some(0),
            // An FB passes its own formal or static by its address: AR2
            // points into the instance, `+AR2 P#n` moves it to byte n and
            // `TAR2` loads that address (oracle cat_call_p3, FB 950).
            (
                mn!("+AR2"),
                Some(Operand::Pointer {
                    area: None,
                    byte,
                    bit,
                }),
            ) => {
                self.ar2 = Some(
                    self.ar2?
                        .checked_add(byte.checked_mul(8)? + u32::from(*bit))?,
                )
            }
            (mn!("TAR2"), None) => {
                let bits = self.ar2?;
                self.accu = Some(Operand::Pointer {
                    area: Some(Area::Di),
                    byte: bits / 8,
                    bit: (bits % 8) as u8,
                });
            }
            (
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number,
                }),
            ) => self.db = Some(*number),
            (mn!("L"), Some(source)) => self.accu = Some(qualified(self.db, source)),
            (mn!("T"), Some(cell)) => {
                let value = self.accu.clone()?;
                self.cells.insert(Staged::Cell(local_offset(cell)?), value);
            }
            (mn!("A"), Some(source)) => self.rlo = Some(qualified(self.db, source)),
            (mn!("SET"), None) => self.rlo = Some(Operand::Const(Constant::Bool(true))),
            (mn!("CLR"), None) => self.rlo = Some(Operand::Const(Constant::Bool(false))),
            // The first `= L R.0` saves the caller's RLO: nothing staged.
            (
                mn!("="),
                Some(Operand::Bit {
                    area: Area::L,
                    byte,
                    bit,
                }),
            ) => {
                if let Some(value) = self.rlo.take() {
                    self.cells.insert(Staged::Bit(*byte, *bit), value);
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// Copy-back after the call: a staged cell read back, then written to the
/// actual (catalog/calls.md 1.4).
#[derive(Default)]
struct CopyBack {
    from: Option<Staged>,
    db: Option<u16>,
    to: BTreeMap<Staged, Operand>,
}

impl CopyBack {
    fn step(&mut self, instruction: &Instr) -> Option<()> {
        let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
            return None;
        };
        match (*mnemonic, operand) {
            (mn!("LAR2"), Some(Operand::Local { .. })) => {}
            (
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number,
                }),
            ) => self.db = Some(*number),
            (mn!("L"), Some(cell)) => self.from = Some(Staged::Cell(local_offset(cell)?)),
            (
                mn!("A"),
                Some(Operand::Bit {
                    area: Area::L,
                    byte,
                    bit,
                }),
            ) => self.from = Some(Staged::Bit(*byte, *bit)),
            (mn!("T") | mn!("="), Some(destination)) => {
                self.to
                    .insert(self.from.take()?, qualified(self.db, destination));
            }
            _ => return None,
        }
        Some(())
    }
}

fn local_offset(cell: &Operand) -> Option<u16> {
    match *cell {
        Operand::Local { offset, .. }
        | Operand::Cell {
            area: Area::L,
            offset,
            ..
        } => Some(offset),
        _ => None,
    }
}

/// A DB access after `OPN DB n` inside the frame names its block.
fn qualified(db: Option<u16>, operand: &Operand) -> Operand {
    match (db, operand) {
        (Some(db), Operand::Bit { area: Area::Db, .. } | Operand::Cell { area: Area::Db, .. }) => {
            Operand::Qualified {
                db,
                inner: Box::new(operand.clone()),
            }
        }
        _ => operand.clone(),
    }
}

/// The actual one descriptor passes: a POINTER or ANY assembled from its
/// staged cells, else a scalar. `None` for what this pass does not read yet
/// (the other composite formals, P on an output).
fn actual(
    descriptor: &ParamDescriptor,
    formal: &CallFormal,
    staging: &Staging,
    copy_back: &BTreeMap<Staged, Operand>,
    caller: &Interface,
    blocks: &Blocks,
) -> Option<Operand> {
    let ty = formal.ty;
    let (area, bit_address) = match *descriptor {
        ParamDescriptor::Pointer { area, bit_address } => (area, bit_address),
        ParamDescriptor::Number(number) => return numbered_actual(ty, number),
    };
    let byte = u16::try_from(bit_address / 8).ok()?;
    let bit = (bit_address % 8) as u8;
    let cells = StagedCells::at(staging, byte);
    match (ty, area) {
        // An ANY temporary goes to an ANY formal as it is, nothing staged
        // (oracle cat_call_p2 FC 930 `a := #t`); STEP 7 refuses a POINTER
        // temporary or formal for a POINTER formal (FC 931, 933).
        (DataType::Any, ParamArea::V) if cells.get(0).is_none() => {
            let temp = caller
                .temp_at(byte, bit)
                .filter(|temp| temp.ty == DataType::Any)?;
            Some(Operand::Symbol(temp.name.to_owned()))
        }
        (DataType::Pointer | DataType::Any, ParamArea::V) => {
            pointer_or_any(ty, |offset| cells.get(offset), caller, blocks)
        }
        (
            DataType::DateAndTime | DataType::String | DataType::Array | DataType::Struct,
            ParamArea::V,
        ) => composite_pointer(formal, |offset| cells.get(offset), caller, blocks),
        _ => scalar_actual(area, byte, bit, formal, staging, copy_back),
    }
}

/// The actuals of a `UC`/`CC FC|SFC n` whose parameter list no frame
/// folded (the SCL compiler calls so, `unfolded_frame_words`): each
/// descriptor goes to the formal at its place, as in a frame, read with
/// nothing staged. A pointer into the caller's locals (V, L) is a value the
/// code before stages there: `None`, unread. `None` for the whole list
/// when it does not match the formals.
pub fn unfolded_actuals(
    list: &[ParamDescriptor],
    formals: &[CallFormal],
) -> Option<Vec<Option<Operand>>> {
    let unstaged = Staging::default();
    let no_copy = BTreeMap::new();
    let actual = |descriptor: &ParamDescriptor, formal: &CallFormal| match *descriptor {
        ParamDescriptor::Number(number) => numbered_actual(formal.ty, number),
        ParamDescriptor::Pointer {
            area: ParamArea::V | ParamArea::L,
            ..
        } => None,
        ParamDescriptor::Pointer { area, bit_address } => {
            let byte = u16::try_from(bit_address / 8).ok()?;
            let bit = (bit_address % 8) as u8;
            scalar_actual(area, byte, bit, formal, &unstaged, &no_copy)
        }
    };
    (list.len() == formals.len()).then(|| {
        list.iter()
            .zip(formals)
            .map(|(descriptor, formal)| actual(descriptor, formal))
            .collect()
    })
}

/// A scalar actual: the copy-back destination or the staged value for a
/// pointer into the caller's staging cells, else the caller's own local; an
/// absolute address in the formal's width.
fn scalar_actual(
    area: ParamArea,
    byte: u16,
    bit: u8,
    formal: &CallFormal,
    staging: &Staging,
    copy_back: &BTreeMap<Staged, Operand>,
) -> Option<Operand> {
    let ty = formal.ty;
    let width = scalar_width(ty)?;
    let area = match area {
        ParamArea::V => {
            let staged = match width {
                Width::Bit => Staged::Bit(byte, bit),
                _ => Staged::Cell(byte),
            };
            if let Some(destination) = copy_back.get(&staged) {
                return Some(destination.clone());
            }
            if let Some(value) = staging.cells.get(&staged) {
                return Some(typed(value.clone(), ty));
            }
            Area::L
        }
        ParamArea::L => Area::L,
        ParamArea::I => Area::I,
        ParamArea::Q => Area::Q,
        ParamArea::M => Area::M,
        ParamArea::Db => Area::Db,
        ParamArea::Di => Area::Di,
        // The periphery an input reads is PI, the one an output writes PQ
        // (oracle cat_call1 FC 501 `PIB 256`; cat_call_p1 FC 910, 914, 916
        // `i := PIW 256, o := PQW 256` and the B and D widths). STEP 7
        // refuses PQ on an input, PI on an output and either on an IN_OUT
        // (cat_call_b1 FC 731; cat_call_p1 FC 911-913, 915, 917, 918).
        ParamArea::P => match formal.section {
            Section::In => Area::Pi,
            Section::Out => Area::Pq,
            _ => return None,
        },
    };
    Some(match (area, width) {
        (_, Width::Bit) => Operand::Bit { area, byte, bit },
        // The caller's own local, named by the names pass.
        (Area::L, width) => Operand::local(width, byte),
        (area, width) => Operand::Cell {
            area,
            width,
            offset: byte,
        },
    })
}

/// The staged cells of one composite actual, from its first byte.
struct StagedCells<'a> {
    staging: &'a Staging,
    start: u16,
}

impl<'a> StagedCells<'a> {
    fn at(staging: &'a Staging, start: u16) -> Self {
        StagedCells { staging, start }
    }

    fn get(&self, offset: u16) -> Option<&'a Operand> {
        self.staging
            .cells
            .get(&Staged::Cell(self.start.checked_add(offset)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{
        blocks::DbMembers,
        db_values::fixtures::{
            cat_call2_db1, cat_call2_db3, cat_call2_db3_positional, cat_esc2_db891, cat_nest1_db5,
        },
        interface::{Declaration, FormalSpec, InstanceAccess, LocalRange, Section},
    };

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    /// One frame per row, bytes and STEP 7's text from the oracle catalog
    /// (catalog/calls.tsv, runs cat_call_b1 and cat_call*): callee FC with
    /// the one formal `x`, an FC caller without locals.
    #[test]
    fn stl_fc_frames_fold_into_one_call() {
        let rows = [
            (
                Section::In,
                DataType::Int,
                "10 01 41 60 00 52 30 03 00 05 7E 66 00 53 3D 67 70 0B 00 04 87 00 02 98 10 02",
                "CALL FC 103 ( | x := 5)",
            ),
            (
                Section::In,
                DataType::Bool,
                "10 01 41 60 00 52 68 1D 41 61 00 52 3D 64 70 0B 00 04 87 00 02 91 10 02",
                "CALL FC 100 ( | x := TRUE)",
            ),
            (
                Section::Out,
                DataType::Bool,
                "10 01 41 60 00 52 3D 6B 70 0B 00 04 83 00 00 A7 10 02",
                "CALL FC 107 ( | x := M 20.7)",
            ),
            (
                Section::Out,
                DataType::Int,
                "10 01 41 60 00 52 3D 6E 70 0B 00 04 87 00 02 98 7E 62 00 53 20 01 7E 46 00 04 10 02",
                "CALL FC 110 ( | x := DB1.DBW 4)",
            ),
            (
                Section::InOut,
                DataType::Byte,
                "10 01 41 60 00 52 20 01 7E 41 00 04 7E 65 00 53 3D 73 70 0B 00 04 87 00 02 98 7E 61 00 53 20 01 7E 45 00 04 10 02",
                "CALL FC 115 ( | x := DB1.DBB 4)",
            ),
            // FB 601: the caller saves AR2 around the frame.
            (
                Section::In,
                DataType::Byte,
                "10 01 41 60 00 56 FE 6F 00 52 3D 65 70 0B 00 04 80 00 08 00 FE 6B 00 52 10 02",
                "CALL FC 101 ( | x := PIB 256)",
            ),
        ];
        for (section, ty, bytes, expected) in rows {
            let number = expected[8..11].parse().unwrap();
            let callee = Interface {
                declarations: vec![Declaration {
                    name: "x".into(),
                    section,
                    ty,
                    shape: None,
                }],
                ..Interface::default()
            };
            let callees = Blocks::from([(BlockKind::Fc, number, callee)]);
            let decoded = crate::test_support::decode_every_prefix(
                &hex(bytes),
                &Interface::default(),
                &callees,
            );
            let text: Vec<_> = decoded
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
            assert_eq!(text, [expected], "{bytes}");
        }
    }

    /// ANY and POINTER actuals, staged in the caller's locals, and numbered
    /// ones (oracle run cat_call2, FC 530 → FC 140 `x : ANY`, FC 533 → FC 143
    /// `x : POINTER`, FC 536-540 → FC 146-150; numbers past 255 from probe
    /// num1).
    /// The expected text is the reading that compiles to the same bytes,
    /// which is not always the form the source wrote (`P#M 10.3 BOOL 1` there,
    /// `M 10.3` here; oracle probe ptr1).
    #[test]
    fn stl_any_and_pointer_actuals_are_assembled() {
        let rows = [
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 04 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 83 00 00 50 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#M 10.0 BYTE 4)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 04 7E 66 01 89 30 03 00 02 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 83 00 00 50 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#M 10.0 WORD 2)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 0A 7E 66 01 8B 30 03 00 01 7E 66 01 8D 38 04 84 00 00 00 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#DB1.DBX 0.0 BYTE 10)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 02 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 81 00 00 00 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#I 0.0 BYTE 2)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 01 7E 66 01 89 30 03 00 08 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 82 00 00 00 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#Q 0.0 BOOL 8)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 01 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 87 00 00 03 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := #t_b)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 04 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 87 00 00 A0 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#L 20.0 BYTE 4)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 04 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 87 00 00 10 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#L 2.0 WORD 1)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 01 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 83 00 00 53 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#M 10.3 BOOL 1)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 08 7E 66 01 89 30 03 00 02 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 83 00 00 60 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#M 12.0 REAL 2)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 14 7E 66 01 8B 30 03 00 03 7E 66 01 8D 38 04 84 00 00 30 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := DB3.arr)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 06 7E 66 01 8B 30 03 00 03 7E 66 01 8D 38 04 84 00 00 00 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := DB3.s)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 14 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 87 00 09 40 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := #t_arr)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 06 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 87 00 09 E0 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := #t_st)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 04 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 83 00 00 50 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#M 10.0 WORD 1)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 04 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 01 7E 66 01 8D 38 04 84 00 00 20 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#DB1.DBX 4.0 WORD 1)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 06 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 83 00 00 60 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#M 12.0 DWORD 1)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 05 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 87 00 00 20 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := #t_i)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 1D 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 1D 00 00 05 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := T 5)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 1C 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 1C 00 00 03 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := C 3)",
            ),
            (
                DataType::Any,
                "10 01 41 60 01 88 30 00 10 02 7E 66 01 89 30 03 00 01 7E 66 01 8B 30 03 00 00 7E 66 01 8D 38 04 80 00 08 00 7E 67 01 8F 3D 8C 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 140 ( | x := P#P 256.0 BYTE 1)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 83 00 00 50 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := P#M 10.0)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 01 7E 66 01 89 38 04 84 00 00 13 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := P#DB1.DBX 2.3)",
            ),
            // cat_call2 FC 534: a POINTER to the start of a DB member names it.
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 01 7E 66 01 89 38 04 84 00 00 00 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := DB1.#a)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 81 00 00 09 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := P#I 1.1)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 86 00 00 A0 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := P##t_tm)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 86 00 00 01 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := P#L 0.1)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 86 00 00 03 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := P##t_b)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 87 00 00 20 7E 67 01 8B 3D 8F 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 143 ( | x := #t_i)",
            ),
            (
                DataType::Pointer,
                "10 01 41 60 00 0c 30 03 00 00 7e 66 00 0d 38 04 83 00 00 60 7e 67 00 0f 3d 8f 70 0b 00 04 87 00 00 68 10 02",
                "CALL FC 143 ( | x := P#M 12.0)",
            ),
            (
                DataType::BlockDb,
                "10 01 41 60 01 88 3D 92 70 0B 00 04 01 2C 00 00 10 02",
                "CALL FC 146 ( | x := DB 300)",
            ),
            (
                DataType::BlockFc,
                "10 01 41 60 01 88 3D 93 70 0B 00 04 12 34 00 00 10 02",
                "CALL FC 147 ( | x := FC 4660)",
            ),
            (
                DataType::BlockFb,
                "10 01 41 60 01 88 3D 94 70 0B 00 04 02 01 00 00 10 02",
                "CALL FC 148 ( | x := FB 513)",
            ),
            (
                DataType::Timer,
                "10 01 41 60 01 88 3D 95 70 0B 00 04 01 2C 00 00 10 02",
                "CALL FC 149 ( | x := T 300)",
            ),
            (
                DataType::Counter,
                "10 01 41 60 01 88 3D 96 70 0B 00 04 00 03 00 00 10 02",
                "CALL FC 150 ( | x := C 3)",
            ),
            // cat_call2 FC 505: a composite formal gets a POINTER to the
            // caller's temporary, db 0 and P#V 32.0.
            (
                DataType::DateAndTime,
                "10 01 41 60 01 88 30 03 00 00 7E 66 01 89 38 04 87 00 01 00 7E 67 01 8B 3D 73 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 115 ( | x := #t_dtm)",
            ),
            // cat_call2 FC 505: a DB member, db 3 and P#DBX 288.0.
            (
                DataType::DateAndTime,
                "10 01 41 60 01 88 30 03 00 03 7E 66 01 89 38 04 84 00 09 00 7E 67 01 8B 3D 73 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 115 ( | x := DB3.dtm)",
            ),
            // cat_call2 FC 505 with DB 7, which has no declaration: no
            // member to name, the pointer as staged.
            (
                DataType::DateAndTime,
                "10 01 41 60 01 88 30 03 00 07 7E 66 01 89 38 04 84 00 09 00 7E 67 01 8B 3D 73 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 115 ( | x := P#DB7.DBX 288.0)",
            ),
            // The same DB with no declaration text (DB 8): its top-level
            // members are named positionally, STEP 7 prints `DB8.STAT..`;
            // an address inside an array (arr[1], byte 8) keeps the
            // pointer.
            (
                DataType::DateAndTime,
                "10 01 41 60 01 88 30 03 00 08 7E 66 01 89 38 04 84 00 09 00 7E 67 01 8B 3D 73 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 115 ( | x := DB8.STAT8)",
            ),
            (
                DataType::DateAndTime,
                "10 01 41 60 01 88 30 03 00 08 7E 66 01 89 38 04 84 00 00 40 7E 67 01 8B 3D 73 70 0B 00 04 87 00 0C 48 10 02",
                "CALL FC 115 ( | x := P#DB8.DBX 8.0)",
            ),
            // cat_esc2 FC 891: `DB891.s.m` and `DB891.s` are the same two
            // bytes and STEP 7 names the outer.
            (
                DataType::Any,
                "10 01 41 60 00 00 30 00 10 02 7E 66 00 01 30 03 00 02 7E 66 00 03 30 03 03 7B 7E 66 00 05 38 04 84 00 00 00 7E 67 00 07 3D 82 70 0B 00 04 87 00 00 08 10 02",
                "CALL FC 130 ( | x := DB891.s)",
            ),
        ];
        let caller = Interface {
            local_ranges: [
                ("t_i", DataType::Int, 4, 2),
                ("t_tm", DataType::Time, 20, 4),
                ("t_dtm", DataType::DateAndTime, 32, 8),
                ("t_arr", DataType::Array, 296, 20),
                ("t_st", DataType::Struct, 316, 6),
            ]
            .into_iter()
            .map(|(name, ty, start, size)| LocalRange {
                bit: None,
                start,
                end: start + size,
                name: name.into(),
                ty,
                array: None,
            })
            .chain([LocalRange {
                start: 0,
                end: 0,
                bit: Some(3),
                name: "t_b".into(),
                ty: DataType::Bool,
                array: None,
            }])
            .collect(),
            ..Interface::default()
        };
        for (ty, bytes, expected) in rows {
            let number = expected[8..11].parse().unwrap();
            let callee = Interface {
                declarations: vec![Declaration {
                    name: "x".into(),
                    section: Section::In,
                    ty,
                    shape: None,
                }],
                ..Interface::default()
            };
            let mut callees = Blocks::from([(BlockKind::Fc, number, callee)]);
            callees.insert_data_block(1, DbMembers::Declared(cat_call2_db1().members));
            callees.insert_data_block(3, DbMembers::Declared(cat_call2_db3().members));
            callees.insert_data_block(8, DbMembers::positional(cat_call2_db3_positional()));
            callees.insert_data_block(891, DbMembers::Declared(cat_esc2_db891().members));
            let decoded = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees);
            let text: Vec<_> = decoded
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
            assert_eq!(text, [expected], "{bytes}");
        }
    }

    /// Frames whose actuals the caller does not stage, one per row (oracle
    /// runs cat_call_p1 FC 910, 914, 916: periphery by the formal's section;
    /// cat_call_p2 FC 930: the caller's ANY temporary `t` at L 2).
    #[test]
    fn unstaged_actuals_fold_into_one_call() {
        let words = |ty| {
            [
                ("i", Section::In),
                ("o", Section::Out),
                ("io", Section::InOut),
            ]
            .map(|(name, section)| FormalSpec {
                name: name.into(),
                section,
                ty,
            })
        };
        let rows = [
            (
                words(DataType::Word).to_vec(),
                "10 01 41 60 00 00 FB 70 03 84 70 0B 00 08 80 00 08 00 80 00 08 00 83 00 00 00 10 02",
                "CALL FC 900 ( | i := PIW 256, | o := PQW 256, | io := MW 0)",
            ),
            (
                words(DataType::Byte).to_vec(),
                "10 01 41 60 00 00 FB 70 03 84 70 0B 00 08 80 00 08 40 80 00 08 40 83 00 00 00 10 02",
                "CALL FC 900 ( | i := PIB 264, | o := PQB 264, | io := MB 0)",
            ),
            (
                words(DataType::DWord).to_vec(),
                "10 01 41 60 00 00 FB 70 03 84 70 0B 00 08 80 00 08 60 80 00 08 60 83 00 00 00 10 02",
                "CALL FC 900 ( | i := PID 268, | o := PQD 268, | io := MD 0)",
            ),
            (
                vec![FormalSpec {
                    name: "a".into(),
                    section: Section::In,
                    ty: DataType::Any,
                }],
                "10 01 41 60 00 0C FB 70 03 84 70 0B 00 04 87 00 00 10 10 02",
                "CALL FC 900 ( | a := #t)",
            ),
        ];
        let caller = Interface {
            local_ranges: [("w", DataType::Word, 0, 2), ("t", DataType::Any, 2, 10)]
                .into_iter()
                .map(|(name, ty, start, size)| LocalRange {
                    bit: None,
                    start,
                    end: start + size,
                    name: name.into(),
                    ty,
                    array: None,
                })
                .collect(),
            ..Interface::default()
        };
        for (formals, bytes, expected) in rows {
            let callee = Interface::from_formals(formals.into_iter());
            let callees = Blocks::from([(BlockKind::Fc, 900, callee)]);
            let decoded = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees);
            let text: Vec<_> = decoded
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
            assert_eq!(text, [expected], "{bytes}");
        }
    }

    /// An FB passes its own formal or static by its instance address, `TAR2`
    /// after `+AR2 P#n`, with the DB number from `DINO` (oracle run
    /// cat_call_p3: the FB's own interface `i_dt : DT` in, statics `s_i :
    /// INT`, `s_dt : DT`, `s_arr : ARRAY [1..20] OF BYTE`, `s_str :
    /// STRING [10]`, `s_st : STRUCT a, b : INT`, temporaries `t_w : WORD`,
    /// `t_dt : DT`; callees FC 940 `p : POINTER`, 941 `a : ANY`, 942 `d : DT`,
    /// 943 `x : ARRAY [1..20] OF BYTE` in/out, 945 `st : STRUCT`). Without
    /// the declaration text the members keep the record's names, `IN0` for
    /// `i_dt` and `STAT1`-`STAT5` for the statics.
    #[test]
    fn an_fb_passes_its_own_members_by_instance_address() {
        let pointer = |at: &str, callee: &str| {
            format!(
                "10 01 41 60 00 0E FE 6F 00 0A FB 4D 7E 66 00 0F FE 0A {at} FE 0D FE 6B 00 0A \
                 7E 67 00 11 FB 70 {callee} 70 0B 00 04 87 00 00 78 FE 6B 00 0A 10 02"
            )
        };
        let any = |element: &str, count: &str, at: &str| {
            format!(
                "10 01 41 60 00 0E FE 6F 00 0A 30 00 10 {element} 7E 66 00 0F 30 03 {count} \
                 7E 66 00 11 FB 4D 7E 66 00 13 FE 0A {at} FE 0D FE 6B 00 0A 7E 67 00 15 \
                 FB 70 03 AD 70 0B 00 04 87 00 00 78 FE 6B 00 0A 10 02"
            )
        };
        let rows = [
            // FB 950, 951, 960, 963: POINTER.
            (pointer("00 40", "03 AC"), "CALL FC 940 ( | p := #STAT1)"),
            (pointer("00 90", "03 AC"), "CALL FC 940 ( | p := #STAT3)"),
            (pointer("00 50", "03 AC"), "CALL FC 940 ( | p := #STAT2)"),
            (pointer("00 00", "03 AC"), "CALL FC 940 ( | p := #IN0)"),
            // FB 952-954, 961, 964: ANY, element type and count.
            (any("02", "00 14", "00 90"), "CALL FC 941 ( | a := #STAT3)"),
            (
                any("02", "00 01", "00 98"),
                "CALL FC 941 ( | a := #STAT3[2])",
            ),
            (any("05", "00 01", "00 40"), "CALL FC 941 ( | a := #STAT1)"),
            (any("02", "00 04", "01 90"), "CALL FC 941 ( | a := #STAT5)"),
            (any("02", "00 08", "00 00"), "CALL FC 941 ( | a := #IN0)"),
            // FB 955-957, 959: DT, ARRAY and STRUCT by the formal's type.
            (pointer("00 50", "03 AE"), "CALL FC 942 ( | d := #STAT2)"),
            (pointer("00 00", "03 AE"), "CALL FC 942 ( | d := #IN0)"),
            (pointer("00 90", "03 AF"), "CALL FC 943 ( | x := #STAT3)"),
            (pointer("01 90", "03 B1"), "CALL FC 945 ( | st := #STAT5)"),
        ];
        let mut caller = Interface::from_ssbpart(&hex(
            "01 00 00 1D 00 00 00 0E 01 05 04 0E 04 10 04 01 01 00 14 00 02 04 13 04 0A \
             11 04 02 05 04 05 04 04 05 0E 05",
        ));
        caller.instance_access = Some(InstanceAccess::Ar2Relative);
        let callee = |name: &str, section, ty| Interface {
            declarations: vec![Declaration {
                name: name.into(),
                section,
                ty,
                shape: None,
            }],
            ..Interface::default()
        };
        let callees = Blocks::from([
            (
                BlockKind::Fc,
                940,
                callee("p", Section::In, DataType::Pointer),
            ),
            (BlockKind::Fc, 941, callee("a", Section::In, DataType::Any)),
            (
                BlockKind::Fc,
                942,
                callee("d", Section::In, DataType::DateAndTime),
            ),
            (
                BlockKind::Fc,
                943,
                callee("x", Section::InOut, DataType::Array),
            ),
            (
                BlockKind::Fc,
                945,
                callee("st", Section::In, DataType::Struct),
            ),
        ]);
        for (bytes, expected) in rows {
            let decoded = crate::test_support::decode_every_prefix(&hex(&bytes), &caller, &callees);
            let text: Vec<_> = decoded
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
            assert_eq!(text, [expected], "{bytes}");
        }
    }

    /// SFC 46 (STP) has no formals; its frame is the call alone.
    #[test]
    fn a_frame_without_parameters_folds() {
        let decoded = crate::test_support::decode_every_prefix(
            &hex("10 07 41 60 00 14 FB 74 00 2E 70 0B 00 02 10 08"),
            &Interface::default(),
            &Blocks::default(),
        );
        let text: Vec<_> = decoded.iter().map(Instr::text).collect();
        assert_eq!(text, ["CALL SFC 46 ;"]);
    }

    /// An SFC the built-in table does not list takes its formals from the
    /// project's stub: its interface record, named by its declaration text
    /// (oracle cat_sfcany FC 1250 calling SFC 52).
    #[test]
    fn an_sfc_stub_in_the_project_gives_the_formals() {
        let bytes = hex(concat!(
            "10 07 41 60 00 0C 68 1D 41 61 00 0C 30 03 A1 01 7E 66 00 0D ",
            "30 00 10 05 7E 66 00 0F 30 03 00 01 7E 66 00 11 30 03 00 00 7E 66 00 13 ",
            "38 04 87 00 00 10 7E 67 00 15 30 00 10 05 7E 66 00 19 30 03 00 01 ",
            "7E 66 00 1B 30 03 00 00 7E 66 00 1D 38 04 87 00 00 20 7E 67 00 1F ",
            "FB 74 00 34 70 0B 00 0C 87 00 00 61 87 00 00 68 87 00 00 78 87 00 00 C8 ",
            "87 00 00 00 10 08",
        ));
        let mut stub = Interface::from_ssbpart(&[
            0x01, 0, 0, 0x0a, 0, 0, 0, 0x01, 0x01, 0x04, 0x01, 0x16, 0x01, 0x16, 0x01, 0x05, 0x06,
            0x4e,
        ]);
        stub.apply_declaration_text(
            "VAR_INPUT\r\n  SEND : BOOL ;\r\n  EVENTN : WORD ;\r\n  INFO1 : ANY ;\r\n  \
             INFO2 : ANY ;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  RET_VAL : INT ;\r\nEND_VAR\r\n",
        );
        let caller = Interface {
            local_names: [(0, "t_ret".into())].into(),
            type_names: [("t_ret".into(), "INT".into())].into(),
            local_ranges: [("t_ret", 0), ("t_a", 2), ("t_b", 4)]
                .into_iter()
                .map(|(name, start)| LocalRange {
                    bit: None,
                    start,
                    end: start + 2,
                    name: name.into(),
                    ty: DataType::Int,
                    array: None,
                })
                .collect(),
            ..Interface::default()
        };
        let call = |callees: &Blocks| {
            crate::test_support::decode_every_prefix(&bytes, &caller, callees)
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            call(&Blocks::from([(BlockKind::Sfc, 52, stub)])),
            [
                "CALL SFC   52 ( | SEND := TRUE, | EVENTN := W#16#A101, | INFO1 := #t_a, | \
                 INFO2 := #t_b, | RET_VAL := #t_ret)"
            ]
        );
        // Without the stub the frame stays as its instructions.
        assert_ne!(call(&Blocks::default()).len(), 1);
    }

    /// An upload's stub of SFC 52 has no declaration text: the Standard
    /// Library's names the formals (megaupl2: `IN0 := FALSE, IN1 := ..`).
    #[test]
    fn an_upload_stub_of_an_sfc_is_named_from_the_library() {
        if !crate::sysif::library_present() {
            return;
        }
        let bytes = hex(concat!(
            "10 07 41 60 00 0C 68 1D 41 61 00 0C 30 03 A1 01 7E 66 00 0D ",
            "30 00 10 05 7E 66 00 0F 30 03 00 01 7E 66 00 11 30 03 00 00 7E 66 00 13 ",
            "38 04 87 00 00 10 7E 67 00 15 30 00 10 05 7E 66 00 19 30 03 00 01 ",
            "7E 66 00 1B 30 03 00 00 7E 66 00 1D 38 04 87 00 00 20 7E 67 00 1F ",
            "FB 74 00 34 70 0B 00 0C 87 00 00 61 87 00 00 68 87 00 00 78 87 00 00 C8 ",
            "87 00 00 00 10 08",
        ));
        let mut stub = Interface::from_ssbpart(&[
            0x01, 0, 0, 0x0a, 0, 0, 0, 0x01, 0x01, 0x04, 0x01, 0x16, 0x01, 0x16, 0x01, 0x05, 0x06,
            0,
        ]);
        let call = |stub: &Interface| {
            let callees = Blocks::from([(BlockKind::Sfc, 52, stub.clone())]);
            crate::test_support::decode_every_prefix(&bytes, &Interface::default(), &callees)
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect::<Vec<_>>()
        };
        assert!(call(&stub)[0].contains("IN0 := TRUE"), "{:?}", call(&stub));
        assert!(stub.apply_system_text(true, 52));
        let named = call(&stub);
        assert!(
            named[0].contains("SEND := TRUE") && named[0].contains("EVENTN := W#16#A101"),
            "{named:?}"
        );
    }

    /// A STRUCT and its first STRUCT member start at the same DB address;
    /// the callee's formal says which one the caller passed (oracle run
    /// cat_nest1: callers FC 700, 701, 706, 707 differ only in the callee).
    #[test]
    fn a_composite_db_actual_is_the_member_that_holds_the_formal() {
        let caller = |db_address: &str, callee: u8| {
            hex(&format!(
                "10 01 41 60 00 00 30 03 00 05 7e 66 00 01 38 04 84 {db_address} 7e 67 00 03 \
                 3d {callee:02x} 70 0b 00 04 87 00 00 08 10 02"
            ))
        };
        let rows = [
            // FC 120 x : UDT 110, FC 121 x : UDT 100.
            (
                "00 00 40",
                120,
                "11 01 02 11 01 02 05 01 08 01 05 01",
                "DB5.arr[2]",
            ),
            ("00 00 40", 121, "11 01 02 05 01 08 01", "DB5.arr[2].inner"),
            // FC 126 x : STRUCT i : STRUCT a, b; FC 124 x : STRUCT a, b.
            ("00 01 00", 126, "11 01 01 11 01 02 05 01 08 01", "DB5.o"),
            ("00 01 00", 124, "11 01 02 05 01 08 01", "DB5.o.i"),
        ];
        for (db_address, number, formal, member) in rows {
            let formal = hex(formal);
            let mut ssb = hex("01 00 00 00 00 00 00");
            ssb[3] = formal.len() as u8;
            ssb.extend(formal);
            let mut callees =
                Blocks::from([(BlockKind::Fc, number, Interface::from_ssbpart(&ssb))]);
            callees.insert_data_block(5, DbMembers::Declared(cat_nest1_db5().members));
            let decoded = crate::test_support::decode_every_prefix(
                &caller(db_address, number as u8),
                &Interface {
                    ..Interface::default()
                },
                &callees,
            );
            let text: Vec<_> = decoded
                .iter()
                .map(|i| i.text().replace('\n', " | "))
                .collect();
            assert_eq!(text, [format!("CALL FC {number} ( | IN0 := {member})")]);
        }
    }

    #[test]
    fn fb_composite_actual_frames_fold_by_typed_instance_area() {
        use crate::interface::{InstanceAccess, MemberSlot, MemberSpace};

        let callee = Interface::from_formals(
            [
                FormalSpec {
                    name: "i_dt".into(),
                    section: Section::In,
                    ty: DataType::DateAndTime,
                },
                FormalSpec {
                    name: "o_d".into(),
                    section: Section::Out,
                    ty: DataType::DWord,
                },
            ]
            .into_iter(),
        );
        let callees = Blocks::from([(BlockKind::Fc, 1260, callee)]);
        let make_caller = |access| {
            let range = |name: &str, ty, start, end| LocalRange {
                bit: None,
                start,
                end,
                name: name.into(),
                ty,
                array: None,
            };
            Interface {
                instance_access: Some(access),
                fb_static_base: Some(0),
                fb_static_ranges: vec![
                    range("s_i", DataType::Int, 2, 4),
                    range("s_dt", DataType::DateAndTime, 4, 12),
                    range("s_d", DataType::DWord, 12, 16),
                    range("s_s", DataType::Struct, 16, 28),
                ],
                members: vec![
                    MemberSlot {
                        space: MemberSpace::Instance,
                        root: "s_s".into(),
                        byte: 18,
                        bit: None,
                        ty: DataType::DWord,
                        size: 4,
                        depth: 1,
                        array: None,
                        placeholder: String::new(),
                        path: "s_s.d".into(),
                        named: true,
                        of_instance: None,
                        recorded: false,
                    },
                    MemberSlot {
                        space: MemberSpace::Instance,
                        root: "s_s".into(),
                        byte: 22,
                        bit: None,
                        ty: DataType::DateAndTime,
                        size: 8,
                        depth: 1,
                        array: None,
                        placeholder: String::new(),
                        path: "s_s.t".into(),
                        named: true,
                        of_instance: None,
                        recorded: false,
                    },
                ],
                ..Interface::default()
            }
        };
        let rows = [
            (
                InstanceAccess::Absolute,
                "10 01 FB 4D 7E 66 00 00 38 04 84 00 00 20 7E 67 00 02 FB 70 04 EC 70 0B 00 06 87 00 00 00 87 00 00 30 7E 63 00 06 7E 57 00 0C 10 02",
                "CALL FC 1260 ( | i_dt := #s_dt, | o_d := #s_d)",
            ),
            (
                InstanceAccess::Absolute,
                "10 01 FB 4D 7E 66 00 00 38 04 84 00 00 B0 7E 67 00 02 FB 70 04 EC 70 0B 00 06 87 00 00 00 87 00 00 30 7E 63 00 06 7E 57 00 12 10 02",
                "CALL FC 1260 ( | i_dt := #s_s.t, | o_d := #s_s.d)",
            ),
            (
                InstanceAccess::Ar2Relative,
                "10 01 41 60 00 04 FE 6F 00 00 FB 4D 7E 66 00 05 FE 0A 00 20 FE 0D FE 6B 00 00 7E 67 00 07 FB 70 04 EC 70 0B 00 06 87 00 00 28 87 00 00 58 FE 6B 00 00 7E 63 00 0B BE 5F 00 60 10 02",
                "CALL FC 1260 ( | i_dt := #s_dt, | o_d := #s_d)",
            ),
            (
                InstanceAccess::Ar2Relative,
                "10 01 41 60 00 04 FE 6F 00 00 FB 4D 7E 66 00 05 FE 0A 00 B0 FE 0D FE 6B 00 00 7E 67 00 07 FB 70 04 EC 70 0B 00 06 87 00 00 28 87 00 00 58 FE 6B 00 00 7E 63 00 0B BE 5F 00 90 10 02",
                "CALL FC 1260 ( | i_dt := #s_s.t, | o_d := #s_s.d)",
            ),
        ];
        for (access, bytes, expected) in rows {
            let decoded = crate::test_support::decode_every_prefix(
                &hex(bytes),
                &make_caller(access),
                &callees,
            );
            let text = decoded
                .iter()
                .map(|instruction| instruction.text().replace('\n', " | "))
                .collect::<Vec<_>>();
            assert_eq!(text, [expected], "{access:?}: {bytes}");
        }

        let absolute_code = hex(rows[0].1);
        let multi_instance = make_caller(InstanceAccess::Ar2Relative);
        let unfolded =
            crate::test_support::decode_every_prefix(&absolute_code, &multi_instance, &callees);
        assert_ne!(unfolded.len(), 1);
        assert!(
            unfolded
                .iter()
                .all(|instruction| { !instruction.text().starts_with("CALL FC 1260") })
        );
    }

    /// A parameter list no frame folded: a number for a BLOCK_DB formal
    /// (probe num1), an absolute pointer in the formal's width, a local
    /// left unread, a list of another length refused.
    #[test]
    fn an_unfolded_list_gives_its_absolute_actuals() {
        let formal = |name: &str, section, ty| CallFormal {
            name: name.into(),
            section,
            ty,
            shape: None,
        };
        let formals = [
            formal("run", Section::In, DataType::Bool),
            formal("dbp", Section::In, DataType::BlockDb),
            formal("speed", Section::Out, DataType::Int),
            formal("work", Section::InOut, DataType::Int),
        ];
        let list = [
            ParamDescriptor::Pointer {
                area: ParamArea::M,
                bit_address: 10 * 8 + 6,
            },
            ParamDescriptor::Number(12),
            ParamDescriptor::Pointer {
                area: ParamArea::Db,
                bit_address: 12 * 8,
            },
            ParamDescriptor::Pointer {
                area: ParamArea::V,
                bit_address: 16,
            },
        ];
        let got: Vec<_> = unfolded_actuals(&list, &formals)
            .unwrap()
            .iter()
            .map(|a| a.as_ref().map(ToString::to_string))
            .collect();
        let want = [Some("M 10.6"), Some("DB 12"), Some("DBW 12"), None];
        assert_eq!(got, want.map(|w| w.map(String::from)));
        assert_eq!(unfolded_actuals(&list[..2], &formals), None);
    }
}
