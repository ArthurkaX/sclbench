//! The checks two compiler options add to the code (oracle lift139–141),
//! taken out before lowering so the code is the one the options' absence
//! gives, and the options kept for the lifted source's pragma.
//!
//! Every block keeps the OK flag in a bit after its temporaries, set by
//! the prologue `SET; SAVE; = L 2.1`. With `Scl_SetOKFlag` the compiler
//! clears it where a value goes wrong: each check jumps to an error exit
//! `c: CLR; = L 2.1` that rejoins the code after it,
//!
//! - an overflow, `+I; JO c; JU b; c: CLR; = L 2.1; b: T #t` (lift139 FC
//!   3517), also after `NEGD` in ABS and `RND` in ROUND;
//! - a DINT narrowed to INT, `PUSH; AD DW#16#FFFF8000; JZ b; XOD
//!   DW#16#FFFF8000; JZ b; c: CLR; = L 0.1; b: TAK` (FC 3518, also after
//!   `RND; JO c` in REAL_TO_INT, lift141b FC 3533); one to BYTE, CHAR
//!   or WORD masks the bits it drops, `PUSH; AW W#16#FF00; TAK; JZ b; c:
//!   CLR; = L 0.1; b: AW W#16#FF` (lift490 FC11360);
//! - a negative shift count, `L DW#16#0; <I; JC c; TAK` before the shift
//!   and `JU b; c: CLR; = L 0.1; b:` after it (FC 3533); a rotation by a
//!   count has no other check, so the count goes through AR1 only for it,
//!   `LAR1; TAK; <check>; TAR1; RLD` where the plain code is `RLD`.
//!
//! With `Scl_MonitorArrayLimits` each subscript, widened to DINT, is
//! compared with its bounds into the flag, `L L#1; >=D; A L 0.1; = L
//! 0.1; TAK; L L#10; <=D; A L 0.1; = L 0.1; TAK` (lift141 FC 3531).
//!
//! The option also makes each conversion copy the flag to BR, `CLR; A L
//! 0.1; SAVE` or a lone `SAVE` where RLO holds the flag (lift140 FC 3529,
//! `L #a; ITD; T #y; SAVE; L #a`). Those go too: the copy leaves its
//! logic chain open, and a comparison after it goes on with the chain
//! (lift139 FC 3518, `DTR; CLR; A L 0.1; SAVE; +R; ..; T #z; L #a; L
//! #b; >I; A #c; = #q`). The end of the block saves the flag the same way
//! in both modes, before `BE`, and a RETURN before `BEU` (lift14 FB
//! 1713); those stay, lowered as the epilogue.
//!
//! `Scl_CreateDebugInfo` adds no checks: it keeps loads the optimized
//! code leaves out, which execution passes over; the lifted source keeps
//! the option ([`debug`]).

use crate::ast::Options;
use crate::machine::CodelessCopy;
use copies::{WIDENINGS, is_db_cell, local_offset};
use found::Checks;
use sclbench_mc7::{Constant, DecodedCode, Instr, InstrKind, Interface, Mnemonic, Operand, mn};
use std::borrow::Cow;
use std::collections::BTreeMap;

mod codeless;
mod copies;
mod debug;
mod exits;
mod found;
mod indexed;
mod length;
mod window;

pub use debug::{DebugEvidence, DebugSign, DebugVerdict, FoundSign};
pub(crate) use debug::{
    Reading, dead_reads, kept_reload, reloaded_bit, taken_for_a_comparison, taken_for_commutative,
};
pub(crate) use indexed::every_check_indexed;

/// What the checks of `Scl_SetOKFlag` show a conversion or a product
/// to be (the checks), by its offset.
pub(crate) type FlagHints = BTreeMap<usize, FlagHint>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlagHint {
    /// An `RND` whose overflow goes to a narrowing's error exit:
    /// REAL_TO_INT rounds and narrows as one function, where
    /// `DINT_TO_INT(ROUND(r))` checks the two apart (lift141b FC 3533).
    ExplicitRealToInt,
    /// A narrowing check's `TAK`, taken out: the value it leaves is the
    /// DINT narrowed to INT, which the stored type alone does not tell,
    /// `INT_TO_WORD(DINT_TO_INT(d))` checks the range where
    /// `DINT_TO_WORD(d)` masks (fuzzed lift528 FB13027).
    Narrowed,
    /// A WORD mask's `TAK`, taken out: the value it leaves is the DINT or
    /// DWORD narrowed to WORD, `WORD_TO_INT(DINT_TO_WORD(d))` where the
    /// stored type alone would give `DINT_TO_INT(d)` (oracle lift669b
    /// FC14328).
    Worded,
    /// The instruction after a TIME_OF_DAY range check's error exit, both
    /// taken out: the value checked is the DINT converted to TIME_OF_DAY,
    /// which a comparison's operands do not tell, `DINT_TO_TOD(a) =
    /// DINT_TO_TOD(b)` is `==D` on the checked DINTs (oracle lift808
    /// FC25120).
    DayTime,
    /// An `ITD` or `DTR` no copy of the flag follows: SCL widens there
    /// without a function, `sum + v[j]` for a DINT `sum` and an INT
    /// element is `L v[j]; ITD; L #sum; +D` where `INT_TO_DINT(v[j])`
    /// copies the flag after the `ITD` (lift142h FC 3540, lift139 FC
    /// 3518).
    ImplicitWidening,
    /// A `*R` a copy of the flag follows: SQR ([`crate::machine::Step::Square`]).
    Square,
    /// A constant SCL converted by a function and folded: the function
    /// still copies the flag, before the statement's first load, `SAVE;
    /// L #y; L L#3; ==D` for `y = INT_TO_DINT(3)` (oracle lift500 FC11571),
    /// one copy per function, `SAVE; SAVE; L L#7` for
    /// `TRUNC(INT_TO_REAL(7))` (FC11572).
    /// `first` when the source writes it before the operand of a
    /// commutative operation the code loads first: its copy comes before
    /// that operand's code, `SAVE; L #x; SAVE; L W#16#FF; OW` for
    /// `INT_TO_WORD(255) OR INT_TO_WORD(x)` (oracle lift500 FC11576).
    Folded { functions: u8, first: bool },
    /// A constant the copy of the flag after the store at offset `store`
    /// before its statement may be folded into, besides the `functions`
    /// its own copies tell, or else the stored value's conversion without
    /// code owns that copy: lowering tells them by the types (oracle
    /// lift531 FC13049, FC13050). `first` when the fold that owns the
    /// copy is written before the operand the code loads first, as for
    /// [`FlagHint::Folded`]: `T #oi; SAVE; L #wa; L #wb; AW; L W#16#A;
    /// AW` for `oi := ix; ow := INT_TO_WORD(10) AND (wa AND wb)` (oracle
    /// lift575 FC13369, FC13372, FC13373, FC13376; lift504 FB11700).
    SharedCopy {
        store: usize,
        functions: u8,
        first: bool,
    },
    /// A variable, sum or product a copy of the flag follows before its
    /// store or a narrowing's check: the inner conversion without code of a chain,
    /// to the bit string of its width, `+I; CLR; A L 15.1; SAVE; PUSH; AW
    /// W#16#FF00; ..` for `WORD_TO_BYTE(INT_TO_WORD(ix + 1))`, `+I; ..;
    /// SAVE; T #ti; SAVE` for `WORD_TO_INT(INT_TO_WORD(ix + 1))`, where
    /// the outer one copies after (oracle lift539 FC13122, FC13124).
    Recast,
    /// The end's lone `SAVE` right after a bounds check's store of the
    /// flag: it saves the option's flag, which the source leaves unsaid
    /// (oracle lift502 FB11632), as the prologue's `SET; SAVE` does.
    SavesFlag,
    /// A folded function's copy of the flag with no constant left in its
    /// statement: the compiler folded the whole operand away, `A L 16.1;
    /// SAVE; L #inwo4; T #outwo8` for `outwo8 := SHR(IN := 16#1, N := 3)
    /// OR inwo4` (oracle lift480 FC11179). No text gives that copy, so the
    /// block is refused.
    Unplaced { copies: u8 },
    /// A word of a global DB loaded with a copy of the flag nothing else
    /// explains: WORD_TO_INT of the DB's absolute word, which copies after
    /// the store, `L DBW 0; T #n; SAVE; ITD` for `n :=
    /// WORD_TO_INT(DB1.DW[0]); x := a[n]`, or after the load inside an
    /// expression, `L DBW 0; SAVE; L 1; +I` for `WORD_TO_INT(DB1.DW[0]) +
    /// 1` (oracle lift612 FC13874-FC13876). Lowering takes it where an INT
    /// is declared at that word and the value is used as one.
    AbsoluteWord,
    /// A word or double word logic operation a copy of the flag follows
    /// that nothing else explains: the conversion of its value to INT or
    /// DINT, `OW; T #oi; SAVE` for `oi := WORD_TO_INT(wa OR wb)`, or else a
    /// function the compiler folded away, `OW; T #ow; SAVE` for `ow := (wa
    /// OR wb) OR SHR(IN := 16#1, N := 4)` (oracle lift627 FC1191, FB1192;
    /// the pairwise fuzzer found it). Lowering tells them by the type
    /// stored and refuses the second: no text gives that copy.
    LogicCopy,
    /// A copy of the flag after the store of a call's result: the call is
    /// a conversion SCL compiles to a library FC, which copies the flag as
    /// one without code does, `UC FC 33 {..}; LAR2 LD 4; L LD 8; T #t; A L
    /// 0.1; SAVE` for `t := S5TIME_TO_TIME(s5)` (mega upload FB92), where
    /// the same FC called by its name copies nothing and with
    /// `Scl_SetOKFlag` off the two compile alike (FC291). Keyed by the load
    /// of the result.
    ConversionCall,
    /// Copies of the flag after a store beyond its own conversion's that
    /// no constant of the next statement takes: conversions without code
    /// of the variable ACCU1 still holds, which that statement uses
    /// first, `L #n; T #pw; SAVE; SAVE; ITD` for `pw := INT_TO_WORD(n);
    /// x := a[WORD_TO_INT(pw)].r` (oracle lift610 FC13863, FC13865,
    /// FC13866), where `a[n]` copies once (FC13864). Keyed by the store;
    /// `copy` is the first such copy, where a block lowering cannot place
    /// them is refused.
    HeldConversions { functions: u8, copy: usize },
    /// An index the bounds checks test that reaches no `LAR1`: the
    /// compiler folded the element's value away, `0 MOD av[ki]` and
    /// `av[ki] MOD 1` with Scl_MonitorArrayLimits leave the checked index
    /// and then `L 0; T #iy` (oracle lift653 FC1654, FC1661; the pairwise
    /// fuzzer, seed 39's FB20030). A dead index the constant 0 stored
    /// right after it takes is [`FlagHint::FoldedElement`]; any other is
    /// refused rather than lifted as `iy := 0`, which compiles to no index
    /// (a folded element in a sum, pr1123p FC23629).
    DeadIndex,
    /// A copy of the flag that ENO's read follows: refused, as the flag is
    /// constant TRUE in the lifted code.
    EnoRead,
    /// A `JCN` or `JC` right after a standard function's `T`, with no copy
    /// of the flag (Scl_SetOKFlag off): it tests the RLO the prologue's
    /// `SET` left, the source's `IF ENO` (oracle lblk1204h FC37527 and
    /// every third block to FC37551).
    EnoLeftover,
    /// The 0 stored right after a dead index: the value of the element
    /// the compiler folded away, `av[ki] * 0 + 0` ([`FoldedElement`]).
    FoldedElement(FoldedElement),
    /// A copy of the flag inside an expression that a conversion without
    /// code owns and nothing else tells: an operand of two each converted
    /// once, or a round trip's two copies right after a value. Keyed by the
    /// copy's first instruction; lowering puts the conversion there
    /// ([`crate::machine::Step::Codeless`]).
    Codeless(CodelessCopy),
}

/// An element whose value the compiler folded away to the INT 0 it
/// stores, the bounds check of its index kept: `L #ixi; ITD; <check>; L
/// L#1; -D; L L#16; *D; L 0; T #oxi` for `oxi := arv[ixi] * 0` with
/// Scl_MonitorArrayLimits (oracle pr1123l FC23403; without the option
/// `L 0; T #oxi`, FC23404). `0 * arv[ixi]` and `arv[ixi] MOD 1` are the
/// same code (lift680 FB14900 against FB14902, lift653 FC1654 against
/// FC23403), unoptimized `0 * av[ki]` stages the index, `T LD 22; L 0; T
/// #iy` (lift653 FC1661). The check names the array by its bounds only:
/// lowering takes the one array of the block that has them, its elements
/// INT. An array of the instance adds the instance's address after the
/// store, `T #oxi; TAK; TAR2; +D` (lift680 FB14900). Inside an IF the
/// pointer is set aside in a cell after the store and swapped back, `T
/// #oxi; TAK; T LD 10; TAK` (pr1123p FC23635, `arv[ixi] * 0`; also before
/// a call and in fz1119n83 FB20085).
///
/// Both orders hit SCL's internal error in 'loadAKKU1' more often than
/// not, the original sources too (lift653 FC1661 and pr1123l FC23403 do
/// not compile again: probe runs ca1err, ca1alt); where the lifted text
/// compiles it is equal (recompile round ca1a: lift653 FC1654, lift680
/// FB14902). The same text `0 * arv[ixi]` did not compile as FB14900 in
/// that round, nor as lift808 FB25127 in a WHILE (rc808c), whose sources
/// write the element first and compiled.
///
/// `arv[ixi] * 0 + 0`, `0 + arv[ixi] * 0`, `arv[ixi] * 0 - 0` and `0 *
/// arv[ixi] + 0` compile reliably and to the same code as `arv[ixi] * 0`
/// in an FC (oracle pr1123s FC23621-FC23624 against pr1123l FC23403,
/// FC23628 against pr1123p FC23635, FC23632 and FC23633 against lift653
/// FC1661 and FC1654), so the lifted text is the sum; for an array of the
/// instance the sum adds the instance's address before the store, `TAR2;
/// +D; L 0; T #oxi` (pr1123s FB23629, FB23630), the product `arv[ixi] * 0`
/// after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FoldedElement {
    pub(crate) lower: i32,
    pub(crate) upper: i32,
    pub(crate) instance: InstanceAddress,
}

/// Where the pointer to a folded element gets the instance's address
/// (`TAR2; +D`), which tells the array's home and the lifted form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstanceAddress {
    /// None: an array of the temporaries, `arv[ixi] * 0 + 0`.
    None,
    /// Before the store, `arv[ixi] * 0 + 0` (oracle pr1123s FB23629,
    /// FB23630).
    BeforeStore,
    /// After the store, `arv[ixi] * 0` (oracle lift680 FB14900, FB14902;
    /// pr1123p FB23625; lift808 FB25127).
    AfterStore,
}

/// The code without the options' checks, the options they show and the
/// conversions they tell apart.
pub(crate) struct Stripped<'c> {
    pub(crate) code: Cow<'c, DecodedCode>,
    pub(crate) options: Options,
    pub(crate) hints: FlagHints,
    /// What the code tells of `Scl_CreateDebugInfo`; the steps of
    /// [`debug::DebugInfo::Indexed`] the lifter confirms by the arrays they index.
    pub(crate) debug: Reading,
    /// The bounds checks taken out, each of which the lifted text must
    /// answer with an element ([`every_check_indexed`]).
    pub(crate) checked: Vec<CheckedIndex>,
}

/// A bounds check of `Scl_MonitorArrayLimits` taken out of the code: the
/// subscript it tests is gone with it, so only an element of the lifted text
/// that has a variable subscript of those bounds stands for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CheckedIndex {
    /// The offset of the check's last instruction.
    pub(crate) offset: usize,
    /// The lower and upper bound it compares with, where both are
    /// constants the check loads.
    pub(crate) bounds: Option<(i32, i32)>,
}

/// The code without the options' checks, and without the dead reads of a
/// call's BOOL outputs that `Scl_CreateDebugInfo` leaves behind.
pub(crate) fn strip<'c>(code: &'c DecodedCode, iface: &Interface) -> Stripped<'c> {
    let stripped = strip_checks(optimized(code), iface);
    if !stripped.options.debug_info {
        return stripped;
    }
    let dead = dead_reads(&stripped.code.instructions);
    if !dead.contains(&true) {
        return stripped;
    }
    let mut owned = stripped.code.into_owned();
    owned.instructions = owned
        .instructions
        .into_iter()
        .zip(dead)
        .filter(|(_, dead)| !dead)
        .map(|(instruction, _)| instruction)
        .collect();
    Stripped {
        code: Cow::Owned(owned),
        ..stripped
    }
}

/// The code with the prologue the optimized code has: without
/// `Scl_OptimizeObjectCode` the compiler sets RLO again before it stores
/// the OK flag, `SET; SAVE; SET; = L 2.1` (oracle lift424 FC 10014, and
/// every block of lift480 compiled without the option, none with it).
fn optimized(code: &DecodedCode) -> Cow<'_, DecodedCode> {
    match code.instructions.as_slice() {
        [set, save, again, assign, ..]
            if is(set, mn!("SET"))
                && is(save, mn!("SAVE"))
                && is(again, mn!("SET"))
                && is(assign, mn!("=")) =>
        {
            let mut owned = code.clone();
            owned.instructions.remove(2);
            Cow::Owned(owned)
        }
        _ => Cow::Borrowed(code),
    }
}

/// The code without the options' checks.
fn strip_checks<'c>(code: Cow<'c, DecodedCode>, iface: &Interface) -> Stripped<'c> {
    let unoptimized = matches!(code, Cow::Owned(_));
    let reading = if unoptimized {
        debug::Code::Unoptimized
    } else {
        debug::Code::Optimized
    };
    let temps = debug::Temps::of(iface);
    let debug = debug::read(&code.instructions, reading, &temps);
    let hints = if unoptimized {
        restaged(&code.instructions).collect()
    } else {
        FlagHints::new()
    };
    let unchanged = Stripped {
        code,
        options: Options {
            debug_info: debug.info.told(),
            unoptimized,
            ..Options::default()
        },
        hints,
        debug: debug.clone(),
        checked: Vec::new(),
    };
    let Some(flag) = flag(&unchanged.code.instructions).cloned() else {
        return unchanged;
    };
    let code = &unchanged.code;
    let found = Checks::find(&code.instructions, &flag);
    if !found.preserves_jump_targets(&code.instructions) {
        return unchanged;
    }
    let instructions = kept(&code.instructions, &found.dropped);
    let mut hints = hints_of(&found, &instructions);
    if unoptimized && !found.ok_flag {
        for (offset, hint) in restaged(&instructions) {
            hints.entry(offset).or_insert(hint);
        }
    }
    let stripped_code = if unoptimized {
        debug::Code::StrippedUnoptimized
    } else {
        debug::Code::Stripped
    };
    let debug = debug.or_stripped(debug::read(&instructions, stripped_code, &temps));
    let options = Options {
        ok_flag: found.ok_flag,
        array_limits: found.array_limits,
        debug_info: debug.info.told(),
        unoptimized,
    };
    let stripped = DecodedCode {
        instructions,
        hidden: code.hidden.clone(),
        registers: code.registers.clone(),
        labels: code.labels.clone(),
    };
    Stripped {
        code: Cow::Owned(stripped),
        options,
        hints,
        debug,
        checked: found.checked,
    }
}

/// The instructions the checks did not take out, in order.
fn kept(instructions: &[Instr], dropped: &[bool]) -> Vec<Instr> {
    instructions
        .iter()
        .zip(dropped)
        .filter(|(_, dropped)| !**dropped)
        .map(|(instruction, _)| instruction.clone())
        .collect()
}

/// What the checks found tell of the conversions, by the offset of the
/// instruction each hint sits at.
fn hints_of(found: &Checks, instructions: &[Instr]) -> FlagHints {
    scanned_hints(found, instructions)
        .chain(named_hints(found))
        .collect()
}

/// The hints the code around the checks tells: the widenings no copy of the
/// flag follows ([`FlagHint::ImplicitWidening`]) and a `*R` one does
/// ([`FlagHint::Square`]).
fn scanned_hints<'a>(
    found: &'a Checks,
    instructions: &'a [Instr],
) -> impl Iterator<Item = (usize, FlagHint)> + 'a {
    let implicit = instructions
        .iter()
        .filter(|instruction| {
            found.ok_flag && WIDENINGS.iter().any(|&widen| is(instruction, widen))
        })
        .map(|instruction| instruction.offset)
        .filter(|offset| !found.copied.contains(offset))
        .map(|offset| (offset, FlagHint::ImplicitWidening));
    let squares = instructions
        .iter()
        .filter(|instruction| {
            is(instruction, mn!("*R")) && found.copied.contains(&instruction.offset)
        })
        .map(|instruction| (instruction.offset, FlagHint::Square));
    implicit.chain(squares)
}

/// The hints the checks name by offset themselves.
fn named_hints(found: &Checks) -> impl Iterator<Item = (usize, FlagHint)> + '_ {
    let real_to_int = found
        .real_to_int
        .iter()
        .map(|&offset| (offset, FlagHint::ExplicitRealToInt));
    let narrowed = found
        .narrowed
        .iter()
        .map(|&offset| (offset, FlagHint::Narrowed));
    let worded = found
        .worded
        .iter()
        .map(|&offset| (offset, FlagHint::Worded));
    let day_time = found
        .day_time
        .iter()
        .map(|&offset| (offset, FlagHint::DayTime));
    let folded = found
        .folded
        .iter()
        .filter(|(offset, _)| !found.shared.contains_key(offset))
        .map(|(&offset, &functions)| {
            let first = found.first.contains(&offset);
            (offset, FlagHint::Folded { functions, first })
        });
    let shared = found.shared.iter().map(|(&offset, &store)| {
        let functions = found.folded.get(&offset).copied().unwrap_or(0);
        let first = found.shared_first.contains(&offset);
        (
            offset,
            FlagHint::SharedCopy {
                store,
                functions,
                first,
            },
        )
    });
    let recast = found
        .recast
        .iter()
        .map(|&offset| (offset, FlagHint::Recast));
    let saves_flag = found.saves_flag.map(|offset| (offset, FlagHint::SavesFlag));
    let unplaced = found.unplaced.map(|offset| {
        let copies = found.unplaced_copies;
        (offset, FlagHint::Unplaced { copies })
    });
    let dead_index = found.dead_index.map(|offset| (offset, FlagHint::DeadIndex));
    let eno_read = found
        .eno_read()
        .iter()
        .map(|&offset| (offset, FlagHint::EnoRead));
    let folded_elements = found
        .folded_elements
        .iter()
        .map(|(&offset, &element)| (offset, FlagHint::FoldedElement(element)));
    let held = found.held.iter().map(|(&store, copies)| {
        let functions = u8::try_from(copies.len()).unwrap_or(u8::MAX);
        let copy = copies.first().copied().unwrap_or(store);
        (store, FlagHint::HeldConversions { functions, copy })
    });
    let absolute = found
        .absolute
        .iter()
        .map(|&offset| (offset, FlagHint::AbsoluteWord));
    let logic = found
        .logic
        .iter()
        .map(|&offset| (offset, FlagHint::LogicCopy));
    let conversion_calls = found
        .conversion_calls
        .iter()
        .map(|&offset| (offset, FlagHint::ConversionCall));
    real_to_int
        .chain(narrowed)
        .chain(worded)
        .chain(day_time)
        .chain(folded)
        .chain(shared)
        .chain(recast)
        .chain(saves_flag)
        .chain(unplaced)
        .chain(dead_index)
        .chain(eno_read)
        .chain(
            found
                .eno_leftover()
                .iter()
                .map(|&offset| (offset, FlagHint::EnoLeftover)),
        )
        .chain(folded_elements)
        .chain(held)
        .chain(absolute)
        .chain(logic)
        .chain(conversion_calls)
        .chain(
            found
                .codeless
                .iter()
                .map(|(&offset, &copy)| (offset, FlagHint::Codeless(copy))),
        )
}

/// The stores of unoptimized code that a conversion without code stages
/// again ([`FlagHint::Recast`]): each conversion's value goes to the
/// statement's cell, and one converting it loads it back and stores it
/// there again, `L LW [AR1,P#8.0]; T LW 26; L LW 26; T LW 26; L #ia; L
/// LW 26; +I` for `ia + WORD_TO_INT(INT_TO_WORD(av[ki]))`, a store more
/// for `WORD_TO_INT(INT_TO_WORD(WORD_TO_INT(aw[ki])))` and for
/// `WORD_TO_INT(INT_TO_WORD(av[ki] + 1))`, whose sum is staged first
/// (oracle lift662 FC14171, FC14177, FC14183, FC14185). With the OK
/// flag its copies tell them (`Checks::restaged`), where a narrowing with
/// code is staged the same way (lift632 FC1245).
/// INT_TO_BYTE stages its argument the same way before its mask, `+I; T
/// LW 28; L LW 28; T LW 28; L LW 28; AW W#16#FF` for
/// `BYTE_TO_WORD(INT_TO_BYTE(inin4 + DB11860.gint))` (oracle lift509
/// FC11888), so a restage the mask takes is its own.
fn restaged(instructions: &[Instr]) -> impl Iterator<Item = (usize, FlagHint)> + '_ {
    (0..instructions.len().saturating_sub(2)).filter_map(|at| {
        let [store, load, again] = &instructions[at..at + 3] else {
            return None;
        };
        let cell = store.operand();
        let masked = match instructions.get(at + 3..at + 5) {
            Some([reload, mask]) => {
                is(reload, mn!("L"))
                    && reload.operand() == cell
                    && is(mask, mn!("AW"))
                    && constant(mask).is_some()
            }
            _ => false,
        };
        let staged = is(store, mn!("T"))
            && is(load, mn!("L"))
            && is(again, mn!("T"))
            && local_offset(store).is_some()
            && load.operand() == cell
            && load.label.is_none();
        // A loaded value is staged only by a conversion it goes through
        // to another one, `L LW [AR1,P#8.0]; T LW 26; L LW 26; T #iy` for
        // `iy := WORD_TO_INT(INT_TO_WORD(av[ki]))`; one conversion stores
        // it at once, `L LW [AR1,P#8.0]; T #wy` (oracle lift662 FC14179,
        // FC14181). A store into a DB cell is the statement's own and not a
        // re-stage, so the stage before it is the value's last one:
        // `L #t; T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L LW 8; T DBW 12`
        // for `DB20000.gword := DINT_TO_WORD(TIME_TO_DINT(t))` stages the
        // DWORD once, its DINT_TO_WORD's. That arm took the word stage for
        // a conversion's and named DINT_TO_INT in front of it, one stage
        // more than the source has (fz1119n359 FC20202). The same statement
        // in oracle lift745f FC16807 keeps an `OPN DB 20000` between the
        // two, so `again` is no `T` there and the triple never formed.
        // Into a variable the same where the value was staged twice
        // before: DINT_TO_WORD stages its DINT again and narrows only at
        // the word store, `T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L LW 8;
        // T #rec.mword` for `rec.mword := DINT_TO_WORD(TIME_TO_DINT(t))`
        // (oracle lift745b FC16865, FC16866; the pairwise fuzzer, seed
        // 1471's FC20716, which recompiled with an INT_TO_WORD(DINT_TO_INT(
        // ..)) narrowing at the first word stage), where `tmpwo :=
        // INT_TO_WORD(DINT_TO_INT(TIME_TO_DINT(t)))` stages the DINT once,
        // `T LD 8; L LD 8; T LW 8; L LW 8; T #tmpwo` (lift745a FC16825).
        let restage = at > 3
            && matches!(&instructions[at - 4..at], [store, load, again, reload]
                if is(store, mn!("T"))
                    && is(again, mn!("T"))
                    && is(load, mn!("L"))
                    && is(reload, mn!("L"))
                    && local_offset(store).is_some()
                    && [load, again, reload].iter().all(|other| other.operand() == store.operand()));
        let loaded = !is_db_cell(again)
            && at > 0
            && !restage
            && is(&instructions[at - 1], mn!("L"))
            && instructions[at - 1].operand() != cell;
        (staged && !masked && (again.operand() == cell || loaded))
            .then_some((store.offset, FlagHint::Recast))
    })
}

/// The offset of a call's return value that unoptimized code copies onto
/// itself right after the call, `UC FC 27000 {P#L 18.0, P#L 52.0}; L LD 52;
/// T LD 52`: the staging of a conversion without code of the value, `ot :=
/// DINT_TO_TIME(od MOD od2) + DINT_TO_TIME(FC27000(a := od2))` (probe
/// kept1126b, FC28010-FC28013, and with the operands swapped
/// FC28018-FC28021). A function without code takes the return value there
/// that no type of the call names, and the staging, unlike a load into
/// another cell, is not read back as one (the pairwise fuzzer, seed
/// 1641's FC21278). A return value with no conversion is read at once,
/// `UC ..; L LD 52; L #d2; +D` (FC28082). A copy of the OK flag after the
/// staging names the conversion by the types around it, `UC FC 13327 ..;
/// L LW 4; T LW 4; A L 2.1; SAVE` for `WORD_TO_INT(FC13327(a := ti)) * 2`
/// (oracle lift570 FC13329), and is left to them: the stripped code holds
/// its hint at the store. Only the cell `returned` gives for the call, its
/// RET_VAL's, is the conversion's: a copy of an output's actual is the
/// statement `x := x`, `UC FC 20001 {.., P#L 18.0, P#L 2.0, P#L 0.0}; L
/// #tmpdi13; T #tmpdi13` (the pairwise fuzzer, seed 1271's FC20383).
pub(crate) fn restaged_return(
    instructions: &[Instr],
    hints: &FlagHints,
    returned: impl Fn(&Instr) -> Option<u32>,
) -> Option<usize> {
    instructions.windows(3).find_map(|window| {
        let [call, load, store] = window else {
            return None;
        };
        if hints.contains_key(&store.offset) {
            return None;
        }
        let cell = local_offset(load)?;
        let copied = is(load, mn!("L"))
            && is(store, mn!("T"))
            && load.operand() == store.operand()
            && load.label.is_none()
            && store.label.is_none()
            && returned(call) == Some(8 * u32::from(cell));
        copied.then_some(load.offset)
    })
}

/// The OK flag's bit, from the prologue `SET; SAVE; = L n.1`.
pub(crate) fn flag(instructions: &[Instr]) -> Option<&Operand> {
    match instructions {
        [set, save, assign, ..]
            if is(set, mn!("SET")) && is(save, mn!("SAVE")) && is(assign, mn!("=")) =>
        {
            assign.operand()
        }
        _ => None,
    }
}

/// The prologue, `SET; SAVE; = flag`.
pub(crate) const PROLOGUE: usize = 3;

fn is(instruction: &Instr, mnemonic: Mnemonic) -> bool {
    instruction.mnemonic() == Some(mnemonic)
}

/// Whether the constant loaded at `statement[at]` only scales an index
/// for AR1, `L L#1; -D; L L#16; *D; LAR1`; unoptimized code stages each
/// step in a cell, `-D; T LD 22; L LD 22; L L#16; *D; T LD 22; LAR1 LD
/// 22` (oracle lift653 FC1615, FC1623). A member of an element adds its
/// offset to the scaled index right before LAR1, `L L#1; -D; L L#32; *D;
/// L L#16; +D; LAR1` for `a[WORD_TO_INT(pw)].rc` (oracle lift610
/// FC13863); a `+D` elsewhere is the index's own sum.
fn addresses(statement: &[&Instr], at: usize) -> bool {
    let scales = statement
        .get(at + 1)
        .is_some_and(|next| is(next, mn!("-D")) || is(next, mn!("*D")));
    (scales || member_offset(statement, at + 1)) && reaches_lar1(statement, at + 1)
}

/// Whether the steps of an index from `statement[from]` on go into AR1,
/// or into the cell the statement loads AR1 from once the next index is
/// scaled ([`set_aside`]).
fn reaches_lar1(statement: &[&Instr], from: usize) -> bool {
    for (at, instruction) in statement.iter().enumerate().skip(from) {
        let index = is(instruction, mn!("-D"))
            || is(instruction, mn!("*D"))
            || is(instruction, mn!("L"))
                && matches!(constant(instruction), Some(Constant::Dint(_)))
            || staged(instruction)
            || member_offset(statement, at);
        if is(instruction, mn!("*D")) && set_aside(statement, at + 1) {
            return true;
        }
        if is(instruction, mn!("LAR1")) || !index {
            return is(instruction, mn!("LAR1"));
        }
    }
    false
}

/// Whether the scaled index in ACCU1 before `statement[from]` is set
/// aside in a local cell while the next operand loads, `TAK; T LD 10;
/// TAK`, and the statement loads AR1 from that cell: `*D; L #n; ITD; TAK;
/// T LD 10; TAK; ..; LAR1 LD 10` for the first of `DB13861.a[..].st <>
/// DB13862.a[n].st` (oracle lift611 FC13869; lift237 FC3946).
fn set_aside(statement: &[&Instr], from: usize) -> bool {
    let rest = &statement[from..];
    let Some(tak) = rest
        .iter()
        .position(|instruction| is(instruction, mn!("TAK")) || is(instruction, mn!("LAR1")))
    else {
        return false;
    };
    let cell = match rest.get(tak..tak + 3) {
        Some([first, store, second])
            if is(first, mn!("TAK")) && is(store, mn!("T")) && is(second, mn!("TAK")) =>
        {
            local_offset(store)
        }
        _ => None,
    };
    cell.is_some_and(|cell| {
        rest[tak + 3..].iter().any(|instruction| {
            is(instruction, mn!("LAR1")) && local_offset(instruction) == Some(cell)
        })
    })
}

/// Whether `statement[plus]` is the `+D` of a member's offset: a DINT
/// constant added to the scaled index right before LAR1.
fn member_offset(statement: &[&Instr], plus: usize) -> bool {
    let (Some(before), Some(added)) = (plus.checked_sub(1), statement.get(plus)) else {
        return false;
    };
    let lar1_next = statement[plus + 1..]
        .iter()
        .find(|instruction| !staged(instruction))
        .is_some_and(|instruction| is(instruction, mn!("LAR1")));
    is(added, mn!("+D"))
        && matches!(constant(statement[before]), Some(Constant::Dint(_)))
        && statement[..before]
            .iter()
            .rev()
            .find(|instruction| !staged(instruction))
            .is_some_and(|instruction| is(instruction, mn!("*D")))
        && lar1_next
}

/// A step of unoptimized code staged in a local cell, `T LD 22; L LD 22`.
fn staged(instruction: &Instr) -> bool {
    (is(instruction, mn!("T")) || is(instruction, mn!("L"))) && local_offset(instruction).is_some()
}

/// Whether a conversion of a constant gives this one, as lowering
/// unfolds a folded one: an INT, a DINT or a WORD in INT's range, a
/// whole REAL.
fn convertible(constant: &Constant) -> bool {
    match *constant {
        Constant::Int(_) => true,
        Constant::Dint(value) => i16::try_from(value).is_ok(),
        Constant::Word(value) => i16::try_from(value).is_ok(),
        Constant::Real(bits) => {
            let value = f32::from_bits(bits);
            value.fract() == 0.0 && value.abs() < 16_777_216.0
        }
        _ => false,
    }
}

fn constant(instruction: &Instr) -> Option<&Constant> {
    match &instruction.kind {
        InstrKind::Op {
            operand: Some(Operand::Const(constant)),
            ..
        } => Some(constant),
        _ => None,
    }
}

fn jumps_to(jump: &Instr, target: &Instr) -> bool {
    jump.jump_target() == Some(target.offset as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{Area, Width};

    fn op(offset: usize, mnemonic: Mnemonic, operand: Option<Operand>) -> Instr {
        Instr {
            offset,
            bytes: vec![0, 0],
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        }
    }

    fn local(width: Width, offset: u16) -> Option<Operand> {
        Some(Operand::Local { width, offset })
    }

    /// A call's return value copied onto itself is a staged conversion;
    /// one copied into another cell, or another cell the call passes, is
    /// not (probe kept1126b FC28010, FC28090; seed 1271's FC20383).
    #[test]
    fn a_return_value_copied_onto_itself_is_staged() {
        use sclbench_mc7::{BlockKind, ParamArea, ParamDescriptor};
        let call = |offset| Instr {
            offset,
            bytes: vec![0xfb, 0x70],
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fc,
                    number: 27000,
                },
                parameters: Some(
                    [18, 52]
                        .map(|byte| ParamDescriptor::Pointer {
                            area: ParamArea::V,
                            bit_address: 8 * byte,
                        })
                        .to_vec(),
                ),
            },
        };
        let cases: [(u16, u16, Option<usize>); 4] = [
            (52, 52, Some(4)),
            (52, 48, None),
            (48, 48, None),
            (18, 18, None),
        ];
        for (loaded, stored, expected) in cases {
            let code = [
                call(0),
                op(4, mn!("L"), local(Width::Dword, loaded)),
                op(6, mn!("T"), local(Width::Dword, stored)),
            ];
            let none = FlagHints::new();
            let returned = |_: &Instr| Some(8 * 52);
            let found = restaged_return(&code, &none, returned);
            assert_eq!(found, expected, "{loaded} {stored}");
            // The flag's copy after the store names the conversion.
            let named = FlagHints::from([(6, FlagHint::Recast)]);
            assert_eq!(restaged_return(&code, &named, returned), None);
        }
    }

    /// A stage the statement stores to a DB cell right after is no
    /// conversion of its own: `T LD 8; L LD 8; T LD 8; L LD 8; T LW 8; L
    /// LW 8; T DB20000.DBW 12` stages its value once (oracle lift745f
    /// FC16807), where the same statement with the DB already open — no
    /// `OPN` before the store — was read as a chain one conversion longer
    /// (fz1119n359 FC20202). A store into a cell of the block's own stays
    /// a re-stage the `loaded` arm tells (oracle lift662 FC14179).
    #[test]
    fn a_stage_stored_to_a_db_cell_right_after_is_no_re_stage() {
        let staged = vec![
            op(
                0x00,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: sclbench_mc7::BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(0x04, mn!("L"), local(Width::Word, 4)),
            op(0x08, mn!("T"), local(Width::Word, 8)),
            op(0x0c, mn!("L"), local(Width::Word, 8)),
            op(
                0x10,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 12,
                }),
            ),
        ];
        // `L LW 8` before the store loads another cell, so this is the
        // plain `loaded` arm over a DB cell.
        let hints: Vec<_> = restaged(&staged).collect();
        assert!(hints.is_empty(), "{hints:?}");

        // Into the block's own cell the same shape is a re-stage.
        let staged = vec![
            op(0x00, mn!("L"), local(Width::Word, 4)),
            op(0x04, mn!("T"), local(Width::Word, 8)),
            op(0x08, mn!("L"), local(Width::Word, 8)),
            op(0x0c, mn!("T"), local(Width::Word, 8)),
        ];
        assert_eq!(
            restaged(&staged).collect::<Vec<_>>(),
            vec![(0x04, FlagHint::Recast)]
        );
    }

    /// A DINT staged twice before its word stage is DINT_TO_WORD's, which
    /// narrows at the word store, `rec.mword := DINT_TO_WORD(TIME_TO_DINT(
    /// t))` (oracle lift745b FC16865; the pairwise fuzzer, seed 1471's
    /// FC20716); staged once, the word stage is DINT_TO_INT's, `tmpwo :=
    /// INT_TO_WORD(DINT_TO_INT(TIME_TO_DINT(t)))` (lift745a FC16825). The
    /// hints by the instructions' index; the last store is the variable.
    #[test]
    fn a_dint_staged_twice_narrows_at_the_word_store() {
        use Width::{Dword, Word};
        type Code<'a> = &'a [(Mnemonic, Width, u16)];
        let rows: &[(&str, Code, &[usize])] = &[
            (
                "lift745a FC16825",
                &[
                    (mn!("L"), Dword, 0),
                    (mn!("T"), Dword, 8),
                    (mn!("L"), Dword, 8),
                    (mn!("T"), Word, 8),
                    (mn!("L"), Word, 8),
                    (mn!("T"), Word, 20),
                ],
                &[1, 3],
            ),
            (
                "lift745b FC16865",
                &[
                    (mn!("L"), Dword, 0),
                    (mn!("T"), Dword, 8),
                    (mn!("L"), Dword, 8),
                    (mn!("T"), Dword, 8),
                    (mn!("L"), Dword, 8),
                    (mn!("T"), Word, 8),
                    (mn!("L"), Word, 8),
                    (mn!("T"), Word, 20),
                ],
                &[1],
            ),
        ];
        for (run, code, want) in rows {
            let staged: Vec<_> = code
                .iter()
                .enumerate()
                .map(|(at, &(mnemonic, width, offset))| op(at, mnemonic, local(width, offset)))
                .collect();
            let got: Vec<_> = restaged(&staged).map(|(at, _)| at).collect();
            assert_eq!(got, *want, "{run}");
        }
    }

    /// The constants of an element's address are no operands: its lower
    /// bound, its size and a member's offset added last, `L L#1; -D; L
    /// L#32; *D; L L#16; +D; LAR1` for `a[WORD_TO_INT(pw)].rc` (oracle
    /// lift610 FC13863); a `+D` the index itself adds is its sum.
    #[test]
    fn an_element_member_offset_addresses() {
        let dint = |value| Some(Operand::Const(Constant::Dint(value)));
        let (sub, mul, add) = (mn!("-D"), mn!("*D"), mn!("+D"));
        type Code<'a> = &'a [(Mnemonic, Option<Operand>)];
        let cases: &[(Code, &[bool])] = &[
            (
                &[
                    (mn!("L"), dint(1)),
                    (sub, None),
                    (mn!("L"), dint(32)),
                    (mul, None),
                    (mn!("L"), dint(16)),
                    (add, None),
                    (mn!("LAR1"), None),
                ],
                &[true, false, true, false, true, false, false],
            ),
            // `a[d + DINT#16]` with a lower bound 0: the sum comes first.
            (
                &[
                    (mn!("L"), dint(16)),
                    (add, None),
                    (mn!("L"), dint(8)),
                    (mul, None),
                    (mn!("LAR1"), None),
                ],
                &[false, false, true, false, false],
            ),
        ];
        for (at, (code, expected)) in cases.iter().enumerate() {
            let code: Vec<Instr> = code
                .iter()
                .enumerate()
                .map(|(index, (mnemonic, operand))| op(index * 4, *mnemonic, operand.clone()))
                .collect();
            let statement: Vec<&Instr> = code.iter().collect();
            let found: Vec<bool> = (0..statement.len())
                .map(|index| addresses(&statement, index))
                .collect();
            assert_eq!(found, *expected, "case {at}");
        }
    }
}
