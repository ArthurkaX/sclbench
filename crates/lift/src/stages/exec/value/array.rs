//! Elements of ARRAYs (oracle lift12). A constant subscript is a direct
//! address. Any other is a pointer the compiler computes in DINT and loads
//! into AR1 (`LAR1`, or `LAR1 LD n` after spilling it while the value to
//! store was computed): the bit offset of the element from the
//! declaration holding the array, which is the displacement of `[AR1,
//! P#..]`. Its terms are each variable subscript widened with `ITD` times
//! its dimension's step, and a constant, which the compiler folds from
//! the lower bounds, the constant subscripts and the array's offset in a
//! STRUCT:
//!
//! - `a[i]` of `ARRAY[1..5] OF INT` is `(ITD(i) - 1) * 16`, `a[i + 1]`
//!   `(ITD(i + 1) - 1) * 16` (FC 1975, lift36 FC 2320);
//! - `t[i, j]` of `ARRAY[1..3, 1..4] OF INT` is `(((ITD(i) - 1) * 4 +
//!   ITD(j)) - 1) * 16` (FC 1978), `t[i, 1]` `(ITD(i) - 1) * 64` and
//!   `t[2, j]` `(ITD(j) + 3) * 16` (lift36 FC 2322);
//! - `s.arr[i]` of an `ARRAY[1..4] OF BYTE` 2 bytes into `s` is
//!   `(ITD(i) - 1) * 8 + 16` with `s`'s address as the displacement (lift35
//!   FB 2306); of two arrays in one STRUCT, the constant tells which (lift36
//!   FB 2325).
//!
//! An array in an FB's instance adds the instance's address to the offset
//! (`TAR2; +D`) and addresses `DIW [AR1,P#base]` (oracle lift14 FB 1710).
//! One in a global DB is addressed `DBW [AR1,P#0.0]` with its offset in
//! the DB (oracle lift42 FC 2420).
//! A sum that no element of the arrays fits is refused.
//!
//! A store to any element of an array makes every earlier read of the
//! array stale.

use super::{
    Machine, State, Uses, Value, ValueId,
    call::{CallId, Destination},
    recover::literal_expr,
    state::{Key, Vars},
};
use crate::{
    ast::{BinOp, Expr, Stmt, Subscripts},
    error::Reason,
    frame::{ArrayLayout, Home, Memory, by_factor},
    machine::{Arith, At, Bits, Convert, Element, Literal, Num, PointerBase, Ty},
    machine::{FoldedElement, InstanceAddress},
    shape::extent,
};
use sclbench_mc7::{Bounds, Width};
use std::collections::BTreeMap;

pub(super) type AccessId = usize;

/// An element as the code names it: of an array, or an absolute address
/// (`dbp.DW[i]`, `PIW[i]`, through.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Access {
    pub(super) base: Base,
    pub(super) subscripts: Vec<Subscript>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Base {
    Array(usize),
    /// A STRUCT of an element of the ARRAY OF STRUCT that projection
    /// `array` takes the STRUCT's first member of: its subscripts and the
    /// first `kept` names of the member, none for the whole element.
    Struct {
        array: usize,
        kept: usize,
    },
    /// The ARRAY member of an element that projection `array` takes the
    /// elements of: its subscripts but the last group's.
    Row(usize),
    Slice {
        array: usize,
        rank: usize,
    },
    /// The bit, byte, word or double word at the subscripts.
    Absolute {
        region: Region,
        width: Width,
    },
}

/// Where an absolute address is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    /// The DB a value names: a BLOCK_DB, or a DB number.
    Db(ValueId),
    Memory(Memory),
}

impl Access {
    /// What the element's reads take the version of: the array, or the
    /// global memory.
    pub(super) fn key(&self) -> Key {
        match self.base {
            Base::Array(array)
            | Base::Struct { array, .. }
            | Base::Row(array)
            | Base::Slice { array, .. } => Key::Var(array),
            Base::Absolute { .. } => Key::Global,
        }
    }

    /// The array, for a call's output copied into an element.
    pub(super) fn array(&self) -> Result<usize, Reason> {
        match self.base {
            Base::Array(array) => Ok(array),
            Base::Struct { .. } | Base::Row(_) | Base::Slice { .. } | Base::Absolute { .. } => {
                Err(Reason::CallOutput)
            }
        }
    }

    /// Whether every variable subscript is a value computed before value
    /// `after`.
    pub(super) fn indexed_before(&self, after: ValueId) -> bool {
        self.subscripts.iter().all(|subscript| match *subscript {
            Subscript::Const(_) => true,
            Subscript::Value(value) => value < after,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Subscript {
    Const(i32),
    /// An INT value.
    Value(ValueId),
}

/// A pointer's value: `Σ ITD(term) * factor + Σ base * times + constant`.
#[derive(Debug, Default, Clone)]
pub(super) struct Sum {
    /// The INTs and their factors in bits.
    pub(super) terms: Vec<(ValueId, i64)>,
    /// How many times each base address is added.
    pub(super) bases: BTreeMap<PointerBase, i64>,
    pub(super) constant: i64,
}

impl Sum {
    fn plus(mut self, other: Sum) -> Sum {
        self.terms.extend(other.terms);
        for (base, times) in other.bases {
            *self.bases.entry(base).or_default() += times;
        }
        self.constant += other.constant;
        self
    }

    /// Whether both add up the same terms, bases and constant, in any
    /// order and however often a term was added.
    pub(super) fn same_as(self, other: Sum) -> bool {
        self.normal() == other.normal()
    }

    fn normal(self) -> (BTreeMap<ValueId, i64>, BTreeMap<PointerBase, i64>, i64) {
        let mut terms = BTreeMap::new();
        for (term, factor) in self.terms {
            *terms.entry(term).or_default() += factor;
        }
        let nonzero = |times: &mut i64| *times != 0;
        terms.retain(|_, times| nonzero(times));
        let mut bases = self.bases;
        bases.retain(|_, times| nonzero(times));
        (terms, bases, self.constant)
    }

    fn times(mut self, factor: i64) -> Sum {
        for term in &mut self.terms {
            term.1 *= factor;
        }
        for times in self.bases.values_mut() {
            *times *= factor;
        }
        self.constant *= factor;
        self
    }

    /// The subscripts that address an element of `layout`, if the sum is
    /// its bit offset from the declaration holding it: a dimension is a
    /// term with the dimension's factor, or constant; the constant is the
    /// array's offset plus the constant subscripts' share, less the
    /// lower bounds of the others.
    pub(super) fn subscripts(&self, layout: &ArrayLayout) -> Option<Vec<Subscript>> {
        self.subscripts_of(layout.home, layout.offset(), &layout.dims, &layout.factors)
    }

    /// The subscripts of the element of `layout` at the address the sum
    /// is: an ANY's area pointer holds the element's own address, not one
    /// relative to its declaration (`(ITD(k) - 1) * 32` into
    /// `DB3837.arr[k].b` adds the array's 16, oracle lift213 FC 3840).
    pub(super) fn addresses(&self, layout: &ArrayLayout) -> Option<Vec<Subscript>> {
        self.subscripts_of(layout.home, layout.base(), &layout.dims, &layout.factors)
    }

    /// Whether the sum adds the base address of `home` once and no other:
    /// the instance's for the instance, none for L or a DB.
    pub(super) fn based_in(&self, home: Home) -> bool {
        let base = match home {
            Home::Local | Home::Db(_) => None,
            Home::Instance => Some(PointerBase::Instance),
            Home::Formal(var) => Some(PointerBase::Formal(var)),
            Home::Memory(_) => return false,
        };
        self.bases
            .iter()
            .filter(|(_, times)| **times != 0)
            .map(|(base, times)| (*base, *times))
            .eq(base.map(|base| (base, 1)))
    }

    /// [`Sum::subscripts`] of an array of `home` by its offset from the
    /// declaration holding it, its dimensions and their steps.
    pub(super) fn subscripts_of(
        &self,
        home: Home,
        offset: u32,
        dims: &[Bounds],
        factors: &[u32],
    ) -> Option<Vec<Subscript>> {
        // The pointer into a pointer formal's actual adds that actual's
        // address (`TAR1; L LD 2; +D`, oracle lift128 FC 3430); an absolute
        // area holds no arrays.
        if !self.based_in(home) {
            return None;
        }
        let order = by_factor(factors);
        let factors = factors
            .iter()
            .map(|&factor| i64::from(factor))
            .collect::<Vec<_>>();
        let mut subscripts: Vec<Option<Subscript>> = vec![None; factors.len()];
        let mut rest = self.constant - i64::from(offset);
        for &(value, factor) in &self.terms {
            let mut found = (0..factors.len()).filter(|&dim| factors[dim] == factor);
            // A dimension of one index has no step, yet a subscript the
            // code computes is still scaled: `one[0 + 0]` of `ARRAY[0..0]
            // OF INT` is `ITD; L L#0; +D; L L#16; *D` (lift228h FC 3903).
            let mut single = (0..factors.len()).filter(|&dim| factors[dim] == 0);
            let dim = match (found.next(), found.next()) {
                (Some(dim), None) => dim,
                (None, _) => match (single.next(), single.next()) {
                    (Some(dim), None) => dim,
                    _ => return None,
                },
                (Some(_), Some(_)) => return None,
            };
            if subscripts[dim].is_some() {
                return None;
            }
            subscripts[dim] = Some(Subscript::Value(value));
            rest += i64::from(dims[dim].lower) * factor;
        }
        for dim in order {
            let subscript = &mut subscripts[dim];
            if subscript.is_some() {
                continue;
            }
            // A dimension of one index has no step to show.
            let step = match factors[dim] {
                0 => 0,
                factor => rest.div_euclid(factor),
            };
            if !(0..i64::from(extent(dims[dim]))).contains(&step) {
                return None;
            }
            rest -= step * factors[dim];
            let constant = i64::from(dims[dim].lower) + step;
            *subscript = Some(Subscript::Const(i32::try_from(constant).ok()?));
        }
        if rest != 0 {
            return None;
        }
        subscripts.into_iter().collect()
    }
}

impl Machine<'_> {
    /// The element a load or store addresses now. A pointer resolves to
    /// the one array of the declaration holding it that its constant fits.
    pub(super) fn access(&mut self, state: &State, element: Element) -> Result<AccessId, Reason> {
        let layout = self.frame.array(element.array).ok_or(Reason::ArrayIndex)?;
        let (array, subscripts) = match element.at {
            At::Item(item)
            | At::StructItem { item, .. }
            | At::RowItem { item }
            | At::SliceItem { item, .. } => (
                element.array,
                layout
                    .subscripts(item)
                    .into_iter()
                    .map(Subscript::Const)
                    .collect(),
            ),
            At::Value(address)
            | At::Struct { address, .. }
            | At::Row { address }
            | At::Slice { address, .. } => {
                let sum = self.sum(address).ok_or(Reason::ArrayIndex)?;
                (
                    element.array,
                    sum.addresses(layout).ok_or(Reason::ArrayIndex)?,
                )
            }
            At::Offset(pointer) => {
                let sum = self.sum(pointer).ok_or(Reason::ArrayIndex)?;
                (
                    element.array,
                    sum.subscripts(layout).ok_or(Reason::ArrayIndex)?,
                )
            }
            At::Pointer => {
                let pointer = state.ar1.ok_or(Reason::ArrayIndex)?;
                let sum = self.sum(pointer).ok_or(Reason::ArrayIndex)?;
                let mut found = self
                    .frame
                    .siblings(element.array)
                    .filter_map(|layout| Some((layout.var, sum.subscripts(layout)?)));
                let Some(only) = found.next() else {
                    return match element.absolute {
                        Some(through) => self.through_access(state, through),
                        None => Err(Reason::ArrayIndex),
                    };
                };
                if found.next().is_some() {
                    return Err(Reason::ArrayIndex);
                }
                only
            }
        };
        let base = match element.at {
            At::Struct { kept, .. } | At::StructItem { kept, .. } => {
                if layout.whole_outer(kept) {
                    let outer = layout.groups.first().map_or(0, |group| group.rank);
                    Self::row_start_rank(layout, &subscripts, layout.dims.len() - outer)?;
                }
                Base::Struct { array, kept }
            }
            At::Row { .. } | At::RowItem { .. } => {
                Machine::row_start(layout, &subscripts)?;
                Base::Row(array)
            }
            At::Slice { rank, .. } | At::SliceItem { rank, .. } => {
                Self::row_start_rank(layout, &subscripts, rank)?;
                Base::Slice { array, rank }
            }
            _ => Base::Array(array),
        };
        self.accesses.push(Access { base, subscripts });
        let id = self.accesses.len() - 1;
        if let (At::Pointer, Some(pointer)) = (element.at, state.ar1) {
            self.access_pointers.insert(id, pointer);
        }
        Ok(id)
    }

    /// Whether `subscripts` of projection `layout` name the first element
    /// of the ARRAY member its last group indexes, which an ANY to the
    /// whole member points at.
    fn row_start(layout: &ArrayLayout, subscripts: &[Subscript]) -> Result<(), Reason> {
        let rank = layout.groups.last().map_or(0, |group| group.rank);
        Self::row_start_rank(layout, subscripts, rank)
    }

    fn row_start_rank(
        layout: &ArrayLayout,
        subscripts: &[Subscript],
        rank: usize,
    ) -> Result<(), Reason> {
        let inner = subscripts
            .len()
            .checked_sub(rank)
            .ok_or(Reason::ArrayIndex)?;
        let first = subscripts[inner..]
            .iter()
            .zip(&layout.dims[inner..])
            .all(|(subscript, dim)| *subscript == Subscript::Const(dim.lower.into()));
        first.then_some(()).ok_or(Reason::ArrayIndex)
    }

    /// Whether `step` is the bits a dimension of a multi-dimensional
    /// subscript group moves, at a subscript the code computed, beside a
    /// constant one it folds the lower bounds into; a row, `items[idx]`
    /// of `ARRAY[1..3, 1..3]`, folds nothing (oracle lift379 FC9430).
    pub(super) fn scales_dimension(&self, step: i32) -> bool {
        self.accesses.iter().any(|access| {
            let array = match access.base {
                Base::Array(array)
                | Base::Row(array)
                | Base::Struct { array, .. }
                | Base::Slice { array, .. } => array,
                Base::Absolute { .. } => return false,
            };
            let Some(layout) = self.frame.array(array) else {
                return false;
            };
            // A row's or slice's trailing subscripts are its start, no
            // subscripts the source writes.
            let start = match access.base {
                Base::Slice { rank, .. } => rank,
                Base::Row(_) => layout.groups.last().map_or(0, |group| group.rank),
                _ => 0,
            };
            let written = access.subscripts.len().saturating_sub(start);
            let subscripts = &access.subscripts[..written];
            let mut first = 0;
            layout.groups.iter().any(|group| {
                let dims = first..first + group.rank;
                first += group.rank;
                // A slice writes the group's leading subscripts only,
                // `b[idx, 1]` of `ARRAY[1..2, 1..1, 1..3]` (oracle lift386
                // FC9808).
                let written = dims.start.min(subscripts.len())..dims.end.min(subscripts.len());
                let group_subscripts = &subscripts[written];
                group.rank >= 2
                    && group_subscripts
                        .iter()
                        .any(|subscript| matches!(subscript, Subscript::Const(_)))
                    && dims.into_iter().any(|dim| {
                        matches!(subscripts.get(dim), Some(Subscript::Value(_)))
                            && layout
                                .factors
                                .get(dim)
                                .is_some_and(|&factor| i64::from(factor) == i64::from(step))
                    })
            })
        })
    }

    /// The pointer as a sum of widened INTs times their factors, the
    /// instance's address and a constant; `None` for any other value.
    pub(super) fn sum(&self, value: ValueId) -> Option<Sum> {
        let node = &self.nodes[value];
        if node.ty != Ty::Num(Num::DInt) {
            return None;
        }
        match node.value {
            Value::Const(Literal::DInt(constant)) => Some(Sum {
                constant: i64::from(constant),
                ..Sum::default()
            }),
            // The constant `L L#1` the code loaded as a DINT that a variable
            // holds as an INT is widened by the lifter, not by the code:
            // its sum is the constant (fz1126s1641 FC20893).
            Value::Convert {
                convert: Convert::IntToDInt,
                of,
                syntax: super::Syntax::Function,
            } if matches!(self.nodes[of].value, Value::Const(Literal::Int(_))) => {
                let Value::Const(Literal::Int(constant)) = self.nodes[of].value else {
                    return None;
                };
                Some(Sum {
                    constant: i64::from(constant),
                    ..Sum::default()
                })
            }
            Value::Convert {
                convert: Convert::IntToDInt,
                of,
                ..
            } => Some(Sum {
                terms: vec![(of, 1)],
                ..Sum::default()
            }),
            // An INT subscript is a term as its own load, the widening
            // having been taken off above; a DINT one is loaded as it
            // stands, with no `ITD` to take off, and is the term itself
            // (`L #i; L L#1; -D; L L#32; *D` for `arr1[i].w` with a DINT
            // `i`, oracle pr1124e FC23004/FC23014 against the INT
            // FC23001, whose `ITD` makes the Convert above).
            Value::Load { .. } => Some(Sum {
                terms: vec![(value, 1)],
                ..Sum::default()
            }),
            Value::Base(base) => Some(Sum {
                bases: BTreeMap::from([(base, 1)]),
                ..Sum::default()
            }),
            Value::Arith {
                op: op @ (Arith::Add | Arith::Sub),
                left,
                right,
            } => {
                let sign = if op == Arith::Add { 1 } else { -1 };
                Some(self.sum(left)?.plus(self.sum(right)?.times(sign)))
            }
            Value::Arith {
                op: Arith::Mul,
                left,
                right,
            } => match self.nodes[right].value {
                Value::Const(Literal::DInt(factor)) => {
                    Some(self.sum(left)?.times(i64::from(factor)))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The lower bound a pointer's one subscript subtracts, `ITD; L L#1;
    /// -D` (or adds negated, `L L#-1; +D`), 0 when it subtracts none,
    /// `ITD; L L#48; *D` of `ARRAY[0..n] OF STRUCT` (oracle lift407 FB9997):
    /// the sum folds it into the constant with the padding.
    pub(super) fn lower_bound(&self, value: ValueId) -> i64 {
        let Value::Arith { op, left, right } = self.nodes[value].value else {
            return 0;
        };
        let widened = matches!(
            self.nodes[left].value,
            Value::Convert {
                convert: Convert::IntToDInt,
                ..
            }
        );
        let constant = match self.nodes[right].value {
            Value::Const(Literal::DInt(c)) if widened => Some(i64::from(c)),
            _ => None,
        };
        match (op, constant) {
            (Arith::Sub, Some(c)) => c,
            (Arith::Add, Some(c)) => -c,
            (Arith::Add | Arith::Sub | Arith::Mul, _) => match self.lower_bound(left) {
                0 => self.lower_bound(right),
                lower => lower,
            },
            _ => 0,
        }
    }

    /// The element as SCL, while the array still holds what was read; its
    /// address may be one the code computed before a call and read after
    /// ([`super::Statement`]).
    pub(super) fn element(
        &self,
        vars: &Vars,
        access: AccessId,
        version: u32,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let access = &self.accesses[access];
        if vars.version(access.key()) != version {
            return Err(Reason::StaleValue);
        }
        self.addressed(vars, access, uses)
    }

    /// The element whose address the statement in progress computed, as
    /// the variables were when the code computed it ([`super::Statement`]).
    pub(super) fn addressed(
        &self,
        vars: &Vars,
        access: &Access,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let from = self
            .statement
            .as_ref()
            .map_or(self.calls.len(), |statement| statement.first_call);
        self.addressed_from(vars, access, from, uses)
    }

    /// The element as the variables were when the code computed its
    /// address: before the first call from `from` on that it made after.
    pub(super) fn addressed_from(
        &self,
        vars: &Vars,
        access: &Access,
        from: CallId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let moment = match self.computed(access) {
            Some(value) => self.next_call(from, value),
            None => self.calls.len(),
        };
        self.target(self.as_of(vars, moment), access, uses)
    }

    /// The last value an element's address is computed from; a constant
    /// is the same whenever it is.
    fn computed(&self, access: &Access) -> Option<ValueId> {
        let db = match access.base {
            Base::Absolute {
                region: Region::Db(db),
                ..
            } => Some(db),
            _ => None,
        };
        access
            .subscripts
            .iter()
            .filter_map(|subscript| match *subscript {
                Subscript::Value(value) => Some(value),
                Subscript::Const(_) => None,
            })
            .chain(db)
            .filter(|&value| !matches!(self.nodes[value].value, Value::Const(_)))
            .max()
    }

    /// The element as the target of a store or as an operand.
    pub(super) fn target(
        &self,
        vars: &Vars,
        access: &Access,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let subscripts = access
            .subscripts
            .iter()
            .map(|subscript| match *subscript {
                Subscript::Const(constant) => Ok(Expr::Int(constant)),
                Subscript::Value(value) => self.subscript(vars, value, uses),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (array, whole) = match access.base {
            Base::Array(array) | Base::Row(array) | Base::Slice { array, .. } => (array, None),
            Base::Struct { array, kept } => (array, Some(kept)),
            Base::Absolute {
                region: Region::Db(db),
                width,
            } => {
                return Ok(Expr::Through {
                    db: Box::new(self.expr(vars, db, uses)?),
                    width,
                    subscripts,
                });
            }
            Base::Absolute {
                region: Region::Memory(memory),
                width,
            } => {
                return Ok(Expr::Index {
                    array: memory.indexed(width),
                    groups: vec![Subscripts {
                        subscripts,
                        member: String::new(),
                    }],
                });
            }
        };
        let groups = self.groups(array, subscripts, access, whole)?;
        Ok(Expr::Index {
            array: self.frame.name(array).to_owned(),
            groups,
        })
    }

    /// The subscripts as the array's declared groups, place by place: a
    /// row drops its last group, a slice keeps only the subscripts the
    /// rank it addresses writes, and a whole STRUCT drops or keeps the
    /// members the store names.
    fn groups(
        &self,
        array: usize,
        subscripts: Vec<Expr>,
        access: &Access,
        whole: Option<usize>,
    ) -> Result<Vec<Subscripts>, Reason> {
        let mut subscripts = subscripts.into_iter();
        let layout = self.frame.array(array).ok_or(Reason::ArrayIndex)?;
        let mut groups = layout
            .groups
            .iter()
            .map(|group| Subscripts {
                subscripts: subscripts.by_ref().take(group.rank).collect(),
                member: group.member.clone(),
            })
            .collect::<Vec<_>>();
        if let Base::Row(_) = access.base {
            groups.pop();
        }
        if let Base::Slice { rank, .. } = access.base {
            let last = groups.last_mut().ok_or(Reason::ArrayIndex)?;
            let keep = last
                .subscripts
                .len()
                .checked_sub(rank)
                .ok_or(Reason::ArrayIndex)?;
            last.subscripts.truncate(keep);
        }
        if whole.is_some_and(|kept| layout.whole_outer(kept)) {
            groups.truncate(1);
            if let Some(outer) = groups.first_mut() {
                outer.member.clear();
            }
        } else if let (Some(kept), Some(last)) = (whole, groups.last_mut()) {
            last.member = last
                .member
                .split('.')
                .filter(|name| !name.is_empty())
                .take(kept)
                .map(|name| format!(".{name}"))
                .collect();
        }
        Ok(groups)
    }

    /// A subscript the code computed into a pointer. The code addresses
    /// an element by a constant directly, `tb[0]` is `A L 0.0`; a constant
    /// in a pointer is the value a variable holds, `k := 0; IF tb[k]` is
    /// `L 0; T #k; ..; ITD; LAR1; A L [AR1,P#0.0]` (oracle lift119 FC 3354).
    /// `Scl_CreateDebugInfo` computes a constant expression at run time,
    /// `awc[0 + 0]` is `L 0; ITD; L L#0; +D; L L#16; *D`, a literal
    /// directly, `awc[0]` is `DBW 10` (oracle lift227 FC 3899): such a constant is the
    /// expression `c + 0`, which SCL folds the same way.
    pub(super) fn subscript(
        &self,
        vars: &Vars,
        value: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        let Value::Const(literal) = self.nodes[value].value else {
            return self.expr(vars, value, uses);
        };
        match self.holder(&vars.holders, value) {
            Some(var) => Ok(Expr::Var(self.frame.name(var).to_owned())),
            None if self.debug_info => Ok(Expr::Binary {
                op: BinOp::Add,
                left: Box::new(literal_expr(literal)),
                right: Box::new(literal_expr(Literal::Int(0))),
            }),
            None => Err(Reason::ArrayIndex),
        }
    }

    /// `L` of an element.
    pub(super) fn load_element(
        &mut self,
        state: &State,
        element: Element,
    ) -> Result<ValueId, Reason> {
        let access = self.access(state, element)?;
        let ty = self.access_ty(access)?;
        let version = state.vars.version(self.accesses[access].key());
        Ok(self.value(Value::Element { access, version }, ty))
    }

    /// `T` into an element: a statement, or the copy of a call's output;
    /// the array's earlier reads are stale after it.
    pub(super) fn store_element(
        &mut self,
        state: &mut State,
        element: Element,
        value: ValueId,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        if let Value::Out { call, arg } = self.nodes[value].value
            && self.holder(&state.vars.holders, value).is_none()
        {
            // A pointer names the member of an ARRAY OF STRUCT only by its
            // constant: the outputs of one call into members of one element
            // share the instruction's offset (oracle lift390 FB9853).
            let access = self.access(state, element)?;
            let ty = self.element_ty(self.accesses[access].array()?)?;
            if self.nodes[value].ty != ty {
                return Err(Reason::Mixed);
            }
            return self.copy_out(state, call, arg, Destination::Element(element), stmts);
        }
        let access = self.access(state, element)?;
        let ty = self.access_ty(access)?;
        let mut uses = Uses::new();
        let target = self.addressed(&state.vars, &self.accesses[access], &mut uses)?;
        let value = self.converted(state, value, ty, &mut uses)?;
        self.push(state, Stmt::Assign { target, value }, uses, stmts)?;
        self.stored(state, access);
        Ok(())
    }

    /// `=` into an element of an ARRAY OF BOOL.
    pub(super) fn store_bit_element(
        &mut self,
        state: &mut State,
        element: Element,
        value: Expr,
        mut uses: Uses,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        let access = self.access(state, element)?;
        let target = self.addressed(&state.vars, &self.accesses[access], &mut uses)?;
        self.push(state, Stmt::Assign { target, value }, uses, stmts)?;
        self.stored(state, access);
        Ok(())
    }

    /// The type of the value at an access: an element's, or the bit string
    /// of an absolute address.
    fn access_ty(&self, access: AccessId) -> Result<Ty, Reason> {
        match self.accesses[access].base {
            Base::Array(array) => self.element_ty(array),
            Base::Struct { .. } | Base::Row(_) | Base::Slice { .. } => Err(Reason::ArrayIndex),
            Base::Absolute { width, .. } => {
                Bits::of_width(width).map(Ty::Bits).ok_or(Reason::Mixed)
            }
        }
    }

    /// After a store at an access: the array's reads are stale, or, at an
    /// absolute address, every read of global memory
    /// ([`Machine::stored_through`]).
    fn stored(&mut self, state: &mut State, access: AccessId) {
        match self.accesses[access].base {
            Base::Array(array)
            | Base::Struct { array, .. }
            | Base::Row(array)
            | Base::Slice { array, .. } => {
                self.store(state, array);
            }
            Base::Absolute { .. } => self.stored_through(state),
        }
    }

    /// The type of an element's value: a number or a bit string; an
    /// element of an ARRAY OF BOOL is a bit.
    fn element_ty(&self, array: usize) -> Result<Ty, Reason> {
        self.frame
            .array(array)
            .and_then(|layout| layout.kind()?.value())
            .ok_or(Reason::Mixed)
    }

    /// The 0 in ACCU1 as the element of the one INT or DINT array of the
    /// block with the element's bounds that the pointer in ACCU2 addresses,
    /// times 0: an element the compiler folded away and whose index only
    /// its bounds check keeps ([`Step::FoldedElement`]). The pointer adds
    /// the instance's address if the store comes after it. Any array of
    /// those bounds compiles to the same code, so one only is named; two
    /// are refused. The text is `arv[ixi] * 0 + 0`, which SCL compiles
    /// reliably, but `arv[ixi] * 0` for an array of the instance that gets
    /// its address after the store ([`InstanceAddress`]): the sum adds it
    /// before. Of that product's two orders, one code (oracle lift680 FB14900
    /// against FB14902), the element first compiled in every source that has
    /// it (FB14900, pr1123p FB23625, lift808 FB25127, inside a WHILE).
    /// SCL's internal error in 'loadAKKU1' hits this product in either order
    /// and does not follow the text: in oracle run ord1 the source of
    /// FB25127 failed where the lifted text, one newline apart, compiled to
    /// the same code; a failed recompile of it is a retry, not a DIFF.
    ///
    /// [`Step::FoldedElement`]: crate::machine::Step::FoldedElement
    pub(super) fn folded_element(
        &mut self,
        state: &mut State,
        element: FoldedElement,
    ) -> Result<(), Reason> {
        let zero = state.accu1.ok_or(Reason::UnknownState)?;
        // A DINT element folds to `L L#0`: `ard[ixi] * 0` and `ard[ixi] * 0
        // + 0` are one code (oracle pr1123p FC23627, pr1123s FC23627), but `0
        // * ard[ixi]` never compiled (pr1123p FC23628 and its probe) and no run
        // has a DINT element of the instance after the store, so the product
        // is INT only.
        let ty = match self.nodes[zero].value {
            Value::Const(Literal::Int(0)) => Ty::Num(Num::Int),
            Value::Const(Literal::DInt(0)) if element.instance != InstanceAddress::AfterStore => {
                Ty::Num(Num::DInt)
            }
            _ => return Err(Reason::ArrayIndex),
        };
        let pointer = state.accu2.ok_or(Reason::ArrayIndex)?;
        let sum = self.sum(pointer).ok_or(Reason::ArrayIndex)?;
        let (home, based) = match element.instance {
            InstanceAddress::None => (Home::Local, Home::Local),
            InstanceAddress::BeforeStore => (Home::Instance, Home::Instance),
            InstanceAddress::AfterStore => (Home::Instance, Home::Local),
        };
        let bounds = [Bounds {
            lower: i16::try_from(element.lower).unwrap_or(i16::MAX),
            upper: i16::try_from(element.upper).unwrap_or(i16::MIN),
        }];
        let mut found = self.frame.whole_arrays(home).filter_map(|layout| {
            let subscripts = sum.subscripts_of(based, 0, &layout.dims, &layout.factors)?;
            let fits = layout.dims.as_slice() == bounds
                && layout.kind().and_then(|kind| kind.value()) == Some(ty)
                && matches!(subscripts[..], [Subscript::Value(_)]);
            fits.then_some((layout.var, subscripts))
        });
        let (Some((array, subscripts)), None) = (found.next(), found.next()) else {
            return Err(Reason::ArrayIndex);
        };
        self.accesses.push(Access {
            base: Base::Array(array),
            subscripts,
        });
        let access = self.accesses.len() - 1;
        let version = state.vars.version(Key::Var(array));
        let value = self.value(Value::Element { access, version }, ty);
        let product = Value::Arith {
            op: Arith::Mul,
            left: value,
            right: zero,
        };
        let folded = if element.instance == InstanceAddress::AfterStore {
            product
        } else {
            let product = self.value(product, ty);
            let added = self.value(self.nodes[zero].value.clone(), ty);
            Value::Arith {
                op: Arith::Add,
                left: product,
                right: added,
            }
        };
        state.accu1 = Some(self.value(folded, ty));
        Ok(())
    }

    /// `LAR1`: the pointer from ACCU1 or a spill, a DINT.
    pub(super) fn load_ar1(&self, state: &mut State, spill: Option<u16>) -> Result<(), Reason> {
        let pointer = match spill {
            None => state.accu1,
            Some(offset) => state.scratch.get(&offset).map(|spill| spill.value),
        }
        .ok_or(Reason::UnknownState)?;
        if self.nodes[pointer].ty != Ty::Num(Num::DInt) {
            return Err(Reason::Mixed);
        }
        state.ar1 = Some(pointer);
        Ok(())
    }
}
