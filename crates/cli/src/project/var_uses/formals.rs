//! A DB member reached through a STRUCT formal of an FB that STL code
//! passes by pointer: the FB's code never names the DB, and the caller
//! never names the member, so neither shows in the DB's users. Both halves
//! are in the code, though.
//!
//! The caller of an FB with an instance DB stores the actual into the
//! instance before `UC FB n`: a word with the DB's number and a double word
//! with the area pointer, at the formal's slot (`L W#16#10; T DBW 24; L
//! DW#16#84000000; T DBD 26`, the pointer `P#DBX 0.0` of DB 16). The FB reads
//! the same two cells through its own instance (`L DIW [AR2,P#24.0]` for the
//! number, `L DID [AR2,P#26.0]; LAR1` for the pointer) and addresses the
//! members from AR1 (`= [AR1,P#48.2]`). Evidence: synthetic holdout B, OB1
//! calling FB 73 with DB 90 and the DB 16 STRUCT as `Boiler`.
//!
//! A formal given two different actuals (by the same instance DB, or by one
//! caller between calls) is left out, as is an FB whose address register is
//! reloaded by anything this pass does not read.

use sclbench_lift::Flow;
use sclbench_mc7::{
    AddressRegister, Area, Constant, DbAddress, Instr, InstrKind, Mnemonic, Operand, Width,
};
use std::collections::BTreeMap;

/// A member access an FB makes through a formal's pointer: `byte` and
/// `bit` count from the start of what the caller passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FormalAccess {
    pub width: Width,
    pub byte: u16,
    pub bit: u8,
    pub flow: Flow,
}

/// The accesses of an FB's code through each formal slot of the instance
/// (the byte of its DB number word there), as the code shows them;
/// `flow_of` says whether an operation reads or writes.
pub(super) fn formal_accesses(
    instructions: &[Instr],
    flow_of: impl Fn(Mnemonic) -> Flow,
) -> BTreeMap<u16, Vec<FormalAccess>> {
    let mut found: BTreeMap<u16, Vec<FormalAccess>> = BTreeMap::new();
    let mut track = Track {
        ar2: Some(0),
        ar1: None,
    };
    for (at, instr) in instructions.iter().enumerate() {
        if instr.label.is_some() {
            track.ar1 = None;
        }
        let InstrKind::Op { mnemonic, operand } = &instr.kind else {
            // a callee leaves AR1 as it likes; AR2 is the caller's again
            track.ar1 = None;
            continue;
        };
        if let Some((slot, access)) = track.access(*mnemonic, operand.as_ref(), &flow_of) {
            found.entry(slot).or_default().push(access);
        }
        track.step(instructions, at, *mnemonic, operand.as_ref());
    }
    found
}

/// AR2 and AR1 as far as the listing shows them.
#[derive(Debug)]
struct Track {
    /// AR2 moved from the instance's start by this many bits (16-bit
    /// wrap); `None` once anything else wrote it.
    ar2: Option<i32>,
    /// AR1 holds the pointer of the formal at this slot, moved on by `add`
    /// bytes.
    ar1: Option<(u16, u16)>,
}

impl Track {
    fn access(
        &self,
        mnemonic: Mnemonic,
        operand: Option<&Operand>,
        flow_of: &impl Fn(Mnemonic) -> Flow,
    ) -> Option<(u16, FormalAccess)> {
        let (slot, add) = self.ar1?;
        let Some(Operand::RegisterIndirect {
            area: None | Some(Area::Db),
            width,
            register: AddressRegister::Ar1,
            byte,
            bit,
        }) = operand
        else {
            return None;
        };
        let access = FormalAccess {
            width: *width,
            byte: add.checked_add(*byte)?,
            bit: *bit,
            flow: flow_of(mnemonic),
        };
        Some((slot, access))
    }

    fn step(&mut self, all: &[Instr], at: usize, mnemonic: Mnemonic, operand: Option<&Operand>) {
        match (mnemonic, operand) {
            (Mnemonic::Lar1, None) => self.ar1 = self.pointer_loaded(all, at),
            (Mnemonic::AddAr1, Some(Operand::Pointer { byte, bit: 0, .. })) => {
                self.ar1 = self.ar1.and_then(|(slot, add)| {
                    Some((slot, add.checked_add(u16::try_from(*byte).ok()?)?))
                });
            }
            // another DB opened: the area-less accesses are in that one
            (Mnemonic::Lar1 | Mnemonic::AddAr1 | Mnemonic::Cdb | Mnemonic::Opn, _) => {
                self.ar1 = None;
            }
            (Mnemonic::AddAr2, Some(Operand::Pointer { byte, bit, .. })) => {
                let bits = i32::try_from(*byte).ok().map(|b| b * 8 + i32::from(*bit));
                // the instruction adds a 16-bit count of bits: P#7704.0
                // undoes P#488.0
                self.ar2 = self.ar2.zip(bits).map(|(a, b)| (a + b) & 0xFFFF);
            }
            (Mnemonic::Lar2 | Mnemonic::AddAr2, _) => self.ar2 = None,
            _ => {}
        }
    }

    /// The slot whose pointer `LAR1` at `at` loads: `L DID [AR2,P#26.0]`
    /// right before it, with the DB number word of the same formal read
    /// (`L DIW [AR2,P#24.0]`) a few instructions earlier, AR2 at the
    /// instance's start.
    fn pointer_loaded(&self, all: &[Instr], at: usize) -> Option<(u16, u16)> {
        if self.ar2 != Some(0) {
            return None;
        }
        let before = at.checked_sub(1)?;
        let slot = di_cell(all.get(before)?, Width::Dword)?.checked_sub(2)?;
        let number_read = all[at.saturating_sub(8)..before]
            .iter()
            .any(|i| di_cell(i, Width::Word) == Some(slot));
        number_read.then_some((slot, 0))
    }
}

/// The byte of `L D?W [AR2,P#n.0]`, a load of a cell of the instance of
/// `width`.
fn di_cell(instr: &Instr, width: Width) -> Option<u16> {
    let InstrKind::Op {
        mnemonic: Mnemonic::L,
        operand:
            Some(Operand::RegisterIndirect {
                area: Some(Area::Di),
                width: w,
                register: AddressRegister::Ar2,
                byte,
                bit: 0,
            }),
    } = &instr.kind
    else {
        return None;
    };
    (*w == width).then_some(*byte)
}

/// What a caller stored into an instance DB before calling its FB: the
/// formal at `slot` points at `byte` of `db`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Passed {
    pub instance: u16,
    pub slot: u16,
    pub db: u16,
    pub byte: u16,
}

/// The constant `T` at `at` stores, into a cell `address` of `width`
/// (`L W#16#10; T DBW 24`, `L DW#16#84000000`, `L P#DBX 0.0`).
fn stored_value(instructions: &[Instr], at: usize, width: Width) -> Option<u32> {
    let InstrKind::Op {
        mnemonic: Mnemonic::T,
        ..
    } = &instructions.get(at)?.kind
    else {
        return None;
    };
    let InstrKind::Op {
        mnemonic: Mnemonic::L,
        operand: Some(loaded),
    } = &instructions.get(at.checked_sub(1)?)?.kind
    else {
        return None;
    };
    match (width, loaded) {
        (Width::Word, Operand::Const(Constant::Word(w))) => Some(u32::from(*w)),
        (Width::Word, Operand::Const(Constant::Int(i))) => Some(u32::from(u16::try_from(*i).ok()?)),
        (Width::Dword, Operand::Const(Constant::Dword(d))) => Some(*d),
        (
            Width::Dword,
            Operand::Pointer {
                area: Some(Area::Db),
                byte,
                bit,
            },
        ) => Some(0x8400_0000 | (byte << 3) | u32::from(*bit)),
        _ => None,
    }
}

/// The actuals a block passes by pointer: at each `UC FB` whose DI is an
/// instance DB, the formals whose number word and pointer were stored into
/// that DB before. `cells` is the DB cell each instruction touches and
/// `calls` the DB (DI) each call runs with, both one per instruction.
pub(super) fn passed(
    instructions: &[Instr],
    cells: &[Option<DbAddress>],
    calls: &[Option<u16>],
) -> Vec<Passed> {
    let mut words: BTreeMap<(u16, u16), u16> = BTreeMap::new();
    let mut pointers: BTreeMap<(u16, u16), u32> = BTreeMap::new();
    let mut found = Vec::new();
    for at in 0..instructions.len() {
        if let Some(cell) = cells.get(at).copied().flatten() {
            let key = (cell.db, cell.byte);
            match cell.width {
                Width::Word => {
                    if let Some(v) = stored_value(instructions, at, Width::Word) {
                        words.insert(key, v as u16);
                    }
                }
                Width::Dword => {
                    if let Some(v) = stored_value(instructions, at, Width::Dword) {
                        pointers.insert(key, v);
                    }
                }
                _ => {}
            }
        }
        if let Some(instance) = calls.get(at).copied().flatten() {
            found.extend(passed_at(&words, &pointers, instance));
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The formals of instance DB `instance` with a number word at `slot` and
/// a pointer at `slot + 2` stored.
fn passed_at(
    words: &BTreeMap<(u16, u16), u16>,
    pointers: &BTreeMap<(u16, u16), u32>,
    instance: u16,
) -> Vec<Passed> {
    let mut found = Vec::new();
    for (&(db, slot), &number) in words {
        let Some(&pointer) = slot.checked_add(2).and_then(|p| pointers.get(&(db, p))) else {
            continue;
        };
        // an area pointer to a DB (`84`) at a whole byte
        if db != instance || number == 0 || pointer >> 24 != 0x84 || pointer & 7 != 0 {
            continue;
        }
        found.push(Passed {
            instance,
            slot,
            db: number,
            byte: u16::try_from((pointer & 0x7_FFFF) >> 3).unwrap_or(u16::MAX),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instr(mnemonic: Mnemonic, operand: Option<Operand>) -> Instr {
        Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        }
    }

    fn di(width: Width, byte: u16) -> Option<Operand> {
        Some(Operand::RegisterIndirect {
            area: Some(Area::Di),
            width,
            register: AddressRegister::Ar2,
            byte,
            bit: 0,
        })
    }

    fn through_ar1(width: Width, byte: u16, bit: u8) -> Option<Operand> {
        Some(Operand::RegisterIndirect {
            area: None,
            width,
            register: AddressRegister::Ar1,
            byte,
            bit,
        })
    }

    fn pointer(byte: u32) -> Option<Operand> {
        Some(Operand::Pointer {
            area: None,
            byte,
            bit: 0,
        })
    }

    fn flow(mnemonic: Mnemonic) -> Flow {
        match mnemonic {
            Mnemonic::Assign | Mnemonic::T => Flow::Out,
            _ => Flow::In,
        }
    }

    /// The FB loads the formal's number and pointer, then writes a bit and
    /// reads a double word through AR1.
    fn through_formal() -> Vec<Instr> {
        use Mnemonic::{A, Assign, L, Lar1, Tak};
        vec![
            instr(L, di(Width::Word, 24)),
            instr(Tak, None),
            instr(L, di(Width::Dword, 26)),
            instr(Lar1, None),
            instr(A, through_ar1(Width::Bit, 48, 3)),
            instr(Assign, through_ar1(Width::Bit, 48, 2)),
            instr(L, through_ar1(Width::Dword, 4, 0)),
        ]
    }

    fn found(list: &[Instr]) -> Vec<(u16, u16, u8, Flow)> {
        formal_accesses(list, flow)
            .into_iter()
            .flat_map(|(slot, v)| {
                v.into_iter()
                    .map(move |a| (slot, a.byte, a.bit, a.flow))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn a_pointer_taken_from_a_formal_slot_gives_the_members_it_reaches() {
        let want = [
            (24, 48, 3, Flow::In),
            (24, 48, 2, Flow::Out),
            (24, 4, 0, Flow::In),
        ];
        assert_eq!(found(&through_formal()), want);
    }

    #[test]
    fn a_pointer_without_the_number_read_a_call_or_a_new_open_gives_nothing() {
        use Mnemonic::{A, Cdb, Opn};
        let mut no_number = through_formal();
        no_number.remove(0);
        assert_eq!(found(&no_number), []);
        for cut in [
            instr(Cdb, None),
            instr(Opn, Some(Operand::Symbol("dbp".into()))),
        ] {
            let mut list = through_formal();
            list.insert(4, cut);
            assert_eq!(found(&list), [], "after {:?}", list[4]);
        }
        let mut labelled = through_formal();
        labelled.insert(4, instr(A, through_ar1(Width::Bit, 0, 0)));
        labelled[4].label = Some("M001".into());
        // the label forgets AR1 before the access
        assert_eq!(found(&labelled).len(), 0);
    }

    #[test]
    fn ar2_moved_into_a_multi_instance_is_not_the_instance_s_start() {
        use Mnemonic::{AddAr2, Lar2};
        let mut moved = through_formal();
        moved.insert(0, instr(AddAr2, pointer(488)));
        assert_eq!(found(&moved), []);
        // and back: P#7704.0 is 488 bytes less, in a 16-bit count of bits
        let mut back = through_formal();
        back.insert(0, instr(AddAr2, pointer(7704)));
        back.insert(0, instr(AddAr2, pointer(488)));
        assert_eq!(found(&back).len(), 3);
        let mut loaded = through_formal();
        loaded.insert(0, instr(Lar2, None));
        assert_eq!(found(&loaded), []);
    }

    #[test]
    fn a_pointer_moved_on_adds_its_bytes() {
        use Mnemonic::AddAr1;
        let mut list = through_formal();
        list.insert(4, instr(AddAr1, pointer(10)));
        let got = found(&list);
        assert_eq!((got[0].1, got[2].1), (58, 14));
    }

    fn store(db: u16, byte: u16, width: Width) -> Option<DbAddress> {
        Some(DbAddress {
            db,
            width,
            byte,
            bit: 0,
        })
    }

    /// `L W#16#10; T DBW 24; L DW#16#84000000; T DBD 26; UC FB`, then the
    /// same formal given another pointer.
    fn stores() -> (Vec<Instr>, Vec<Option<DbAddress>>) {
        use Mnemonic::{L, T};
        let number = |v| instr(L, Some(Operand::Const(Constant::Word(v))));
        let area = |v| instr(L, Some(Operand::Const(Constant::Dword(v))));
        let list = vec![
            number(0x10),
            instr(T, None),
            area(0x8400_0000),
            instr(T, None),
            instr(Mnemonic::Tak, None),
            number(0x10),
            instr(T, None),
            area(0x8400_0040),
            instr(T, None),
            instr(Mnemonic::Tak, None),
        ];
        let cells = vec![
            None,
            store(90, 24, Width::Word),
            None,
            store(90, 26, Width::Dword),
            None,
            None,
            store(90, 24, Width::Word),
            None,
            store(90, 26, Width::Dword),
            None,
        ];
        (list, cells)
    }

    #[test]
    fn a_caller_s_stores_before_the_call_give_the_actual() {
        let (list, cells) = stores();
        let mut calls = vec![None; list.len()];
        calls[4] = Some(90);
        let got = passed(&list, &cells, &calls);
        let want = Passed {
            instance: 90,
            slot: 24,
            db: 16,
            byte: 0,
        };
        assert_eq!(got, [want]);
        // the second call, after the pointer changed: both are listed
        calls[9] = Some(90);
        let got = passed(&list, &cells, &calls);
        assert_eq!(got.iter().map(|p| p.byte).collect::<Vec<_>>(), [0, 8]);
        // a call with another DB in DI takes none of them
        let mut other = vec![None; list.len()];
        other[4] = Some(91);
        assert_eq!(passed(&list, &cells, &other), []);
    }
}
