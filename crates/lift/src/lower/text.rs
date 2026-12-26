//! `to := from` of two STRINGs one of which the code reaches through a
//! pointer, an FC's STRING formal or an FB's IN_OUT one: the compiler
//! copies with a loop of its own (oracle lift189 FC 3751, `b := a` of two
//! formals). The target's capacity and the source's length, the smaller
//! of the two stored as the target's length, then that many characters,
//! four at a time and the rest one by one, each side's area pointer in a
//! scratch double word and its DB number in a scratch word:
//!
//! ```text
//! <to> L B [AR1,P#0.0]; <from> L B [AR1,P#1.0]; >=I; JC m; TAK;
//! m: <to> T B [AR1,P#1.0]; L B#16#4; /I; T LW q; RRD 16; T LW r;
//! <pointers of to, then from>; L B#16#0; L LW q; ==I; JC b;
//! d: T LW q; LAR1 LD f; OPN DB [LW g]; L D [AR1,P#2.0]; +AR1 P#4.0;
//! TAR1 LD f; LAR1 LD t; OPN DB [LW u]; T D [AR1,P#2.0]; +AR1 P#4.0;
//! TAR1 LD t; L LW q; LOOP d; b: <the same by bytes, r>; e:
//! ```
//!
//! `<to>` and `<from>` load AR1 with the actual's pointer and open its DB,
//! TAKs between keeping the accumulators. A STRING held by value is
//! reached by its bytes instead, the target's capacity stored as a
//! constant, and the loop takes its pointer from a constant or AR2:
//!
//! - in L: `L B#16#4; T LB 0` (FC 3752, `t := a`), `L LB 3`, the pointer
//!   `L DW#16#87000010`, through `LD [AR1,..]` without a DB (lift191 FB
//!   3759, `io := 'k'`, the constant built in scratch first);
//! - in the instance: `L DIB [AR2,P#9.0]`, `TAR2; + L#64` and `L DINO`
//!   (lift195h FB 3769);
//! - in a DB: `T DB3773.DBB 2`, `L DW#16#84000010` and the DB's number as
//!   a word constant (lift195h FC 3772).
//!
//! The two values the accumulators must hold where they are compared and
//! stored are checked by following them through the loads and TAKs.

use super::DbRegisters;
use super::pointer::Prologue;
use crate::frame::Frame;
use crate::machine::{Cell, Indexed, TextEnd, TextFrom, TextMove, TextRef, Within};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, Constant, Instr, InstrKind, Operand, Register, Width, mn,
};
use std::ops::Range;

/// Where one side of the copy is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// Through the pointer an FC passes for its formal, by the formal's
    /// place among the formals.
    Formal(usize, u16),
    /// Through the pointer an FB keeps in its instance at a byte.
    Kept(u16),
    /// An element of an ARRAY OF STRING formal, the offset in bits in a
    /// scratch double word: `L D [AR1,P#2.0]; L LD n; +D; LAR1`.
    Indexed(usize, u16),
    /// An element of an ARRAY OF STRING of a global DB, the absolute
    /// address in bits in a scratch double word: `LAR1 LD n; OPN DB k;
    /// T DBB [AR1,P#0.0]`.
    Db(u16, u16),
    Held(Holder),
}

/// A byte of a STRING held by value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holder {
    Local(u16),
    Instance(u16),
    Db { db: u16, byte: u16 },
}

impl Holder {
    fn byte(self) -> u16 {
        match self {
            Holder::Local(byte) | Holder::Instance(byte) | Holder::Db { byte, .. } => byte,
        }
    }

    fn at(self, byte: u16) -> Holder {
        match self {
            Holder::Local(_) => Holder::Local(byte),
            Holder::Instance(_) => Holder::Instance(byte),
            Holder::Db { db, .. } => Holder::Db { db, byte },
        }
    }

    /// The word the STRING starts with, for the frame to name.
    fn header(self) -> Operand {
        let width = Width::Word;
        match self {
            Holder::Local(offset) => Operand::Local { width, offset },
            Holder::Instance(byte) => Operand::RegisterIndirect {
                area: Some(Area::Di),
                width,
                register: AddressRegister::Ar2,
                byte,
                bit: 0,
            },
            Holder::Db { db, byte } => Operand::Qualified {
                db,
                inner: Box::new(Operand::Cell {
                    area: Area::Db,
                    width,
                    offset: byte,
                }),
            },
        }
    }
}

/// What the accumulators hold, as far as the copy needs to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Capacity,
    Length,
    /// The smaller of the two, the length the target gets.
    Least,
    /// What the accumulator held where the code did not say.
    Other,
}

/// An instruction of the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Prologue(Prologue),
    /// `L B#16#n`, `L W#16#n`, `L DW#16#n`.
    Byte(u8),
    Word(u16),
    Dword(u32),
    /// `L`/`T` of a byte of a STRING held by value.
    HeldByte {
        load: bool,
        at: Holder,
    },
    /// `L`/`T DBB n` in the DB open, or `DIB n` in an FC's DI register
    /// (lift196 FC 3775 reads a DB's STRING through DI while DB holds a
    /// formal's), before it is known.
    DbByte {
        load: bool,
        byte: u16,
    },
    /// `OPN DB n` or `OPN DI n`, which only qualifies the accesses after
    /// it.
    OpenDb,
    /// `L LW n`.
    LoadWord(u16),
    /// `LAR1 LD n`.
    Ar1From(u16),
    /// `L`/`T` of a byte through AR1 in the global DB `db` the code opened
    /// by number, `DBB` of DB or `DIB` of DI.
    DbThrough {
        load: bool,
        db: u16,
        byte: u16,
    },
    /// `OD DW#16#n`: the area of a pointer made from an address.
    OrDword(u32),
    /// `L LD n`: the offset of an element, or what the copy spilled.
    LoadDword(u16),
    /// `+D`.
    AddD,
    /// `+AR1 P#n.0`.
    AddAr1(u32),
    Tar2,
    /// `+ L#n`.
    AddDint(i32),
    /// `L DINO`.
    InstanceDb,
    /// `L`/`T` through AR1 at `P#byte.0`: the opened DB without an area, L
    /// with one.
    Through {
        load: bool,
        local: bool,
        width: Width,
        byte: u16,
    },
    AtLeast,
    Equal,
    Divide,
    /// `RRD 16`.
    RotateHalf,
    Jc(usize),
    Loop(usize),
    Other,
}

impl Op {
    fn of(instruction: &Instr) -> Op {
        match Prologue::of(instruction) {
            Prologue::Other => {}
            prologue => return Op::Prologue(prologue),
        }
        if let Some(target) = instruction.jump_target() {
            let target = usize::try_from(target).unwrap_or(usize::MAX);
            return match instruction.mnemonic() {
                Some(mn!("JC")) => Op::Jc(target),
                Some(mn!("LOOP")) => Op::Loop(target),
                _ => Op::Other,
            };
        }
        let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
            return Op::Other;
        };
        let load = *mnemonic == mn!("L");
        match (*mnemonic, operand.as_ref()) {
            (mn!(">=I"), None) => Op::AtLeast,
            (mn!("==I"), None) => Op::Equal,
            (mn!("/I"), None) => Op::Divide,
            (mn!("TAR2"), None) => Op::Tar2,
            (mn!("+D"), None) => Op::AddD,
            (mn!("OD"), Some(Operand::Const(Constant::Dword(area)))) => Op::OrDword(*area),
            (mn!("RRD"), Some(Operand::Const(Constant::Int(16)))) => Op::RotateHalf,
            (mn!("L"), Some(Operand::Const(Constant::Byte(byte)))) => Op::Byte(*byte),
            (mn!("L"), Some(Operand::Const(Constant::Word(word)))) => Op::Word(*word),
            (mn!("L"), Some(Operand::Const(Constant::Dword(dword)))) => Op::Dword(*dword),
            (mn!("+"), Some(Operand::Const(Constant::Dint(dint)))) => Op::AddDint(*dint),
            (mn!("L"), Some(Operand::Register(Register::Dino))) => Op::InstanceDb,
            (
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db | BlockKind::Di,
                    ..
                }),
            ) => Op::OpenDb,
            (
                mn!("+AR1"),
                Some(&Operand::Pointer {
                    area: None,
                    byte,
                    bit: 0,
                }),
            ) => Op::AddAr1(byte),
            (
                mn!("LAR1"),
                Some(&Operand::Local {
                    width: Width::Dword,
                    offset,
                }),
            ) => Op::Ar1From(offset),
            (
                mn!("L"),
                Some(&Operand::Local {
                    width: Width::Word,
                    offset,
                }),
            ) => Op::LoadWord(offset),
            (
                mn!("L"),
                Some(&Operand::Local {
                    width: Width::Dword,
                    offset,
                }),
            ) => Op::LoadDword(offset),
            (mn!("L") | mn!("T"), Some(operand)) => Op::byte_of(load, operand),
            _ => Op::Other,
        }
    }

    /// `L`/`T` of a byte: of L, of the instance, of the DB open, or
    /// through AR1.
    fn byte_of(load: bool, operand: &Operand) -> Op {
        match *operand {
            Operand::Local {
                width: Width::Byte,
                offset,
            } => Op::HeldByte {
                load,
                at: Holder::Local(offset),
            },
            Operand::RegisterIndirect {
                area: Some(Area::Di),
                width: Width::Byte,
                register: AddressRegister::Ar2,
                byte,
                bit: 0,
            } => Op::HeldByte {
                load,
                at: Holder::Instance(byte),
            },
            Operand::Cell {
                area: Area::Db | Area::Di,
                width: Width::Byte,
                offset,
            } => Op::DbByte { load, byte: offset },
            Operand::RegisterIndirect {
                area: area @ (None | Some(Area::L)),
                width,
                register: AddressRegister::Ar1,
                byte,
                bit: 0,
            } => Op::Through {
                load,
                local: area.is_some(),
                width,
                byte,
            },
            _ => Op::Other,
        }
    }
}

/// The copy's instructions, read one at a time by their place among the
/// instructions, and what the accumulators hold.
struct Reader<'i> {
    instructions: &'i [Instr],
    ops: Vec<(usize, Op)>,
    at: usize,
    accu: [Held; 2],
    scratch: Vec<u16>,
    /// The double words the copy spilled from ACCU1 and what they held.
    spills: Vec<(u16, Held)>,
    /// The double word the copy spills the index offset in ACCU1 to.
    index_in_accu: Option<u16>,
}

/// Where the loop takes one side's pointer from: the scratch double word
/// of the area pointer and, but in L, the scratch word of the DB number.
#[derive(Debug, Clone, Copy)]
struct Side {
    pointer: u16,
    db: Option<u16>,
}

impl Reader<'_> {
    fn peek(&self, ahead: usize) -> Option<Op> {
        self.ops.get(self.at + ahead).map(|&(_, op)| op)
    }

    fn next(&mut self) -> Option<Op> {
        let op = self.peek(0)?;
        self.at += 1;
        Some(op)
    }

    fn eat(&mut self, op: Op) -> Option<()> {
        (self.next()? == op).then_some(())
    }

    /// The offset of the instruction after those read, the end of the
    /// code after the last: an `OPN DB` skipped may be where a jump lands.
    fn offset(&self) -> Option<usize> {
        match self.instructions.get(self.len()) {
            Some(instruction) => Some(instruction.offset),
            None => {
                let last = self.instructions.last()?;
                Some(last.offset + last.bytes.len())
            }
        }
    }

    /// How many instructions the ops read so far take.
    fn len(&self) -> usize {
        self.at
            .checked_sub(1)
            .map_or(0, |last| self.ops[last].0 + 1)
    }

    fn load(&mut self, held: Held) {
        self.accu = [held, self.accu[0]];
    }

    /// TAKs the compiler writes to keep ACCU1 across a pointer's loads.
    fn taks(&mut self) {
        while self.peek(0) == Some(Op::Prologue(Prologue::Tak)) {
            self.at += 1;
            self.accu.swap(0, 1);
        }
    }

    /// One instruction of a prologue, the TAKs after it.
    fn step(&mut self, op: Prologue) -> Option<()> {
        self.eat(Op::Prologue(op))?;
        if matches!(
            op,
            Prologue::Pointer(_)
                | Prologue::DbNumber
                | Prologue::Address
                | Prologue::KeptDbNumber(_)
                | Prologue::KeptAddress(_)
        ) {
            self.load(Held::Other);
        }
        if let Prologue::Keep(word) = op {
            self.scratch.push(word);
        }
        self.taks();
        Some(())
    }

    /// The prologue that loads AR1 with the actual's pointer and opens
    /// its DB, starting at the next instruction: for `end` when given, any
    /// pointer otherwise. The DB number goes through a scratch word. An
    /// element at a variable index adds the offset to the area pointer
    /// before `LAR1`, and the capacity or length the code spilled because
    /// of it is loaded again after.
    fn reach(&mut self, end: Option<End>) -> Option<End> {
        let mut found = match self.peek(0)? {
            Op::Prologue(Prologue::Pointer(index)) => End::Formal(index, 0),
            Op::Prologue(Prologue::KeptDbNumber(byte)) => End::Kept(byte),
            _ => return None,
        };
        match found {
            End::Formal(index, _) => {
                self.step(Prologue::Pointer(index))?;
                self.step(Prologue::Lar1)?;
                self.spilled_accu()?;
                self.step(Prologue::DbNumber)?;
            }
            End::Kept(byte) => self.step(Prologue::KeptDbNumber(byte))?,
            End::Indexed(..) | End::Db(..) | End::Held(_) => return None,
        }
        let Some(Op::Prologue(Prologue::Keep(word))) = self.peek(0) else {
            return None;
        };
        self.step(Prologue::Keep(word))?;
        self.step(Prologue::Open(word))?;
        match found {
            End::Kept(byte) => self.step(Prologue::KeptAddress(byte.checked_add(2)?))?,
            _ => self.step(Prologue::Address)?,
        }
        if let (End::Formal(index, _), Some(offset)) = (found, self.offset_added()) {
            found = End::Indexed(index, offset);
        }
        self.step(Prologue::Lar1)?;
        let same = |end, found| match (end, found) {
            (End::Formal(a, _), End::Formal(b, _)) => a == b,
            _ => end == found,
        };
        if end.is_some_and(|end| !same(end, found)) {
            return None;
        }
        self.reloaded();
        Some(found)
    }

    /// `L LD n; +D` after the area pointer: the offset of an element.
    fn offset_added(&mut self) -> Option<u16> {
        let (Some(Op::LoadDword(offset)), Some(Op::AddD)) = (self.peek(0), self.peek(1)) else {
            return None;
        };
        self.at += 2;
        self.accu = [Held::Other, Held::Other];
        self.scratch.push(offset);
        Some(offset)
    }

    /// `T LD n` of ACCU1 into scratch, between the TAKs that bring it
    /// there: what the compiler does with the capacity, the length or the
    /// index offset when the next pointer's loads would lose it. The
    /// offset has no value of the copy's, it is ACCU1 as the copy is
    /// entered. Whether there was one is not asked.
    fn spilled_accu(&mut self) -> Option<()> {
        loop {
            let (at, accu) = (self.at, self.accu);
            self.taks();
            let Some(Op::Prologue(Prologue::Spill(dword))) = self.peek(0) else {
                self.at = at;
                self.accu = accu;
                return Some(());
            };
            self.at += 1;
            self.scratch.push(dword);
            match self.accu[0] {
                Held::Other if self.index_in_accu.is_none() => self.index_in_accu = Some(dword),
                Held::Other => return None,
                held => self.spills.push((dword, held)),
            }
            self.taks();
        }
    }

    /// `L LD n` of what the copy spilled, back into ACCU1.
    fn reloaded(&mut self) {
        let Some(Op::LoadDword(dword)) = self.peek(0) else {
            return;
        };
        let Some(&(_, held)) = self.spills.iter().rev().find(|(spill, _)| *spill == dword) else {
            return;
        };
        self.at += 1;
        self.load(held);
    }

    /// The target's capacity into ACCU1: loaded through its pointer, or
    /// stored as a constant into the first byte of one held by value.
    fn capacity(&mut self) -> Option<(End, Option<u8>)> {
        if let Some(Op::Byte(capacity)) = self.peek(0) {
            self.at += 1;
            self.load(Held::Capacity);
            self.spilled_accu()?;
            if let Some(Op::HeldByte { load: false, at }) = self.peek(0) {
                self.at += 1;
                return Some((End::Held(at), Some(capacity)));
            }
            let (end, byte) = self.side(false)?;
            return Some((Self::at_byte(end, byte)?, Some(capacity)));
        }
        let (end, byte) = self.side(true)?;
        self.load(Held::Capacity);
        self.spilled_accu()?;
        Some((Self::at_byte(end, byte)?, None))
    }

    /// One side's byte through its pointer: of a pointer formal or an
    /// instance's, or of an element of a global DB.
    fn side(&mut self, load: bool) -> Option<(End, u16)> {
        match self.peek(0)? {
            Op::Prologue(Prologue::Pointer(_) | Prologue::KeptDbNumber(_)) => {
                let end = self.reach(None)?;
                Some((end, self.through_byte(load)?))
            }
            _ => self.db_access(load),
        }
    }

    /// `LAR1 LD n; OPN DB k; L B [AR1,P#byte.0]` of an element of a global
    /// DB. Optimized, the address is ACCU1 as the copy is entered, for a
    /// bare `LAR1` between TAKs, and the copy spills it after the access
    /// for the pointers the loops build (lsta1204c `FC34010`).
    fn db_access(&mut self, load: bool) -> Option<(End, u16)> {
        let offset = match self.peek(0)? {
            Op::Ar1From(offset) => {
                self.at += 1;
                Some(offset)
            }
            _ => {
                self.taks();
                self.eat(Op::Prologue(Prologue::Lar1))?;
                self.taks();
                None
            }
        };
        let Op::DbThrough {
            load: found,
            db,
            byte,
        } = self.next()?
        else {
            return None;
        };
        if found != load {
            return None;
        }
        let offset = match offset {
            Some(offset) => offset,
            None => {
                self.spilled_accu()?;
                self.index_in_accu?
            }
        };
        self.scratch.push(offset);
        Some((End::Db(db, offset), byte))
    }

    fn at_byte(end: End, byte: u16) -> Option<End> {
        match end {
            End::Formal(index, _) => Some(End::Formal(index, byte)),
            _ if byte == 0 => Some(end),
            _ => None,
        }
    }

    fn through_byte(&mut self, load: bool) -> Option<u16> {
        match self.next()? {
            Op::Through {
                load: found,
                local: false,
                width: Width::Byte,
                byte,
            } if found == load => Some(byte),
            _ => None,
        }
    }

    /// The source's length into ACCU1, beside the capacity.
    fn length(&mut self) -> Option<End> {
        let end = match self.peek(0)? {
            Op::HeldByte { load: true, at } => {
                self.at += 1;
                End::Held(at.at(at.byte().checked_sub(1)?))
            }
            _ => {
                let (end, byte) = self.side(true)?;
                Self::at_byte(end, byte.checked_sub(1)?)?
            }
        };
        self.load(Held::Length);
        Some(end)
    }

    /// `L`/`T` through AR1; `L D [AR1,P#2.0]` reads as a prologue's.
    fn through(&mut self, load: bool, local: bool, width: Width, byte: u16) -> Option<()> {
        let through = Op::Through {
            load,
            local,
            width,
            byte,
        };
        match self.next()? {
            op if op == through => Some(()),
            Op::Prologue(Prologue::Address)
                if load && !local && width == Width::Dword && byte == 2 =>
            {
                Some(())
            }
            _ => None,
        }
    }

    /// `>=I; JC m; TAK; m:`: the smaller of the two in ACCU1.
    fn least(&mut self) -> Option<()> {
        let mut compared = self.accu;
        compared.sort_by_key(|held| *held as u8);
        if compared != [Held::Capacity, Held::Length] {
            return None;
        }
        self.eat(Op::AtLeast)?;
        let Op::Jc(target) = self.next()? else {
            return None;
        };
        self.eat(Op::Prologue(Prologue::Tak))?;
        (self.offset()? == target).then_some(())?;
        self.accu = [Held::Least, Held::Other];
        self.spilled_accu()
    }

    /// The smaller one stored as the target's length.
    fn store_length(&mut self, to: End) -> Option<()> {
        match to {
            End::Held(at) => self.eat(Op::HeldByte {
                load: false,
                at: at.at(at.byte().checked_add(1)?),
            })?,
            End::Db(..) => {
                let (found, byte) = self.db_access(false)?;
                (found == to && byte == 1).then_some(())?;
            }
            _ => {
                self.reach(Some(to))?;
                let offset = match to {
                    End::Formal(_, byte) => byte,
                    _ => 0,
                };
                self.through(false, false, Width::Byte, offset.checked_add(1)?)?;
            }
        }
        (self.accu[0] == Held::Least).then_some(())
    }

    /// `L B#16#4; /I; T LW q; RRD 16; T LW r`: the double words and the
    /// bytes left, their scratch words.
    fn split(&mut self) -> Option<(u16, u16)> {
        self.eat(Op::Byte(4))?;
        self.eat(Op::Divide)?;
        let words = self.kept()?;
        self.eat(Op::RotateHalf)?;
        let bytes = self.kept()?;
        Some((words, bytes))
    }

    /// `T LW n` into scratch.
    fn kept(&mut self) -> Option<u16> {
        let Op::Prologue(Prologue::Keep(word)) = self.next()? else {
            return None;
        };
        self.scratch.push(word);
        Some(word)
    }

    /// `T LD n` into scratch.
    fn spilled(&mut self) -> Option<u16> {
        let Op::Prologue(Prologue::Spill(dword)) = self.next()? else {
            return None;
        };
        self.scratch.push(dword);
        Some(dword)
    }

    /// The pointer of one side kept in scratch for the loops: the area
    /// pointer, then the DB number.
    fn pointer(&mut self, end: End) -> Option<Side> {
        let pointer = match end {
            End::Formal(index, byte) => {
                self.eat(Op::Prologue(Prologue::Pointer(index)))?;
                self.eat(Op::Prologue(Prologue::Lar1))?;
                self.eat(Op::Prologue(Prologue::Address))?;
                if byte != 0 {
                    self.eat(Op::AddDint(i32::from(byte) * 8))?;
                }
                let pointer = self.spilled()?;
                self.eat(Op::Prologue(Prologue::Pointer(index)))?;
                self.eat(Op::Prologue(Prologue::Lar1))?;
                self.eat(Op::Prologue(Prologue::DbNumber))?;
                pointer
            }
            End::Indexed(index, offset) => {
                self.eat(Op::Prologue(Prologue::Pointer(index)))?;
                self.eat(Op::Prologue(Prologue::Lar1))?;
                self.eat(Op::Prologue(Prologue::Address))?;
                self.eat(Op::LoadDword(offset))?;
                self.eat(Op::AddD)?;
                let pointer = self.spilled()?;
                self.eat(Op::Prologue(Prologue::Pointer(index)))?;
                self.eat(Op::Prologue(Prologue::Lar1))?;
                self.eat(Op::Prologue(Prologue::DbNumber))?;
                pointer
            }
            End::Db(db, offset) => {
                self.eat(Op::LoadDword(offset))?;
                self.eat(Op::OrDword(0x8400_0000))?;
                let pointer = self.spilled()?;
                self.eat(Op::Word(db))?;
                pointer
            }
            End::Kept(byte) => {
                self.eat(Op::Prologue(Prologue::KeptAddress(byte.checked_add(2)?)))?;
                let pointer = self.spilled()?;
                self.eat(Op::Prologue(Prologue::KeptDbNumber(byte)))?;
                pointer
            }
            // Area 87 is the block's own L, which the loop reaches
            // through `LD [AR1,..]`.
            End::Held(Holder::Local(byte)) => {
                self.eat(Op::Dword(0x8700_0000 | (u32::from(byte) * 8)))?;
                let pointer = self.spilled()?;
                return Some(Side { pointer, db: None });
            }
            End::Held(Holder::Instance(byte)) => {
                self.eat(Op::Tar2)?;
                self.eat(Op::AddDint(i32::from(byte) * 8))?;
                let pointer = self.spilled()?;
                self.eat(Op::InstanceDb)?;
                pointer
            }
            End::Held(Holder::Db { db, byte }) => {
                self.eat(Op::Dword(0x8400_0000 | (u32::from(byte) * 8)))?;
                let pointer = self.spilled()?;
                self.eat(Op::Word(db))?;
                pointer
            }
        };
        let db = self.kept()?;
        Some(Side {
            pointer,
            db: Some(db),
        })
    }

    /// One loop of the copy, `count` moves of `width` from `from` to `to`,
    /// skipped when the count is zero.
    fn copy_loop(&mut self, width: Width, count: u16, from: Side, to: Side) -> Option<()> {
        let step = match width {
            Width::Dword => 4,
            _ => 1,
        };
        self.eat(Op::Byte(0))?;
        self.eat(Op::LoadWord(count))?;
        self.eat(Op::Equal)?;
        let Op::Jc(end) = self.next()? else {
            return None;
        };
        let top = self.offset()?;
        self.eat(Op::Prologue(Prologue::Keep(count)))?;
        for (side, load) in [(from, true), (to, false)] {
            self.eat(Op::Ar1From(side.pointer))?;
            if let Some(db) = side.db {
                self.eat(Op::Prologue(Prologue::Open(db)))?;
            }
            self.through(load, side.db.is_none(), width, 2)?;
            self.eat(Op::AddAr1(step))?;
            self.eat(Op::Prologue(Prologue::SpillAr1(side.pointer)))?;
        }
        self.eat(Op::LoadWord(count))?;
        self.eat(Op::Loop(top))?;
        (self.offset()? == end).then_some(())
    }
}

/// `L`/`T` of a byte through AR1 in the DB or DI register, opened by the
/// number `opened`.
fn db_through(instruction: &Instr, registers: DbRegisters) -> Option<Op> {
    let InstrKind::Op { mnemonic, operand } = &instruction.kind else {
        return None;
    };
    let Some(&Operand::RegisterIndirect {
        area: Some(area @ (Area::Db | Area::Di)),
        width: Width::Byte,
        register: AddressRegister::Ar1,
        byte,
        bit: 0,
    }) = operand.as_ref()
    else {
        return None;
    };
    let load = match *mnemonic {
        mn!("L") => true,
        mn!("T") => false,
        _ => return None,
    };
    Some(Op::DbThrough {
        load,
        db: registers.number(area == Area::Di)?,
        byte,
    })
}

/// The copy starting `instructions`: how many it takes, and the move.
pub(super) struct Found {
    pub(super) len: usize,
    pub(super) moved: TextMove,
}

/// The copy starting `instructions`, whose DB accesses `qualify` resolves
/// by their place among them.
pub(super) fn copy(
    instructions: &[Instr],
    qualify: impl Fn(usize, &Operand) -> Option<Operand>,
    registers: impl Fn(usize) -> DbRegisters,
    frame: &Frame<'_>,
) -> Option<Found> {
    let mut ops = Vec::new();
    for (index, instruction) in instructions.iter().take(120).enumerate() {
        let op = match Op::of(instruction) {
            Op::OpenDb => continue,
            Op::DbByte { load, byte } => {
                let qualified = instruction
                    .operand()
                    .and_then(|operand| qualify(index, operand));
                let Some(Operand::Qualified { db, .. }) = qualified else {
                    ops.push((index, Op::Other));
                    continue;
                };
                Op::HeldByte {
                    load,
                    at: Holder::Db { db, byte },
                }
            }
            Op::Other => db_through(instruction, registers(index)).unwrap_or(Op::Other),
            op => op,
        };
        ops.push((index, op));
    }
    let mut reader = Reader {
        instructions,
        ops,
        at: 0,
        accu: [Held::Other; 2],
        scratch: Vec::new(),
        spills: Vec::new(),
        index_in_accu: None,
    };
    // A copy starts with its first instruction, not an `OPN DB` before.
    if reader.ops.first().is_none_or(|&(index, _)| index != 0) {
        return None;
    }
    let (to, capacity) = reader.capacity()?;
    let from = reader.length()?;
    reader.least()?;
    reader.store_length(to)?;
    let (words, bytes) = reader.split()?;
    let to_side = reader.pointer(to)?;
    let from_side = reader.pointer(from)?;
    reader.copy_loop(Width::Dword, words, from_side, to_side)?;
    reader.copy_loop(Width::Byte, bytes, from_side, to_side)?;
    let to = target(to, capacity, frame)?;
    let from = source(from, frame)?;
    let scratch = scratch_span(&reader.scratch, frame)?;
    // The offset the copy spills is the one an end adds.
    if let Some(spilled) = reader.index_in_accu {
        let ends = [
            match to {
                TextEnd::Indexed(indexed) => Some(indexed),
                TextEnd::Ref(_) => None,
            },
            match from {
                TextFrom::Indexed(indexed) => Some(indexed),
                _ => None,
            },
        ];
        if !ends.iter().flatten().any(|end| end.index == spilled) {
            return None;
        }
    }
    Some(Found {
        len: reader.len(),
        moved: TextMove {
            from,
            to,
            scratch,
            index_in_accu: reader.index_in_accu,
        },
    })
}

/// The STRING named by an endpoint. Oracle lift373 FC8933 uses a formal
/// pointer plus P#10.0 for element two, and adds L#80 to its loop pointer.
fn var(end: End, frame: &Frame<'_>) -> Option<TextRef> {
    let owner = match end {
        End::Indexed(..) | End::Db(..) => return None,
        End::Formal(index, byte) => frame.formal_text(index, byte)?,
        End::Kept(byte) => TextRef::Var(frame.pointer_in_instance(byte)?),
        End::Held(at) => match frame.cell(&at.header())? {
            Cell::Text(text) if text.part == crate::machine::TextPart::Header => text.owner,
            _ => return None,
        },
    };
    frame.text_owner_capacity(owner).map(|_| owner)
}

/// An element of an ARRAY OF STRING at a variable index: of the formal, or
/// of a global DB; which element is for execution to tell from the offset.
fn indexed(end: End, capacity: Option<u8>, frame: &Frame<'_>) -> Option<Indexed> {
    let (within, index) = match end {
        End::Indexed(formal, index) => {
            let array = frame
                .formal_at(formal)
                .filter(|&var| frame.is_pointer_formal(var))?;
            (Within::Formal(array), index)
        }
        End::Db(db, index) => (Within::Db(db), index),
        _ => return None,
    };
    Some(Indexed {
        within,
        index,
        capacity,
    })
}

/// The target, the capacity stored into one held by value its own.
fn target(end: End, capacity: Option<u8>, frame: &Frame<'_>) -> Option<TextEnd> {
    if let End::Indexed(..) | End::Db(..) = end {
        return indexed(end, capacity, frame).map(TextEnd::Indexed);
    }
    let owner = var(end, frame)?;
    (capacity.is_none() || capacity == frame.text_owner_capacity(owner))
        .then_some(TextEnd::Ref(owner))
}

/// The source: a STRING, or a constant the code built in scratch.
fn source(end: End, frame: &Frame<'_>) -> Option<TextFrom> {
    if let End::Indexed(..) | End::Db(..) = end {
        return indexed(end, None, frame).map(TextFrom::Indexed);
    }
    if let End::Held(at @ Holder::Local(byte)) = end
        && let Some(Cell::Scratch { .. }) = frame.cell(&at.header())
    {
        return Some(TextFrom::Scratch(byte));
    }
    var(end, frame).map(TextFrom::Ref)
}

/// The bytes of the scratch words and double words the copy writes, all
/// of them scratch.
fn scratch_span(words: &[u16], frame: &Frame<'_>) -> Option<Range<u16>> {
    let scratch = |offset| {
        matches!(
            frame.cell(&Operand::Local {
                width: Width::Word,
                offset,
            }),
            Some(Cell::Scratch { .. })
        )
    };
    if !words.iter().all(|&word| scratch(word)) {
        return None;
    }
    let start = *words.iter().min()?;
    let end = words.iter().max()?.checked_add(4)?;
    Some(start..end)
}
