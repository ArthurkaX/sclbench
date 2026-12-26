//! A variable loaded again past its store, which the optimized code leaves out.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::{constant, is};
use super::taken::{converts_accu1, overlaps, writes_into};
use super::words::{COMPARISONS, accus_kept, is_comparison};
use sclbench_mc7::{Instr, Operand, ParameterRef, mn};
use std::collections::BTreeSet;

/// Whether a store of a variable `stored` takes for held in ACCU1, or a
/// load of one `loaded` does, is loaded again after nothing but bit
/// logic, comparisons and conditional jumps, a load's reload stored as it
/// is ([`DebugSign::KeptReload`]); no jump lands between, which would
/// bring another ACCU1.
pub(crate) fn kept_reload(
    instructions: &[Instr],
    all: &[Instr],
    stored: impl Fn(&Operand) -> bool + Copy,
    loaded: impl Fn(&Operand) -> bool + Copy,
) -> bool {
    let targets: BTreeSet<i64> = instructions.iter().filter_map(Instr::jump_target).collect();
    instructions.iter().enumerate().any(|(at, store)| {
        let Some(rest) = held_reload(instructions, at, store, stored, loaded) else {
            return false;
        };
        reload_stored_as_it_is(instructions, all, &targets, at, store, rest)
            || reload_past_a_statement(instructions, all, &targets, at, store, rest)
            || reload_past_the_conversions(instructions, all, &targets, at, store, rest)
            || reload_past_a_self_store(instructions, all, &targets, at, store, rest)
            || reload_before_an_operation(&targets, store, rest)
    })
}

/// What a variable the caller holds in ACCU1 leaves in the code: the
/// instructions before its reload, past only bit logic, conditional jumps
/// and comparisons.
fn keeps(instruction: &Instr) -> bool {
    [
        mn!("A"),
        mn!("AN"),
        mn!("O"),
        mn!("ON"),
        mn!("X"),
        mn!("XN"),
        mn!("="),
        mn!("S"),
        mn!("R"),
        mn!("CLR"),
        mn!("SET"),
        mn!("NOT"),
        mn!("SAVE"),
        mn!("JC"),
        mn!("JCN"),
        // A global DB's bit written between, `T #cnt; OPN DB 14379; A
        // DBX 0.1; = DBX 0.0; L #cnt` with the option, `= DBX 0.0; T
        // #oia` without (oracle lift672 FC14380-FB14387; the pairwise
        // fuzzer, seed 69's FB20042).
        mn!("OPN"),
    ]
    .into_iter()
    .chain(COMPARISONS)
    .any(|mnemonic| is(instruction, mnemonic))
}

/// The instructions after the store or load at `at`, where what it holds
/// can still be read again ([`kept_reload`]); `None` where the caller takes
/// no variable the instruction names.
fn held_reload<'i>(
    instructions: &'i [Instr],
    at: usize,
    store: &Instr,
    stored: impl Fn(&Operand) -> bool,
    loaded: impl Fn(&Operand) -> bool,
) -> Option<&'i [Instr]> {
    let holds = match store.operand() {
        Some(operand) if is(store, mn!("T")) => stored(operand),
        Some(operand) if is(store, mn!("L")) => loaded(operand),
        _ => false,
    };
    holds.then(|| &instructions[at + 1..])
}

/// A load whose reload stores it as it is, one statement apart:
/// `L #sa; T #sb; L #sa; L 7` for `sb := sa; r := sa MOD 7` with the
/// option, `L #sa; T #sb; L 7` without (oracle lift624b FC1161-FB1164).
/// A DB store's block may be opened between the load and the copy.
fn reload_stored_as_it_is(
    instructions: &[Instr],
    all: &[Instr],
    targets: &BTreeSet<i64>,
    at: usize,
    store: &Instr,
    rest: &[Instr],
) -> bool {
    let skipped = usize::from(rest.first().is_some_and(|open| is(open, mn!("OPN"))));
    let first = &rest[skipped..];
    if let [copy, load, ..] = first
            && is(store, mn!("L"))
            && is(copy, mn!("T"))
            && is(load, mn!("L"))
            && load.operand() == store.operand()
            && copy.operand() != store.operand()
            && !overlaps(copy, store)
            && !rest[..skipped + 2]
                .iter()
                .any(|instruction| targets.contains(&(instruction.offset as i64)))
            && accus_kept(all, &instructions[at..at + 3 + skipped])
            // The reload is the statement's first operand, and the other
            // one is loaded after it: the option loads the variable the
            // store made, `L #sa; T #sb; L #sb; L 7` for `sb := sa; r :=
            // sa MOD 7`, where the operation right after the reload is a
            // fold of two equal values, `L #x; T #y; L #x; <R` for `y :=
            // x; IF y < x` — the option compiles that `L #x; T #y; L #y;
            // TAK; <R`, the value loaded again as the operand the source
            // names (oracle fz1119n535 FB20105: the code without the
            // option, lifted as with it, compiled to the other bytes).
            // A comparison needs both its operands loaded whoever compiles
            // it, so the reload there is no sign. A unary replaces ACCU1
            // and needs no operand: `L #x; T #a; L #x; NEGD; T #x` for `a
            // := DINT_TO_WORD(x); x := -x` with the option, `L #x; T #a;
            // NEGD; T #x` without, the store leaving `x` in ACCU1 (oracle
            // fz1120s1191 FB20174, whose source declares the option: the
            // recompile is DIFF without it and equal with it).
            && first.get(2).is_some_and(|after| {
                is(after, mn!("L")) || is(after, mn!("T")) || converts_accu1(after)
            })
    {
        return true;
    }
    false
}

/// A store held in ACCU1 stays in ACCU2 past another variable's
/// load (its DB opened first or not) and store, and the code
/// without the option takes it back with TAK: `T #sa; L DB1.DBD 14;
/// T #w; L #sa` with the option, `T #w; TAK` without, a TEMP, a
/// static, an FB's output, the middle load a DB member or an input
/// (oracle lift626b FC1181-FB1184; the pairwise fuzzer found it in
/// an UNTIL condition).
/// Conversions of ACCU1 alone may come between, `T #t; L #x; ITD;
/// T #w; L #t` for `w := INT_TO_DINT(x); q := t > 8`, and so DTR,
/// NEGI, `ITD; DTR` (oracle lift637 FC1361-FB1376, `TAK` without).
/// The DB of the store may be opened after the load, `T #ti; L #kv;
/// OPN DB 20000; T DBW 12; L #ti` (the pairwise fuzzer, seed 206's
/// FC20312, in an UNTIL condition), and the load may have opened its
/// own DB first, `T #ti; OPN DB 20003; L DBW 2; OPN DI 20000; T DIW 2;
/// L #ti` (fz1119n279, the pairwise fuzzer's FC20335).
/// A load copied into another variable and loaded again after a
/// second statement's own load and store: `L #x; T #a; L #y; T #b; L
/// #x; T #c` with the option, `L #x; T #a; L #y; T #b; TAK; T #c`
/// without, the value of the first load taken back out of ACCU1
/// instead (oracle lift755 FB17871 and FB17873, whose source is
/// `tmpinres := DINT_TO_INT(tmpdires); outin7 := DINT_TO_INT(indi19);
/// tmpdw13 := DINT_TO_DWORD(tmpdires)`; FB17872 and FB17874 are that
/// source at debug=n, with the `TAK`). The first branch above reads
/// the same pair one statement apart; here the value crosses the
/// second statement's load into ACCU2 and its store of the other
/// variable, which is the same span widened by one statement.
///
/// What the span alone does not settle is whether the reload belongs
/// to a statement of its own, and the store target does: the three
/// stores write three different variables, as SCL's three statements
/// do. The window the corpus has beside these four, with the same
/// span, writes the reload back into the first store's own variable —
/// `L #ix; T #ti; L #dv; T #td; L #ix; T #ti` for `ti := ix + 0`
/// (lift555 FB13240 at debug=y, FB13241 at debug=n, and FC13236
/// against FC13237 at the option's two settings). ACCU1 holds `x`
/// after `T #x` with the option and without, so SCL writes no second
/// statement for it and the second `L #ix; T #ti` is the first
/// store's value written again. The other statements the corpus has
/// between a load and its reload of this span — `L #s; T #r15; L #s;
/// T #r16` for `r15 := s - 0; r16 := s * 1` in lift634b FB1287 —
/// put a load of the same variable in the second place, which the
/// tests below refuse.
fn reload_past_a_statement(
    instructions: &[Instr],
    all: &[Instr],
    targets: &BTreeSet<i64>,
    at: usize,
    store: &Instr,
    rest: &[Instr],
) -> bool {
    let written = |instruction: &Instr| instruction.operand().cloned();
    if let [first_copy, other_load, other_copy, reload, copy, ..] = rest
        && is(store, mn!("L"))
        && is(first_copy, mn!("T"))
        && is(other_load, mn!("L"))
        && constant(other_load).is_none()
        && is(other_copy, mn!("T"))
        && is(reload, mn!("L"))
        && is(copy, mn!("T"))
        && reload.operand() == store.operand()
        && let (Some(x), Some(a), Some(b), Some(c)) = (
            written(store),
            written(first_copy),
            written(other_copy),
            written(copy),
        )
        && a != b
        && c != a
        && c != b
        && x != a
        && x != b
        && x != c
        && other_load.operand() != Some(&a)
        && other_load.operand() != Some(&b)
        && !rest[..5]
            .iter()
            .any(|instruction| targets.contains(&(instruction.offset as i64)))
        && accus_kept(all, &instructions[at..at + 6])
    {
        return true;
    }
    false
}

/// A reload that crosses the conversions of ACCU1 between the statement's
/// own load and the store the value was taken back from, and the DB open
/// either side of them.
fn reload_past_the_conversions(
    instructions: &[Instr],
    all: &[Instr],
    targets: &BTreeSet<i64>,
    at: usize,
    store: &Instr,
    rest: &[Instr],
) -> bool {
    let opened = usize::from(rest.first().is_some_and(|open| is(open, mn!("OPN"))));
    let converted = rest.get(opened + 1..).map_or(0, |after| {
        after.iter().take_while(|i| converts_accu1(i)).count()
    });
    let reopened = usize::from(
        rest.get(opened + converted + 1)
            .is_some_and(|open| is(open, mn!("OPN"))),
    );
    let span = opened + converted + reopened;
    if let [load, ..] = &rest[opened..]
        && let [copy, reload, ..] = &rest[span + 1..]
        && is(store, mn!("T"))
        && is(load, mn!("L"))
        && is(copy, mn!("T"))
        && is(reload, mn!("L"))
        && reload.operand() == store.operand()
        && copy.operand() != store.operand()
        && !overlaps(copy, store)
        && !rest[..span + 3]
            .iter()
            .any(|instruction| targets.contains(&(instruction.offset as i64)))
        && accus_kept(all, &instructions[at..at + span + 4])
    {
        return true;
    }
    false
}

/// A reload of the store's variable past **another statement's own
/// load and store**, both statements' bit logic and conditional
/// jumps between them, and the reload opening the next statement:
///
/// ```text
/// T #tmpinres; A #tmpbo12; JCN A7e1; L #outdi9; T #outdi9;
/// A #rec.mbool; JCN A7e2; L #tmpinres; L 1; TAK; <=I    with the option
/// T #tmpinres; ...                    TAK; L 1; TAK; <=I   without
/// ```
///
/// for `tmpinres := DB20003.o; IF tmpbo12 THEN outdi9 := outdi9; IF
/// rec.mbool THEN CASE tmpinres OF 1..3:` (fz1119n263 FC20081; the
/// pair's other side is c17d, the same text compiled with the option
/// flipped). The value is not taken back out of ACCU2: with the
/// option it is **reloaded by name**, and without it the `TAK` two
/// instructions later is what supplies it. The intervening statement
/// is a self-store here, `outdi9 := outdi9`, which is why the second
/// statement leaves ACCU1 holding the first one's value.
///
/// The probe (`night/req/t6g-1`, pr1123k) holds the same shape for an
/// FC's output and a TEMP (FC23301, FC23302 — a call's result held
/// across `tb := ic` and two IFs) and shows what the intervening
/// statement's absence does: without it the reload is a `TAK` in both
/// modes (FC23303), so the second statement is what the sign reports
/// and not the jump. A `NOT` in the bit logic is no obstacle either
/// (FC23305, and FC23307 for the control with the comparison on two
/// loaded variables).
fn reload_past_a_self_store(
    instructions: &[Instr],
    all: &[Instr],
    targets: &BTreeSet<i64>,
    at: usize,
    store: &Instr,
    rest: &[Instr],
) -> bool {
    if is(store, mn!("T")) {
        let lead = rest
            .iter()
            .take_while(|instruction| keeps(instruction))
            .count();
        let other = rest.get(lead..lead + 2);
        if let Some([other_load, other_store]) = other
            && is(other_load, mn!("L"))
            && is(other_store, mn!("T"))
                // The statement is a **self-store**, `outdi9 := outdi9`: its
                // load and store name the one variable, a formal's two
                // sections (`L P#9.In; T P#9.Io`) for an FC's output. That
                // is what leaves ACCU1 holding the earlier store's value
                // (`T #x; ...; L #x` needs the `TAK` without the option).
                && same_variable(other_load, other_store)
                && !overlaps(other_load, store)
                && !overlaps(other_store, store)
        {
            let after = &rest[lead + 2..];
            let mid = after
                .iter()
                .take_while(|instruction| keeps(instruction))
                .count();
            let opened = usize::from(
                after[mid..]
                    .first()
                    .is_some_and(|open| is(open, mn!("OPN"))),
            );
            if let Some(reload) = after.get(mid + opened)
                && is(reload, mn!("L"))
                    && reload.operand() == store.operand()
                    && !after[..mid + opened]
                        .iter()
                        .any(|instruction| writes_into(instruction, store))
                    && !rest[..lead + 2 + mid + opened]
                        .iter()
                        .any(|instruction| targets.contains(&(instruction.offset as i64)))
                    // The reload is the statement's first operand and
                    // `TAK` takes it back for the operation: `L #tmpinres; L
                    // 1; TAK; <=I`. A comparison needs **both** its operands
                    // loaded whoever compiles it, so a reload the comparison
                    // follows directly is no sign: `L #tmpin11; L 6; >I` in
                    // the WHILE/REPEAT loop of fz1117s27 FC20036, which stops
                    // lifting at all once this branch fires, and its
                    // neighbours fz1119n135 FC20486 and fz1120s1311 FC20577.
                    && after.get(mid + opened + 1).is_some_and(|next| is(next, mn!("L")))
                    && after.get(mid + opened + 2).is_some_and(|swap| is(swap, mn!("TAK")))
                    // No jump may land on the reload: both paths would reach
                    // it, and then no accumulator brings the value along.
                    // `T #tmpin13; A #tmpbo17; JCN A7d0; L #outdw9; T
                    // #outdw9; A7d0: L #tmpin13; L 6; TAK; ==I` looks like
                    // the shape above and has the `TAK` with the option
                    // **off** as well (fz1119n135 FC20486).
                    && !targets.contains(&(reload.offset as i64))
                    && accus_kept(all, &instructions[at..at + lead + 4 + mid + opened])
            {
                return true;
            }
        }
    }
    false
}

/// A local loaded last for a comparison is loaded again for the
/// next operation only with the option, `L #a; L #sx; >I; = #q; L
/// #sx; L 1; TAK; ==I` for `q := a > sx; CASE sx OF 1: ..`, and so
/// before `+I` or a comparison with a variable; without it `L 1;
/// TAK; ==I` (oracle lift633c FC1291-FC1298, a TEMP, FB1301-FB1302,
/// a static). An FC's formal is loaded again either way (`loaded`).
/// Loaded twice in a row it is both operands, `L #d; L #d; >D` for
/// `d > d`, with the option or without (lift428 FB10083).
///
/// Nor is a reload an operand of the comparison that comes next: a
/// comparison loads both its operands whoever compiles it, so no
/// accumulator holds one for it. `v := x; IF x <> v` after the store
/// compiles `L #x; T #v; L #v; <>I` without the option and with it
/// when `x` is the comparison's right operand (fz1119n487 FB20030,
/// fz1119n887 FB20409, both `Scl_CreateDebugInfo:='n'` and both
/// taking the pragma from this sign before); the option's own
/// shape reaches the value with `TAK` instead, `L #inc2; TAK; ==I`
/// (lift741 FC16694 against FC16690).
///
/// `T v; L v; <load>; <comparison>` is no sign either — 137 blocks
/// without the option and 173 with it, no separation — but the
/// guard is deliberately only the one instruction after the reload:
/// widening it to the comparison past a load left every other
/// sentence unread and cost 49 blocks that declare the option their
/// pragma.
fn reload_before_an_operation(targets: &BTreeSet<i64>, store: &Instr, rest: &[Instr]) -> bool {
    let between = rest
        .iter()
        .take_while(|instruction| keeps(instruction))
        .count();
    let stored = || rest.get(between + 1).is_some_and(|next| is(next, mn!("T")));
    rest.get(between).is_some_and(|load| {
        is(load, mn!("L"))
            && load.operand() == store.operand()
            && !rest.get(between + 1).is_some_and(is_comparison)
            && (is(store, mn!("T")) || between > 0 || stored())
            && !rest[..between]
                .iter()
                .any(|instruction| writes_into(instruction, store))
            && !rest[..=between]
                .iter()
                .any(|instruction| targets.contains(&(instruction.offset as i64)))
    })
}

/// Whether two operands name the one variable, an FC formal's two sections
/// included: `L P#9.In` and `T P#9.Io` are `outdi9 := outdi9`.
fn same_variable(a: &Instr, b: &Instr) -> bool {
    match (a.operand(), b.operand()) {
        (Some(a), Some(b)) if a == b => true,
        (
            Some(Operand::Parameter(ParameterRef::FcSlot { slot: a, .. })),
            Some(Operand::Parameter(ParameterRef::FcSlot { slot: b, .. })),
        ) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::mn;
    use sclbench_mc7::{Area, Constant, Operand, Width};

    use sclbench_mc7::BlockKind;

    #[test]
    fn reload_past_db_load_and_db_store_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("T"), Some(local(10))),
            op(
                2,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number: 20003,
                }),
            ),
            op(
                4,
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 2,
                }),
            ),
            op(
                6,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Di,
                    number: 20000,
                }),
            ),
            op(
                8,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::Di,
                    width: Width::Word,
                    offset: 2,
                }),
            ),
            op(10, mn!("L"), Some(local(10))),
            op(12, mn!("BE"), None),
        ];
        assert!(kept_reload(
            &instructions,
            &instructions,
            |operand| matches!(operand, Operand::Cell { area: Area::L, .. }),
            |_| false,
        ));
    }

    /// fz1119n487 FB20030 and fz1119n887 FB20409, both declaring
    /// `Scl_CreateDebugInfo:='n'`: a reload that is the compared operand is
    /// no sign, since a comparison loads both its operands whoever compiles
    /// it. `v := x; IF x <> v` is `L #x; T #v; L #v; <>I` without the
    /// option; with it the value is reached by `TAK`, `L #inc2; TAK; ==I`
    /// (lift741 FC16694) — so the `TAK`, not a reload, is the option's side.
    /// The block before, `T #tmpwo13; L #tmpwo13; L 1; +I`, keeps its sign:
    /// an arithmetic operation reads ACCU1 and the reload is real there.
    #[test]
    fn a_reload_compared_as_its_own_operand_is_no_debug_sign() {
        let local = |offset| {
            Some(Operand::Cell {
                area: Area::L,
                width: Width::Word,
                offset,
            })
        };
        let stored = |operand: &Operand| matches!(operand, Operand::Cell { area: Area::L, .. });
        // `T #tmpwo13; L #tmpwo13; <>I` — the reload goes into ACCU2 as the
        // comparison's left operand.
        let compared = vec![
            op(0, mn!("T"), local(10)),
            op(2, mn!("L"), local(10)),
            op(4, mn!("<>I"), None),
            op(6, mn!("JCN"), None),
        ];
        assert!(!kept_reload(&compared, &compared, stored, |_| false));
        // The same reload into an addition keeps the sign.
        let added = vec![
            op(0, mn!("T"), local(10)),
            op(2, mn!("L"), local(10)),
            op(4, mn!("L"), Some(Operand::Const(Constant::Int(1)))),
            op(6, mn!("+I"), None),
        ];
        assert!(kept_reload(&added, &added, stored, |_| false));
    }

    /// The pairwise fuzzer, seed 815's FC20327: a REAL function leaves
    /// ACCU2 alone, so `T #ti; L #xr; SQRT; T #xr; L #ti; L 21; >I` shows
    /// the option, where the code without it has `TAK`.
    #[test]
    fn a_reload_past_a_real_function_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("T"), Some(local(10))),
            op(2, mn!("L"), Some(local(12))),
            op(4, mn!("SQRT"), None),
            op(6, mn!("T"), Some(local(12))),
            op(8, mn!("L"), Some(local(10))),
            op(10, mn!("L"), Some(Operand::Const(Constant::Int(21)))),
            op(12, mn!(">I"), None),
            op(14, mn!("BE"), None),
        ];
        assert!(kept_reload(
            &instructions,
            &instructions,
            |operand| matches!(operand, Operand::Cell { area: Area::L, .. }),
            |_| false,
        ));
    }

    /// Oracle lift755 FB17871: a load copied into another variable and
    /// loaded again after the next statement's own load and store, `L
    /// #tmpdires; T #tmpinres; L #indi19; T #outin7; L #tmpdires; T
    /// #tmpdw13` for `tmpinres := DINT_TO_INT(tmpdires); outin7 :=
    /// DINT_TO_INT(indi19); tmpdw13 := DINT_TO_DWORD(tmpdires)`; FB17872 is
    /// that source at debug=n and has `TAK` where the second load is.
    #[test]
    fn a_reload_two_statements_after_its_load_is_a_debug_sign() {
        let instructions = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("T"), Some(local(4))),
            op(4, mn!("L"), Some(local(8))),
            op(6, mn!("T"), Some(local(10))),
            op(8, mn!("L"), Some(local(0))),
            op(10, mn!("T"), Some(local(12))),
            op(12, mn!("SAVE"), None),
        ];
        assert!(kept_reload(
            &instructions,
            &instructions,
            |operand| matches!(operand, Operand::Cell { area: Area::L, .. }),
            |operand| matches!(operand, Operand::Cell { area: Area::L, .. }),
        ));
    }

    /// Oracle fz1120s1191 FB20174: `a := DINT_TO_WORD(x); x := -x` is `L
    /// #x; T #a; L #x; NEGD; T #x` with the option, `L #x; T #a; NEGD; T
    /// #x` without — the store leaves `x` in ACCU1, and a unary replacing
    /// ACCU1 needs no operand of its own, unlike the comparison the
    /// `first.get(2)` guard was written for.
    #[test]
    fn a_reload_before_a_unary_is_a_debug_sign() {
        let reloaded = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("T"), Some(local(4))),
            op(4, mn!("L"), Some(local(0))),
            op(6, mn!("NEGD"), None),
            op(8, mn!("T"), Some(local(0))),
            op(10, mn!("SAVE"), None),
        ];
        let kept = |operand: &Operand| matches!(operand, Operand::Cell { area: Area::L, .. });
        assert!(kept_reload(&reloaded, &reloaded, kept, kept));
        // Without the reload the unary reads what the store left in ACCU1.
        let taken = vec![
            op(0, mn!("L"), Some(local(0))),
            op(2, mn!("T"), Some(local(4))),
            op(4, mn!("NEGD"), None),
            op(6, mn!("T"), Some(local(0))),
            op(8, mn!("SAVE"), None),
        ];
        assert!(!kept_reload(&taken, &taken, kept, kept));
    }

    /// FC20081's span: the store's value crosses another statement's
    /// self-store and two conditional jumps, and is loaded again by name
    /// rather than taken back out of ACCU2 (fz1119n263; c17d is the same
    /// text at debug=n and loads nothing).
    #[test]
    fn a_reload_past_another_statements_self_store_is_a_debug_sign() {
        let bit = |byte: u16| {
            Some(Operand::Bit {
                area: Area::L,
                byte,
                bit: 0,
            })
        };
        let branch = |offset: usize, target: usize| jump(offset, mn!("JCN"), target);
        let reloaded = vec![
            op(0, mn!("T"), Some(local(14))),
            op(2, mn!("A"), bit(0)),
            branch(4, 20),
            op(6, mn!("L"), Some(local(16))),
            op(8, mn!("T"), Some(local(16))),
            op(10, mn!("A"), bit(20)),
            branch(12, 22),
            op(14, mn!("L"), Some(local(14))),
            op(16, mn!("L"), Some(local(18))),
            op(18, mn!("TAK"), None),
            op(20, mn!("<=I"), None),
        ];
        let kept = |operand: &Operand| matches!(operand, Operand::Cell { area: Area::L, .. });
        let loaded = |_: &Operand| false;
        assert!(kept_reload(&reloaded, &reloaded, kept, loaded));
        // The same span with the value taken back out of ACCU2 (c17d).
        let taken = vec![
            op(0, mn!("T"), Some(local(14))),
            op(2, mn!("A"), bit(0)),
            branch(4, 20),
            op(6, mn!("L"), Some(local(16))),
            op(8, mn!("T"), Some(local(16))),
            op(10, mn!("A"), bit(20)),
            branch(12, 22),
            op(14, mn!("TAK"), None),
            op(16, mn!("L"), Some(local(18))),
            op(18, mn!("TAK"), None),
            op(20, mn!("<=I"), None),
        ];
        assert!(!kept_reload(&taken, &taken, kept, loaded));
        // And the reload a jump lands on, which both paths reach: the `TAK`
        // is there with the option off too (fz1119n135 FC20486).
        let landed_on = vec![
            op(0, mn!("T"), Some(local(14))),
            op(2, mn!("A"), bit(0)),
            branch(4, 10),
            op(6, mn!("L"), Some(local(16))),
            op(8, mn!("T"), Some(local(16))),
            op(10, mn!("L"), Some(local(14))),
            op(12, mn!("L"), Some(local(18))),
            op(14, mn!("TAK"), None),
            op(16, mn!("<=I"), None),
        ];
        assert!(!kept_reload(&landed_on, &landed_on, kept, loaded));
    }
}
