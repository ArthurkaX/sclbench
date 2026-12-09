//! The pointers to STRUCT parameters of FCs: the callee's prologue that
//! loads AR1 with the pointer to its formal's actual, and the caller's
//! pointer to its actual staged in scratch.

use crate::frame::{Aggregate, Aggregates, BlockType, Frame, Home, Memory, Pointee};
use crate::machine::{BitCell, Cell, Place as ActualPlace, Pointed, Space, Step, Through};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, Constant, IndirectTarget, Instr, InstrKind, Operand,
    ParameterRef, Register, Section, Width, mn,
};
use std::collections::{BTreeMap, BTreeSet};

/// The prologue of an access to a STRUCT formal of an FC, as one step.
pub(super) struct Binding {
    /// How many instructions it takes.
    pub(super) len: usize,
    pub(super) formal: usize,
    pub(super) scratch: u16,
    pub(super) keeps: bool,
    /// The pointer of an element read after the formal's member, spilled
    /// to a scratch double word before the prologue.
    pub(super) spill: Option<Spill>,
    /// Whether it ends with AR1 at the actual; without, the actual's area
    /// pointer stays in ACCU1 for the code to add an element's offset to.
    pub(super) loads_ar1: bool,
}

/// Where the prologue takes an element's pointer it spills from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spill {
    /// `TAK; T LD n; TAK` after `L P##s; LAR1`: ACCU1 before the prologue.
    Accu1(u16),
    /// `TAK; T LW n; TAK` after `L P##s; LAR1`: the ACCU1 value of a word
    /// the compiler holds in a scratch word while the prologue loads the
    /// DB number through ACCU1 (oracle lq17a FC43001, FC43021, `res :=
    /// tbi[k] - WORD_TO_INT(w)`).
    Held(u16),
    /// `TAR1 LD n` after `L P##s`: AR1 before the prologue.
    Ar1(u16),
}

/// An instruction of a formal's prologue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Prologue {
    /// `L P##s`: the formal by its place among the formals.
    Pointer(usize),
    Lar1,
    Tak,
    /// `L W [AR1,P#0.0]`: the DB number of the actual's pointer.
    DbNumber,
    /// `T LW n`.
    Keep(u16),
    /// `T LD n`.
    Spill(u16),
    /// `TAR1 LD n`.
    SpillAr1(u16),
    /// `OPN DB [LW n]`.
    Open(u16),
    /// `L D [AR1,P#2.0]`: the area pointer of the actual.
    Address,
    /// `L DIW [AR2,P#n.0]`: the DB number of the pointer an FB's instance
    /// keeps at byte `n`.
    KeptDbNumber(u16),
    /// `L DID [AR2,P#n.0]`: the area pointer of the pointer the instance
    /// keeps at byte `n - 2`.
    KeptAddress(u16),
    Other,
}

/// Where the prologue takes the pointer to the actual from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PointerFrom {
    /// An FC's parameter, by the formal's place among the formals.
    Parameter(usize),
    /// An FB's instance, at a byte.
    Instance(u16),
}

impl Prologue {
    pub(super) fn of(instruction: &Instr) -> Self {
        let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
            return Prologue::Other;
        };
        let through = |width, byte| Operand::RegisterIndirect {
            area: None,
            width,
            register: AddressRegister::Ar1,
            byte,
            bit: 0,
        };
        let kept = |width| match *operand.as_ref()? {
            Operand::RegisterIndirect {
                area: Some(Area::Di),
                register: AddressRegister::Ar2,
                width: found,
                byte,
                bit: 0,
            } if found == width => Some(byte),
            _ => None,
        };
        if *mnemonic == mn!("L") {
            if let Some(byte) = kept(Width::Word) {
                return Prologue::KeptDbNumber(byte);
            }
            if let Some(byte) = kept(Width::Dword) {
                return Prologue::KeptAddress(byte);
            }
        }
        match (*mnemonic, operand.as_ref()) {
            (mn!("L"), Some(Operand::PointerTo(formal))) => match **formal {
                Operand::Parameter(ParameterRef::CallFormal { index }) => Prologue::Pointer(index),
                _ => Prologue::Other,
            },
            (mn!("LAR1"), None) => Prologue::Lar1,
            (mn!("TAK"), None) => Prologue::Tak,
            (mn!("L"), Some(operand)) if *operand == through(Width::Word, 0) => Prologue::DbNumber,
            (mn!("L"), Some(operand)) if *operand == through(Width::Dword, 2) => Prologue::Address,
            (
                mn!("T"),
                Some(Operand::Local {
                    width: Width::Word,
                    offset,
                }),
            ) => Prologue::Keep(*offset),
            (
                mn!("T"),
                Some(Operand::Local {
                    width: Width::Dword,
                    offset,
                }),
            ) => Prologue::Spill(*offset),
            (
                mn!("TAR1"),
                Some(Operand::Local {
                    width: Width::Dword,
                    offset,
                }),
            ) => Prologue::SpillAr1(*offset),
            (
                mn!("OPN"),
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Db),
                    via,
                }),
            ) => match **via {
                Operand::Local {
                    width: Width::Word,
                    offset,
                } => Prologue::Open(offset),
                _ => Prologue::Other,
            },
            _ => Prologue::Other,
        }
    }
}

/// The prologue starting `instructions`. The pointer of a STRUCT formal
/// is six bytes, the DB number and the area pointer of the actual: the
/// compiler opens the DB and loads the area pointer into AR1 (oracle
/// lift39 FC 2380, 2381). With a value in ACCU1 to keep, a TAK follows
/// each load that pushes it into ACCU2 (FC 2387, `L 3; L P##s; LAR1; TAK;
/// L W [AR1,P#0.0]; T LW 2; TAK; OPN DB [LW 2]; L D [AR1,P#2.0]; LAR1;
/// TAK; T W [AR1,P#0.0]`). The DB number goes through a scratch word.
/// The pointer of an element of a DB read after the formal's member
/// (`s.b XOR DB3120.arr[i].x`) is in ACCU1 at the prologue, which spills
/// it to a scratch double word between two TAKs (oracle lift102 FC 3120,
/// `L P##s; LAR1; TAK; T LD 2; TAK; L W [AR1,P#0.0]; ..`): `T LD 2`
/// before the prologue, as the `L W` loses ACCU2 after it. With the
/// element read first and its pointer in AR1, `TAR1 LD 2` spills AR1
/// (lift104h FC 3151, `DB3150.rec[k].on <> s.f`, `LAR1; OPN DB 3150; A
/// DBX [AR1,P#0.0]; L P##s; TAR1 LD 2; LAR1; L W [AR1,P#0.0]; ..`).
///
/// An FB keeps the pointer to an IN_OUT STRUCT's or ARRAY's actual in its
/// instance, and loads it from there with TAKs that keep ACCU1 (oracle
/// lift128 FB 3433, `L DIW [AR2,P#8.0]; T LW 2; TAK; OPN DB [LW 2]; L DID
/// [AR2,P#10.0]; LAR1; TAK`).
pub(super) fn binding(instructions: &[Instr], frame: &Frame<'_>) -> Option<Binding> {
    use Prologue::{
        Address, DbNumber, Keep, KeptAddress, KeptDbNumber, Lar1, Open, Pointer, Spill, SpillAr1,
        Tak,
    };
    let formal = |place| match place {
        PointerFrom::Parameter(index) => frame
            .formal_at(index)
            .filter(|&var| frame.is_pointer_formal(var)),
        PointerFrom::Instance(byte) => frame.pointer_in_instance(byte),
    };
    let window = instructions
        .iter()
        .take(10)
        .map(Prologue::of)
        .collect::<Vec<_>>();
    let binding = match window.as_slice() {
        [
            Pointer(index),
            Lar1,
            Tak,
            DbNumber,
            Keep(kept),
            Tak,
            Open(opened),
            Address,
            Lar1,
            Tak,
        ] if kept == opened => Binding {
            len: 10,
            formal: formal(PointerFrom::Parameter(*index))?,
            scratch: *kept,
            keeps: true,
            spill: None,
            loads_ar1: true,
        },
        // An element of an ARRAY formal at an offset the code computed
        // before: `L LD 6; +D; LAR1` after the area pointer for `w[k + 1]`
        // (oracle lift128 FC 3432).
        [
            Pointer(index),
            Lar1,
            Tak,
            Spill(spill),
            Tak,
            DbNumber,
            Keep(kept),
            Open(opened),
            Address,
            last,
        ] if kept == opened => Binding {
            len: if *last == Lar1 { 10 } else { 9 },
            formal: formal(PointerFrom::Parameter(*index))?,
            scratch: *kept,
            keeps: false,
            spill: Some(self::Spill::Accu1(*spill)),
            loads_ar1: *last == Lar1,
        },
        [
            Pointer(index),
            Lar1,
            Tak,
            Keep(held),
            Tak,
            DbNumber,
            Keep(kept),
            Open(opened),
            Address,
            last,
        ] if kept == opened && held != kept => Binding {
            len: if *last == Lar1 { 10 } else { 9 },
            formal: formal(PointerFrom::Parameter(*index))?,
            scratch: *kept,
            keeps: false,
            spill: Some(self::Spill::Held(*held)),
            loads_ar1: *last == Lar1,
        },
        [
            Pointer(index),
            SpillAr1(spill),
            Lar1,
            DbNumber,
            Keep(kept),
            Open(opened),
            Address,
            Lar1,
            ..,
        ] if kept == opened => Binding {
            len: 8,
            formal: formal(PointerFrom::Parameter(*index))?,
            scratch: *kept,
            keeps: false,
            spill: Some(self::Spill::Ar1(*spill)),
            loads_ar1: true,
        },
        // The offset may be spilled before, `T LD 12; TAK; .. L D
        // [AR1,P#2.0]; L LD 12; +D; LAR1` for `a[i]` (lift130 FC 3451).
        [
            Pointer(index),
            Lar1,
            DbNumber,
            Keep(kept),
            Open(opened),
            Address,
            last,
            ..,
        ] if kept == opened => Binding {
            len: if *last == Lar1 { 7 } else { 6 },
            formal: formal(PointerFrom::Parameter(*index))?,
            scratch: *kept,
            keeps: false,
            spill: None,
            loads_ar1: *last == Lar1,
        },
        [
            KeptDbNumber(byte),
            Keep(kept),
            Tak,
            Open(opened),
            KeptAddress(address),
            Lar1,
            Tak,
            ..,
        ] if kept == opened && byte.checked_add(2) == Some(*address) => Binding {
            len: 7,
            formal: formal(PointerFrom::Instance(*byte))?,
            scratch: *kept,
            keeps: true,
            spill: None,
            loads_ar1: true,
        },
        // `fl[i + 1]`: the offset kept in ACCU1 goes to the area pointer,
        // `L DID [AR2,P#4.0]; +D; LAR1` (lift130 FB 3455).
        [
            KeptDbNumber(byte),
            Keep(kept),
            Tak,
            Open(opened),
            KeptAddress(address),
            ..,
        ] if kept == opened && byte.checked_add(2) == Some(*address) => Binding {
            len: 5,
            formal: formal(PointerFrom::Instance(*byte))?,
            scratch: *kept,
            keeps: true,
            spill: None,
            loads_ar1: false,
        },
        _ => return None,
    };
    let scratch = |width, offset| {
        matches!(
            frame.cell(&Operand::Local { width, offset }),
            Some(Cell::Scratch { .. })
        )
    };
    let spilled = binding.spill.is_none_or(|spill| match spill {
        self::Spill::Accu1(offset) | self::Spill::Ar1(offset) => scratch(Width::Dword, offset),
        self::Spill::Held(offset) => scratch(Width::Word, offset),
    });
    (scratch(Width::Word, binding.scratch) && spilled).then_some(binding)
}

/// What lowering knows of AR1 and the accumulators between instructions:
/// the STRUCT formal whose actual AR1 points at, and where the area
/// pointer of a formal's actual is. Each way through the lowering loop
/// states its effect, the folded prologue and staging too: a staged
/// pointer goes through the accumulators (sol t882 found a staging that
/// kept a stale area pointer).
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Registers {
    ar1: Option<usize>,
    /// The formal whose actual's DB the prologue opened, while the DB
    /// register holds it: an access through AR1 without an area is in
    /// that actual, AR1 at an element after a `LAR1` of a pointer the code
    /// computed from the actual's address (oracle lift128 FC 3430).
    db: Option<usize>,
    pointer: Option<AreaPointer>,
}

impl Registers {
    /// Where AR1 points into a pointer formal's actual.
    pub(super) fn pointee(&self) -> Option<Pointee> {
        self.ar1
            .map(Pointee::Actual)
            .or(self.db.map(Pointee::Element))
    }

    pub(super) fn bound(&mut self, binding: &Binding) {
        self.ar1 = binding.loads_ar1.then_some(binding.formal);
        self.db = Some(binding.formal);
        self.pointer = (!binding.keeps).then_some(AreaPointer {
            formal: binding.formal,
            in_accu2: false,
        });
    }

    pub(super) fn staged(&mut self) {
        self.pointer = None;
    }

    /// Whether `instruction` is a bare `LAR1` that points AR1 at the
    /// actual again, and AR1 there after it.
    pub(super) fn rebind(&mut self, instruction: &Instr) -> bool {
        let bare = matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: mn!("LAR1"),
                operand: None,
            }
        );
        match self.pointer {
            Some(pointer) if bare && !pointer.in_accu2 => {
                self.ar1 = Some(pointer.formal);
                true
            }
            _ => false,
        }
    }

    /// The registers after `instruction`, lowered to `step`.
    pub(super) fn after(&mut self, instruction: &Instr, step: &Step) {
        self.pointer = self
            .pointer
            .and_then(|pointer| pointer.after(instruction, step));
        if moves_ar1(instruction) {
            self.ar1 = None;
        }
        if changes_db(instruction) {
            self.db = None;
        }
    }
}

/// The area pointer of a formal's actual that its prologue leaves in
/// ACCU1, the DB register still at the actual's DB. A bare `LAR1` while
/// it is in ACCU1 points AR1 at the actual again: `s.b <> DB3120.arr[i].x`
/// reads the member twice, `.. O; LAR1; AN [AR1,P#4.0]` (oracle lift103 FC
/// 3140), and the statements after it read it again the same way (lift105
/// FC 3160, `); JCN A7d0; LAR1; A [AR1,P#4.0]`), also with a value pushed
/// in front of it, `L 0; TAK; LAR1; TAK; T W [AR1,P#0.0]` (FC 3161).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AreaPointer {
    formal: usize,
    in_accu2: bool,
}

impl AreaPointer {
    /// Where the pointer is after `instruction`, lowered to `step`: a load
    /// pushes it into ACCU2 and out of the accumulators, TAK swaps them;
    /// the bit logic, a transfer, a load of AR1 and a jump leave both (the
    /// code a jump lands on starts afresh). Another DB in the DB register,
    /// or any other step, loses it.
    fn after(self, instruction: &Instr, step: &Step) -> Option<Self> {
        if moves_ar1(instruction) && !matches!(step, Step::LoadAr1 { .. }) {
            return None;
        }
        let in_accu2 = match step {
            Step::Load(_) | Step::LoadConst(_) if self.in_accu2 => return None,
            Step::Load(_) | Step::LoadConst(_) | Step::Swap => !self.in_accu2,
            Step::LoadAr1 { .. }
            | Step::Set
            | Step::Clr
            | Step::Save
            | Step::Not
            | Step::OrTerm
            | Step::Open { .. }
            | Step::Close
            | Step::Logic { .. }
            | Step::Assign(_)
            | Step::Transfer(_)
            | Step::OpenDb { .. }
            | Step::OpenVia { .. }
            | Step::Jump { .. } => self.in_accu2,
            _ => return None,
        };
        Some(AreaPointer { in_accu2, ..self })
    }
}

/// Whether an instruction may leave AR1 elsewhere: a load of it, a call,
/// or another DB in the DB register, where the prologue opened the
/// actual's DB for an area-crossing pointer into it. The DI register is
/// not that one: the compiler opens an instance and goes on through AR1
/// without a new prologue.
fn moves_ar1(instruction: &Instr) -> bool {
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return true;
    };
    match (*mnemonic, operand) {
        (mn!("LAR1") | mn!("+AR1") | mn!("CAR") | mn!("POP") | mn!("CDB"), _) => true,
        (mn!("OPN"), Some(operand)) => !opens_di(operand),
        _ => false,
    }
}

/// Whether `instruction` may leave another DB in the DB register: a call,
/// a DB opened, the registers swapped.
fn changes_db(instruction: &Instr) -> bool {
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return true;
    };
    match (*mnemonic, operand) {
        (mn!("CDB"), _) => true,
        (mn!("OPN"), Some(operand)) => !opens_di(operand),
        _ => false,
    }
}

fn opens_di(operand: &Operand) -> bool {
    matches!(
        operand,
        Operand::Block {
            kind: BlockKind::Di,
            ..
        } | Operand::MemoryIndirect {
            target: IndirectTarget::Block(BlockKind::Di),
            ..
        }
    )
}

/// Where a staged pointer points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// The caller's temporaries, which are the callee's V area.
    Caller {
        byte: u16,
    },
    Db {
        number: u16,
        byte: u16,
    },
    /// An absolute address in the bit, input or output area.
    Memory {
        area: Memory,
        byte: u16,
        bit: u8,
    },
    /// The FB's instance, at AR2 moved by the offset.
    Instance {
        byte: u16,
    },
    /// A byte inside an IN_OUT STRUCT or ARRAY formal of an FC or FB,
    /// addressed through the formal's six-byte descriptor (oracle lift320
    /// FC5406, lift342, lift343); byte 0 is the whole formal.
    Formal {
        var: usize,
        byte: u16,
    },
}

/// The six-byte pointer to a call's STRUCT actual, staged in a scratch
/// word and the double word after it: the DB number, 0 for none, and the
/// area pointer. A temporary is `L W#16#0; T LW 10; L DW#16#87000000; T
/// LD 12`, area V at its address (oracle lift39 FC 2382); a member of DB
/// 2383 at byte 2 `L W#16#94F; T LW 2; L DW#16#84000010; T LD 4`, area DB
/// (FC 2384); an FB's static at DI 2 `L DINO; T LW 2; TAR2; + L#16; T LD
/// 4`, the instance's DB and AR2 moved to the static (FB 2385).
pub(super) struct Staged {
    pub(super) len: usize,
    pub(super) scratch: u16,
    pub(super) target: Target,
}

/// An instruction of a staged pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    DbNumber(u16),
    InstanceDb,
    AreaPointer(u32),
    InstanceAddress,
    /// `+ L#n`.
    Plus(i32),
    Word(u16),
    Dword(u16),
    Other,
}

impl Stage {
    pub(super) fn of(instruction: &Instr) -> Self {
        let InstrKind::Op {
            mnemonic,
            operand: Some(operand),
        } = &instruction.kind
        else {
            return match instruction.mnemonic() {
                Some(mn!("TAR2")) => Stage::InstanceAddress,
                _ => Stage::Other,
            };
        };
        match (*mnemonic, operand) {
            (mn!("L"), Operand::Const(Constant::Word(number))) => Stage::DbNumber(*number),
            (mn!("L"), Operand::Const(Constant::Dword(pointer))) => Stage::AreaPointer(*pointer),
            (mn!("L"), Operand::Register(Register::Dino)) => Stage::InstanceDb,
            (mn!("+"), Operand::Const(Constant::Dint(value))) => Stage::Plus(*value),
            (mn!("T"), Operand::Local { width, offset }) => match width {
                Width::Word => Stage::Word(*offset),
                Width::Dword => Stage::Dword(*offset),
                _ => Stage::Other,
            },
            _ => Stage::Other,
        }
    }
}

impl Staged {
    /// The staged pointer starting `instructions`.
    pub(super) fn of(instructions: &[Instr]) -> Option<Self> {
        use Stage::{AreaPointer, DbNumber, Dword, InstanceAddress, InstanceDb, Plus, Word};
        let window = instructions
            .iter()
            .take(5)
            .map(Stage::of)
            .collect::<Vec<_>>();
        let (staged, area) = match window.as_slice() {
            [
                InstanceDb,
                Word(word),
                InstanceAddress,
                Plus(offset),
                Dword(dword),
                ..,
            ] => (
                Staged {
                    len: 5,
                    scratch: *word,
                    target: instance(*offset)?,
                },
                *dword,
            ),
            [
                DbNumber(number),
                Word(word),
                AreaPointer(pointer),
                Dword(dword),
                ..,
            ] => (
                Staged {
                    len: 4,
                    scratch: *word,
                    target: area(*number, *pointer)?,
                },
                *dword,
            ),
            _ => return None,
        };
        (word_after(staged.scratch) == Some(area)).then_some(staged)
    }

    /// The STRUCT, ARRAY or STRING the pointer points at, or the STRING
    /// constant built in scratch.
    pub(super) fn actual(&self, frame: &Frame<'_>) -> Option<Pointed> {
        let scratch = |offset| {
            let word = Operand::Local {
                width: Width::Word,
                offset,
            };
            matches!(frame.cell(&word), Some(Cell::Scratch { .. }))
        };
        if !scratch(self.scratch) {
            return None;
        }
        match self.target {
            Target::Caller { byte } if scratch(byte) => Some(Pointed::Scratch(byte)),
            target => target.actual(frame).map(Pointed::Vars),
        }
    }

    /// A scalar POINTER actual, kept separately so STRUCT actual resolution
    /// retains its size based disambiguation.
    pub(super) fn place(&self, frame: &Frame<'_>) -> Option<crate::machine::Place> {
        match self.target {
            Target::Caller { byte } if byte != self.scratch => {
                frame.pointed_at(Home::Local, byte, 0)
            }
            Target::Instance { byte } if frame.block == BlockType::Fb => {
                frame.pointed_at(Home::Instance, byte, 0)
            }
            Target::Formal { var, byte } => frame.pointed_at_formal(var, byte, 0),
            Target::Memory { area, byte, bit } => {
                let width = if bit == 0 { Width::Byte } else { Width::Bit };
                let through = Through {
                    space: Space::Memory(area),
                    width,
                    byte,
                    bit,
                    indexed: false,
                };
                Some(if width == Width::Bit {
                    ActualPlace::Bit(BitCell::Through(through))
                } else {
                    ActualPlace::Cell(Cell::Through(through))
                })
            }
            _ => None,
        }
    }
}

impl Target {
    /// The STRUCT or ARRAY there.
    fn actual(self, frame: &Frame<'_>) -> Option<Aggregates> {
        match self {
            Target::Caller { byte } => frame.aggregates_at(Home::Local, byte),
            Target::Db { number, byte } => frame.aggregates_at(Home::Db(number), byte),
            Target::Instance { byte } if frame.block == BlockType::Fb => {
                frame.aggregates_at(Home::Instance, byte)
            }
            Target::Formal { var, byte: 0 } => frame.aggregates_at(Home::Formal(var), 0),
            Target::Instance { .. } | Target::Memory { .. } | Target::Formal { .. } => None,
        }
    }
}

/// The six-byte descriptor of an IN_OUT aggregate formal relayed to a
/// POINTER actual. FCs address it with P##; FBs keep it in the instance.
/// A member or element adds its bit offset; at offset 0 the bytes are the
/// same as for the whole formal (lift342 FC7800 = lift343 FC7820), so it
/// lifts as the whole formal.
pub(super) fn formal_element(instructions: &[Instr], frame: &Frame<'_>) -> Option<Staged> {
    use Prologue::{Address, DbNumber, Keep, Lar1, Pointer};
    let (var, word, dword, add, len) = match frame.block {
        BlockType::Fc => {
            let (Pointer(index), Lar1, DbNumber, Keep(word), Pointer(index2), Lar1, Address) = (
                Prologue::of(instructions.first()?),
                Prologue::of(instructions.get(1)?),
                Prologue::of(instructions.get(2)?),
                Prologue::of(instructions.get(3)?),
                Prologue::of(instructions.get(4)?),
                Prologue::of(instructions.get(5)?),
                Prologue::of(instructions.get(6)?),
            ) else {
                return None;
            };
            if index != index2 {
                return None;
            }
            let (add, dword, len) = descriptor_tail(instructions, 7, word)?;
            (frame.formal_at(index)?, word, dword, add, len + 7)
        }
        BlockType::Fb => {
            let (Prologue::KeptDbNumber(offset), Keep(word), Prologue::KeptAddress(address)) = (
                Prologue::of(instructions.first()?),
                Prologue::of(instructions.get(1)?),
                Prologue::of(instructions.get(2)?),
            ) else {
                return None;
            };
            if offset.checked_add(2) != Some(address) {
                return None;
            }
            let (add, dword, len) = descriptor_tail(instructions, 3, word)?;
            (
                frame.pointer_in_instance(offset)?,
                word,
                dword,
                add,
                len + 3,
            )
        }
    };
    let declaration = frame.declarations.get(var)?;
    if declaration.section != Section::InOut
        || !frame.is_pointer_formal(var)
        || !matches!(
            frame.cell(&Operand::Local {
                width: Width::Word,
                offset: word
            }),
            Some(Cell::Scratch { .. })
        )
        || !matches!(
            frame.cell(&Operand::Local {
                width: Width::Dword,
                offset: dword
            }),
            Some(Cell::Scratch { .. })
        )
    {
        return None;
    }
    let valid = if add == 0 {
        frame.aggregates_at(Home::Formal(var), 0).is_some()
    } else {
        frame.pointed_at_formal(var, add, 0).is_some()
    };
    valid.then_some(Staged {
        len,
        scratch: word,
        target: Target::Formal { var, byte: add },
    })
}

/// Decode the optional bit-address add and final double-word spill shared by
/// the FC and FB descriptor shapes.
fn descriptor_tail(instructions: &[Instr], start: usize, word: u16) -> Option<(u16, u16, usize)> {
    let add = match &instructions.get(start)?.kind {
        InstrKind::Op {
            mnemonic: mn!("+"),
            operand: Some(Operand::Const(Constant::Dint(value))),
        } => byte_of(u32::try_from(*value).ok()?)?,
        _ => 0,
    };
    let spill_at = start + usize::from(add != 0);
    let Prologue::Spill(dword) = Prologue::of(instructions.get(spill_at)?) else {
        return None;
    };
    if word.checked_add(2) != Some(dword) {
        return None;
    }
    Some((add, dword, spill_at + 1 - start))
}

/// The pointer to an IN_OUT STRUCT's or ARRAY's actual a call stores into
/// the instance of the FB it calls, the DB number and the area pointer,
/// as the instance keeps it (oracle lift130 FB 3457, `L W#16#D7A; T DIW
/// [AR2,P#16.0]; L DW#16#84000000; T DID [AR2,P#18.0]` for a
/// multi-instance; FC 3459, `T DBW 8; ..; T DBD 10` into an instance DB
/// open by number).
pub(super) struct Kept {
    pub(super) len: usize,
    /// The variable of the pointer in the instance.
    pub(super) pointer: usize,
    pub(super) actual: usize,
}

impl Kept {
    /// The pointer stored by `instructions`, whose stores the DB register
    /// states `open` qualify.
    pub(super) fn of(
        instructions: &[Instr],
        qualify: impl Fn(usize, &Operand) -> Option<Operand>,
        frame: &Frame<'_>,
    ) -> Option<Self> {
        let stores = Stores::of(instructions)?;
        let word = qualify(1, stores.word)?;
        let dword = qualify(stores.len - 1, stores.dword)?;
        let pointer = frame.reference_stored(&word, &dword)?;
        let aggregate = Aggregate::of(frame.ty(pointer))?;
        let actual = stores.target.actual(frame)?.of(aggregate)?;
        // A member of a STRUCT may be reached through a view the callee's
        // formal shapes (oracle struct_views FB9991): left to the staged
        // pointer there.
        (stores.len == 4 || frame.is_declared(actual)).then_some(Kept {
            len: stores.len,
            pointer,
            actual,
        })
    }

    /// The DB a pointer `instructions` store points into, before the
    /// frame knows where they store it.
    pub(super) fn db(instructions: &[Instr]) -> Option<u16> {
        match Stores::of(instructions)?.target {
            Target::Db { number, .. } => Some(number),
            Target::Caller { .. }
            | Target::Instance { .. }
            | Target::Memory { .. }
            | Target::Formal { .. } => None,
        }
    }
}

/// A pointer's DB number and area pointer, each a constant the code
/// stores: `L W#16#D7A; T DIW [AR2,P#16.0]; L DW#16#84000000; T DID
/// [AR2,P#18.0]` (lift130 FB 3457).
struct Stores<'i> {
    len: usize,
    target: Target,
    word: &'i Operand,
    dword: &'i Operand,
}

impl<'i> Stores<'i> {
    fn of(instructions: &'i [Instr]) -> Option<Self> {
        let stored = |instruction: &'i Instr| match &instruction.kind {
            InstrKind::Op {
                mnemonic: mn!("T"),
                operand: Some(operand),
            } => Some(operand),
            _ => None,
        };
        // An actual in the caller's own instance: `L DINO; T DIW
        // [AR2,P#24.0]; TAR2; + L#16; T DID [AR2,P#26.0]` (oracle lift808
        // FB25326, `worker(values_io := values_list, ..)` in a loop).
        if let [number, word, address, plus, dword, ..] = instructions
            && let (Stage::InstanceDb, Stage::InstanceAddress, Stage::Plus(offset)) =
                (Stage::of(number), Stage::of(address), Stage::of(plus))
        {
            return Some(Stores {
                len: 5,
                target: instance(offset)?,
                word: stored(word)?,
                dword: stored(dword)?,
            });
        }
        let [number, word, area_pointer, dword, ..] = instructions else {
            return None;
        };
        let (Stage::DbNumber(number), Stage::AreaPointer(pointer)) =
            (Stage::of(number), Stage::of(area_pointer))
        else {
            return None;
        };
        Some(Stores {
            len: 4,
            target: area(number, pointer)?,
            word: stored(word)?,
            dword: stored(dword)?,
        })
    }
}

/// The word after scratch word `word`, where the area pointer goes.
fn word_after(word: u16) -> Option<u16> {
    word.checked_add(2)
}

/// A STRUCT starts at a byte.
fn byte_of(bits: u32) -> Option<u16> {
    bits.is_multiple_of(8)
        .then(|| u16::try_from(bits / 8).ok())
        .flatten()
}

/// The target of DB number `number` and area pointer `pointer`: area V
/// without a DB, or a DB's area with one.
fn area(number: u16, pointer: u32) -> Option<Target> {
    const V: u32 = 0x87;
    const DB: u32 = 0x84;
    let bits = pointer & 0x00FF_FFFF;
    match (number, pointer >> 24) {
        (0, V) => Some(Target::Caller {
            byte: byte_of(bits)?,
        }),
        (number, DB) if number != 0 => Some(Target::Db {
            number,
            byte: byte_of(bits)?,
        }),
        (0, area @ 0x81..=0x83) => Some(Target::Memory {
            area: match area {
                0x81 => Memory::I,
                0x82 => Memory::Q,
                _ => Memory::M,
            },
            byte: u16::try_from(bits / 8).ok()?,
            bit: (bits % 8) as u8,
        }),
        _ => None,
    }
}

/// The target of AR2 moved by `offset` bits.
fn instance(offset: i32) -> Option<Target> {
    Some(Target::Instance {
        byte: byte_of(u32::try_from(offset).ok()?)?,
    })
}

/// What an access through a formal's pointer reaches: its width and its
/// displacement from the formal's first byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FormalReach {
    pub(crate) width: Width,
    /// None after AR1 was moved (`+AR1`): the displacement is then from
    /// another place than the formal's start.
    pub(crate) byte: Option<u16>,
}

/// The widths the code reaches into each formal through the formal's
/// pointer: after `L P##w`, the `L W [AR1,P#0.0]` and `L D [AR1,P#2.0]`
/// of the prologue and the `LAR1` that ends it, every `[AR1,P#n.b]` until
/// AR1 or the flow moves. An FC reaches an AT view over a scalar formal
/// this way only, `wb[7]` of `wb AT w : ARRAY[0..15] OF BOOL` is `A
/// [AR1,P#0.7]` (oracle lift120 FC 3363, lift419 FC9986-FC9992), while
/// `w` itself stays `#w`. An FB reaches one over a scalar IN_OUT as over
/// the pointer it keeps for a STRUCT, `L DIW [AR2,P#4.0]; T LW 2; TAK;
/// OPN DB [LW 2]; L DID [AR2,P#6.0]; LAR1` with `w` at byte 4, though the
/// instance holds the WORD itself there (oracle lift422 FB10008, FB10009,
/// lift423 FB10013).
pub(crate) fn formal_reaches(
    instructions: &[Instr],
) -> BTreeMap<PointerFrom, BTreeSet<FormalReach>> {
    let mut reaches = BTreeMap::<PointerFrom, BTreeSet<FormalReach>>::new();
    // The formal, whether its prologue has loaded the area pointer, and
    // whether AR1 holds it.
    let mut state: Option<(PointerFrom, bool, bool)> = None;
    let mut moved = false;
    for instruction in instructions {
        if instruction.label.is_some() {
            state = None;
        }
        if matches!(
            &instruction.kind,
            InstrKind::Op {
                mnemonic: mn!("+AR1"),
                ..
            }
        ) {
            moved = true;
        }
        let prologue = Prologue::of(instruction);
        // An offset added to the loaded pointer before LAR1 (`L LD 16; +D`
        // of an element's index) moves it as `+AR1` does.
        if matches!(state, Some((_, true, false)))
            && matches!(prologue, Prologue::Other)
            && matches!(instruction.kind, InstrKind::Op { .. })
        {
            moved = true;
        }
        state = match (state, prologue) {
            (_, Prologue::Pointer(index)) => {
                moved = false;
                Some((PointerFrom::Parameter(index), false, false))
            }
            (_, Prologue::KeptDbNumber(byte)) => {
                moved = false;
                Some((PointerFrom::Instance(byte), false, false))
            }
            (Some((through @ PointerFrom::Parameter(_), false, _)), Prologue::Address) => {
                Some((through, true, false))
            }
            (Some((PointerFrom::Instance(byte), false, _)), Prologue::KeptAddress(address))
                if byte.checked_add(2) == Some(address) =>
            {
                Some((PointerFrom::Instance(byte), true, false))
            }
            (Some((through, true, false)), Prologue::Lar1) => Some((through, true, true)),
            (Some((_, true, true)), Prologue::Lar1) => None,
            (Some((through, true, true)), _) => match &instruction.kind {
                InstrKind::Op {
                    operand:
                        Some(Operand::RegisterIndirect {
                            area: None,
                            register: AddressRegister::Ar1,
                            width,
                            byte,
                            ..
                        }),
                    ..
                } => {
                    reaches.entry(through).or_default().insert(FormalReach {
                        width: *width,
                        byte: (!moved).then_some(*byte),
                    });
                    Some((through, true, true))
                }
                InstrKind::Op { .. } => Some((through, true, true)),
                _ => None,
            },
            (state, _) => state,
        };
    }
    reaches
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::Mnemonic;

    fn bare(mnemonic: Mnemonic) -> Instr {
        Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Op {
                mnemonic,
                operand: None,
            },
        }
    }

    fn bound() -> Registers {
        let mut registers = Registers::default();
        registers.bound(&Binding {
            len: 7,
            formal: 3,
            scratch: 6,
            keeps: false,
            spill: None,
            loads_ar1: true,
        });
        registers
    }

    /// `L 0; TAK; LAR1` points AR1 at the actual again (oracle lift105 FC
    /// 3161); a second load pushes the pointer out, and a staged pointer
    /// overwrites both accumulators (sol t882).
    #[test]
    fn the_area_pointer_follows_the_accumulators() {
        let load = Step::Load(Cell::Scratch {
            offset: 2,
            width: Width::Word,
        });
        let cases: &[(&[(Mnemonic, &Step)], bool)] = &[
            (&[], true),
            (&[(mn!("L"), &load)], false),
            (&[(mn!("L"), &load), (mn!("TAK"), &Step::Swap)], true),
            (
                &[
                    (mn!("L"), &load),
                    (mn!("L"), &load),
                    (mn!("TAK"), &Step::Swap),
                ],
                false,
            ),
            (
                &[(mn!("NOT"), &Step::Not), (mn!("SAVE"), &Step::Save)],
                true,
            ),
        ];
        for (number, &(steps, rebinds)) in cases.iter().enumerate() {
            let mut registers = bound();
            for &(mnemonic, step) in steps {
                registers.after(&bare(mnemonic), step);
            }
            assert_eq!(
                registers.rebind(&bare(mn!("LAR1"))),
                rebinds,
                "case {number}"
            );
        }
        let mut registers = bound();
        registers.staged();
        assert!(!registers.rebind(&bare(mn!("LAR1"))));
    }
}
