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
    frames::{Landings, bld, written::WrittenFormals},
    instr::*,
    interface::{FormalSpec, InstanceAccess, Interface},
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
    } = prelude(rest)?;
    let mut frame = Frame {
        instance,
        reopen,
        di: Di::Instance,
        caller,
    };
    // The writes end at the instruction that enters the instance, the one
    // before the call: a multi-instance enters by `+AR2 P#start`, which
    // the writes also use to stage an address (oracle cat_call_io2 FB 1140),
    // so the call bounds them, not the first instruction they refuse.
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
    let call_at = len + rest[len..].iter().position(called)?.checked_sub(1)?;
    let [enter, call, leave, ..] = rest.get(call_at..)? else {
        return None;
    };
    let start = instance_start(instance, enter)?;
    let number = called_fb(opening.callee(), call, leave)?;
    let mut writes = Transfers::default();
    let mut copies = Vec::new();
    let mut at = len;
    while at < call_at {
        if bld(&rest[at]) == Some(11) {
            if !copies.is_empty() {
                return None;
            }
            let (copy, used) = Copy::parse(
                &rest[at..call_at],
                &frame,
                CopyDirection::In,
                CopyContext {
                    kind: opening.callee(),
                    number,
                    start,
                    caller,
                    blocks,
                },
            )?;
            copies.push(copy);
            at += used;
        } else {
            writes.write(&rest[at], &mut frame)?;
            at += 1;
        }
    }
    let mut copy_back = Transfers::default();
    let mut close = call_at + 3;
    // One IN copy before the call and one OUT copy after it, the order the
    // compiler emits them (oracle cat_call_io1 FC 1030, FC 1032).
    let mut copied_out = false;
    while close < rest.len() {
        if bld(&rest[close]) == Some(11) {
            if std::mem::replace(&mut copied_out, true) {
                return None;
            }
            let (copy, used) = Copy::parse(
                &rest[close..],
                &frame,
                CopyDirection::Out,
                CopyContext {
                    kind: opening.callee(),
                    number,
                    start,
                    caller,
                    blocks,
                },
            )?;
            copies.push(copy);
            close += used;
        } else if copy_back.read(&rest[close], &mut frame).is_some() {
            close += 1;
        } else {
            break;
        }
    }
    if !matches!(op(rest.get(close)?), Some((mn!("CDB"), None)))
        || bld(rest.get(close + 1)?) != Some(opening.closing())
    {
        return None;
    }
    if writes.pending() || copy_back.pending() {
        return None;
    }
    let writes = rebased(writes.cells, start)?;
    let reads = rebased(copy_back.cells, start)?;
    let missing = missing_fb(rest[0].offset, opening.callee(), number, blocks, written);
    let args = arguments(
        writes,
        &reads,
        copies,
        Callee {
            kind: opening.callee(),
            number,
            missing: missing.as_ref(),
        },
        caller,
        blocks,
    )?;
    let form = match args.is_empty() {
        true => CallForm::Bare,
        false => CallForm::Parameters,
    };
    let target = match instance {
        Instance::Db(db) => CallTarget::Instance {
            kind: opening.callee(),
            number,
            db,
        },
        Instance::Multi => CallTarget::Local(
            caller
                .multi_instance(start, opening.callee(), number)?
                .to_owned(),
        ),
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Instance {
    /// Its own DB, opened as `OPN DI inst`, cells at their offsets.
    Db(u16),
    /// A multi-instance in the caller's instance, reopened through the DB
    /// number saved from `DINO`, cells `[AR2,P#..]` from the caller's base.
    Multi,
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
}

/// `BLD 3, = L R.0, CDB, OPN DI inst, TAR2 LD n` (`BLD 9` for an SFB) or
/// `BLD 14, = L R.0, L DINO, T LW s, CDB, OPN DI [LW s], TAR2 LD n`.
fn prelude(rest: &[Instr]) -> Option<Prelude> {
    let opening = Opening::of(bld(rest.first()?)?)?;
    let saves = |save: &Instr| {
        matches!(
            op(save),
            Some((mn!("="), Some(Operand::Bit { area: Area::L, .. })))
        )
    };
    let swaps = |cdb: &Instr| matches!(op(cdb), Some((mn!("CDB"), None)));
    let keeps =
        |tar2: &Instr| matches!(op(tar2), Some((mn!("TAR2"), Some(cell))) if local_cell(cell));
    match (opening, rest) {
        (Opening::Fb | Opening::Sfb, [_, save, cdb, open, tar2, ..]) => {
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
            (saves(save) && swaps(cdb) && keeps(tar2)).then(|| Prelude {
                opening,
                instance: Instance::Db(number),
                reopen: reopen.clone(),
                len: 5,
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
            let stashes = local_cell(stashed) && same_place(stashed, via);
            (saves(save) && loads && stashes && swaps(cdb) && keeps(tar2)).then(|| Prelude {
                opening,
                instance: Instance::Multi,
                reopen: reopen.clone(),
                len: 7,
            })
        }
        _ => None,
    }
}

/// `LAR2 P#DBX 0.0` before an FB with its own instance, `+AR2 P#54.0`
/// before a multi-instance: the byte the callee's instance starts at.
fn instance_start(instance: Instance, enter: &Instr) -> Option<u16> {
    match (instance, op(enter)?) {
        (
            Instance::Db(_),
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
    let leaves = matches!(op(leave)?, (mn!("LAR2"), Some(cell)) if local_cell(cell));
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
fn rebased(cells: BTreeMap<Cell, Operand>, start: u16) -> Option<BTreeMap<Cell, Operand>> {
    let start = start.checked_mul(8)?;
    cells
        .into_iter()
        .map(|(cell, value)| {
            let bits = cell.bits.checked_sub(start)?;
            Some((Cell { bits, ..cell }, value))
        })
        .collect()
}

fn local_cell(operand: &Operand) -> bool {
    matches!(
        operand,
        Operand::Cell { area: Area::L, .. } | Operand::Local { .. }
    )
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
    /// multi-instance, see `rebased`).
    fn instance_cell(&self, operand: &Operand) -> Option<Cell> {
        if self.di != Di::Instance {
            return None;
        }
        match (self.instance, operand) {
            (
                Instance::Db(_),
                &Operand::Bit {
                    area: Area::Di,
                    byte,
                    bit,
                },
            ) => Cell::at(byte, bit, Width::Bit),
            (
                Instance::Db(_),
                &Operand::Cell {
                    area: Area::Di,
                    width,
                    offset,
                },
            ) => Cell::at(offset, 0, width),
            (
                Instance::Multi,
                &Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    width,
                    register: AddressRegister::Ar2,
                    byte,
                    bit,
                },
            ) => Cell::at(byte, bit, width),
            _ => None,
        }
    }

    /// The caller's actual in an access the frame makes: a DI access while
    /// another DB is open through DI is that DB's, and one while the
    /// instance is open is the source's own `DIX 4.5`, which STEP 7 reads
    /// after `OPN DI` (oracle cat_call_b12 FC 712; no run reads the
    /// caller's instance so around a multi-instance); after `CDB` the
    /// caller's own instance is in DB, so `DBNO` is that instance number
    /// (oracle cat_call_io2, FB 1140) and an FB caller reaches its formals
    /// and statics as `DBX [AR2,P#..]` (oracle cat_call3 FB 600, `#in_b`).
    /// A direct DB access has no evidence and is not read.
    fn actual(&self, operand: &Operand) -> Option<Operand> {
        match (self.di, operand) {
            (Di::Instance, Operand::Register(Register::Dbno))
                if matches!(self.instance, Instance::Db(_)) =>
            {
                Some(Operand::Register(Register::Dino))
            }
            (
                Di::Instance,
                Operand::Bit { area: Area::Di, .. } | Operand::Cell { area: Area::Di, .. },
            ) => matches!(self.instance, Instance::Db(_)).then(|| operand.clone()),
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
mod tests {
    use super::*;
    use crate::{
        blocks::DbMembers,
        db_values::fixtures::cat_call_io2_db1101,
        interface::{DataType, Declaration, LocalRange, Section},
    };

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    /// FB `number` with the one formal `x` at the start of its instance.
    fn callee(section: Section, ty: DataType) -> Interface {
        Interface {
            declarations: vec![Declaration {
                name: "x".into(),
                section,
                ty,
                shape: None,
            }],
            fb_formals: [(0, "x".into())].into(),
            ..Interface::default()
        }
    }

    fn folded(bytes: &str, caller: &Interface, callee: Interface) -> Vec<String> {
        let number = 200;
        let callees = Blocks::from([(BlockKind::Fb, number, callee)]);
        crate::test_support::decode_every_prefix(&hex(bytes), caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect()
    }

    /// One frame per row, bytes and STEP 7's text from oracle run cat_call3
    /// (FC 500-517 calling FB 200-217 with instance DB 200-217, renumbered
    /// to FB 200 / DB 200 here): an FC caller whose locals have no name at
    /// the addresses used.
    #[test]
    fn stl_fb_frames_fold_into_one_call() {
        let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
        let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52";
        let close = "FB 7C 10 04";
        let rows = [
            (Section::In, DataType::Bool, "68 1D 41 50 00 00", "", "TRUE"),
            (
                Section::In,
                DataType::Bool,
                "87 14 41 50 00 00",
                "",
                "M 20.7",
            ),
            // cat_call_b12 FC 712: the source's DIX, read with the instance open.
            (
                Section::In,
                DataType::Bool,
                "00 55 00 04 41 50 00 00",
                "",
                "DIX 4.5",
            ),
            (
                Section::In,
                DataType::Bool,
                "FB 79 00 01 00 53 00 02 FB 79 00 C8 41 50 00 00",
                "",
                "DB1.DBX 2.3",
            ),
            (
                Section::In,
                DataType::Byte,
                "28 FF 7E 55 00 00",
                "",
                "B#16#FF",
            ),
            (
                Section::In,
                DataType::Word,
                "30 03 12 34 7E 56 00 00",
                "",
                "W#16#1234",
            ),
            (
                Section::In,
                DataType::Int,
                "30 03 FF FB 7E 56 00 00",
                "",
                "-5",
            ),
            (
                Section::In,
                DataType::Int,
                "7E 02 01 00 7E 56 00 00",
                "",
                "PIW 256",
            ),
            (
                Section::In,
                DataType::Real,
                "38 03 3F C0 00 00 7E 57 00 00",
                "",
                "1.500000e+00",
            ),
            (
                Section::In,
                DataType::DInt,
                "1A 0C 7E 57 00 00",
                "",
                "MD 12",
            ),
            (
                Section::Out,
                DataType::Bool,
                "",
                "00 50 00 00 DA 80",
                "Q 0.2",
            ),
            (
                Section::Out,
                DataType::Bool,
                "",
                "00 50 00 00 FB 79 00 01 41 53 00 02 FB 79 00 C8",
                "DB1.DBX 2.3",
            ),
            (
                Section::Out,
                DataType::Word,
                "",
                "7E 52 00 00 53 80",
                "QW 0",
            ),
            (
                Section::InOut,
                DataType::Int,
                "7E 62 00 14 7E 56 00 00",
                "7E 52 00 00 7E 66 00 14",
                "LW 20",
            ),
            (
                Section::InOut,
                DataType::Int,
                "FB 79 00 01 7E 52 00 04 FB 79 00 C8 7E 56 00 00",
                "7E 52 00 00 FB 79 00 01 7E 56 00 04 FB 79 00 C8",
                "DB1.DBW 4",
            ),
            (
                Section::InOut,
                DataType::Bool,
                "C2 80 41 50 00 00",
                "00 50 00 00 DA 80",
                "Q 0.2",
            ),
        ];
        let caller = Interface {
            ..Interface::default()
        };
        for (section, ty, writes, copy_back, actual) in rows {
            let bytes = format!("{prelude} {writes} {call} {copy_back} {close}");
            let text = folded(&bytes, &caller, callee(section, ty));
            let expected = format!("CALL FB 200 , DB 200 ( | x := {actual})");
            assert_eq!(text, [expected], "{bytes}");
        }
    }

    /// An FB caller reaches its own formals through AR2 in DB after `CDB`
    /// (oracle cat_call3 FB 600, `A DBX [AR2,P#0.0]` is `#in_b`); a frame
    /// without parameters is the bare call; a cell that is no formal of its
    /// width leaves the frame unfolded.
    #[test]
    fn caller_instance_bare_call_and_unknown_cells() {
        let prelude = "10 03 41 60 00 56 FB 7C FB 79 00 C8 FE 6F 00 52";
        let call = "FE 0B 84 00 00 00 75 C8 FE 6B 00 52 FB 7C 10 04";
        let fb_caller = Interface {
            instance_access: Some(crate::InstanceAccess::Ar2Relative),
            fb_formals: [(0, "in_b".into())].into(),
            fb_formal_ranges: vec![LocalRange {
                start: 0,
                end: 0,
                bit: Some(0),
                name: "in_b".into(),
                ty: DataType::Bool,
                array: None,
            }],
            ..Interface::default()
        };
        let text = folded(
            &format!("{prelude} 79 48 00 00 41 50 00 00 {call}"),
            &fb_caller,
            callee(Section::In, DataType::Bool),
        );
        assert_eq!(text, ["CALL FB 200 , DB 200 ( | x := #in_b)"]);

        let text = folded(
            &format!("{prelude} {call}"),
            &Interface::default(),
            callee(Section::In, DataType::Bool),
        );
        assert_eq!(text, ["CALL FB 200 , DB 200"]);

        // `T DIW 0` into a BYTE formal.
        let text = folded(
            &format!("{prelude} 30 03 00 05 7E 56 00 00 {call}"),
            &Interface::default(),
            callee(Section::In, DataType::Byte),
        );
        assert_eq!(text.first().map(String::as_str), Some("BLD 3"));
    }

    /// An instance's formals, one `(name, section, type, bit offset)` per row.
    fn instance(rows: &[(&str, Section, DataType, u16)]) -> Interface {
        let declarations = rows
            .iter()
            .map(|&(name, section, ty, _)| Declaration {
                name: name.into(),
                section,
                ty,
                shape: None,
            })
            .collect();
        Interface {
            declarations,
            fb_formals: rows
                .iter()
                .map(|&(name, _, _, bits)| (bits, name.into()))
                .collect(),
            ..Interface::default()
        }
    }

    /// Oracle run cat_call_sfb1: an SFB call is the FB frame opened by
    /// `BLD 9` and closed by `BLD 10`. FC 781 calls TON (SFB 4) with
    /// instance DB 70 and passes the instance's own `DB70.DBX 0.0`, so the
    /// write and the copy-back reopen the instance the frame has open;
    /// FC 784 calls PUT (SFB 15) with DB 71, whose IN_OUT ANY formals take
    /// four cells each (`ADDR_1 := P#DB6.DBX 0.0 BYTE 8`; STEP 7 shows
    /// `SD_1` by DB 6's member name, which this test's DB 6 does not have).
    #[test]
    fn sfb_frames_fold_with_any_and_own_instance() {
        let ton = instance(&[
            ("IN", Section::In, DataType::Bool, 0),
            ("PT", Section::In, DataType::Time, 16),
            ("Q", Section::Out, DataType::Bool, 48),
            ("ET", Section::Out, DataType::Time, 64),
        ]);
        let mut put = vec![
            ("REQ", Section::In, DataType::Bool, 0),
            ("ID", Section::In, DataType::Word, 16),
            ("DONE", Section::Out, DataType::Bool, 32),
            ("ERROR", Section::Out, DataType::Bool, 33),
            ("STATUS", Section::Out, DataType::Word, 48),
        ];
        let any = ["ADDR_1", "ADDR_2", "ADDR_3", "ADDR_4", "SD_1"];
        put.extend(
            (0..)
                .zip(any)
                .map(|(i, name)| (name, Section::InOut, DataType::Any, 64 + i * 80)),
        );
        let rows = [
            (
                4,
                ton,
                "10 09 41 60 00 08 FB 7C FB 79 00 46 FE 6F 00 04 \
                 FB 79 00 46 00 50 00 00 FB 79 00 46 41 50 00 00 \
                 FE 0B 84 00 00 00 FB 76 00 04 FE 6B 00 04 \
                 00 50 00 06 FB 79 00 46 41 50 00 06 FB 79 00 46 \
                 7E 53 00 08 FB 79 00 06 7E 57 00 00 FB 79 00 46 FB 7C 10 0A",
                "CALL SFB 4 , DB 70 ( | IN := DB70.DBX 0.0, | Q := DB70.DBX 6.0, | \
                 ET := DB6.DBD 0)",
            ),
            (
                15,
                instance(&put),
                "10 09 41 60 00 08 FB 7C FB 79 00 47 FE 6F 00 04 \
                 80 00 41 50 00 00 30 03 00 03 7E 56 00 02 \
                 30 00 10 02 7E 56 00 08 30 03 00 08 7E 56 00 0A \
                 30 03 00 06 7E 56 00 0C 38 04 84 00 00 00 7E 57 00 0E \
                 30 00 10 02 7E 56 00 30 30 03 00 02 7E 56 00 32 \
                 30 03 00 06 7E 56 00 34 38 04 84 00 00 00 7E 57 00 36 \
                 FE 0B 84 00 00 00 FB 76 00 0F FE 6B 00 04 \
                 00 50 00 04 FB 79 00 47 41 50 00 04 FB 79 00 47 \
                 00 51 00 04 9A 00 7E 52 00 06 13 1E FB 7C 10 0A",
                "CALL SFB 15 , DB 71 ( | REQ := M 0.0, | ID := W#16#3, | \
                 DONE := DB71.DBX 4.0, | ERROR := M 0.2, | STATUS := MW 30, | \
                 ADDR_1 := P#DB6.DBX 0.0 BYTE 8, | SD_1 := P#DB6.DBX 0.0 BYTE 2)",
            ),
        ];
        for (number, callee, bytes, expected) in rows {
            let callees = Blocks::from([(BlockKind::Sfb, number, callee)]);
            let text: Vec<_> = crate::test_support::decode_every_prefix(
                &hex(bytes),
                &Interface::default(),
                &callees,
            )
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect();
            assert_eq!(text, [expected], "SFB {number}");
        }
    }

    /// Oracle run cat_call_p4 FC 792: an FC passes its own ANY temporary to
    /// the IN_OUT ANY of an SFB instance by copying its ten bytes, and STEP 7
    /// shows the temporary itself.
    #[test]
    fn an_any_temporary_copied_whole_is_the_actual() {
        let brcv = instance(&[
            ("EN_R", Section::In, DataType::Bool, 0),
            ("ID", Section::In, DataType::Word, 16),
            ("RD_1", Section::InOut, DataType::Any, 96),
        ]);
        let caller = Interface {
            local_ranges: [("a", DataType::Any, 0, 10), ("len", DataType::Word, 10, 2)]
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
        let callees = Blocks::from([(BlockKind::Sfb, 13, brcv)]);
        let bytes = "10 09 41 60 00 10 FB 7C FB 79 00 50 FE 6F 00 0C \
                     7E 63 00 00 7E 57 00 0C 7E 63 00 04 7E 57 00 10 \
                     7E 62 00 08 7E 56 00 14 \
                     FE 0B 84 00 00 00 FB 76 00 0D FE 6B 00 0C FB 7C 10 0A";
        let text: Vec<_> = crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
            .iter()
            .map(|i| i.text().replace('\n', " | "))
            .collect();
        assert_eq!(text, ["CALL SFB 13 , DB 80 ( | RD_1 := #a)"]);
    }

    /// Oracle run cat_call_fbany: FC 760-779 call FB 140 (`x : ANY`,
    /// `p : POINTER`, `k : INT`, all IN) with DB 140, writing an ANY as four
    /// cells and a POINTER as two, in the order an FC stages them. The
    /// DB 6 here has no members, so STEP 7's `DB6.f` is its ANY.
    #[test]
    fn fb_any_and_pointer_inputs_fold() {
        let prelude = "10 03 41 60 00 0C FB 7C FB 79 00 8C FE 6F 00 08";
        let call = "FE 0B 84 00 00 00 75 8C FE 6B 00 08 FB 7C 10 04";
        let rows = [
            (
                "30 00 10 02 7E 56 00 00 30 03 00 02 7E 56 00 02 \
                 30 03 00 06 7E 56 00 04 38 04 84 00 00 00 7E 57 00 06",
                "x := P#DB6.DBX 0.0 BYTE 2",
            ),
            (
                "30 03 00 00 7E 56 00 0A 38 04 83 00 00 60 7E 57 00 0C",
                "p := P#M 12.0",
            ),
            (
                "30 00 10 02 7E 56 00 00 30 03 00 02 7E 56 00 02 \
                 30 03 00 06 7E 56 00 04 38 04 84 00 00 00 7E 57 00 06 \
                 30 03 00 00 7E 56 00 0A 38 04 83 00 00 20 7E 57 00 0C \
                 30 03 00 07 7E 56 00 10",
                "x := P#DB6.DBX 0.0 BYTE 2, | p := P#M 4.0, | k := 7",
            ),
        ];
        let fb140 = instance(&[
            ("x", Section::In, DataType::Any, 0),
            ("p", Section::In, DataType::Pointer, 80),
            ("k", Section::In, DataType::Int, 128),
        ]);
        let callees = Blocks::from([(BlockKind::Fb, 140, fb140)]);
        for (writes, actuals) in rows {
            let bytes = hex(&format!("{prelude} {writes} {call}"));
            let text: Vec<_> =
                crate::test_support::decode_every_prefix(&bytes, &Interface::default(), &callees)
                    .iter()
                    .map(|i| i.text().replace('\n', " | "))
                    .collect();
            assert_eq!(text, [format!("CALL FB 140 , DB 140 ( | {actuals})")]);
        }
    }

    /// Oracle run cat_call_b14: FB 858-862 call `inst : FB 400`, the
    /// multi-instance at byte 54 of their instance, with FB 400's
    /// `a : BOOL` (IN), `b : INT` (IN), `c : BOOL` (OUT), `d : INT`
    /// (IN_OUT); without a static of that FB at that byte the frame stays.
    #[test]
    fn multi_instance_frames_fold_into_one_call() {
        let prelude = "10 0E 41 60 00 58 FB 4D 7E 66 00 56 FB 7C FB 69 00 56 FE 6F 00 52";
        let call = "FE 0A 01 B0 FB 72 01 90 FE 6B 00 52";
        let close = "FB 7C 10 0F";
        let rows = [
            (
                "80 01 79 DA 01 B0 12 0A BE 5E 01 C0 12 0C BE 5E 01 E0",
                "79 58 01 D0 98 02 BE 5A 01 E0 13 0C",
                ["M 1.0", "MW 10", "M 2.0", "MW 12"],
            ),
            (
                "79 48 00 00 79 DA 01 B0 BE 4A 00 20 BE 5E 01 C0 BE 4A 01 40 BE 5E 01 E0",
                "79 58 01 D0 79 CA 00 90 BE 5A 01 E0 BE 4E 01 40",
                ["#in_b", "#in_i", "#out_b", "#io_i"],
            ),
            (
                "FB 79 00 01 00 50 00 00 FB 69 00 56 79 DA 01 B0 \
                 FB 79 00 01 7E 52 00 02 FB 69 00 56 BE 5E 01 C0 \
                 FB 79 00 01 7E 52 00 06 FB 69 00 56 BE 5E 01 E0",
                "79 58 01 D0 FB 79 00 01 41 50 00 04 FB 69 00 56 \
                 BE 5A 01 E0 FB 79 00 01 7E 56 00 06 FB 69 00 56",
                ["DB1.DBX 0.0", "DB1.DBW 2", "DB1.DBX 4.0", "DB1.DBW 6"],
            ),
        ];
        let formal = |name: &str, section, ty| Declaration {
            name: name.into(),
            section,
            ty,
            shape: None,
        };
        let fb400 = Interface {
            declarations: vec![
                formal("a", Section::In, DataType::Bool),
                formal("b", Section::In, DataType::Int),
                formal("c", Section::Out, DataType::Bool),
                formal("d", Section::InOut, DataType::Int),
            ],
            fb_formals: [
                (0, "a".into()),
                (16, "b".into()),
                (32, "c".into()),
                (48, "d".into()),
            ]
            .into(),
            ..Interface::default()
        };
        let caller = |fb: &str| Interface {
            instance_access: Some(crate::InstanceAccess::Ar2Relative),
            fb_formals: [
                (0, "in_b".into()),
                (32, "in_i".into()),
                (144, "out_b".into()),
                (320, "io_i".into()),
            ]
            .into(),
            fb_formal_ranges: vec![
                LocalRange {
                    start: 0,
                    end: 0,
                    bit: Some(0),
                    name: "in_b".into(),
                    ty: DataType::Bool,
                    array: None,
                },
                LocalRange {
                    start: 4,
                    end: 6,
                    bit: None,
                    name: "in_i".into(),
                    ty: DataType::Int,
                    array: None,
                },
                LocalRange {
                    start: 18,
                    end: 18,
                    bit: Some(0),
                    name: "out_b".into(),
                    ty: DataType::Bool,
                    array: None,
                },
                LocalRange {
                    start: 40,
                    end: 42,
                    bit: None,
                    name: "io_i".into(),
                    ty: DataType::Int,
                    array: None,
                },
            ],
            type_names: [
                ("in_b".into(), "BOOL".into()),
                ("in_i".into(), "INT".into()),
                ("out_b".into(), "BOOL".into()),
                ("io_i".into(), "INT".into()),
                ("inst".into(), fb.into()),
            ]
            .into(),
            fb_static_base: Some(54 * 8),
            fb_static_ranges: vec![LocalRange {
                bit: None,
                start: 0,
                end: 8,
                name: "inst".into(),
                ty: DataType::PointerStruct,
                array: None,
            }],
            ..Interface::default()
        };
        let callees = Blocks::from([(BlockKind::Fb, 400, fb400)]);
        for (writes, copy_back, [a, b, c, d]) in rows {
            let bytes = hex(&format!("{prelude} {writes} {call} {copy_back} {close}"));
            let text = |caller| -> Vec<String> {
                crate::test_support::decode_every_prefix(&bytes, &caller, &callees)
                    .iter()
                    .map(|i| i.text().replace('\n', " | "))
                    .collect()
            };
            let expected = format!("CALL #inst ( | a := {a}, | b := {b}, | c := {c}, | d := {d})");
            assert_eq!(text(caller("FB 400")), [expected]);
            assert_eq!(
                text(caller("FB 401")).first().map(String::as_str),
                Some("BLD 14")
            );
        }
    }

    /// Oracle run sfbinst1, FB 1670: `CALL #t` of `t : SFB 4` at byte 8 of
    /// its instance opens with `BLD 16` and closes with `BLD 17`; the bytes
    /// are the whole code and interface subblocks.
    #[test]
    fn a_multi_instance_sfb_frame_folds_into_one_call() {
        let code = hex(
            "10 10 41 60 00 06 FB 4D 7E 66 00 04 FB 7C FB 69 00 04 FE 6F 00 00 \
             79 48 00 00 79 DA 00 40 38 03 00 00 07 D0 BE 5F 00 50 FE 0A 00 40 \
             FB 76 00 04 FE 6B 00 00 FB 7C 10 11 79 58 00 70 79 DA 00 20 65 00",
        );
        let mut caller = Interface::from_ssbpart(&hex(
            "01 00 00 20 00 00 00 01 01 05 01 01 02 05 04 1B 04 00 11 04 07 01 01 \
             0B 01 01 02 0B 02 02 04 0B 04 0B 04 01 04 04 04 00",
        ));
        caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
        crate::name_instances(&mut caller, &Blocks::default());
        let text: Vec<_> =
            crate::test_support::decode_every_prefix(&code, &caller, &Blocks::default())
                .iter()
                .map(|instruction| instruction.text().replace('\n', " | "))
                .collect();
        assert_eq!(
            text,
            [
                "CALL #STAT4 ( | IN := #IN0, | PT := T#2S)",
                "A #STAT4.Q",
                "= #OUT2",
            ]
        );
    }

    /// Oracle run cat_call_io2: FB 1110 has the composite IN_OUT formals
    /// `u : UDT 1100`, `s : STRUCT`, `a : ARRAY`, `i_dt : DATE_AND_TIME`,
    /// each a POINTER in its instance (DIW 0 / DID 2, 6, 12, 18). FC 1130
    /// passes the members of DB 1101, FC 1131 its temporaries, FB 1142 the
    /// members again to the multi-instance `inst`; the bytes are the whole
    /// code subblock of each.
    #[test]
    fn composite_inout_frames_fold_into_one_call() {
        let rows = [
            (
                "FC 1130",
                "10 03 41 60 00 04 FB 7C FB 79 04 60 FE 6F 00 00 30 03 04 4D 7E 56 00 00 38 04 84 00 00 10 7E 57 00 02 30 03 04 4D 7E 56 00 06 38 04 84 00 00 50 7E 57 00 08 30 03 04 4D 7E 56 00 0C 38 04 84 00 00 70 7E 57 00 0E 30 03 04 4D 7E 56 00 12 38 04 84 00 01 10 7E 57 00 14 FE 0B 84 00 00 00 FB 72 04 56 FE 6B 00 00 FB 7C 10 04 65 00",
                "CALL FB 1110 , DB 1120 ( | u := DB1101.m_u, | s := DB1101.m_s, | a := DB1101.m_arr, | i_dt := DB1101.m_dt)",
            ),
            (
                "FC 1131",
                "10 03 41 60 00 20 FB 7C FB 79 04 60 FE 6F 00 1C 30 03 00 00 7E 56 00 00 38 04 87 00 00 00 7E 57 00 02 30 03 00 00 7E 56 00 06 38 04 87 00 00 40 7E 57 00 08 30 03 00 00 7E 56 00 0C 38 04 87 00 00 60 7E 57 00 0E 30 03 00 00 7E 56 00 12 38 04 87 00 00 A0 7E 57 00 14 FE 0B 84 00 00 00 FB 72 04 56 FE 6B 00 1C FB 7C 10 04 65 00",
                "CALL FB 1110 , DB 1120 ( | u := #t_u, | s := #t_s, | a := #t_a, | i_dt := #t_dt)",
            ),
            (
                "FB 1142",
                "10 0E 41 60 00 06 FB 4D 7E 66 00 04 FB 7C FB 69 00 04 FE 6F 00 00 30 03 04 4D BE 5E 00 00 38 04 84 00 00 10 BE 5F 00 10 30 03 04 4D BE 5E 00 30 38 04 84 00 00 50 BE 5F 00 40 30 03 04 4D BE 5E 00 60 38 04 84 00 00 70 BE 5F 00 70 30 03 04 4D BE 5E 00 90 38 04 84 00 01 10 BE 5F 00 A0 FE 0A 00 00 FB 72 04 56 FE 6B 00 00 FB 7C 10 0F 65 00",
                "CALL #inst ( | u := DB1101.m_u, | s := DB1101.m_s, | a := DB1101.m_arr, | i_dt := DB1101.m_dt)",
            ),
            (
                "FB 1140",
                "10 03 41 60 00 04 FB 7C FB 79 04 60 FE 6F 00 00 FB 4C 7E 56 00 00 FE 0A 00 00 FE 0D FE 6B 00 00 7E 57 00 02 FB 4C 7E 56 00 06 FE 0A 00 40 FE 0D FE 6B 00 00 7E 57 00 08 FB 4C 7E 56 00 0C FE 0A 00 60 FE 0D FE 6B 00 00 7E 57 00 0E FB 4C 7E 56 00 12 FE 0A 00 A0 FE 0D FE 6B 00 00 7E 57 00 14 FE 0B 84 00 00 00 FB 72 04 56 FE 6B 00 00 FB 7C 10 04 65 00",
                "CALL FB 1110 , DB 1120 ( | u := #t_u, | s := #t_s, | a := #t_a, | i_dt := #t_dt)",
            ),
            (
                "FB 1044",
                "10 03 41 60 00 04 FB 7C FB 79 03 FC FE 6F 00 00 FB 4C 7E 56 00 18 FE 0A 00 60 FE 0D FE 6B 00 00 7E 57 00 1A FE 0B 84 00 00 00 FB 72 03 F2 FE 6B 00 00 FB 7C 10 04 65 00",
                "CALL FB 1010 , DB 1020 ( | a := #s_a)",
            ),
        ];
        let formal = |name: &str, ty| Declaration {
            name: name.into(),
            section: Section::InOut,
            ty,
            shape: None,
        };
        let fb1110 = Interface {
            declarations: vec![
                formal("u", DataType::Struct),
                formal("s", DataType::Struct),
                formal("a", DataType::Array),
                formal("i_dt", DataType::DateAndTime),
            ],
            fb_formals: [
                (0, "u".into()),
                (48, "s".into()),
                (96, "a".into()),
                (144, "i_dt".into()),
            ]
            .into(),
            ..Interface::default()
        };
        let fb1010 = Interface {
            declarations: vec![formal("a", DataType::Array)],
            fb_formals: [(24 * 8, "a".into())].into(),
            ..Interface::default()
        };
        let temp = |name: &str, ty, start, size| LocalRange {
            bit: None,
            start,
            end: start + size,
            name: name.into(),
            ty,
            array: None,
        };
        let mut callees = Blocks::from([(BlockKind::Fb, 1110, fb1110)]);
        callees.insert_interface(BlockKind::Fb, 1010, fb1010);
        callees.insert_data_block(1101, DbMembers::Declared(cat_call_io2_db1101().members));
        for (name, bytes, expected) in rows {
            let mut caller = match name {
                "FC 1131" => Interface {
                    local_ranges: vec![
                        temp("t_u", DataType::Struct, 0, 8),
                        temp("t_s", DataType::Struct, 8, 4),
                        temp("t_a", DataType::Array, 12, 8),
                        temp("t_dt", DataType::DateAndTime, 20, 8),
                    ],
                    ..Interface::default()
                },
                "FB 1142" => Interface {
                    fb_static_base: Some(0),
                    fb_static_ranges: vec![temp("inst", DataType::PointerStruct, 0, 24)],
                    type_names: [("inst".into(), "FB 1110".into())].into(),
                    ..Interface::default()
                },
                "FB 1140" => Interface {
                    fb_static_base: Some(0),
                    fb_static_ranges: vec![
                        temp("t_u", DataType::Struct, 0, 8),
                        temp("t_s", DataType::Struct, 8, 4),
                        temp("t_a", DataType::Array, 12, 8),
                        temp("t_dt", DataType::DateAndTime, 20, 8),
                    ],
                    ..Interface::default()
                },
                "FB 1044" => Interface {
                    fb_static_base: Some(0),
                    fb_static_ranges: vec![
                        temp("s_u", DataType::Struct, 0, 6),
                        temp("s_s", DataType::Struct, 6, 6),
                        temp("s_a", DataType::Array, 12, 8),
                    ],
                    ..Interface::default()
                },
                _ => Interface::default(),
            };
            if name.starts_with("FB ") {
                caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
            }
            let text: Vec<_> =
                crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
                    .iter()
                    .map(|i| i.text().replace('\n', " | "))
                    .collect();
            assert_eq!(text, [expected], "{name}");
        }
    }

    /// Oracle cat_call_io2 FC 1132–1136: compiler BLKMOVs stage IN and OUT
    /// ANYs in V locals and call SFC 20 inside the FB frame.
    #[test]
    fn composite_in_and_out_copy_frames_fold_into_one_call() {
        let rows = [
            (
                "FC 1132",
                "10 03 41 60 00 04 FB 7C FB 79 04 61 FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 08 7E 66 00 09 30 03 04 4D 7E 66 00 0B 38 04 84 00 00 10 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 08 7E 66 00 13 30 03 04 61 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 FE 0B 84 00 00 00 FB 72 04 57 FE 6B 00 00 FB 7C 10 04 65 00",
                "CALL FB 1111 , DB 1121 ( | i_u := DB1101.m_u)",
            ),
            (
                "FC 1133",
                "10 03 41 60 00 20 FB 7C FB 79 04 61 FE 6F 00 1C 10 0B 30 00 10 02 7E 66 00 23 30 03 00 08 7E 66 00 25 30 03 00 00 7E 66 00 27 38 04 87 00 00 00 7E 67 00 29 30 00 10 02 7E 66 00 2D 30 03 00 08 7E 66 00 2F 30 03 04 61 7E 66 00 31 38 04 84 00 00 00 7E 67 00 33 FB 74 00 14 70 0B 00 08 87 00 01 18 87 00 01 08 87 00 01 68 FE 0B 84 00 00 00 FB 72 04 57 FE 6B 00 1C FB 7C 10 04 65 00",
                "CALL FB 1111 , DB 1121 ( | i_u := #t_u)",
            ),
            (
                "FC 1134",
                "10 03 41 60 00 04 FB 7C FB 79 04 62 FE 6F 00 00 FE 0B 84 00 00 00 FB 72 04 58 FE 6B 00 00 10 0B 70 06 7E 66 00 1B 30 00 10 02 7E 66 00 07 30 03 00 04 7E 66 00 09 30 03 04 62 7E 66 00 0B 38 04 84 00 00 00 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 04 7E 66 00 13 30 03 04 4D 7E 66 00 15 38 04 84 00 00 50 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 7E 62 00 1B 70 07 FB 7C 10 04 65 00",
                "CALL FB 1112 , DB 1122 ( | o_s := DB1101.m_s)",
            ),
            (
                "FC 1135",
                "10 03 41 60 00 20 FB 7C FB 79 04 62 FE 6F 00 1C FE 0B 84 00 00 00 FB 72 04 58 FE 6B 00 1C 10 0B 70 06 7E 66 00 37 30 00 10 02 7E 66 00 23 30 03 00 04 7E 66 00 25 30 03 04 62 7E 66 00 27 38 04 84 00 00 00 7E 67 00 29 30 00 10 02 7E 66 00 2D 30 03 00 04 7E 66 00 2F 30 03 00 00 7E 66 00 31 38 04 87 00 00 40 7E 67 00 33 FB 74 00 14 70 0B 00 08 87 00 01 18 87 00 01 08 87 00 01 68 7E 62 00 37 70 07 FB 7C 10 04 65 00",
                "CALL FB 1112 , DB 1122 ( | o_s := #t_s)",
            ),
            (
                "FC 1136",
                "10 03 41 60 00 04 FB 7C FB 79 04 63 FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 0C 7E 66 00 09 30 03 04 4D 7E 66 00 0B 38 04 84 00 00 B0 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 0C 7E 66 00 13 30 03 04 63 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 FE 0B 84 00 00 00 FB 72 04 59 FE 6B 00 00 FB 7C 10 04 65 00",
                "CALL FB 1113 , DB 1123 ( | i_str := DB1101.m_str)",
            ),
        ];
        let formal = |name: &str, section, ty| Declaration {
            name: name.into(),
            section,
            ty,
            shape: None,
        };
        let mut callees = Blocks::from([
            (
                BlockKind::Fb,
                1111,
                Interface {
                    declarations: vec![formal("i_u", Section::In, DataType::Struct)],
                    fb_formals: [(0, "i_u".into())].into(),
                    ..Interface::default()
                },
            ),
            (
                BlockKind::Fb,
                1112,
                Interface {
                    declarations: vec![formal("o_s", Section::Out, DataType::Struct)],
                    fb_formals: [(0, "o_s".into())].into(),
                    ..Interface::default()
                },
            ),
            (
                BlockKind::Fb,
                1113,
                Interface {
                    declarations: vec![formal("i_str", Section::In, DataType::String)],
                    fb_formals: [(0, "i_str".into())].into(),
                    ..Interface::default()
                },
            ),
        ]);
        callees.insert_data_block(1101, DbMembers::Declared(cat_call_io2_db1101().members));
        let temp = |name: &str, ty, start, size| LocalRange {
            bit: None,
            start,
            end: start + size,
            name: name.into(),
            ty,
            array: None,
        };
        for (name, bytes, expected) in rows {
            let mut caller = match name {
                "FC 1133" => Interface {
                    local_ranges: vec![temp("t_u", DataType::Struct, 0, 8)],
                    ..Interface::default()
                },
                "FC 1135" => Interface {
                    local_ranges: vec![temp("t_s", DataType::Struct, 8, 4)],
                    ..Interface::default()
                },
                _ => Interface::default(),
            };
            if name.starts_with("FB ") {
                caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
            }
            let text: Vec<_> =
                crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
                    .iter()
                    .map(|instruction| instruction.text().replace('\n', " | "))
                    .collect();
            assert_eq!(text, [expected], "{name}");
        }
    }

    /// Oracle run cat_call_io1: one frame with an IN copy, composite IN_OUT
    /// pointers, an elementary IN_OUT through `OPN DI <actual DB>`, the
    /// OUT copy with the status word saved around it, and the elementary
    /// IN_OUT copied back. FB 1010 (i_u IN, o_s OUT, u, s, a, n IN_OUT at
    /// instance bytes 0, 8, 12, 18, 24, 30) is called by FC 1030 (first
    /// network) and FB 1042 (`inst`, a multi-instance at byte 0); FB 1011
    /// (i_str IN, o_str OUT, i_dt IN_OUT at 0, 12, 24) by FC 1032. DB 1001
    /// has the layout of DB 1101 of cat_call_io2.
    #[test]
    fn composite_copies_with_inout_pointers_fold_into_one_call() {
        let rows = [
            (
                "FC 1030",
                "10 03 41 60 00 04 FB 7C FB 79 03 FC FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 08 7E 66 00 09 30 03 03 E9 7E 66 00 0B 38 04 84 00 00 10 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 08 7E 66 00 13 30 03 03 FC 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 30 03 03 E9 7E 56 00 0C 38 04 84 00 00 10 7E 57 00 0E 30 03 03 E9 7E 56 00 12 38 04 84 00 00 50 7E 57 00 14 30 03 03 E9 7E 56 00 18 38 04 84 00 00 70 7E 57 00 1A FB 79 03 E9 7E 52 00 2A FB 79 03 FC 7E 56 00 1E FE 0B 84 00 00 00 FB 72 03 F2 FE 6B 00 00 10 0B 70 06 7E 66 00 1B 30 00 10 02 7E 66 00 07 30 03 00 04 7E 66 00 09 30 03 03 FC 7E 66 00 0B 38 04 84 00 00 40 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 04 7E 66 00 13 30 03 03 E9 7E 66 00 15 38 04 84 00 00 50 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 7E 62 00 1B 70 07 7E 52 00 1E FB 79 03 E9 7E 56 00 2A FB 79 03 FC FB 7C 10 04",
                "CALL FB 1010 , DB 1020 ( | i_u := DB1001.m_u, | o_s := DB1001.m_s, | u := DB1001.m_u, | s := DB1001.m_s, | a := DB1001.m_arr, | n := DB1001.DBW 42)",
            ),
            (
                "FC 1032",
                "10 03 41 60 00 04 FB 7C FB 79 03 FE FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 07 30 03 00 0C 7E 66 00 09 30 03 03 E9 7E 66 00 0B 38 04 84 00 00 B0 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 0C 7E 66 00 13 30 03 03 FE 7E 66 00 15 38 04 84 00 00 00 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 30 03 03 E9 7E 56 00 18 38 04 84 00 01 10 7E 57 00 1A FE 0B 84 00 00 00 FB 72 03 F3 FE 6B 00 00 10 0B 70 06 7E 66 00 1B 30 00 10 02 7E 66 00 07 30 03 00 0C 7E 66 00 09 30 03 03 FE 7E 66 00 0B 38 04 84 00 00 60 7E 67 00 0D 30 00 10 02 7E 66 00 11 30 03 00 0C 7E 66 00 13 30 03 03 E9 7E 66 00 15 38 04 84 00 00 B0 7E 67 00 17 FB 74 00 14 70 0B 00 08 87 00 00 38 87 00 00 28 87 00 00 88 7E 62 00 1B 70 07 FB 7C 10 04 65 00",
                "CALL FB 1011 , DB 1022 ( | i_str := DB1001.m_str, | o_str := DB1001.m_str, | i_dt := DB1001.m_dt)",
            ),
            (
                "FB 1042",
                "10 0E 41 60 00 06 FB 4D 7E 66 00 04 FB 7C FB 69 00 04 FE 6F 00 00 10 0B 30 00 10 02 7E 66 00 09 30 03 00 08 7E 66 00 0B 30 03 03 E9 7E 66 00 0D 38 04 84 00 00 10 7E 67 00 0F 30 00 10 02 7E 66 00 13 30 03 00 08 7E 66 00 15 FB 4D 7E 66 00 17 FE 0A 00 00 FE 0D FE 6B 00 00 7E 67 00 19 FB 74 00 14 70 0B 00 08 87 00 00 48 87 00 00 38 87 00 00 98 30 03 03 E9 BE 5E 00 60 38 04 84 00 00 10 BE 5F 00 70 30 03 03 E9 BE 5E 00 90 38 04 84 00 00 50 BE 5F 00 A0 30 03 03 E9 BE 5E 00 C0 38 04 84 00 00 70 BE 5F 00 D0 FB 79 03 E9 7E 52 00 2A FB 69 00 04 BE 5E 00 F0 FE 0A 00 00 FB 72 03 F2 FE 6B 00 00 10 0B 70 06 7E 66 00 09 30 00 10 02 7E 66 00 0B 30 03 00 04 7E 66 00 0D FB 4D 7E 66 00 0F FE 0A 00 40 FE 0D FE 6B 00 00 7E 67 00 11 30 00 10 02 7E 66 00 15 30 03 00 04 7E 66 00 17 30 03 03 E9 7E 66 00 19 38 04 84 00 00 50 7E 67 00 1B FB 74 00 14 70 0B 00 08 87 00 00 58 87 00 00 38 87 00 00 A8 7E 62 00 09 70 07 BE 5A 00 F0 FB 79 03 E9 7E 56 00 2A FB 69 00 04 FB 7C 10 0F 65 00",
                "CALL #inst ( | i_u := DB1001.m_u, | o_s := DB1001.m_s, | u := DB1001.m_u, | s := DB1001.m_s, | a := DB1001.m_arr, | n := DB1001.DBW 42)",
            ),
        ];
        let formal = |name: &str, section, ty| Declaration {
            name: name.into(),
            section,
            ty,
            shape: None,
        };
        let fb1010 = Interface {
            declarations: vec![
                formal("i_u", Section::In, DataType::Struct),
                formal("o_s", Section::Out, DataType::Struct),
                formal("u", Section::InOut, DataType::Struct),
                formal("s", Section::InOut, DataType::Struct),
                formal("a", Section::InOut, DataType::Array),
                formal("n", Section::InOut, DataType::Int),
            ],
            fb_formals: [
                (0, "i_u".into()),
                (64, "o_s".into()),
                (96, "u".into()),
                (144, "s".into()),
                (192, "a".into()),
                (240, "n".into()),
            ]
            .into(),
            ..Interface::default()
        };
        let fb1011 = Interface {
            declarations: vec![
                formal("i_str", Section::In, DataType::String),
                formal("o_str", Section::Out, DataType::String),
                formal("i_dt", Section::InOut, DataType::DateAndTime),
            ],
            fb_formals: [
                (0, "i_str".into()),
                (96, "o_str".into()),
                (192, "i_dt".into()),
            ]
            .into(),
            ..Interface::default()
        };
        let mut callees = Blocks::from([(BlockKind::Fb, 1010, fb1010)]);
        callees.insert_interface(BlockKind::Fb, 1011, fb1011);
        callees.insert_data_block(1001, DbMembers::Declared(cat_call_io2_db1101().members));
        for (name, bytes, expected) in rows {
            let caller = match name {
                "FB 1042" => Interface {
                    instance_access: Some(crate::InstanceAccess::Ar2Relative),
                    fb_static_base: Some(0),
                    fb_static_ranges: vec![LocalRange {
                        bit: None,
                        start: 0,
                        end: 32,
                        name: "inst".into(),
                        ty: DataType::PointerStruct,
                        array: None,
                    }],
                    type_names: [("inst".into(), "FB 1010".into())].into(),
                    ..Interface::default()
                },
                _ => Interface::default(),
            };
            let text: Vec<_> =
                crate::test_support::decode_every_prefix(&hex(bytes), &caller, &callees)
                    .iter()
                    .map(|instruction| instruction.text().replace('\n', " | "))
                    .collect();
            assert_eq!(text, [expected], "{name}");
            // The status word restored from another cell than it was saved
            // to is no copy of the frame; nothing is folded.
            let broken = bytes
                .replace("7E 62 00 1B 70 07", "7E 62 00 1D 70 07")
                .replace("7E 62 00 09 70 07", "7E 62 00 0B 70 07");
            let text = crate::test_support::decode_every_prefix(&hex(&broken), &caller, &callees);
            assert!(
                text.iter()
                    .all(|instruction| instruction.text() != expected),
                "{name}"
            );
        }
    }
}
