use super::super::{Machine, State, Value};
use crate::{
    ast::{Arg, Expr},
    machine::{Cell, Kind, Num, Param, Pass, Place},
};
use sclbench_mc7::Section;

/// An FC's input copied into a scratch cell, with the order of its store.
pub(super) struct Staged {
    arg: usize,
    seq: u32,
    copied: Copied,
}

/// What the code copied into an input's cell, by the order the compiler
/// copies it in ([`evaluation_order`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Copied {
    /// A constant, also a conversion of one the compiler folded (lift537
    /// FC13109 `rb := INT_TO_REAL(2)` is `L 2.000000e+00` copied after
    /// `ia := ix`).
    Constant,
    /// An INT variable as loaded.
    Int,
    /// A variable of another type as loaded.
    Variable,
    /// A value computed, or a conversion without code.
    Composite,
    /// An element, whose subscripts no probe has placed yet.
    Unplaced,
}

impl Machine<'_> {
    /// An input passed by value through a scratch cell: what the code
    /// copied into it, and when.
    pub(super) fn staged_input(&self, state: &State, param: &Param, arg: usize) -> Option<Staged> {
        let Pass::Value {
            place: Place::Cell(Cell::Scratch { offset, .. }),
            kind,
        } = param.pass
        else {
            return None;
        };
        if param.section != Section::In {
            return None;
        }
        let spill = state.scratch.get(&offset)?;
        let mut value = spill.value;
        while let Value::Convert { of, .. } = self.nodes[value].value
            && matches!(
                self.nodes[of].value,
                Value::Const(_) | Value::Convert { .. }
            )
        {
            value = of;
        }
        let copied = match self.nodes[value].value {
            Value::Const(_) => Copied::Constant,
            _ if value != spill.value => Copied::Composite,
            Value::Load { .. } if kind == Kind::Num(Num::Int) => Copied::Int,
            Value::Load { .. } => Copied::Variable,
            Value::Element { .. } => Copied::Unplaced,
            _ => Copied::Composite,
        };
        Some(Staged {
            arg,
            seq: spill.seq,
            copied,
        })
    }
}

/// The inputs in the source's order of evaluation. The compiler computes
/// the composite inputs first, in the order the source names them, and
/// copies the plain ones, a variable or a constant, after them in the
/// order of the formals: `FC(d := k + 2, c := 0, b := li, a := k + 1)` is
/// `L #k; L 2; +I; T LW 2; L #k; L 1; +I; T LW 4; L #li; T LW 6; L 0; T
/// LW 8` with `d` in LW 2, and parentheses, `+ 0` or `* 1` do not make a
/// variable composite (oracle lift607 FB13827-FB13835, lift608
/// FB13842-FB13845). A conversion without code does, `c :=
/// WORD_TO_INT(INT_TO_WORD(DB1.gv))` is copied between the composite
/// inputs around it (lift608 FB13838, FB13839, FB13841): an INT variable
/// copied before the plain inputs' run is written so. The composite
/// inputs take the places of their formals in the order the code computes
/// them; an element or a constant before the run leaves the order alone.
pub(super) fn evaluation_order(args: &mut [Arg], mut staged: Vec<Staged>) {
    staged.sort_by_key(|input| input.seq);
    if staged.iter().any(|input| input.copied == Copied::Unplaced) {
        return;
    }
    let plain = |input: &Staged| {
        matches!(
            input.copied,
            Copied::Constant | Copied::Int | Copied::Variable
        )
    };
    let mut run = staged.len();
    let mut next_formal = usize::MAX;
    while run > 0 && plain(&staged[run - 1]) && staged[run - 1].arg < next_formal {
        run -= 1;
        next_formal = staged[run].arg;
    }
    let composite = &staged[..run];
    let wrapped = |input: &Staged| {
        input.copied == Copied::Int && matches!(args[input.arg].actual, Expr::Var(_))
    };
    if composite
        .iter()
        .any(|input| plain(input) && !wrapped(input))
    {
        return;
    }
    for input in composite.iter().filter(|input| plain(input)) {
        let actual = std::mem::replace(&mut args[input.arg].actual, Expr::Bool(false));
        args[input.arg].actual = codeless_int(actual);
    }
    let order: Vec<usize> = composite.iter().map(|input| input.arg).collect();
    in_source_order(args, &order);
}

/// An INT the compiler takes for composite though the conversions have no
/// code (oracle lift608 FB13838).
fn codeless_int(actual: Expr) -> Expr {
    Expr::Call {
        name: "WORD_TO_INT",
        args: vec![Expr::Call {
            name: "INT_TO_WORD",
            args: vec![actual],
        }],
    }
}

/// The arguments read from or copied into elements through pointers, in
/// the order the code computed the pointers, which is the order the
/// source names them; the other arguments keep their places (oracle
/// lift390 FB9852 `len => st.ch[i].len, ndr => st.ch[i].ndr, ..`
/// computes the pointer to `len` first, lift391 FB9857 `ndr =>
/// st.ch[i].ndr, id := st.ch[i].id, ..` the output's before the input's).
pub(in crate::exec) fn in_source_order(args: &mut [Arg], order: &[usize]) {
    let mut slots = order.to_vec();
    slots.sort_unstable();
    let moved: Vec<Arg> = order.iter().map(|&arg| args[arg].clone()).collect();
    for (slot, arg) in slots.into_iter().zip(moved) {
        args[slot] = arg;
    }
}
