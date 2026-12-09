//! Symbolic execution of the accumulators, the RLO, `/FC` and BR over the
//! blocks in code order. Machine state lives across block edges: the S0
//! compiler reuses what an accumulator still holds (oracle lift3 FC 1725
//! `q := 3; r := 3` is `L 3; T q; T r`; FC 1730 stores the 3 loaded for a
//! comparison), so a block starts with what every predecessor agrees on.

mod any;
mod argument;
mod arith;
mod array;
mod bits;
mod call;
mod convert;
mod copy;
mod effect;
mod logic;
mod math;
mod order;
mod recover;
mod scratch;
mod select;
mod staged;
mod state;
mod steps;
mod store;
mod text;
mod through;
mod timer;
mod walk;

use crate::{
    ast::{Expr, Invoke, Stmt},
    error::Reason,
    frame::{Frame, Home},
    machine::{
        Arith, Cell, Chunk, Convert, Literal, Located, Logic, MathFn, PointerArea, PointerBase,
        Shift, Step, Ty,
    },
};
use array::{Access, AccessId};
use call::CallId;
use logic::{Cond, CondId};
use sclbench_mc7::Width;
use state::{CopyBack, Key, State, Vars};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) use walk::{Executed, run};

type ValueId = usize;

/// The calls whose results an expression read from the scratch area, in
/// the order it reads them; the statement, condition or call that uses the
/// expression hands them to `push`, `consume` or `defer`.
type Uses = Vec<CallId>;

/// Conversions without code from a value where no one function goes
/// ([`Machine::composed`]): `start`, the value read as another type first.
struct Composed {
    start: Option<Value>,
    converts: Vec<Convert>,
}

/// How the source writes a conversion: with its function, or without
/// one where SCL widens a value itself ([`Step::Widen`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Function,
    Implicit,
    /// A conversion without code a store told, of the value ACCU1 still
    /// holds after it ([`Machine::unconverted`]).
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Const(Literal),
    Load {
        var: usize,
        version: u32,
    },
    Arith {
        op: Arith,
        left: ValueId,
        right: ValueId,
    },
    Negate(ValueId),
    Abs(ValueId),
    /// MAX, or MIN without `max`, of two values ([`crate::select`]).
    Extreme {
        max: bool,
        left: ValueId,
        right: ValueId,
    },
    /// LIMIT of `input` between `min` and `max`.
    Limit {
        min: ValueId,
        input: ValueId,
        max: ValueId,
    },
    /// SEL: `one` where the condition holds, otherwise `zero`.
    Select {
        cond: CondId,
        zero: ValueId,
        one: ValueId,
    },
    Math {
        func: MathFn,
        of: ValueId,
        en: Option<crate::ast::Expr>,
    },
    /// NOT of a bit string (`INVI`, `INVD`).
    Not(ValueId),
    /// SHL, SHR, ROL or ROR of a bit string by an INT.
    Shift {
        shift: Shift,
        of: ValueId,
        count: ValueId,
    },
    /// A BOOL as 0 or 1 ([`Ty::FromBool`]); only a BOOL_TO conversion
    /// takes it.
    FromBool(CondId),
    /// AND, OR or XOR of bit strings (`AW`, `OD`).
    BitLogic {
        op: Logic,
        left: ValueId,
        right: ValueId,
    },
    Convert {
        convert: Convert,
        of: ValueId,
        syntax: Syntax,
    },
    /// A function's result the call left in the scratch area.
    Call(CallId),
    /// An output the call left in the scratch area, for argument `arg`.
    Out {
        call: CallId,
        arg: usize,
    },
    /// An array element as read while the array had `version`.
    Element {
        access: AccessId,
        version: u32,
    },
    /// The address of the FB's instance or of a pointer formal's actual, a
    /// DINT the pointer of an array element adds; no SCL expression.
    Base(PointerBase),
    /// A word or double word of a whole; no SCL expression but as one of
    /// a whole copy (copy.rs).
    Chunk(Chunk),
    Text(text::LoadedText),
    /// A stage of STRING_TO_CHAR or CHAR_TO_STRING ([`text::TextStage`]).
    TextStage {
        stage: text::TextStage,
        of: ValueId,
        with: Option<ValueId>,
    },
    /// The pointer of an ANY to an element: its bit address `offset` in
    /// the area; no SCL expression but the ANY's (any.rs).
    AreaPointer {
        area: PointerArea,
        offset: ValueId,
    },
    /// The number of the FB's instance DB, an ANY's DB.
    InstanceDb,
    /// What a scratch cell held at a loop's entry, `of`, under the names
    /// of the loop's entry: a FOR evaluates its `BY` and `TO` once into
    /// hidden cells the test and the increment read, so `BY j` with `j :=
    /// j + 1` in the body steps by `j` as it was ([`Machine::freeze_hidden`]).
    Entry {
        of: ValueId,
        expr: crate::ast::Expr,
    },
}

/// One block after execution: its statements and how it leaves.
#[derive(Clone)]
pub(crate) struct Lifted {
    pub(crate) stmts: Vec<Stmt>,
    pub(crate) exit: LiftedExit,
    pub(crate) offset: usize,
    /// For a loop header, the last block that jumps back to it.
    pub(crate) latch: Option<usize>,
    /// No jump reaches the block: a `JU` the compiler left behind.
    pub(crate) dead: bool,
    /// No jump reaches the block, but it holds code: the THEN of an IF
    /// whose condition the compiler folded to FALSE, which a `JU` skips.
    pub(crate) unreached: bool,
    /// The scratch words the block reads and writes: a CASE's first test
    /// writes its selector (`T LW 12`), each later arm reads it back
    /// (`L LW 12`, oracle lift8; lift9h FC 1918 tells a nested CASE by its
    /// own word).
    pub(crate) scratch: ScratchWords,
    /// The block's last addition loads its second operand only, right after
    /// a store or a `TAK` (see [`kept_addend`]).
    pub(crate) kept_addend: bool,
    /// The block is a lone `CLR`: the exit of a FOR with
    /// Scl_CreateDebugInfo when a label follows it, which a WHILE's lacks
    /// (structure/loops.rs `for_loop`).
    pub(crate) cleared: bool,
    /// The block ends with the jump of a call's EN, which the lifted code
    /// does not have: the call carries `EN :=`, and the call's block and
    /// the join after it belong with this block (`Walk::guard`).
    pub(crate) guard: bool,
}

/// Whether the last addition of a block's `steps` loads only its second
/// operand, right after a store or a `TAK`: the first is what ACCU held
/// from the statement before. With Scl_OptimizeObjectCode a FOR's increment
/// takes a constant step the body left in ACCU and loads the counter alone,
/// `L 1; T #t; L #i; +I`, `L #x; L 1; <>I; = #b; L #i; +I`, `L 3; T #t;
/// L #r; ITD; DTR; T #q; TAK; L #i; +I` (the pairwise fuzzer, seed 2's
/// FB20027, seed 95's FC20236, seed 519's FB20172); a statement that names
/// a constant first loads it, `L 1; L #i; +I`.
pub(crate) fn kept_addend(steps: &[Located]) -> bool {
    let Some(add) = steps
        .iter()
        .rposition(|located| matches!(located.step, Step::Arith { op: Arith::Add, .. }))
    else {
        return false;
    };
    matches!(
        steps[..add],
        [
            ..,
            Located {
                step: Step::Transfer(_) | Step::Assign(_) | Step::Swap,
                ..
            },
            Located {
                step: Step::Load(_),
                ..
            },
        ]
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ScratchWords {
    pub(crate) loaded: Option<u16>,
    pub(crate) stored: Option<u16>,
    /// The last word the block reads: a call's result a CASE tests, after
    /// the call's outputs are copied out (oracle lift235h FB 3940).
    pub(crate) last_loaded: Option<u16>,
}

impl ScratchWords {
    /// The first word the block reads and the last it writes: the selector
    /// is written right before the first test, after any spill of the
    /// statements before the CASE, `t[i] := ABS(a) + ABS(t[1]); CASE ABS(a)
    /// OF ..` is `..; T LW 14; ..; L LW 14; +I; ..; ==I; T LW 10; JC ..`
    /// (oracle lift110h FC 3216).
    fn of(steps: &[Located]) -> Self {
        let find = |load: bool| {
            let mut words = steps.iter().filter_map(|located| match located.step {
                // A CASE selector is an INT; a DINT spill is an array
                // element's pointer (lift12 FC 1973).
                Step::Load(Cell::Scratch {
                    offset,
                    width: Width::Word,
                }) if load => Some(offset),
                Step::Transfer(Cell::Scratch {
                    offset,
                    width: Width::Word,
                }) if !load => Some(offset),
                _ => None,
            });
            if load {
                words.next()
            } else {
                words.next_back()
            }
        };
        let last_loaded = steps.iter().rev().find_map(|located| match located.step {
            Step::Load(Cell::Scratch {
                offset,
                width: Width::Word,
            }) => Some(offset),
            _ => None,
        });
        Self {
            loaded: find(true),
            stored: find(false),
            last_loaded,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LiftedExit {
    Fall,
    Goto(usize),
    /// To `target` when `cond` is `on`, else into the next block.
    Branch {
        cond: Expr,
        target: usize,
        on: bool,
        /// `cond` compares with a value the compiler spilled before: a FOR
        /// loop's end value, evaluated once (oracle lift2 FC 1710 `T LW 6`
        /// before the loop, `L LW 6; <=I` in its header).
        spilled_bound: bool,
    },
    End,
}

/// A value and the type it has in the accumulator.
#[derive(Debug, Clone)]
struct Node {
    value: Value,
    ty: Ty,
}

/// A call with its arguments as rendered at the call, and the first value
/// computed after it: one with a lesser id the code computed before the
/// call, as ids grow as the code runs.
#[derive(Debug, Clone)]
struct Called {
    invoke: Invoke,
    after: ValueId,
    /// The variables right before the call.
    before: Vars,
    /// The first call of its statement.
    first_of_statement: CallId,
}

struct Machine<'f> {
    frame: &'f Frame<'f>,
    /// Every value, by id.
    nodes: Vec<Node>,
    conds: Vec<Cond>,
    /// For each condition, the first value of its earliest operand
    /// ([`Machine::origin`]): where its code starts.
    starts: Vec<Start>,
    next_version: u32,
    /// How many scratch spills the code made so far ([`Spill::seq`]).
    spills: u32,
    /// Every call, by id, with its arguments as rendered at the call.
    calls: Vec<Called>,
    /// Every array element read or written, by id.
    accesses: Vec<Access>,
    /// The pointer in AR1 an access went through.
    access_pointers: BTreeMap<AccessId, ValueId>,
    /// The statement in progress: from its first step to the step that
    /// pushes it, or to the end of its block.
    statement: Option<Statement>,
    /// Where the values loaded from a known place lie, for a whole copy.
    pieces: BTreeMap<ValueId, copy::Piece>,
    /// The `ARRAY OF STRUCT` AT views whole copies name.
    views: Vec<crate::frame::StructView>,
    /// Whether the code was compiled with `Scl_CreateDebugInfo`, which
    /// computes a constant subscript at run time (`checks::debug_info`).
    debug_info: bool,
    /// Whether the code was compiled with `Scl_SetOKFlag`, whose copies of
    /// the flag tell a conversion from a widening.
    ok_flag: bool,
    /// Whether the code was compiled without `Scl_OptimizeObjectCode`,
    /// which spills every value it computes (`checks::optimized`).
    unoptimized: bool,
    /// Whether the step at hand reads back a cell a function staged
    /// ([`staged_reloads`]).
    staged_reload: bool,
    /// The scratch words the block loads and stores on into a variable:
    /// an SFC 20 whose RET_VAL sits in one of them is a call whose result
    /// the source reads, not a copy (oracle lstc1204b FC36224 `rd :=
    /// SFC20(EN := go, ..)`).
    returned_words: BTreeSet<u16>,
    /// The bytes of a global DB's STRUCT a first move of a whole copy
    /// stored alone because the STRUCT it copies from lays out alike but
    /// names its members otherwise; a later move inside them that no
    /// pair covers is that copy ([`Reason::StructNames`]).
    renamed: Option<(Home, std::ops::Range<u16>)>,
    /// Whether this block falls into a loop header, whose FOR's own
    /// expressions SCL evaluates before the loop runs (call.rs `Staging`).
    loop_setup: bool,
    /// Whether this block is a loop header, whose test is the one a FOR's
    /// bound is read off (structure/loops.rs `cycle`).
    loop_header: bool,
    /// Whether the next non-RLO step after the one at hand is a comparison.
    compares_next: bool,
    /// At a comparison, what the statement after it does with the right
    /// operand it leaves in ACCU1 ([`Kept`]).
    kept_next: Option<Kept>,
    /// The constants a comparison left in ACCU1 for the statement after it
    /// ([`Machine::kept_constant`]).
    kept: BTreeSet<ValueId>,
    /// Whether a `TAK` at the step at hand swaps the operands of a
    /// two-operand operation rather than bringing a value back before a load.
    operator_swap: bool,
    /// The folded constants the source writes before the operand they
    /// are loaded after ([`Step::WrittenFirst`]).
    written_first: BTreeSet<ValueId>,
    /// The STRING[1] constant the code builds next is CHAR_TO_STRING's
    /// result ([`Step::CharToString`]).
    char_to_string: bool,
    /// A value spilled and loaded back with an element or call result in
    /// ACCU1, and that operand ([`Machine::loaded_first`]).
    reloaded_after: BTreeSet<(ValueId, ValueId)>,
    /// An operand and the other one Scl_CreateDebugInfo marked a
    /// conversion's argument after it ([`Step::Argument`]).
    arguments: BTreeSet<(ValueId, ValueId)>,
    /// The values a `TAK` moved: with Scl_CreateDebugInfo the compiler
    /// reloads a held variable out of ACCU1 but never a literal, so a
    /// constant no `TAK` touched is still the literal
    /// ([`Machine::held_literals`](exec::Machine)).
    swapped: BTreeSet<ValueId>,
    /// The values a `TAK` brought back to ACCU1 as the left operand of a
    /// TIME operation, which print as the variable they were loaded from
    /// ([`Machine::source_order`]).
    restored: BTreeSet<ValueId>,
    /// Held constants reused from ACCU2 across consecutive operations of the
    /// same associative operator (e.g. `AD; AD`), where printing the literal
    /// would fold or split the reuse (`fz1120s1191 FC21417`).
    reused_in_chain: BTreeSet<ValueId>,
    /// The values a `T` stored into a variable, which ACCU1 still holds
    /// for the next statement to reuse first: `L #d; T #n; L #r; RND; +D`
    /// for `n := DINT_TO_INT(d); d := d + ROUND(r)` (the pairwise fuzzer,
    /// seed 1431's FC20463; [`Machine::both_arguments`],
    /// [`Machine::function_first`]).
    stored: BTreeSet<ValueId>,
    /// Conversions without code that Scl_SetOKFlag gave code all the same,
    /// a range check of their argument, DINT_TO_TOD's step: such a
    /// conversion is the source's own function, not the bits a store left
    /// ([`Machine::codeless_store`]).
    checked: BTreeSet<ValueId>,
}

/// What the statement after a comparison does with the right operand the
/// comparison leaves in ACCU1, loading nothing: stores it, `L B#16#7E; ==I;
/// = #b; T #tb`, or compares it with what it loads, `L B#16#7E; ==I; = #b;
/// L #ib; ==I` (the pairwise fuzzer, seed 1611's FC20434, seed 1615's
/// FC20604).
#[derive(Debug, Clone, Copy)]
enum Kept {
    Stored(Cell),
    Compared,
}

/// The statement in progress, for what its code computed before a call
/// in it that may change what it read. The code computes an element's
/// address ahead: a store's address before the right-hand side,
/// `DB.arr[DB.idx].x := f(..)` loads `idx` and stages the pointer before
/// the call (oracle lift115 FC 3271); an operand's before a call it is
/// read after, `b := DB.f[DB.jdx] AND f(..)` is `L DB.DBW n; ..; T LD 4;
/// UC ..; LAR1 LD 4; A DBX [AR1,P#0.0]` (lift117 FC 3310). A chain spills
/// its terms before a call, `DB.f[i] AND v <> 1 AND f(..) < 15.0`
/// (lift115 FB 3280). Each prints as the variables were then.
#[derive(Debug, Clone, Default)]
struct Statement {
    /// The first call the statement makes, if any: the calls so far.
    first_call: CallId,
    /// The conditions spilled into a scratch bit, by the call the code
    /// made next.
    spilled: BTreeMap<CondId, CallId>,
}

/// Where the code of a condition starts: at a value it computes, or, for
/// a check that computes none (a variable's bit, a call's BOOL result),
/// right before the value computed next. Ordered by the value, a check
/// before the value it precedes: in `f(..) AND a > 1` the call's result
/// starts before the `L #a` of the comparison (oracle lift112 FB 3231).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Start {
    value: ValueId,
    computed: bool,
}

impl Start {
    pub(super) fn before(value: ValueId) -> Start {
        Start {
            value,
            computed: false,
        }
    }

    pub(super) fn at(value: ValueId) -> Start {
        Start {
            value,
            computed: true,
        }
    }
}

impl Machine<'_> {
    fn value(&mut self, value: Value, ty: Ty) -> ValueId {
        self.nodes.push(Node { value, ty });
        self.nodes.len() - 1
    }

    fn convert(&mut self, convert: Convert, of: ValueId, syntax: Syntax) -> ValueId {
        let value = Value::Convert {
            convert,
            of,
            syntax,
        };
        self.value(value, convert.to())
    }

    fn step(
        &mut self,
        state: &mut State,
        step: &Step,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        if self.statement.is_none() {
            self.statement = Some(Statement {
                first_call: self.calls.len(),
                spilled: BTreeMap::new(),
            });
        }
        self.effect(state, step, stmts)
    }

    fn load(&mut self, state: &State, cell: Cell) -> Result<ValueId, Reason> {
        match cell {
            Cell::Var(var) => {
                let ty = self.frame.value_ty(var).ok_or(Reason::Mixed)?;
                if let Some(&CopyBack { call, arg }) = state.instance_outs.get(&var) {
                    return Ok(self.value(Value::Out { call, arg }, ty));
                }
                let version = state.vars.version(Key::Var(var));
                Ok(self.value(Value::Load { var, version }, ty))
            }
            Cell::Element(element) => self.load_element(state, element),
            Cell::Through(through) => self.load_through(state, through),
            Cell::Chunk(chunk) => Ok(self.load_chunk(state, chunk)),
            Cell::Text(text) => self.load_text(state, text),
            Cell::ScratchText(_) => Err(Reason::Text),
            Cell::Scratch { offset, width } => {
                if width == Width::Dword
                    && let Some(fresh) = self.fresh_head(state, offset)
                {
                    return Ok(fresh);
                }
                if width == Width::Dword
                    && let Some(head) = self.result_head(state, offset)
                {
                    return Ok(head);
                }
                let spill = *state.scratch.get(&offset).ok_or(Reason::UnknownState)?;
                if scratch::fits(self.nodes[spill.value].ty, width) {
                    Ok(spill.value)
                } else {
                    Err(Reason::Mixed)
                }
            }
        }
    }

    /// Whether the code loaded `a` before `b`: by the order their code
    /// began, unless one was spilled and loaded back right after the
    /// other's element or call result. A bare element is the last thing
    /// the compiler loads, after the spill, while a function's argument is
    /// loaded whole before it: `(w AND v) = INT_TO_WORD(a[i])` keeps the
    /// AND in `LW 90` and is `L LW [AR1,P#0.0]; L LW 90; TAK; ==I`, where
    /// `WORD_TO_INT(w AND v) = a[i]` loads `LW 90` before `LAR1`, and a
    /// call result `L LW 94; L LW 92; TAK; ==I` (the family matrix,
    /// mx1118a FC22011).
    pub(super) fn loaded_first(&self, a: ValueId, b: ValueId) -> bool {
        self.reload_order(a, b).unwrap_or(a < b)
    }

    /// Whether `a` was loaded before `b` by a spill of one loaded back
    /// right after the other ([`Machine::loaded_first`]).
    fn reload_order(&self, a: ValueId, b: ValueId) -> Option<bool> {
        if self.reloaded_after.contains(&(a, b)) {
            Some(false)
        } else if self.reloaded_after.contains(&(b, a)) {
            Some(true)
        } else {
            None
        }
    }
}
