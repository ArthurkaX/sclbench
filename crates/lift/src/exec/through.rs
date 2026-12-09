//! The words of a DB a value names: a BLOCK_DB, or WORD_TO_BLOCK_DB of a
//! word (oracle lift91, lift92). `OPN #dbp` (in an FB `L DIW [AR2,P#0.0];
//! T LW 2; TAK; OPN DB [LW 2]`) puts the DB in a register, and the
//! accesses through that register are `dbp.DW[2]`, `dbp.DX[1, 3]`.
//!
//! A variable subscript is the bit address in AR1, the byte subscript
//! times 8 plus the bit subscript: `dbp.DW[i]` is `L #i; ITD; L L#8; *D;
//! OPN #dbp; LAR1; L DBW [AR1,P#0.0]` (lift91 FC 2934), `dbp.DW[i + 1]`
//! widens the INT sum (lift92 FC 2950), `dbp.DX[i, 2]` adds `L#2` (FC
//! 2951), `dbp.DX[i, j]` `ITD(j)` (FC 2952).
//!
//! Which variables the DB holds is unknown: a store through it makes every
//! read of a global DB stale, and a store into a global DB, or a call,
//! every read through a register ([`Key::Global`]).
//!
//! A DB opened by number and the areas addressed by the address alone
//! take the same subscripts: `DB3040.DW[i]` (oracle lift96 FC 3030),
//! `PIW[i]`, `MX[i, 3]` (lift100 FC 3090, 3092). A store to one of the
//! areas makes the constant addresses there stale (`MW[i] := w; x :=
//! MW10`, FC 3100), as they are global.

use super::{
    Machine, Start, State, Syntax, Uses, Value, ValueId,
    array::{Access, AccessId, Base, Region, Subscript, Sum},
    logic::{Cond, CondId},
    state::Key,
};
use crate::{
    ast::Stmt,
    error::Reason,
    machine::{Bits, Cell, Convert, DbRegister, Literal, Space, Through, Ty},
};
use sclbench_mc7::Width;

impl Machine<'_> {
    /// `OPN` of the DB the cell's value names.
    pub(super) fn open_via(
        &mut self,
        state: &mut State,
        register: DbRegister,
        cell: Cell,
    ) -> Result<(), Reason> {
        let value = self.load(state, cell)?;
        // WORD_TO_BLOCK_DB(INT_TO_WORD(i)) spills the INT: `L #i; T LW 2;
        // ..; OPN DB [LW 2]` (lift92 FC 2959).
        let value = match self.nodes[value].ty {
            // A BLOCK_DB formal is opened as it is, `OPN #dbp`; the word
            // spilled to a scratch cell and opened from there is a WORD
            // the source converts, `L #dbp; T #w; T LW 8; ..; OPN DB [LW 8]`
            // for `w := BLOCK_DB_TO_WORD(dbp); WORD_TO_BLOCK_DB(w).DW[i]`
            // (mega upload FC156, STEP 7 recompiled `dbp.DW[i]` to `OPN
            // #dbp` without the staging).
            Ty::BlockDb => match self.holder(&state.vars.holders, value) {
                Some(var) if matches!(cell, Cell::Scratch { .. }) => {
                    let word = self.load(state, Cell::Var(var))?;
                    self.convert(Convert::WordToBlockDb, word, Syntax::Function)
                }
                _ => value,
            },
            _ => {
                let word = self.narrowed(value, Ty::Bits(Bits::Word))?;
                let convert = Convert::WordToBlockDb;
                self.convert(convert, word, Syntax::Function)
            }
        };
        match register {
            DbRegister::Db => state.db = Some(value),
            DbRegister::Di => state.di = Some(value),
        }
        Ok(())
    }

    /// The address an access through a register names now.
    pub(super) fn through_access(
        &mut self,
        state: &State,
        through: Through,
    ) -> Result<AccessId, Reason> {
        let region = match through.space {
            Space::Db(number) => {
                Region::Db(self.value(Value::Const(Literal::Db(number)), Ty::BlockDb))
            }
            Space::Register(DbRegister::Db) => Region::Db(state.db.ok_or(Reason::UnknownState)?),
            Space::Register(DbRegister::Di) => Region::Db(state.di.ok_or(Reason::UnknownState)?),
            Space::Memory(memory) => Region::Memory(memory),
        };
        let displacement = i64::from(through.byte) * 8 + i64::from(through.bit);
        let sum = if through.indexed {
            let pointer = state.ar1.ok_or(Reason::ArrayIndex)?;
            let mut sum = self.sum(pointer).ok_or(Reason::ArrayIndex)?;
            sum.constant += displacement;
            sum
        } else {
            Sum {
                constant: displacement,
                ..Sum::default()
            }
        };
        let subscripts = subscripts(&sum, through.width).ok_or(Reason::ArrayIndex)?;
        self.accesses.push(Access {
            base: Base::Absolute {
                region,
                width: through.width,
            },
            subscripts,
        });
        Ok(self.accesses.len() - 1)
    }

    /// Why an indexed access through a DB reached no element: a step of
    /// the index that no array of that DB declares says the code was
    /// compiled against an older declaration of it (oracle: none, the
    /// reason only names what refused the block).
    pub(super) fn stale_stride(&self, state: &State, cell: Cell) -> Option<Reason> {
        let through = match cell {
            Cell::Through(through) => through,
            Cell::Element(element) => element.absolute?,
            _ => return None,
        };
        let db = match through.space {
            Space::Db(db) => db,
            Space::Register(DbRegister::Db) => match self.nodes[state.db?].value {
                Value::Const(Literal::Db(db)) => db,
                _ => return None,
            },
            _ => return None,
        };
        let sum = self.sum(state.ar1.filter(|_| through.indexed)?)?;
        let mut steps = sum.terms.iter().map(|term| term.1);
        let bits = steps.find(|&bits| bits != 8 && bits != 1)?;
        (!self.frame.declares_stride(db, bits)).then_some(Reason::StaleStride { db, bits })
    }

    /// `L` through a register.
    pub(super) fn load_through(
        &mut self,
        state: &State,
        through: Through,
    ) -> Result<ValueId, Reason> {
        let ty = Bits::of_width(through.width).ok_or(Reason::Mixed)?;
        let access = self.through_access(state, through)?;
        let version = state.vars.version(Key::Global);
        Ok(self.value(Value::Element { access, version }, Ty::Bits(ty)))
    }

    /// `T` through a register: a statement.
    pub(super) fn store_through(
        &mut self,
        state: &mut State,
        through: Through,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let ty = Bits::of_width(through.width).ok_or(Reason::Mixed)?;
        let access = self.through_access(state, through)?;
        let mut uses = Uses::new();
        let target = self.target(&state.vars, &self.accesses[access], &mut uses)?;
        let value = self.converted(state, value, Ty::Bits(ty), &mut uses)?;
        self.push(state, Stmt::Assign { target, value }, uses, stmts)?;
        self.stored_through(state);
        Ok(())
    }

    /// A bit through a register as a condition.
    pub(super) fn read_bit_through(
        &mut self,
        state: &State,
        through: Through,
    ) -> Result<CondId, Reason> {
        let access = self.through_access(state, through)?;
        let version = state.vars.version(Key::Global);
        let cond = Cond::Element { access, version };
        Ok(match (through.indexed, state.ar1) {
            (true, Some(pointer)) => self.started(cond, Start::at(self.origin(pointer))),
            _ => self.node(cond),
        })
    }

    /// `=` through a register.
    pub(super) fn assign_through(
        &mut self,
        state: &mut State,
        through: Through,
        rlo: CondId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let access = self.through_access(state, through)?;
        let mut uses = Uses::new();
        let value = self.cond(&state.vars, rlo, &mut uses)?;
        let target = self.target(&state.vars, &self.accesses[access], &mut uses)?;
        self.push(state, Stmt::Assign { target, value }, uses, stmts)?;
        self.stored_through(state);
        Ok(())
    }

    /// After an absolute store: it may be in any global DB, or it is at an
    /// address a constant one may overlap.
    pub(super) fn stored_through(&mut self, state: &mut State) {
        for var in self.frame.shared() {
            self.store(state, var);
        }
        self.store_global(state);
    }
}

/// The subscripts of an access at the bit address `sum`: the byte
/// subscript is the term of factor 8 or the constant's bytes, a bit's
/// subscript the term of factor 1 or the constant's rest. A term beside a
/// constant of its own place has no evidence and is refused.
fn subscripts(sum: &Sum, width: Width) -> Option<Vec<Subscript>> {
    if sum.bases.values().any(|&times| times != 0) || sum.constant < 0 {
        return None;
    }
    let term = |factor: i64| -> Option<Option<ValueId>> {
        let mut found = sum.terms.iter().filter(|term| term.1 == factor);
        let first = found.next().map(|term| term.0);
        if found.next().is_some() {
            return None;
        }
        Some(first)
    };
    if sum
        .terms
        .iter()
        .any(|term| term.1 != 8 && !(term.1 == 1 && width == Width::Bit))
    {
        return None;
    }
    let (byte, bit) = (sum.constant / 8, sum.constant % 8);
    let byte = match term(8)? {
        Some(value) if byte == 0 => Subscript::Value(value),
        Some(_) => return None,
        None => Subscript::Const(i32::try_from(byte).ok()?),
    };
    if width != Width::Bit {
        return (bit == 0).then(|| vec![byte]);
    }
    let bit = match term(1)? {
        Some(value) if bit == 0 => Subscript::Value(value),
        Some(_) => return None,
        None => Subscript::Const(i32::try_from(bit).ok()?),
    };
    Some(vec![byte, bit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sum(terms: &[(ValueId, i64)], constant: i64) -> Sum {
        Sum {
            terms: terms.to_vec(),
            bases: BTreeMap::new(),
            constant,
        }
    }

    #[test]
    fn subscripts_split_the_bit_address_into_byte_and_bit() {
        use Subscript::{Const, Value};
        let rows: &[(Sum, Width, Option<Vec<Subscript>>)] = &[
            // dbp.DW[2]: `L DBW 2`
            (sum(&[], 16), Width::Word, Some(vec![Const(2)])),
            // dbp.DX[1, 3]: `A DBX 1.3`
            (sum(&[], 11), Width::Bit, Some(vec![Const(1), Const(3)])),
            // dbp.DW[i]: `ITD(i) * 8`, lift91 FC 2934
            (sum(&[(5, 8)], 0), Width::Word, Some(vec![Value(5)])),
            // dbp.DX[i, 2]: `ITD(i) * 8 + 2`, lift92 FC 2951
            (
                sum(&[(5, 8)], 2),
                Width::Bit,
                Some(vec![Value(5), Const(2)]),
            ),
            // dbp.DX[i, j]: `ITD(i) * 8 + ITD(j)`, FC 2952
            (
                sum(&[(5, 8), (7, 1)], 0),
                Width::Bit,
                Some(vec![Value(5), Value(7)]),
            ),
            // A word at a bit address, a term beside a constant byte.
            (sum(&[], 12), Width::Word, None),
            (sum(&[(5, 8)], 8), Width::Word, None),
            // A bit term of a word, a term of another factor.
            (sum(&[(5, 1)], 0), Width::Word, None),
            (sum(&[(5, 16)], 0), Width::Word, None),
        ];
        for (sum, width, expected) in rows {
            assert_eq!(&subscripts(sum, *width), expected, "{sum:?} {width:?}");
        }
    }
}
