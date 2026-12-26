//! The inputs an STL caller sets in an FB's instance right before a
//! `UC`/`CC` of the FB (the "unrolled" form, no parameter list): `A x; = DIX
//! 0.1`, `L y; T DIW 2` into the instance DB, or `= #inst.IN1` into the
//! caller's own multi-instance. The value is what the code just before the
//! store holds, read only where it is plain: one operand, an AND or an OR
//! chain of them, perhaps negated, or the cell another `=` stored the same
//! result in. A jump or a call between the store and the `UC`, a store
//! through a register, a value a computation left in ACCU1: nothing is said
//! of that input. An input the code does not write before the call is not
//! listed either (an FB keeps its last value).

use super::{stl_members::Accesses, stl_staging::Flow};
use sclbench_mc7::{AddressRegister, Area, DataType, Interface, Mnemonic, Operand, Section, Width};
use std::collections::BTreeSet;

/// Where the instance the `UC` runs lies, for the stores to find it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) enum Home {
    /// `db` from `base`: the whole DB, or a multi-instance inside it.
    Db { db: u16, base: u16 },
    /// The caller's own multi-instance, named `name` in its statics, at
    /// byte `base` of the caller's instance (what `+AR2` moves AR2 by
    /// before the call).
    Member { name: String, base: u16 },
}

/// An input the code sets: the formal, the value, and the instruction
/// that holds the operand (a member's comment can come from it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct Input {
    pub formal: String,
    pub actual: String,
    pub at: Option<usize>,
}

/// An input of the callee that the instance keeps by value.
struct Slot {
    name: String,
    /// Its index among the callee's declarations: the number a member of a
    /// multi-instance carries in the caller (`IN1`, `STAT3`).
    decl: usize,
    byte: u16,
    bit: Option<u8>,
    /// Bytes it takes; a BOOL one.
    size: u16,
}

/// A place of the instance: where it starts, which bit of a BOOL, how many
/// bytes it takes.
#[derive(Clone, Copy)]
struct CellAt {
    byte: u16,
    bit: Option<u8>,
    size: u16,
}

/// What one store writes into the instance.
enum Target {
    /// Not the instance.
    Other,
    /// A store whose place is not known: nothing before it can be trusted.
    Barrier,
    /// A cell of the instance, by its offset from the instance's start.
    Cell(CellAt),
    /// A member of the caller's own multi-instance, by name.
    Name(String),
}

/// The inputs set before the `UC`/`CC` at `at`, in code order.
pub(in crate::project) fn instance_inputs(
    flow: &Flow<'_>,
    accesses: &[Accesses],
    at: usize,
    callee: &Interface,
    home: &Home,
) -> Vec<Input> {
    let slots = input_slots(callee);
    let reader = Reader { flow, accesses };
    let mut seen = BTreeSet::new();
    let mut found: Vec<(usize, Input)> = Vec::new();
    let mut moved = false;
    let mut next = at;
    while next > 0 && !flow.entered(next) {
        let write = next - 1;
        if flow.breaks(write) {
            break;
        }
        next = write;
        let Some((mnemonic, operand)) = flow.op(write) else {
            continue;
        };
        if matches!(home, Home::Member { .. }) && moves_ar2(mnemonic) {
            // the stores before another move are relative to another AR2
            if moved {
                break;
            }
            moved = true;
            continue;
        }
        let Some(operand) = operand.filter(|_| stores(mnemonic)) else {
            continue;
        };
        let touched = match target(operand, accesses.get(write), home, moved) {
            Target::Other => continue,
            Target::Barrier => break,
            Target::Cell(cell) => slots_at(&slots, Some(cell), None),
            Target::Name(name) => slots_at(&slots, None, Some(&name)),
        };
        for (index, exact) in touched {
            if !seen.insert(index) {
                continue;
            }
            let value = exact.then(|| reader.value(mnemonic, write)).flatten();
            if let Some((actual, at)) = value {
                let formal = slots[index].name.clone();
                found.push((write, Input { formal, actual, at }));
            }
        }
    }
    found.sort_by_key(|(write, _)| *write);
    found.into_iter().map(|(_, input)| input).collect()
}

/// Whether the operation writes its operand.
fn stores(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Assign
            | Mnemonic::T
            | Mnemonic::S
            | Mnemonic::R
            | Mnemonic::EdgeN
            | Mnemonic::EdgeP
            | Mnemonic::Tar1
            | Mnemonic::Tar2
    )
}

/// The scalar inputs of `callee` the instance holds by value (a timer,
/// a block number or a pointer is no value an actual could be read as).
fn input_slots(callee: &Interface) -> Vec<Slot> {
    let declared = callee.declarations();
    callee
        .instance()
        .into_iter()
        .filter(|slot| slot.ty == DataType::Bool || slot.ty.load_width().is_some())
        .filter_map(|slot| {
            let decl = declared
                .iter()
                .position(|d| d.section == Section::In && d.name == slot.name)?;
            Some(Slot {
                size: slot.end.saturating_sub(slot.byte).max(1),
                name: slot.name,
                decl,
                byte: slot.byte,
                bit: slot.bit,
            })
        })
        .collect()
}

/// The declaration index in a member's positional name: `IN1`, `STAT3`,
/// `OUT6` are the declarations 1, 3 and 6. The record numbers every
/// declared variable, and the caller's names for the members of a
/// multi-instance are these (`#Scan.IN0`; STAT where the input has an
/// initial value) until a text names them.
fn positional_index(name: &str) -> Option<usize> {
    let digits = ["IN", "OUT", "IO", "STAT"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))?;
    digits
        .chars()
        .all(|c| c.is_ascii_digit())
        .then(|| digits.parse().ok())
        .flatten()
}

/// The slots a store touches, each with whether the store is exactly that
/// input (same place and size, or the same name). A store that covers part
/// of an input is listed so that no earlier store of it is read.
fn slots_at(slots: &[Slot], cell: Option<CellAt>, name: Option<&str>) -> Vec<(usize, bool)> {
    slots
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| {
            if let Some(name) = name {
                let same = slot.name == name || positional_index(name) == Some(slot.decl);
                return same.then_some((index, true));
            }
            let CellAt { byte, bit, size } = cell?;
            let apart = byte + size <= slot.byte || slot.byte + slot.size <= byte;
            let other_bit = matches!((bit, slot.bit), (Some(a), Some(b)) if a != b);
            if apart || other_bit {
                return None;
            }
            Some((
                index,
                byte == slot.byte && bit == slot.bit && size == slot.size,
            ))
        })
        .collect()
}

/// The member path after `member.` in the composite path `root` + `suffix`,
/// compared piecewise rather than joined into one string.
fn composite_rest(root: &str, suffix: &str, member: &str) -> Option<String> {
    let mut path = root.chars().chain(suffix.chars());
    for expected in member.chars() {
        if path.next() != Some(expected) {
            return None;
        }
    }
    if path.next() != Some('.') {
        return None;
    }
    if member.len() < root.len() {
        Some(format!("{}{}", &root[member.len() + 1..], suffix))
    } else {
        Some(suffix[member.len().saturating_sub(root.len()) + 1..].to_owned())
    }
}

/// Where a store goes, as far as the instance is concerned.
fn target(operand: &Operand, access: Option<&Accesses>, home: &Home, moved: bool) -> Target {
    if let (Home::Member { base, .. }, Some(cell)) = (home, ar2_cell(operand)) {
        // `T DID [AR2,P#114.0]` in the caller: its own instance, relative
        // to the AR2 it entered with, which the `+AR2` before the call
        // moves to the callee. Stores after that move are the callee's own
        // offsets: not read.
        return match (moved, cell.byte.checked_sub(*base)) {
            (true, Some(byte)) => Target::Cell(CellAt { byte, ..cell }),
            _ => Target::Barrier,
        };
    }
    if let Operand::Symbol(name) = operand {
        return match home {
            Home::Member { name: member, .. } => name
                .trim_start_matches('#')
                .strip_prefix(member.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                .map_or(Target::Other, |rest| Target::Name(rest.to_owned())),
            Home::Db { .. } => Target::Other,
        };
    }
    if let Operand::Composite { root, suffix } = operand {
        return match home {
            Home::Member { name: member, .. } => {
                composite_rest(root, suffix, member).map_or(Target::Other, Target::Name)
            }
            Home::Db { .. } => Target::Other,
        };
    }
    if access.is_some_and(|a| a.reach.is_some()) {
        return Target::Barrier;
    }
    if let Some(touched) = access.and_then(|a| a.operand) {
        let address = touched.address;
        return match home {
            Home::Db { db, base } if address.db == *db && address.byte >= *base => {
                Target::Cell(CellAt {
                    byte: address.byte - base,
                    bit: (address.width == Width::Bit).then_some(address.bit),
                    size: width_bytes(address.width),
                })
            }
            _ => Target::Other,
        };
    }
    if reaches_db(operand) {
        Target::Barrier
    } else {
        Target::Other
    }
}

fn width_bytes(width: Width) -> u16 {
    match width {
        Width::Bit | Width::Byte => 1,
        Width::Word => 2,
        Width::Dword => 4,
    }
}

/// Whether the operation sets or moves AR2.
fn moves_ar2(mnemonic: Mnemonic) -> bool {
    matches!(mnemonic, Mnemonic::AddAr2 | Mnemonic::Lar2 | Mnemonic::Car)
}

/// The place `DIW [AR2,P#114.0]` addresses, by offset from AR2.
fn ar2_cell(operand: &Operand) -> Option<CellAt> {
    let Operand::RegisterIndirect {
        area: Some(Area::Di),
        width,
        register: AddressRegister::Ar2,
        byte,
        bit,
    } = *operand
    else {
        return None;
    };
    Some(CellAt {
        byte,
        bit: (width == Width::Bit).then_some(bit),
        size: width_bytes(width),
    })
}

/// Whether the operand may be a place of a DB or of the instance that the
/// access pass did not resolve.
fn reaches_db(operand: &Operand) -> bool {
    match operand {
        Operand::Cell { area, .. } | Operand::Bit { area, .. } => {
            matches!(area, Area::Db | Area::Di)
        }
        Operand::RegisterIndirect { area, .. } => {
            matches!(area, None | Some(Area::Db | Area::Di))
        }
        Operand::MemoryIndirect { .. }
        | Operand::Qualified { .. }
        | Operand::DbPath { .. }
        | Operand::DbMember { .. } => true,
        _ => false,
    }
}

/// The values the code stores, read at the instruction before the store.
struct Reader<'a> {
    flow: &'a Flow<'a>,
    accesses: &'a [Accesses],
}

/// A value read: its text and where its operand sits when it is one.
type Value = (String, Option<usize>);

impl Reader<'_> {
    fn value(&self, mnemonic: Mnemonic, write: usize) -> Option<Value> {
        match mnemonic {
            Mnemonic::T => self.loaded(write),
            Mnemonic::Assign => self.condition(write),
            _ => None,
        }
    }

    /// `L x` right before the `T` at `at`.
    fn loaded(&self, at: usize) -> Option<Value> {
        let load = at.checked_sub(1)?;
        if self.flow.entered(at) {
            return None;
        }
        match self.flow.op(load)? {
            (Mnemonic::L, Some(operand)) => Some((self.plain(load, operand)?, Some(load))),
            _ => None,
        }
    }

    /// The instruction before `at` in the same run.
    fn before(&self, at: usize) -> Option<usize> {
        (!self.flow.entered(at))
            .then(|| at.checked_sub(1))
            .flatten()
    }

    /// The condition the `=` at `at` stores: the string before it. `L`, `T`
    /// and `OPN` between leave the result alone; a `=` right before holds
    /// the same result, so it is that cell.
    fn condition(&self, at: usize) -> Option<Value> {
        let mut j = self.before(at)?;
        while matches!(
            self.flow.op(j)?.0,
            Mnemonic::L | Mnemonic::T | Mnemonic::Opn
        ) {
            j = self.before(j)?;
        }
        if self.flow.op(j)?.0 == Mnemonic::Save {
            j = self.before(j)?;
        }
        let mut inverted = false;
        if self.flow.op(j)?.0 == Mnemonic::Not {
            inverted = true;
            j = self.before(j)?;
        }
        let (text, from) = match self.flow.op(j)? {
            (Mnemonic::Set, None) => ("TRUE".to_owned(), None),
            (Mnemonic::Clr, None) => ("FALSE".to_owned(), None),
            (Mnemonic::Assign, Some(operand)) => (self.plain(j, operand)?, Some(j)),
            (Mnemonic::A | Mnemonic::An | Mnemonic::O | Mnemonic::On, Some(_)) => self.chain(j)?,
            _ => return None,
        };
        Some((negate(text, inverted, from.is_none()), from))
    }

    /// The `A`/`AN` string, or `A` then `O`/`ON`, that ends at `last`,
    /// and when it is one operand, where.
    fn chain(&self, last: usize) -> Option<(String, Option<usize>)> {
        let mut terms: Vec<(Mnemonic, usize)> = Vec::new();
        let mut j = last;
        loop {
            match self.flow.op(j)? {
                (m @ (Mnemonic::A | Mnemonic::An | Mnemonic::O | Mnemonic::On), Some(_)) => {
                    terms.push((m, j));
                }
                (Mnemonic::Opn, _) => {}
                _ => break,
            }
            if self.flow.entered(j) {
                break;
            }
            j = j.checked_sub(1)?;
        }
        terms.reverse();
        let (first, first_at) = *terms.first()?;
        let ands = matches!(first, Mnemonic::A | Mnemonic::An);
        let all_and = terms
            .iter()
            .all(|(m, _)| matches!(m, Mnemonic::A | Mnemonic::An));
        let rest_or = terms[1..]
            .iter()
            .all(|(m, _)| matches!(m, Mnemonic::O | Mnemonic::On));
        let joiner = match (ands, all_and, rest_or) {
            (true, true, _) => " AND ",
            (true, false, true) => " OR ",
            _ => return None,
        };
        if !(self.flow.entered(first_at) || self.flow.string_starts_at(first_at)) {
            return None;
        }
        let mut texts = Vec::new();
        for (m, at) in &terms {
            let (_, Some(operand)) = self.flow.op(*at)? else {
                return None;
            };
            let text = self.plain(*at, operand)?;
            texts.push(negate(
                text,
                matches!(m, Mnemonic::An | Mnemonic::On),
                false,
            ));
        }
        match terms.as_slice() {
            [(_, only)] => Some((texts.remove(0), Some(*only))),
            _ => Some((texts.join(joiner), None)),
        }
    }

    /// An operand as the actual, where it names one place for sure: not a
    /// local cell the compiler staged, not through a register, and a bare
    /// DB access with the DB the listing shows open.
    fn plain(&self, at: usize, operand: &Operand) -> Option<String> {
        match operand {
            Operand::Local { .. }
            | Operand::RegisterIndirect { .. }
            | Operand::MemoryIndirect { .. }
            | Operand::Cell { area: Area::L, .. }
            | Operand::Bit { area: Area::L, .. } => None,
            Operand::Cell {
                area: Area::Db | Area::Di,
                ..
            }
            | Operand::Bit {
                area: Area::Db | Area::Di,
                ..
            } => Some(
                self.accesses
                    .get(at)?
                    .operand?
                    .address
                    .operand()
                    .to_string(),
            ),
            _ => Some(operand.to_string()),
        }
    }
}

/// `NOT x`, or `NOT (a AND b)` for a `compound` text; `TRUE` and `FALSE`
/// swap.
fn negate(text: String, inverted: bool, compound: bool) -> String {
    match (inverted, text.as_str()) {
        (false, _) => text,
        (true, "TRUE") => "FALSE".to_owned(),
        (true, "FALSE") => "TRUE".to_owned(),
        (true, _) if compound => format!("NOT ({text})"),
        (true, _) => format!("NOT {text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{Constant, Instr, InstrKind};

    fn instr(at: usize, kind: InstrKind) -> Instr {
        Instr {
            offset: at * 2,
            bytes: Vec::new(),
            label: None,
            kind,
        }
    }

    fn op(mnemonic: Mnemonic, operand: Option<Operand>) -> InstrKind {
        InstrKind::Op { mnemonic, operand }
    }

    fn mem(byte: u16, bit: u8) -> Option<Operand> {
        Some(Operand::Bit {
            area: Area::M,
            byte,
            bit,
        })
    }

    fn di(width: Width, byte: u16) -> Option<Operand> {
        Some(match width {
            Width::Bit => Operand::Bit {
                area: Area::Di,
                byte,
                bit: 0,
            },
            width => Operand::Cell {
                area: Area::Di,
                width,
                offset: byte,
            },
        })
    }

    /// An FB with BOOL `go` (declaration 0, `IN0` before a text names it)
    /// at DIX 0.0, INT `lim` (`IN1`) at DIW 2 and a BOOL output `done`
    /// (`OUT2`) at DIX 4.0.
    fn callee() -> Interface {
        let mut iface = Interface::from_ssbpart(&[1, 0, 0, 6, 0, 0, 0, 1, 1, 5, 1, 1, 2]);
        iface.apply_declaration_text(
            "VAR_INPUT\n go : BOOL;\n lim : INT;\nEND_VAR\nVAR_OUTPUT\n done : BOOL;\nEND_VAR",
        );
        iface
    }

    /// The inputs before the last instruction (the `UC`); the DB access
    /// pass is run as the export runs it.
    fn inputs(kinds: Vec<InstrKind>, home: &Home) -> Vec<(String, String)> {
        let decoded = kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| instr(i, kind))
            .collect::<Vec<_>>();
        let at = decoded.len() - 1;
        let accesses = super::super::stl_members::db_accesses(&decoded, &[0]);
        let flow = Flow {
            decoded: &decoded,
            starts: &[0],
        };
        instance_inputs(&flow, &accesses, at, &callee(), home)
            .into_iter()
            .map(|i| (i.formal, i.actual))
            .collect()
    }

    fn uc() -> InstrKind {
        InstrKind::BlockCall {
            conditional: false,
            block: Operand::Block {
                kind: sclbench_mc7::BlockKind::Fb,
                number: 9,
            },
            parameters: None,
        }
    }

    fn opn_di(number: u16) -> InstrKind {
        op(
            Mnemonic::Opn,
            Some(Operand::Block {
                kind: sclbench_mc7::BlockKind::Di,
                number,
            }),
        )
    }

    fn home() -> Home {
        Home::Db { db: 12, base: 0 }
    }

    #[test]
    fn an_input_stored_in_the_instance_db_is_the_value_before_the_store() {
        // OPN DI 12; A M 1.0; O M 1.1; = DIX 0.0; L MW.. (a constant);
        // T DIW 2; UC
        let kinds = vec![
            opn_di(12),
            op(Mnemonic::A, mem(1, 0)),
            op(Mnemonic::O, mem(1, 1)),
            op(Mnemonic::Assign, di(Width::Bit, 0)),
            op(Mnemonic::L, Some(Operand::Const(Constant::Int(5)))),
            op(Mnemonic::T, di(Width::Word, 2)),
            uc(),
        ];
        assert_eq!(
            inputs(kinds, &home()),
            [
                ("go".to_owned(), "M 1.0 OR M 1.1".to_owned()),
                ("lim".to_owned(), "5".to_owned())
            ]
        );
    }

    #[test]
    fn a_bare_db_operand_takes_the_db_the_listing_has_open() {
        // OPN DB 7; AN DBX 3.0; = DIX 0.0 (DI 12 open by the OPN before)
        let kinds = vec![
            opn_di(12),
            op(
                Mnemonic::Opn,
                Some(Operand::Block {
                    kind: sclbench_mc7::BlockKind::Db,
                    number: 7,
                }),
            ),
            op(
                Mnemonic::An,
                Some(Operand::Bit {
                    area: Area::Db,
                    byte: 3,
                    bit: 0,
                }),
            ),
            op(Mnemonic::Assign, di(Width::Bit, 0)),
            uc(),
        ];
        assert_eq!(
            inputs(kinds, &home()),
            [("go".to_owned(), "NOT DB7.DBX 3.0".to_owned())]
        );
    }

    #[test]
    fn a_member_of_the_callers_own_multi_instance_is_named() {
        let kinds = vec![
            op(Mnemonic::A, mem(1, 0)),
            op(
                Mnemonic::Assign,
                Some(Operand::Symbol("Scan.IN0".to_owned())),
            ),
            op(Mnemonic::L, mem(2, 0)),
            op(Mnemonic::T, Some(Operand::Symbol("Scan.IN1".to_owned()))),
            // another instance, and the output: not inputs of this call
            op(Mnemonic::A, mem(1, 1)),
            op(
                Mnemonic::Assign,
                Some(Operand::Symbol("Other.IN0".to_owned())),
            ),
            op(Mnemonic::A, mem(1, 1)),
            op(
                Mnemonic::Assign,
                Some(Operand::Symbol("Scan.OUT2".to_owned())),
            ),
            uc(),
        ];
        assert_eq!(
            inputs(
                kinds,
                &Home::Member {
                    name: "Scan".to_owned(),
                    base: 76,
                }
            ),
            [
                ("go".to_owned(), "M 1.0".to_owned()),
                ("lim".to_owned(), "M 2.0".to_owned())
            ]
        );
    }

    #[test]
    fn a_result_stored_twice_is_the_cell_the_first_store_wrote() {
        // A M 1.0; = M 9.0; L MW 2; T DIW 2; = DIX 0.0: `L` and `T` leave
        // the result alone
        let kinds = vec![
            opn_di(12),
            op(Mnemonic::A, mem(1, 0)),
            op(Mnemonic::Assign, mem(9, 0)),
            op(Mnemonic::L, mem(2, 0)),
            op(Mnemonic::T, di(Width::Word, 2)),
            op(Mnemonic::Assign, di(Width::Bit, 0)),
            uc(),
        ];
        let got = inputs(kinds, &home());
        assert!(
            got.contains(&("go".to_owned(), "M 9.0".to_owned())),
            "{got:?}"
        );
    }

    #[test]
    fn a_store_relative_to_ar2_is_read_from_the_instances_offset() {
        // the multi-instance starts at byte 76 of the caller's instance
        let ar2 = |byte| {
            Some(Operand::RegisterIndirect {
                area: Some(Area::Di),
                width: Width::Word,
                register: sclbench_mc7::AddressRegister::Ar2,
                byte,
                bit: 0,
            })
        };
        let scan = Home::Member {
            name: "Scan".to_owned(),
            base: 76,
        };
        let add = || {
            op(
                Mnemonic::AddAr2,
                Some(Operand::Pointer {
                    area: None,
                    byte: 76,
                    bit: 0,
                }),
            )
        };
        let kinds = vec![
            // another cell of the caller's instance, then the input at 2
            op(Mnemonic::L, mem(4, 0)),
            op(Mnemonic::T, ar2(30)),
            op(Mnemonic::L, mem(2, 0)),
            op(Mnemonic::T, ar2(78)),
            add(),
            uc(),
        ];
        assert_eq!(
            inputs(kinds, &scan),
            [("lim".to_owned(), "M 2.0".to_owned())]
        );
        // a store after the `+AR2` is relative to the callee already, and
        // the code before it may not be the same AR2: nothing is said
        let after = vec![
            op(Mnemonic::L, mem(2, 0)),
            op(Mnemonic::T, ar2(78)),
            add(),
            op(Mnemonic::T, ar2(0)),
            uc(),
        ];
        assert_eq!(inputs(after, &scan), []);
    }

    #[test]
    fn what_the_code_does_not_prove_is_left_out() {
        // (kinds, why nothing is shown)
        let cases: Vec<(Vec<InstrKind>, &str)> = vec![
            (
                // a jump between the store and the call
                vec![
                    op(Mnemonic::A, mem(1, 0)),
                    op(Mnemonic::Assign, di(Width::Bit, 0)),
                    op(
                        Mnemonic::Jc,
                        Some(Operand::Jump(sclbench_mc7::Jump::Label("M001".into()))),
                    ),
                    uc(),
                ],
                "jump",
            ),
            (
                // a call before: the store is of another run
                vec![
                    op(Mnemonic::A, mem(1, 0)),
                    op(Mnemonic::Assign, di(Width::Bit, 0)),
                    uc(),
                    uc(),
                ],
                "earlier call",
            ),
            (
                // mixed AND/OR: needs the precedence
                vec![
                    op(Mnemonic::A, mem(1, 0)),
                    op(Mnemonic::A, mem(1, 1)),
                    op(Mnemonic::O, mem(1, 2)),
                    op(Mnemonic::Assign, di(Width::Bit, 0)),
                    uc(),
                ],
                "mixed",
            ),
            (
                // a value computed in ACCU1
                vec![
                    op(Mnemonic::L, mem(2, 0)),
                    op(Mnemonic::L, mem(4, 0)),
                    op(Mnemonic::AddI, None),
                    op(Mnemonic::T, di(Width::Word, 2)),
                    uc(),
                ],
                "arithmetic",
            ),
            (
                // the string began before: `A M 1.0` is part of a longer one
                vec![
                    op(Mnemonic::A, mem(0, 0)),
                    op(Mnemonic::L, mem(2, 0)),
                    op(Mnemonic::T, mem(6, 0)),
                    op(Mnemonic::A, mem(1, 0)),
                    op(Mnemonic::Assign, di(Width::Bit, 0)),
                    uc(),
                ],
                "string continues",
            ),
            (
                // a store through a register may hit the cell
                vec![
                    op(Mnemonic::A, mem(1, 0)),
                    op(Mnemonic::Assign, di(Width::Bit, 0)),
                    op(
                        Mnemonic::Assign,
                        Some(Operand::RegisterIndirect {
                            area: Some(Area::Di),
                            width: Width::Bit,
                            register: sclbench_mc7::AddressRegister::Ar1,
                            byte: 0,
                            bit: 0,
                        }),
                    ),
                    uc(),
                ],
                "register store",
            ),
            (
                // half of the input
                vec![
                    op(Mnemonic::L, mem(2, 0)),
                    op(Mnemonic::T, di(Width::Byte, 2)),
                    uc(),
                ],
                "partial",
            ),
        ];
        for (kinds, why) in cases {
            let got = inputs(kinds, &home());
            assert!(got.is_empty(), "{why}: {got:?}");
        }
    }
}
