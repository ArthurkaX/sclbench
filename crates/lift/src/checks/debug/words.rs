//! The mnemonics the word logic, the comparisons and the bits are built from.
//!
//! Part of [`super`], which weighs every sign this finds.

use super::super::{constant, is};
use sclbench_mc7::{Instr, Mnemonic, mn};

pub(super) fn is_comparison(instruction: &Instr) -> bool {
    COMPARISONS
        .iter()
        .any(|&mnemonic| is(instruction, mnemonic))
}

/// The comparisons, which leave the accumulators as they are.
pub(super) const COMPARISONS: [Mnemonic; 18] = [
    mn!("==I"),
    mn!("<>I"),
    mn!(">I"),
    mn!("<I"),
    mn!(">=I"),
    mn!("<=I"),
    mn!("==D"),
    mn!("<>D"),
    mn!(">D"),
    mn!("<D"),
    mn!(">=D"),
    mn!("<=D"),
    mn!("==R"),
    mn!("<>R"),
    mn!(">R"),
    mn!("<R"),
    mn!(">=R"),
    mn!("<=R"),
];

/// Whether a bit instruction writes into the cell `store` wrote, as a BOOL
/// array AT a TEMP does: `w := 0; bits[0] := a; r := w` is `T #w; A #a; =
/// L 0.0; ..; L #w` with the option or without (oracle lift119 FC3350).
/// Whether the cells `a` and `b` address share a bit.
/// Bit logic and the instructions that set the RLO directly: no ACCU, they
/// leave both accumulators as they were.
pub(super) const BIT_LOGIC: [Mnemonic; 13] = [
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
];

/// Whether the code the checks were stripped of between each two of
/// `window` (`all` is the code before) leaves the accumulators as they
/// were, logic on the RLO and the flag's copies: a conversion's range
/// check pushes ACCU1 into ACCU2, so the variable stored before it is
/// loaded again without the option, `T #tmpin13; L #tmpdires; PUSH; AD
/// DW#16#FFFF8000; ..; TAK; ..; T #outwo5; SAVE; L #tmpin13` for `outwo5 :=
/// INT_TO_WORD(DINT_TO_INT(tmpdires))` before `UNTIL tmpin13 > 22` (found
/// by the pairwise fuzzer).
pub(super) fn accus_kept(all: &[Instr], window: &[Instr]) -> bool {
    // Between the window's first and last instruction: one of it on each side.
    let inside = |offset: usize| {
        window.iter().any(|kept| kept.offset < offset)
            && window.iter().any(|kept| kept.offset > offset)
    };
    all.iter()
        .filter(|instruction| inside(instruction.offset))
        .filter(|instruction| !window.iter().any(|kept| kept.offset == instruction.offset))
        .all(|instruction| BIT_LOGIC.iter().any(|&logic| is(instruction, logic)))
}

/// A comparison of a value with **itself** that the option computed through
/// ACCU2: `L #kv; PUSH; <I` for `kb := kv < kv` (oracle lift800 FB19117,
/// lift802 FB19083 `<D`, FB19127 `<R`, all three `:='y'`; none of the 4291
/// sources without the option has the `PUSH` before a comparison, and the
/// seven twin pairs of `pr1123g` FC23371-FC23384 say the same for every
/// comparison: `<` `<=` `>` `>=` `<R` `=` `<>`, each `:='y'` block with the
/// `PUSH` and its `:='n'` twin without it).
///
/// The `PUSH` is what makes the operands one value — it copies ACCU1 into
/// ACCU2, so the comparison reads the same bits twice — and the option is
/// what emits it: the same source without the option loads the operand again,
/// `L #kx; L #kx; <R` (lift802 FB19128, the twin of FB19127). A repeated load
/// is no sign on its own, the two settings' bytes being equal there (lift802
/// FC19103 `:='y'` and FC19104 `:='n'`, one source, `L #kv; L #kv; <D`).
///
/// `=` and `<>` are already found through the lifted body's own operation
/// ([`crate::ast::self_operation`]), which is the other reading of this sign:
/// without the option their self-comparison folds away entirely, `L #kxs; BTI;
/// T #kv; = #kb` (pr1123g FC23382), so the body alone tells the two settings
/// apart for them. For `<` `<=` `>` `>=` it does not — the `:='n'` compiler
/// keeps `L #kv; <I`, the same body as the option's — which is why the four
/// ordered comparisons are found in the code and not in the AST.
pub(super) fn pushed_self(instructions: &[Instr]) -> Option<usize> {
    instructions.windows(3).position(|window| {
        is(&window[0], mn!("L"))
            && is(&window[1], mn!("PUSH"))
            && is_comparison(&window[2])
            && constant(&window[0]).is_none()
    })
}
/// The left operand of a comparison taken back from ACCU2 for the next
/// statement's store, past the `=` that stores the comparison's result: `L W#16#8000; L DBW 12; ==I; = #ob; TAK; T #sw` for `ob :=
/// W#16#8000 = DB20000.gword; sw := W#16#8000` with the option, `==I; =
/// #ob; L W#16#8000; T #sw` without (the pairwise fuzzer, seed 1641's
/// FB20437 against FB21263; in 18 fuzz runs 35 blocks have it, all with
/// the option, none of the 18 thousand without, each with that one `=`).
/// A FOR's variable step takes its value back right after the comparison
/// that tells its sign, `L 0; >=D; TAK; T LD 18; JC ..; NEGD`, and an
/// index's bounds check after ANDing it into the OK flag, `>=D; A L 0.1; =
/// L 0.1; TAK; T LD 6; TAK`, both without the option too (oracle lift113
/// FC3242, lift144 FC3569).
pub(super) fn taken_back(instructions: &[Instr]) -> Option<usize> {
    (0..instructions.len()).find(|&at| {
        let [compare, rest @ ..] = &instructions[at..] else {
            return false;
        };
        let [assign, swap, store, ..] = rest else {
            return false;
        };
        is_comparison(compare)
            && is(assign, mn!("="))
            && is(swap, mn!("TAK"))
            && is(store, mn!("T"))
            && rest[..3]
                .iter()
                .all(|instruction| instruction.label.is_none())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;
    use sclbench_mc7::{Area, Constant, Operand, Width};

    /// The oracle pair lift802 FB19127 `:='y'` / FB19128 `:='n'`:
    /// `L #kx; PUSH; <R` for `IF kx < kx THEN` against `L #kx; L #kx; <R`.
    #[test]
    fn a_value_pushed_against_itself_is_a_debug_sign() {
        let cell = |offset: u16| {
            Some(Operand::Cell {
                area: Area::L,
                width: Width::Word,
                offset,
            })
        };
        let kept = vec![
            op(0, mn!("L"), cell(10)),
            op(2, mn!("PUSH"), None),
            op(4, mn!("<I"), None),
        ];
        assert_eq!(pushed_self(&kept), Some(0));
        // Without the option the operand is loaded again, and that is no
        // sign: lift802 FC19103 `:='y'` and FC19104 `:='n'` are one source
        // compiled to the same bytes, `L #kv; L #kv; <D`.
        let reloaded = vec![
            op(0, mn!("L"), cell(10)),
            op(2, mn!("L"), cell(10)),
            op(4, mn!("<I"), None),
        ];
        assert_eq!(pushed_self(&reloaded), None);
        // A literal has no store whose value the option could hold.
        let literal = vec![
            op(0, mn!("L"), Some(Operand::Const(Constant::Int(7)))),
            op(2, mn!("PUSH"), None),
            op(4, mn!("<I"), None),
        ];
        assert_eq!(pushed_self(&literal), None);
        // The `PUSH` before a comparison that is not one is a CASE's own
        // (`T #statin10; PUSH; ==I`, lift468 FB10757, `:='n'`): no load.
        let case = vec![
            op(0, mn!("T"), cell(10)),
            op(2, mn!("PUSH"), None),
            op(4, mn!("==I"), None),
        ];
        assert_eq!(pushed_self(&case), None);
    }

    /// `==I; = #ob; TAK; T #sw` for `ob := W#16#8000 = DB20000.gword; sw :=
    /// W#16#8000` (seed 1641's FB20437, with the option), where the code
    /// without it loads the literal again (FB21263).
    #[test]
    fn a_comparison_operand_taken_back_for_a_store_is_a_debug_sign() {
        let bit = Some(Operand::Bit {
            area: Area::L,
            byte: 10,
            bit: 0,
        });
        let taken = vec![
            op(0, mn!("==I"), None),
            op(2, mn!("="), bit.clone()),
            op(4, mn!("TAK"), None),
            op(6, mn!("T"), Some(local(12))),
        ];
        assert_eq!(taken_back(&taken), Some(0));
        // A FOR's variable step, `>=D; TAK; T LD 18; JC` (lift113 FC3242),
        // and an index's bounds check, `>=D; A L 0.1; = L 0.1; TAK; T LD 6`
        // (lift144 FC3569), take it back without the option too.
        let step = vec![
            op(0, mn!(">=D"), None),
            op(2, mn!("TAK"), None),
            op(4, mn!("T"), Some(local(18))),
        ];
        assert_eq!(taken_back(&step), None);
        let bounds = vec![
            op(0, mn!(">=D"), None),
            op(2, mn!("A"), bit.clone()),
            op(4, mn!("="), bit),
            op(6, mn!("TAK"), None),
            op(8, mn!("T"), Some(local(6))),
        ];
        assert_eq!(taken_back(&bounds), None);
    }
}
