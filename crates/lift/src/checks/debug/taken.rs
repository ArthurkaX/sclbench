//! A stored value taken back out of ACCU2 for the next operation.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::is;
use super::super::window::{Accu, accu_use, shift};
use super::swaps::direct_bits;
use super::words::{COMPARISONS, is_comparison};
use sclbench_mc7::{Area, Constant, DataType, Instr, Operand, mn};

/// An instruction that reads ACCU1 and replaces it, leaving ACCU2 as it
/// was — `window`'s `Accu::Unary`, not a list of its own. A mask with a
/// constant is one: `T #n; L #b; AD DW#16#FF; T #c; L #n` for `n := n + 2; c
/// := BYTE_TO_CHAR(b); UNTIL n > 14` with the option, `T #c; TAK` without
/// (the pairwise fuzzer, seed 63's FB20207 and its recompiled round
/// rc1118s). So is a shift or rotate of ACCU1, `T #tmpinres; L #indw17; SLD
/// 4; RLD 7; T #outdw11; L #tmpinres` for `outdw11 := ROL(IN := SHL(IN :=
/// indw17, N := 4), N := 7)` in an UNTIL (fz1119n567 FC20475, `TAK` without
/// the option), the real functions (`T #ti; L #xr; SQRT; T #xr; L #ti; L 21;`
/// and then `>I`; the pairwise fuzzer, seed 815's FC20327, recompiled as
/// rc1121a; the family matrix mx1118b FC22174, FC22176), and
/// the conversions ITD, DTR, NEGI, NEGD, NEGR, TRUNC, RND (`T #tv; L #xr;
/// TRUNC; T #td; L #tv`, oracle lift693b; seed 196's FB20543). The classifier
/// was a hand-kept list and is now read from the accumulator table, which the
/// whole corpus agrees with: no instruction in any oracle run tells the two
/// apart.
/// The commutative operations, whose operand order the compiler may choose:
/// `+ *` in every width, and the word logic's `AND`, `OR`, `XOR`.
pub(super) fn commutative(instruction: &Instr) -> bool {
    [
        mn!("+I"),
        mn!("*I"),
        mn!("+D"),
        mn!("*D"),
        mn!("+R"),
        mn!("*R"),
        mn!("AW"),
        mn!("AD"),
        mn!("OW"),
        mn!("OD"),
        mn!("XOW"),
        mn!("XOD"),
    ]
    .into_iter()
    .any(|mnemonic| is(instruction, mnemonic))
}

/// A held value the store left in ACCU1, a load moving it into ACCU2, and
/// `TAK` bringing it back for the operation next: the option carried the
/// value in the accumulators instead of loading it again, and the code
/// without the option loads it by name there. `then` picks the operation
/// class that reaches the value this way.
///
/// The anchor is the store, not the `TAK`: a computed subexpression also
/// sits in ACCU2 and is taken back by `TAK` with the option **and**
/// without, `L #ky; L #kz; +R; L #kx; TAK; ==R` for `IF kx = (ky + kz)`
/// (oracle lift802 FB18990 and its twin FB18989, whose bytes at the `TAK`
/// are the same).
pub(super) fn taken_from_a_store(
    instructions: &[Instr],
    stored: impl Fn(&Operand) -> bool + Copy,
    then: impl Fn(&Taken) -> bool + Copy,
) -> Option<usize> {
    (0..instructions.len()).find(|&at| match taken_at(instructions, at, stored) {
        Some(taken) => then(&Taken {
            computed: computed_by_conversion(&instructions[..at]),
            ..taken
        }),
        None => false,
    })
}

/// The store, load, swap and operation of a held value taken back out of
/// ACCU2, at the store at `at`; `None` where the instructions there are no
/// such site.
fn taken_at<'a>(
    instructions: &'a [Instr],
    at: usize,
    stored: impl Fn(&Operand) -> bool,
) -> Option<Taken<'a>> {
    let store = instructions.get(at).filter(|i| is(i, mn!("T")))?;
    if !store.operand().is_some_and(stored) {
        return None;
    }
    // The value the store keeps must come from a variable the option holds,
    // not from a cell the block reads on its own: `L DBW 2; T #tmpin14; L
    // #inwo3; TAK; ==I` is `IF inwo3 = INT_TO_WORD(tmpin14)` after `tmpin14
    // := DB20003.o`, and the same block compiled with the option keeps the
    // `TAK` (oracle fz1124s1511 FC20781 against its recompilation
    // fz1124s1511_r), so the `TAK` there is not the option's.
    if at > 0
        && is(&instructions[at - 1], mn!("L"))
        && instructions[at - 1].operand().is_some_and(is_db_read)
    {
        return None;
    }
    // A DB opened for the bit logic that reads a flag through it leaves the
    // accumulators alone too: `T #tmpinres; OPN DB 20000; A DBX 0.0; NOT; L
    // #kidx; TAK; = L 24.2; <=I` with the option, `L #tmpinres` instead of
    // the `TAK` without it (fz1121s1071 FB21048).
    let rest = &instructions[at + 1..];
    let rest = &rest[usize::from(rest.first().is_some_and(|open| is(open, mn!("OPN"))))..];
    // The load that moves the store's value into ACCU2, past the bit logic
    // that leaves the accumulators alone.
    let logic = rest
        .iter()
        .take_while(|instruction| keeps(instruction))
        .count();
    let load = rest.get(logic).filter(|load| is(load, mn!("L")))?;
    // Conversions of the loaded operand follow it, then the swap.
    let converted = rest[logic + 1..]
        .iter()
        .take_while(|instruction| converts_accu1(instruction))
        .count();
    let swap = rest.get(logic + 1 + converted)?;
    // The `TAK` may feed a bit store before the operation that reads it: `L
    // #kidx; TAK; = L 24.2; <=I` for the right operand of `(NOT DB.gbool) OR
    // (kidx <= tmpinres)` (fz1121s1071 FB21048, `L #tmpinres` without the
    // option). A bit store writes the RLO and leaves both accumulators, so
    // the `TAK` still stands for the comparison after it. `NOT` is no such
    // store: it inverts the RLO the comparison reads.
    let stored_rlo = rest[logic + 2 + converted..]
        .iter()
        .take_while(|instruction| {
            [mn!("="), mn!("S"), mn!("R")]
                .into_iter()
                .any(|mnemonic| is(instruction, mnemonic))
        })
        .count();
    let operation = rest.get(logic + 2 + converted + stored_rlo)?;
    // The operation must not be a conversion: `T #i; L #a; L 10; ITD; TAK;
    // ITD; TAK; MOD` takes the width-paired conversion's argument back, in
    // the code with the option and without it (oracle fz1119n695 FC20303,
    // `MOD` of a widened value).
    if !is(swap, mn!("TAK")) || converts_accu1(operation) {
        return None;
    }
    // The code the checks' stripping took out between the load and the `TAK`
    // is a conversion's copy of the OK flag, whose second operand the
    // `TAK` brings back without the option too: `T #tmpdires; L #tmpdi13;
    // CLR; A L 48.1; SAVE; TAK; SAVE; +D` for `DINT_TO_TIME(tmpdi13) +
    // DINT_TO_TIME(tmpdires)` (fz1126s1681 FC21300,
    // `Scl_CreateDebugInfo:='n'`, `Scl_SetOKFlag:='y'`).
    let contiguous = rest[logic..logic + 2 + converted]
        .windows(2)
        .all(|pair| pair[0].offset + pair[0].bytes.len() == pair[1].offset);
    if !contiguous {
        return None;
    }
    Some(Taken {
        after: &rest[logic + 3 + converted + stored_rlo..],
        stored: store,
        loaded: load,
        operation,
        converted: &rest[logic + 1..logic + 1 + converted],
        computed: false,
    })
}

/// The instructions between the store and the load that leave both
/// accumulators as they were: the bit logic, and `CLR`, `SET` and `NOT`,
/// which rewrite the RLO alone, so the store's value is still in ACCU1 past
/// them, `T #ta; CLR; A #ba; NOT; L #ib; TAK; = L 6.3; <=I` for `ta := ia +
/// ib; outbo := (NOT ba) OR (ib <= ta)` (probe pr1123k FC23305), the same
/// bytes with `Scl_SetOKFlag:='n'` (FC23312) and the reload by name at
/// `Scl_OptimizeObjectCode:='n'` (FC23310); without the `NOT` the `TAK` is
/// already read (FC23306). The probe's control, the same `NOT` with the
/// comparison on two loaded variables, has no `TAK` at all (FC23307).
fn keeps(instruction: &Instr) -> bool {
    [
        mn!("A"),
        mn!("AN"),
        mn!("O"),
        mn!("ON"),
        mn!("X"),
        mn!("XN"),
        mn!("CLR"),
        mn!("SET"),
        mn!("NOT"),
    ]
    .into_iter()
    .any(|mnemonic| is(instruction, mnemonic))
}

/// Whether `operand` names a DB cell or member, which a load from it reads on
/// its own.
fn is_db_read(operand: &Operand) -> bool {
    matches!(operand, Operand::Cell { area: Area::Db, .. })
}

/// One `T`/`L`/`TAK`/op site, as the sign's class predicate sees it.
pub(super) struct Taken<'a> {
    /// The instructions after the operation.
    pub(super) after: &'a [Instr],
    /// The store whose target the option held.
    pub(super) stored: &'a Instr,
    /// The load that moved it into ACCU2.
    pub(super) loaded: &'a Instr,
    /// The operation the `TAK` feeds.
    pub(super) operation: &'a Instr,
    /// What stood between the load and the `TAK`: conversions of the loaded
    /// operand, and a shift's own operand where the swap belongs to the
    /// shift.
    pub(super) converted: &'a [Instr],
    /// Whether a conversion computed the value the store keeps, out of an
    /// operation rather than out of one loaded variable.
    pub(super) computed: bool,
}

/// A commutative operation's other operand taken from ACCU2 by `TAK`:
/// `T #kv; L #kyc; BTI; TAK; +I` for `kv := WORD_BCD_TO_INT(kxs); kr := kv
/// + WORD_BCD_TO_INT(kyc)` (oracle lift802 FB18645), the code without the
/// option dropping the `TAK` (FB18646).
pub(crate) fn taken_for_commutative(
    instructions: &[Instr],
    stored: impl Fn(&Operand) -> bool + Copy,
    ty: impl Fn(&Operand) -> Option<DataType> + Copy,
) -> Option<usize> {
    taken_from_a_store(instructions, stored, |taken| {
        if !commutative(taken.operation) {
            return false;
        }
        // The word logic takes its operand from ACCU2 with the option only,
        // a conversion of the loaded operand in between or not: `T #kv;
        // L #kyc; DTB; TAK; AD` for `kr := kx AND DINT_TO_BCD_DWORD(kyc)`
        // (oracle lift802 FC18871 against FC18872, the same source without
        // the option, `L #kyc; DTB; AD`; the recompile round pr1122b's
        // FC23111 says the same, DIFF at the source's `:='y'` and equal at
        // `:='n'`), and the ITB twins lift800 FB18883, lift801 FB18879,
        // FB18917, FC18911, lift802 FB18891, FB18911, all six `:='y'` with
        // their six twins dropping it.
        let word = [
            mn!("AW"),
            mn!("AD"),
            mn!("OW"),
            mn!("OD"),
            mn!("XOW"),
            mn!("XOD"),
        ];
        if word.into_iter().any(|m| is(taken.operation, m)) {
            return word_logic_taken(taken, ty);
        }
        true
    })
}

/// The word logic's own rule, drawn from the 18 corpus sites that have a
/// `TAK` before an `AW`/`AD`/`OW`/`OD`/`XOW`/`XOD` (all `:='y'`; not one of
/// the 4291 sources without the option has it). What drops the `TAK` in the
/// code without the option is the operands' **provenance**, not a conversion
/// standing between the load and the swap — a conversion of the loaded
/// operand is the option's own work in ACCU1 (six of the 18 sites have one):
///
/// - the store's value may not be the result of a conversion: `*I; ITD;
///   T #tmpdires; L #indi2; TAK; AD` computes ACCU1 and the `TAK` stays
///   without the option (fz1119n695 FC20303);
/// - the two operands must be one width, since two widths mean a computed
///   operand reached ACCU2 (`T #kidx` INT then `L #indi2` DINT, fz1119n823
///   FC20140). The declared types may differ, a WORD store against an INT
///   load being the same 16 bits the logic sees (lift802 FB18867 against
///   FB18868, its `:='n'` twin).
///
/// Whether a store's value is the result of a conversion of a **computed**
/// value: `*I; ITD; T #tmpdires` turns an operation's result into the cell the
/// word logic then finds in ACCU1, and the `TAK` after the load stays without
/// the option (fz1119n695 FC20303). A conversion of one loaded variable is
/// the option's own staging and no such mark: `L #kxs; ITB; T #kv` is
/// `kv := INT_TO_BCD_WORD(kxs)` (oracle lift801 FC18911, FB18917, lift802
/// FB18911, all three `:='y'` with a twin that drops the `TAK`).
pub(super) fn computed_by_conversion(before: &[Instr]) -> bool {
    let conversions = before
        .iter()
        .rev()
        .take_while(|instruction| converts_accu1(instruction))
        .count();
    if conversions == 0 {
        return false;
    }
    before[..before.len() - conversions]
        .last()
        .and_then(|instruction| {
            instruction
                .mnemonic()
                .map(|mnemonic| accu_use(mnemonic, instruction.operand().is_some()))
        })
        == Some(Accu::Binary)
}

/// A **shift or rotate** is no conversion of the type: `T #tmpdires; L
/// #tmpdw16; RLD 7; TAK; XOD` takes the rotate's operand back, in the code
/// without the option (fz1119n791 FC20282), and no site with the option has
/// one between load and swap.
pub(super) fn word_logic_taken(taken: &Taken, ty: impl Fn(&Operand) -> Option<DataType>) -> bool {
    let typed = taken
        .converted
        .iter()
        .all(|instruction| !instruction.mnemonic().is_some_and(shift));
    typed && !taken.computed && same_type(taken, ty)
}

/// The stored and the loaded operand of one **width**: the compiler took a
/// value of one kind out of the accumulators, where two widths mean a computed
/// operand reached ACCU2 — `T #kidx` (INT) then `L #indi2` (DINT) is `OW`
/// without the option (fz1119n823 FC20140).
///
/// The declared type is not what separates them: a word logic takes the bits,
/// so a WORD store against an INT load is the same 16 bits it operates on and
/// keeps the `TAK` with the option, `T #kv; L #kys; TAK; AW` for `kv := kx; kr
/// := kv AND INT_TO_WORD(kys)` (oracle lift802 FB18867 against its twin
/// FB18868, the same source compiled without the option, `L #kys; AW`), and a
/// DWORD against a DINT the same 32 (lift801 FB18899, lift802 FC18881). The
/// exact-type test refused 12 such blocks of lift800-lift802.
pub(super) fn same_type(taken: &Taken, ty: impl Fn(&Operand) -> Option<DataType>) -> bool {
    let kind = |instruction: &Instr| instruction.operand().and_then(&ty);
    kind(taken.stored)
        .zip(kind(taken.loaded))
        .is_some_and(|(a, b)| bits(a) == bits(b))
}

/// The word logic's operand width, which is what its code sees: `AW`/`OW`/`XOW`
/// take 16 bits and `AD`/`OD`/`XOD` 32, and INT against WORD or DINT against
/// DWORD are the same bits to them.
pub(super) fn bits(ty: DataType) -> Option<u16> {
    match ty {
        DataType::Byte | DataType::Char => Some(8),
        DataType::Word | DataType::Int => Some(16),
        DataType::DWord | DataType::DInt | DataType::Real => Some(32),
        _ => None,
    }
}

/// A comparison's operand taken from ACCU2 by `TAK`: `T #kv; L #ky; TAK; ==R`
/// for `kv := kx; kb := ky = kv` (oracle lift801 FB18943), the code without
/// the option loading it again, `T #kv; L #ky; L #kv; ==R` (FB18944). The
/// probe's Q4 cell, 0 of 558 bodies without the option.
///
/// **What follows the comparison** is what tells it: the option keeps a
/// stored value for a statement's result, so the comparison is followed by
/// the store, the jump on its flag, `NOT` or the bit logic that combines it;
/// a CASE's label and a FOR bound test the same way and continue computing
/// instead — the table read `T LW 40` after the label's `==I` (fz1117a
/// FB20012), a `L 7` after a loop's `<=I` (fz1117n31 FC20050, lift732
/// FB16511), both in the code without the option too. That admits the
/// comparison of a **literal** with the held value, which the former
/// `constant(loaded) == 0` guard refused: `kv := kx; kb := 7 = kv` is
/// `T #kv; L 7; TAK; ==I; = #kb` with the option (oracle lift802 FC18939
/// against FC18940, FB19047, FB19075, FB19113, lift800 FC19031, FB18963,
/// lift801 FC18945, FC19013, FB19079), the corpus's 10 wanted blocks, and 0
/// blocks without it.
pub(crate) fn taken_for_a_comparison(
    instructions: &[Instr],
    stored: impl Fn(&Operand) -> bool + Copy,
    ty: impl Fn(&Operand) -> Option<DataType> + Copy,
) -> Option<usize> {
    taken_from_a_store(instructions, stored, |taken| {
        // A comparison that computes on is no statement's result: see the
        // doc comment.
        let used = taken.after.first().is_some_and(|next| {
            [
                mn!("="),
                mn!("S"),
                mn!("R"),
                mn!("JCN"),
                mn!("JC"),
                mn!("JCB"),
                mn!("NOT"),
                mn!("A"),
                mn!("AN"),
                mn!("O"),
                mn!("ON"),
                mn!("X"),
                mn!("XN"),
            ]
            .into_iter()
            .any(|m| is(next, m))
        });
        // The store's value must not be a conversion of a computed one:
        // `*I; ITD; T #tmpdires; L #outwo8; TAK; ==I` is `tmpdires :=
        // INT_TO_DINT(arrv[4] * DB20003.o); IF outwo8 = DINT_TO_WORD
        // (tmpdires)`, and the `TAK` stays without the option (oracle
        // fz1124s1551 FC21055, `Scl_CreateDebugInfo:='n'`), as the word
        // logic's own rule already says (fz1119n695 FC20303).
        used && !taken.computed
            && is_comparison(taken.operation)
            && !literal_converts(taken, ty)
            && !width_converts(taken, ty)
    })
}

/// Whether the comparison is of another width than the stored value: a
/// conversion without code between them keeps the stored value in ACCU1
/// without the option too, `L LD 36; T #statdi18; L #tmpdires; TAK; <>I`
/// for `DINT_TO_DATE(tmpdires) <> DINT_TO_DATE(statdi18)` (the pairwise
/// fuzzer, seed 1641's FB20468, `Scl_CreateDebugInfo:='n'`). A BYTE or
/// CHAR compares as a word, `L B#16#41; T #c; L #d; TAK; ==I` for `c :=
/// 'A'; b := d = c` with the option (oracle lift741 FC16694).
fn width_converts(taken: &Taken, ty: impl Fn(&Operand) -> Option<DataType>) -> bool {
    let compared = match COMPARISONS[..6].iter().any(|&m| is(taken.operation, m)) {
        true => 16,
        false => 32,
    };
    (taken.stored.operand().and_then(ty).and_then(bits))
        .is_some_and(|stored| stored.max(16) != compared)
}

/// Whether the comparison's literal is a bit string the stored number is
/// converted to: the conversion without code keeps the stored value in ACCU1
/// without the option too, `L LD 32; T #statdi14; L DW#16#1000; TAK; ==D; =
/// #tmpbo8` for `tmpbo8 := DW#16#00001000 = DINT_TO_DWORD(statdi14)` (the
/// pairwise fuzzer, seed 1636's FB21418, `Scl_CreateDebugInfo:='n'`). The
/// literals of the option's anchors are of the stored type, `L 7` after an
/// INT, `L 1.500000e+00` after a REAL (oracle lift800 FB18963, lift802
/// FB19047).
fn literal_converts(taken: &Taken, ty: impl Fn(&Operand) -> Option<DataType>) -> bool {
    let bit_string = matches!(
        taken.loaded.operand(),
        Some(Operand::Const(
            Constant::Byte(_) | Constant::Word(_) | Constant::Dword(_)
        ))
    );
    let number = taken
        .stored
        .operand()
        .and_then(ty)
        .is_some_and(|stored| matches!(stored, DataType::Int | DataType::DInt));
    bit_string && number
}

pub(super) fn converts_accu1(instruction: &Instr) -> bool {
    matches!(
        instruction
            .mnemonic()
            .map(|mnemonic| accu_use(mnemonic, instruction.operand().is_some())),
        Some(Accu::Unary)
    )
}

pub(super) fn overlaps(a: &Instr, b: &Instr) -> bool {
    let span = |instr: &Instr| instr.operand().and_then(direct_bits);
    span(a).zip(span(b)).is_some_and(|(a, b)| {
        a.place == b.place && a.bits.start < b.bits.end && b.bits.start < a.bits.end
    })
}

pub(super) fn writes_into(instruction: &Instr, store: &Instr) -> bool {
    let writes = [mn!("="), mn!("S"), mn!("R")]
        .into_iter()
        .any(|mnemonic| is(instruction, mnemonic));
    let span = |instr: &Instr| instr.operand().and_then(direct_bits);
    writes
        && span(instruction)
            .zip(span(store))
            .is_some_and(|(bit, cell)| {
                bit.place == cell.place && cell.bits.contains(&bit.bits.start)
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Area, BlockKind, Constant, DataType, Operand, Width};

    /// The naming probe (oracle lift802 FB18645/FB18646): a stored value the
    /// option carried in ACCU2 and took back with `TAK` for a commutative
    /// operation, `T #kv; L #kyc; BTI; TAK; +I` against `T #kv; L #kyc; BTI;
    /// +I`. The store's target must be a variable the compiler holds, which
    /// is the caller's predicate.
    /// `ta := ia + ib; outbo := (NOT ba) OR (ib <= ta)`: the store's value
    /// crosses a `CLR`, a bit read and a `NOT`, and the `TAK` feeds a bit
    /// store before the comparison (probe pr1123k FC23305, the same bytes
    /// with `Scl_SetOKFlag:='n'` in FC23312).
    #[test]
    fn a_comparison_taken_past_a_clear_and_a_not_is_a_debug_sign() {
        let bit = || {
            Some(Operand::Bit {
                area: Area::L,
                byte: 6,
                bit: 3,
            })
        };
        let held = |operand: &Operand| *operand == local(0);
        let kept = vec![
            op(0, mn!("T"), Some(local(0))),
            op(2, mn!("CLR"), None),
            op(4, mn!("A"), bit()),
            op(6, mn!("NOT"), None),
            op(8, mn!("L"), Some(local(2))),
            op(10, mn!("TAK"), None),
            op(12, mn!("="), bit()),
            op(14, mn!("<=I"), None),
            op(16, mn!("O"), bit()),
            op(18, mn!("="), bit()),
        ];
        assert_eq!(taken_for_a_comparison(&kept, held, |_| None), Some(0));
        // The comparison on two loaded variables has no `TAK` at all, the
        // `NOT` present or not (pr1123k FC23307).
        let two_loads = vec![
            op(0, mn!("T"), Some(local(0))),
            op(2, mn!("CLR"), None),
            op(4, mn!("A"), bit()),
            op(6, mn!("NOT"), None),
            op(8, mn!("L"), Some(local(2))),
            op(10, mn!("L"), Some(local(4))),
            op(12, mn!("<=I"), None),
            op(14, mn!("="), bit()),
        ];
        assert_eq!(taken_for_a_comparison(&two_loads, held, |_| None), None);
        // A DB opened for the bit read leaves the accumulators alone too
        // (fz1121s1071 FB21048's `T #v; OPN DB 20000; A DBX 0.0`).
        let opened = vec![
            op(0, mn!("T"), Some(local(0))),
            op(
                2,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(4, mn!("A"), bit()),
            op(6, mn!("L"), Some(local(2))),
            op(8, mn!("TAK"), None),
            op(10, mn!("="), bit()),
            op(12, mn!("<=I"), None),
            op(14, mn!("="), bit()),
        ];
        assert_eq!(taken_for_a_comparison(&opened, held, |_| None), Some(0));
    }

    #[test]
    fn a_stored_value_taken_for_a_commutative_operation_is_a_debug_sign() {
        let cell = |offset: u16| {
            Some(Operand::Cell {
                area: Area::L,
                width: Width::Word,
                offset,
            })
        };
        let held = |operand: &Operand| matches!(operand, Operand::Cell { area: Area::L, .. });
        let typed = |_: &Operand| Some(DataType::Word);
        let kept = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("BTI"), None),
            op(6, mn!("TAK"), None),
            op(8, mn!("+I"), None),
        ];
        assert_eq!(taken_for_commutative(&kept, held, typed), Some(0));
        // The code without the option drops the `TAK`.
        let folded = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("BTI"), None),
            op(6, mn!("+I"), None),
        ];
        assert_eq!(taken_for_commutative(&folded, held, typed), None);
        // A store to a variable the compiler does not hold (an FC's formal)
        // is no anchor.
        assert_eq!(taken_for_commutative(&kept, |_| false, typed), None);
        // A conversion of the loaded operand between the load and the
        // `TAK` is the option's own staging in ACCU1: `T #kv; L #kyc; DTB;
        // TAK; AD` for `kr := kx AND DINT_TO_BCD_DWORD(kyc)` (oracle lift802
        // FC18871 `:='y'` against FC18872 `:='n'`, `L #kyc; DTB; AD`).
        let bcd = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("DTB"), None),
            op(6, mn!("TAK"), None),
            op(8, mn!("AD"), None),
        ];
        assert_eq!(taken_for_commutative(&bcd, held, typed), Some(0));
        // A shift or rotate is no conversion of the type and the `TAK` after
        // it is the shift's: `L #tmpdw16; RLD 7; TAK; XOD` (fz1119n791
        // FC20282, `:='n'`, whose `TAK` stays in both modes).
        let rotated = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("RLD"), Some(Operand::Const(Constant::Int(7)))),
            op(6, mn!("TAK"), None),
            op(8, mn!("XOD"), None),
        ];
        assert_eq!(taken_for_commutative(&rotated, held, typed), None);
        // A word logic over two operands of one type and no conversion is
        // the option's, `T #tmpdires; L #indi2; TAK; AD` for
        // `DINT_TO_DWORD(indi2) AND DINT_TO_DWORD(tmpdires)` (fz1119n695
        // FC20303 has the `ITD` before the store over a computed value,
        // which is why the same bytes are no sign there).
        let addressed = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("TAK"), None),
            op(6, mn!("AD"), None),
        ];
        assert_eq!(taken_for_commutative(&addressed, held, typed), Some(0));
        // The store's own value computed by an operation and converted:
        // `*I; ITD; T #tmpdires; L #indi2; TAK; AD` (fz1119n695 FC20303,
        // `:='n'`).
        let computed = vec![
            op(0, mn!("*I"), None),
            op(2, mn!("ITD"), None),
            op(4, mn!("T"), cell(10)),
            op(6, mn!("L"), cell(12)),
            op(8, mn!("TAK"), None),
            op(10, mn!("AD"), None),
        ];
        assert_eq!(taken_for_commutative(&computed, held, typed), None);
        // The same conversion over one loaded variable is the option's
        // staging, `L #kxs; ITB; T #kv` for `kv := INT_TO_BCD_WORD(kxs)`
        // (oracle lift801 FC18911, `:='y'`).
        let staged = vec![
            op(0, mn!("L"), cell(16)),
            op(2, mn!("ITB"), None),
            op(4, mn!("T"), cell(10)),
            op(6, mn!("L"), cell(12)),
            op(8, mn!("TAK"), None),
            op(10, mn!("AW"), None),
        ];
        assert_eq!(taken_for_commutative(&staged, held, typed), Some(2));
        // Two operands of different **widths**: `T #kidx` (INT) then `L #indi2`
        // (DINT) is `OW` without the option (fz1119n823 FC20140).
        let mixed = |operand: &Operand| match operand {
            Operand::Cell { offset: 10, .. } => Some(DataType::Int),
            _ => Some(DataType::DInt),
        };
        assert_eq!(taken_for_commutative(&addressed, held, mixed), None);
        // Two operands of one width and two declared types are one kind of
        // bits to the word logic: a WORD store and an INT load is the option's
        // `T #kv; L #kys; TAK; AW` (oracle lift802 FB18867), INT against WORD
        // what the code without the option does not have.
        let word_against_int = |operand: &Operand| match operand {
            Operand::Cell { offset: 10, .. } => Some(DataType::Word),
            _ => Some(DataType::Int),
        };
        assert_eq!(
            taken_for_commutative(&addressed, held, word_against_int),
            Some(0)
        );
    }

    /// A comparison's operand taken from ACCU2 instead of loaded again:
    /// `T #kv; L #ky; TAK; ==R` for `kv := kx; kb := ky = kv` (oracle
    /// lift801 FB18943), `L #kv` in the code without the option (FB18944).
    #[test]
    fn a_comparison_operand_taken_from_the_store_is_a_debug_sign() {
        let cell = |offset: u16| {
            Some(Operand::Cell {
                area: Area::L,
                width: Width::Word,
                offset,
            })
        };
        let held = |operand: &Operand| matches!(operand, Operand::Cell { area: Area::L, .. });
        let kept = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("TAK"), None),
            op(6, mn!("==R"), None),
            op(8, mn!("="), cell(14)),
        ];
        assert_eq!(taken_for_a_comparison(&kept, held, |_| None), Some(0));
        // Without the option the operand is loaded again.
        let folded = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("L"), cell(10)),
            op(6, mn!("==R"), None),
        ];
        assert_eq!(taken_for_a_comparison(&folded, held, |_| None), None);
        // A CASE label is the same bytes and no sign: the table read
        // follows the comparison (fz1117a FB20012).
        let label = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), cell(12)),
            op(4, mn!("TAK"), None),
            op(6, mn!("==I"), None),
            op(
                8,
                mn!("T"),
                Some(Operand::Local {
                    width: Width::Word,
                    offset: 40,
                }),
            ),
        ];
        assert_eq!(taken_for_a_comparison(&label, held, |_| None), None);
        // A literal under a comparison keeps the sign where the comparison
        // is a statement's own: `kv := kx; kb := 7 = kv` is `T #kv; L 7;
        // TAK; ==I; = #kb` (oracle lift802 FC18939 against FC18940).
        let stored_literal = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), Some(Operand::Const(Constant::Int(7)))),
            op(4, mn!("TAK"), None),
            op(6, mn!("==I"), None),
            op(8, mn!("="), cell(14)),
        ];
        assert_eq!(
            taken_for_a_comparison(&stored_literal, held, |_| None),
            Some(0)
        );
        // A bit string literal against a stored DINT is the conversion's,
        // no sign: `T #statdi14; L DW#16#1000; TAK; ==D; = #tmpbo8` without
        // the option (seed 1636's FB21418).
        let dint = |operand: &Operand| (*operand == cell(10).unwrap()).then_some(DataType::DInt);
        let converted = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), Some(Operand::Const(Constant::Dword(0x1000)))),
            op(4, mn!("TAK"), None),
            op(6, mn!("==D"), None),
            op(8, mn!("="), cell(14)),
        ];
        assert_eq!(taken_for_a_comparison(&converted, held, dint), None);
        let stored_dint = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), Some(Operand::Const(Constant::Dint(4096)))),
            op(4, mn!("TAK"), None),
            op(6, mn!("==D"), None),
            op(8, mn!("="), cell(14)),
        ];
        assert_eq!(taken_for_a_comparison(&stored_dint, held, dint), Some(0));
        // A FOR bound's literal is no such statement: the comparison's
        // result jumps on its own and nothing stores it (fz1117n31
        // FC20050, lift732 FB16511, both without the option).
        let bound = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("L"), Some(Operand::Const(Constant::Int(5)))),
            op(4, mn!("TAK"), None),
            op(6, mn!("<=I"), None),
            op(8, mn!("L"), Some(Operand::Const(Constant::Int(7)))),
        ];
        assert_eq!(taken_for_a_comparison(&bound, held, |_| None), None);
        // A stored DINT under a word comparison is a conversion's without
        // code, no sign: `T #statdi18; L #tmpdires; TAK; <>I` without the
        // option (seed 1641's FB20468); a CHAR compares as a word and keeps
        // it, `T #c; L #d; TAK; ==I` with the option (lift741 FC16694).
        let word = |code: sclbench_mc7::Mnemonic| {
            vec![
                op(0, mn!("T"), cell(10)),
                op(2, mn!("L"), cell(12)),
                op(4, mn!("TAK"), None),
                op(6, code, None),
                op(8, mn!("="), cell(14)),
            ]
        };
        assert_eq!(taken_for_a_comparison(&word(mn!("<>I")), held, dint), None);
        let char = |operand: &Operand| (*operand == cell(10).unwrap()).then_some(DataType::Char);
        assert_eq!(
            taken_for_a_comparison(&word(mn!("==I")), held, char),
            Some(0)
        );
    }
}
