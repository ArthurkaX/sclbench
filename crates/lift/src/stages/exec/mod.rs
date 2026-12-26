//! Symbolic execution of the accumulators, the RLO, `/FC` and BR over the
//! blocks in code order. Machine state lives across block edges: the S0
//! compiler reuses what an accumulator still holds (oracle lift3 FC 1725
//! `q := 3; r := 3` is `L 3; T q; T r`; FC 1730 stores the 3 loaded for a
//! comparison), so a block starts with what every predecessor agrees on.

#[path = "value/any.rs"]
mod any;
#[path = "value/argument.rs"]
mod argument;
#[path = "value/arith.rs"]
mod arith;
#[path = "value/array.rs"]
mod array;
#[path = "value/bits.rs"]
mod bits;
mod call;
#[path = "flow/callstage.rs"]
mod callstage;
#[path = "value/convert.rs"]
mod convert;
#[path = "memory/copy.rs"]
mod copy;
#[path = "flow/effect.rs"]
mod effect;
#[path = "flow/logic.rs"]
mod logic;
#[path = "value/math.rs"]
mod math;
#[path = "flow/order.rs"]
mod order;
#[path = "flow/recover.rs"]
mod recover;
#[path = "flow/scratch.rs"]
mod scratch;
#[path = "value/select.rs"]
mod select;
#[path = "flow/staged.rs"]
mod staged;
#[path = "flow/state.rs"]
mod state;
#[path = "flow/steps.rs"]
mod steps;
#[path = "memory/store.rs"]
mod store;
mod text;
#[path = "memory/through.rs"]
mod through;
#[path = "flow/timer.rs"]
mod timer;
#[path = "flow/walk.rs"]
mod walk;

use crate::{
    ast::{Expr, Invoke, Stmt, Subscripts},
    error::Reason,
    frame::{Frame, Home, StructView, ViewLayout, ViewShape},
    machine::{
        Arith, At, Cell, Chunk, Compare, Convert, CounterKind, DbRegister, Element, Literal,
        Located, Logic, MathFn, Param, Pass, PointerArea, PointerBase, Shift, Space, Step,
        TcTarget, TextPart, TextRef, Through, TimerKind, Ty,
    },
};
use argument::Reference;
use array::{Access, AccessId, Base, Region, Sum};
use call::{CallId, Resolved, in_source_order};
use callstage::Emitted;
use copy::{Origin, Pair, Spot};
use sclbench_mc7::{Section, Width};
use scratch::forget_cells;
use state::{CopyBack, InstanceArg, Key, State, Vars};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use text::Chars;
use through::subscripts;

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

impl Machine<'_> {
    pub(super) fn argument(
        &mut self,
        state: &State,
        param: &Param,
        uses: &mut Uses,
    ) -> Result<Resolved, Reason> {
        let (actual, effect) = match param.pass.clone() {
            Pass::Value { kind, place } => {
                let (actual, binding) =
                    self.value_argument(state, param.section, kind, place, uses)?;
                return Ok(Resolved {
                    actual,
                    binding,
                    effect: None,
                });
            }
            Pass::Reference {
                scratch,
                aggregate,
                shape,
            } => {
                let reference = Reference { aggregate, shape };
                self.reference_argument(state, param, &reference, scratch, uses)?
            }
            // A BLOCK_DB actual is the number of its DB (oracle lift91
            // FC 2939 `dbp := DB2940`).
            Pass::Db(number) => {
                return Ok(Resolved {
                    actual: Expr::Var(format!("DB{number}")),
                    binding: None,
                    effect: None,
                });
            }
            Pass::Object { prefix, number } => {
                return Ok(Resolved {
                    actual: Expr::Var(format!("{prefix}{number}")),
                    binding: None,
                    effect: None,
                });
            }
            Pass::Any { scratch } => self.any_argument(state, param, scratch, uses)?,
            Pass::Pointer { scratch } => {
                return self.pointer_argument(state, param, scratch, uses);
            }
        };
        Ok(Resolved {
            actual,
            binding: None,
            effect: Some(effect),
        })
    }

    /// The BOOL variable whose value `cond` is, read now.
    pub(in crate::exec) fn bit_source(&self, state: &State, cond: CondId) -> Option<usize> {
        match self.conds[cond] {
            Cond::Bit { var, version } if state.vars.version(Key::Var(var)) == version => Some(var),
            _ => state
                .vars
                .bit_holders
                .iter()
                .find(|&(_, &held)| held == cond)
                .map(|(&var, _)| var),
        }
    }

    /// What any call leaves: the accumulators and the RLO unknown, a new
    /// chain.
    pub(in crate::exec) fn clobbered(state: &mut State) {
        state.accu1 = None;
        state.accu2 = None;
        state.rlo = None;
        state.br = None;
        state.br_origin = state::BrOrigin::Called;
        state.ar1 = None;
        state.db = None;
        state.di = None;
        state.chain = Some(false);
        state.or_bit = Some(OrBit::Clear);
    }

    /// The copy of a staged output into a variable or an element of an
    /// array: the call's argument, filled into the call where it is. An
    /// element by a constant index is addressed directly after the call
    /// (oracle lift65 FB 2631 `A L 0.3; = #fl[3]`, FB 2633 `L LW 8; T
    /// #iv[2]`); one by a variable index takes the pointer computed before
    /// the call (FB 2636 `T LD 8; UC ..; LAR1 LD 8`). SCL computes the
    /// address before the call, so the subscripts must be values computed
    /// before it, and they print as the variables were then, also those
    /// the call or an earlier copy wrote since (FB 2677 `qo := fl[kk], wo
    /// := kk`); a function's result in a subscript is refused.
    pub(in crate::exec) fn copy_out(
        &mut self,
        state: &mut State,
        call: CallId,
        arg: usize,
        into: Destination,
        stmts: &mut [Stmt],
    ) -> Result<(), Reason> {
        let mut pointer = None;
        let (actual, stored) = match into {
            Destination::Var(var) if self.frame.is_return(var) => return Err(Reason::CallOutput),
            Destination::Var(var) => (Expr::Var(self.frame.name(var).to_owned()), var),
            Destination::Element(element) => {
                if element.at == At::Pointer {
                    pointer = state.ar1;
                }
                let access = self.access(state, element)?;
                let access = &self.accesses[access];
                if !access.indexed_before(self.calls[call].after) {
                    return Err(Reason::CallOutput);
                }
                let mut uses = Uses::new();
                let from = self.calls[call].first_of_statement;
                let actual = self.addressed_from(&state.vars, access, from, &mut uses)?;
                if !uses.is_empty() {
                    return Err(Reason::CallOutput);
                }
                (actual, access.array()?)
            }
        };
        let bound = state.staging.bind(call, arg, &actual, pointer)?;
        if bound.fill || bound.order.len() > 1 {
            let invoke = match bound.emitted {
                Emitted::Pending => &mut self.calls[call].invoke,
                Emitted::Statement(index) => match stmts.get_mut(index) {
                    Some(Stmt::Call(invoke)) => invoke,
                    Some(Stmt::Assign {
                        value: Expr::Invoke(invoke),
                        ..
                    }) => invoke,
                    _ => return Err(Reason::CallOutput),
                },
            };
            if bound.fill {
                invoke.args[arg].actual = actual;
            }
            in_source_order(&mut invoke.args, &bound.order);
        }
        state
            .instance_outs
            .retain(|_, &mut out| out != CopyBack { call, arg });
        self.store(state, stored);
        Ok(())
    }

    /// A store into `var` as statement `stmt`: an argument of the next
    /// call when `var` is an input or in/out of a multi-instance.
    pub(in crate::exec) fn instance_arg(
        &self,
        state: &mut State,
        var: usize,
        source: Option<usize>,
        stmt: usize,
    ) {
        if self.frame.instance_of(var).is_some()
            && matches!(self.frame.section(var), Section::In | Section::InOut)
        {
            state.instance_args.push(InstanceArg { stmt, var, source });
        }
    }

    /// The call whose result a value or condition is, for rendering.
    pub(in crate::exec) fn invoke(&self, call: CallId, uses: &mut Uses) -> Expr {
        uses.push(call);
        Expr::Invoke(self.calls[call].invoke.clone())
    }

    /// A statement, admitted by the calls still staged; it ends the
    /// statement in progress ([`call::Statement`]), also when it takes the
    /// place of the stores that were its arguments (`call_instance`).
    pub(in crate::exec) fn push(
        &mut self,
        state: &mut State,
        stmt: Stmt,
        uses: Uses,
        stmts: &mut Vec<Stmt>,
    ) -> Result<(), Reason> {
        // A statement between the moves of a whole copy (copy.rs).
        self.end_copy(state)?;
        self.close_optional(state, &uses, stmts)?;
        state.staging.admit(&uses, stmts.len(), self.loop_setup)?;
        stmts.push(stmt);
        self.statement = None;
        Ok(())
    }

    /// A statement or block edge ends the copy in progress, which must
    /// have been statements of its own.
    pub(super) fn end_copy(&self, state: &mut State) -> Result<(), Reason> {
        if state.text.is_some() || state.text_setup.is_some() || state.payload.is_some() {
            return Err(Reason::Text);
        }
        match state.copy.take() {
            Some(copy) if !copy.as_statements => Err(Reason::Mixed),
            _ => Ok(()),
        }
    }

    /// The name of the view over `base` of `layout` and `shape`, declared
    /// on its first use.
    pub(super) fn view_name(
        &mut self,
        base: usize,
        layout: ViewLayout,
        shape: ViewShape,
    ) -> String {
        if let Some(view) = self.struct_view(base, layout, &shape) {
            return view.name.clone();
        }
        let kind = match layout {
            ViewLayout::Elements { .. } | ViewLayout::Indexed { padding: 0, .. } => "view",
            ViewLayout::Padded { .. } | ViewLayout::Indexed { .. } => "overlay",
        };
        let stem = format!("{}_{kind}", self.frame.name(base));
        let taken = |name: &str| {
            self.frame.has_name(name)
                || self
                    .views
                    .iter()
                    .any(|view| view.name.eq_ignore_ascii_case(name))
        };
        let name = (0..)
            .map(|n| match n {
                0 => stem.clone(),
                n => format!("{stem}{n}"),
            })
            .find(|name| !taken(name))
            .unwrap_or(stem);
        self.views.push(StructView {
            base,
            layout,
            shape,
            name: name.clone(),
        });
        name
    }

    pub(super) fn cond_now(
        &self,
        vars: &Vars,
        id: CondId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Cond::Const(value) = self.conds[id] {
            return Ok(Expr::Bool(value));
        }
        // The RLO after `= v` is `v`, as ACCU1 after `T v` (oracle lift12
        // FC 1986: `x := b[2]; IF x` tests the RLO of `= #x`).
        if let Some(var) = self.holder(&vars.bit_holders, id) {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        self.cond_value(vars, id, uses)
    }

    pub(super) fn started(&mut self, cond: Cond, start: Start) -> CondId {
        self.conds.push(cond);
        self.starts.push(start);
        self.conds.len() - 1
    }

    /// The variables as they were right before call `moment`, or as
    /// `vars` holds them when the code has not made it yet.
    pub(super) fn as_of<'s>(&'s self, vars: &'s Vars, moment: CallId) -> &'s Vars {
        self.calls.get(moment).map_or(vars, |call| &call.before)
    }

    /// The first call from `from` on that the code made after computing
    /// value `value`, or the next call when it makes none.
    pub(super) fn next_call(&self, from: CallId, value: ValueId) -> CallId {
        self.calls[from..]
            .iter()
            .position(|call| call.after > value)
            .map_or(self.calls.len(), |offset| from + offset)
    }

    /// Two operands of a comparison. Two that would print as the same
    /// variable are told apart as arithmetic's are ([`Self::operands`]): the
    /// code holds the variable once, so unless both ACCUs hold its own load
    /// the operand that is no load of it prints as the variable it loads.
    /// `outwo7 := inwo21; outbo8 := (outwo7 = inwo21) & ..` is `L #inwo21; T
    /// #outwo7; L #outwo7; TAK; ==I`, which printed `outwo7 = outwo7` and
    /// recompiled to `L #outwo7; PUSH` in place of the `TAK` (the pairwise
    /// fuzzer, seed 1191's FB21181); `t := xa; r5 := t + xa` is `L #xa; T #t;
    /// L #t; TAK; +I` and prints `t + xa` (oracle lift623 FB1154).
    pub(super) fn compared_pair(
        &self,
        vars: &Vars,
        left: ValueId,
        right: ValueId,
        uses: &mut Uses,
    ) -> Result<(Expr, Expr), Reason> {
        let left_expr = self.compared(vars, left, right, uses)?;
        let right_expr = self.compared(vars, right, left, uses)?;
        if left == right || left_expr != right_expr || !matches!(left_expr, Expr::Var(_)) {
            return Ok((left_expr, right_expr));
        }
        match (self.own_load(vars, left), self.own_load(vars, right)) {
            (Some(own_left), Some(own_right))
                if own_left == left_expr && own_right != right_expr =>
            {
                Ok((left_expr, own_right))
            }
            (Some(own_left), Some(own_right))
                if own_left != left_expr && own_right == right_expr =>
            {
                Ok((own_left, right_expr))
            }
            _ => Ok((left_expr, right_expr)),
        }
    }

    pub(super) fn expr(
        &self,
        vars: &Vars,
        value: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Value::Const(literal) = self.nodes[value].value {
            return Ok(literal_expr(literal));
        }
        // A value used again after `T v` is `v`: the compiler knows ACCU1
        // holds the variable it stored last, not the one it loaded
        // (oracle lift12 FC 1986: `k := i; a[k] := n` reuses ACCU1 after
        // `T #k`, `a[i]` loads `#i` again).
        // The last call is the last one walked, which may lie on another
        // path: a variable that still holds the value here holds it on
        // this one, `T #st; ..; ==I; T LW 36; JC A7e3; JU A7e2; A7e3: ..
        // UC ..; A7e2: L 3; L LW 36` for `st := st MOD 7; CASE st OF 4:
        // .. FC(..) ..; 3:` (the pairwise fuzzer, seed 38's FB20043).
        // A `TAK` brings back a value a store left in ACCU1 as a TIME sum's
        // left operand, and the source has the variable it was loaded from:
        // `L #outti12; T #tmpti18; L #indi26; TAK; +D` is `tmpti18 :=
        // outti12 + DINT_TO_TIME(indi26)`, not the store's variable, which
        // its reload makes a different value (oracle fz1122s1431 FB21156).
        if self.restored.contains(&value)
            && let Value::Load { var, version } = self.nodes[value].value
            && vars.version(Key::Var(var)) == version
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        if let Some(var) = self
            .holder(&vars.holders, value)
            .or_else(|| self.holder(&self.held_by(vars, value).holders, value))
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        match self.nodes[value].value {
            Value::Load { var, version }
                if vars.version(Key::Var(var)) == version
                    || self.read_before_last_call(value, var, version) =>
            {
                return Ok(Expr::Var(self.frame.name(var).to_owned()));
            }
            Value::Element { access, version } => {
                return self.element(vars, access, version, uses);
            }
            _ => {}
        }
        self.value_expr(vars, value, uses)
    }

    /// The variable that holds `id`, as the compiler knows it.
    pub(super) fn holder(&self, holders: &BTreeMap<usize, usize>, id: usize) -> Option<usize> {
        holders
            .iter()
            .find(|&(&var, &held)| held == id && self.frame.held_after_store(var))
            .map(|(&var, _)| var)
    }

    /// The value as [`Machine::expr`] prints it from its parts: a constant
    /// as its literal, anything else unless a variable holds it, which
    /// prints as that variable and hides how it was computed.
    pub(super) fn inline_value(&self, vars: &Vars, value: ValueId) -> Option<&Value> {
        let node = &self.nodes[value].value;
        (matches!(node, Value::Const(_)) || self.holder(&vars.holders, value).is_none())
            .then_some(node)
    }

    /// An operand of arithmetic or bit logic: a constant a variable holds
    /// prints as that variable, as SCL folds a constant operand: `o := 0;
    /// f(a := o / t)` is `L 0; T #o; L #t; /I`, `0 / t` is no code at all
    /// (oracle lift437 FB10274).
    pub(super) fn operand(
        &self,
        vars: &Vars,
        value: ValueId,
        uses: &mut Uses,
    ) -> Result<Expr, Reason> {
        if let Value::Const(_) = self.nodes[value].value
            && let Some(var) = self.holder(&vars.holders, value)
        {
            return Ok(Expr::Var(self.frame.name(var).to_owned()));
        }
        // Converted too, as SCL folds the conversion of a constant: `kidx
        // := 255; w := w OR INT_TO_WORD(kidx)` is `L 255; T #kidx; L #w;
        // OW` (oracle lift462 FC10593).
        if let Value::Convert {
            convert,
            of,
            syntax,
        } = self.nodes[value].value
            && let Value::Const(_) = self.nodes[of].value
            && let Some(var) = self.holder(&vars.holders, of)
        {
            let var = Expr::Var(self.frame.name(var).to_owned());
            return Ok(match syntax {
                Syntax::Implicit => var,
                _ => Expr::Call {
                    name: convert.function(),
                    args: vec![var],
                },
            });
        }
        self.expr(vars, value, uses)
    }

    /// Whether the scratch area holds `value` as a spill. A function's
    /// result is not one: the calls run before the expression around them,
    /// which reads their results in its own order (oracle lift11h FC 1965
    /// `n + FC1952()` is `L #n; L LW 18; +I`, FC 1962 `WHILE i <
    /// FC1952()` is no FOR bound).
    pub(super) fn spilled(&self, state: &State, value: ValueId) -> bool {
        !matches!(self.nodes[value].value, Value::Call(_))
            && state.scratch.values().any(|spill| spill.value == value)
    }

    /// The element of the view over a STRING for one of its byte parts.
    pub(super) fn text_view_expr(&self, owner: TextRef, part: TextPart) -> Result<Expr, Reason> {
        let TextRef::Var(base) = owner else {
            return Err(Reason::Text);
        };
        let (width, index) = Frame::text_view_index(part).ok_or(Reason::Text)?;
        let view = self.frame.text_view(base, width).ok_or(Reason::Text)?;
        Ok(Expr::Index {
            array: self.frame.name(view).to_owned(),
            groups: vec![Subscripts {
                subscripts: vec![Expr::Int(i32::from(index))],
                member: String::new(),
            }],
        })
    }

    /// What a write of the scratch bytes `range` makes stale: the spills
    /// and staged pointers it overlaps, and the bits in it.
    pub(super) fn forget_scratch(&self, state: &mut State, range: Range<u32>) {
        forget_cells(state, &range);
        state
            .scratch_bits
            .retain(|&(byte, _), _| !range.contains(&u32::from(byte)));
    }

    /// What a write of one scratch bit makes stale: the spills and staged
    /// pointers holding its byte; the byte's other bits keep their values.
    pub(super) fn forget_scratch_bit(&self, state: &mut State, byte: u16, bit: u8) {
        forget_cells(state, &span(byte, 1));
        state.scratch_bits.remove(&(byte, bit));
    }

    pub(super) fn assign(&self, var: usize, value: Expr) -> Stmt {
        Stmt::Assign {
            target: Expr::Var(self.frame.name(var).to_owned()),
            value,
        }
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

    /// After an absolute store: it may be in any global DB, or it is at an
    /// address a constant one may overlap.
    pub(super) fn stored_through(&mut self, state: &mut State) {
        for var in self.frame.shared() {
            self.store(state, var);
        }
        self.store_global(state);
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
}

/// The bytes of the anonymous STRING[254] a STRING result goes to.
pub(super) const TEXT_RESULT: u16 = 256;

/// The bytes of a DATE_AND_TIME a call's result goes to.
pub(super) const DATETIME_RESULT: u16 = 8;

/// Where a staged output is copied after the call.
#[derive(Debug, Clone, Copy)]
pub(super) enum Destination {
    Var(usize),
    Element(Element),
}

/// The moves of a whole copy so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingCopy {
    source: Origin,
    target: Spot,
    moved_bytes: u16,
    /// The statements before the copy.
    first_stmt: usize,
    /// The statements the moves made, each a member copied.
    emitted: usize,
    /// Every move so far was one of those statements, which stand when
    /// no whole is filled.
    as_statements: bool,
    /// The wholes the moves may copy, the smallest first.
    pairs: Vec<Pair>,
    /// The code's address sum told the STRUCT's own copy (`Told::Whole`).
    whole_told: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Cond {
    Const(bool),
    /// A hidden bit of a loop's entry under the names of the entry
    /// ([`Value::Entry`]): the FOR's direction of its step.
    Entry(crate::ast::Expr),
    Compare {
        op: Compare,
        left: ValueId,
        right: ValueId,
    },
    Bit {
        var: usize,
        version: u32,
    },
    Not(CondId),
    /// BOOL `=` or, negated, `<>`: only from its bracket template.
    Equal {
        negate: bool,
        left: CondId,
        right: CondId,
    },
    Logic {
        op: Logic,
        left: CondId,
        right: CondId,
    },
    /// The lowest bit of a bit string: BYTE_TO_BOOL, WORD_TO_BOOL or
    /// DWORD_TO_BOOL.
    ToBool {
        bits: crate::machine::Bits,
        of: ValueId,
    },
    /// A BOOL function's result the call left in the scratch area.
    Call(CallId),
    /// A BOOL output the call left in the scratch area.
    Out {
        call: CallId,
        arg: usize,
    },
    /// An element of an ARRAY OF BOOL as read while the array had
    /// `version`.
    Element {
        access: AccessId,
        version: u32,
    },
}

pub(super) type CondId = usize;

/// One entry of the bracket stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Nest {
    op: Logic,
    negate: bool,
    rlo: Option<CondId>,
    or_bit: OrBit,
    chain: bool,
}

/// The OR bit: clear, or set by a bare `O` over the terms before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OrBit {
    Clear,
    Terms(CondId),
}

/// A constant as its SCL literal.
pub(super) fn literal_expr(literal: Literal) -> Expr {
    match literal {
        Literal::Int(constant) => Expr::Int(constant.into()),
        Literal::DInt(constant) => Expr::Int(constant),
        Literal::Real(bits) => Expr::Real(bits),
        Literal::Bits { bits, value } => Expr::BitString { bits, value },
        Literal::Time(millis) => Expr::Time(millis),
        Literal::TimeOfDay(millis) => Expr::TimeOfDay(millis),
        Literal::Date(days) => Expr::Date(days),
        Literal::Char(byte) => Expr::Char(byte),
        Literal::Db(number) => Expr::Var(format!("DB{number}")),
        Literal::S5Time(word) => Expr::Time(crate::machine::s5time_millis(word)),
    }
}

/// The size of a scratch cell in bytes.
pub(super) fn bytes(width: Width) -> u16 {
    match width {
        Width::Bit | Width::Byte => 1,
        Width::Word => 2,
        Width::Dword => 4,
    }
}

/// The scratch bytes from `start`, counted wide so that no offset wraps.
pub(super) fn span(start: u16, len: u16) -> Range<u32> {
    u32::from(start)..u32::from(start) + u32::from(len)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PayloadCopy {
    source: TextRef,
    target: TextRef,
    next: u16,
    end: u16,
}

/// The constant a STRING's header began, still filling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PendingText {
    owner: TextRef,
    chars: Chars,
}

/// The function a timer or counter call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Func {
    Timer(TimerKind),
    Counter(CounterKind),
}

/// A timer or counter started and not yet reset: its function and
/// operand, and the actuals before R.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Started {
    func: Func,
    target: TcTarget,
    args: Vec<Expr>,
    /// A counter's `S C 10` ran: its call lacks only R.
    set: bool,
    uses: Uses,
}
