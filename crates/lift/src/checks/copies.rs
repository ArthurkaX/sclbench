use super::found::Copy;
use super::{FoldedElement, InstanceAddress, constant, is, jumps_to};
use sclbench_mc7::{
    Area, Constant, Instr, InstrKind, Mnemonic, Operand, ParamArea, ParamDescriptor, Width, mn,
};
use std::collections::BTreeSet;

/// Whether `instruction` reaches a cell of a global DB, `T DBW 2` after
/// `OPN DB 1` (the machine code names no DB in an operand: lib.rs).
pub(super) fn is_db_cell(instruction: &Instr) -> bool {
    matches!(
        instruction.operand(),
        Some(Operand::Cell { area: Area::Db, .. })
    )
}

/// Whether `instruction` loads a word of a DB opened by number.
/// `AW`, `OW`, `XOW`, `AD`, `OD`, `XOD` of the two accumulators.
pub(super) fn word_logic(instruction: &Instr) -> bool {
    instruction.operand().is_none()
        && [
            mn!("AW"),
            mn!("OW"),
            mn!("XOW"),
            mn!("AD"),
            mn!("OD"),
            mn!("XOD"),
        ]
        .into_iter()
        .any(|mnemonic| is(instruction, mnemonic))
}

pub(super) fn loads_db_word(instruction: &Instr) -> bool {
    is(instruction, mn!("L"))
        && matches!(
            instruction.operand(),
            Some(Operand::Cell {
                area: Area::Db,
                width: Width::Word,
                ..
            })
        )
}

/// The offset of a local cell an instruction reads or writes.
pub(super) fn local_offset(instruction: &Instr) -> Option<u16> {
    match instruction.operand()? {
        Operand::Local { offset, .. }
        | Operand::Cell {
            area: Area::L,
            offset,
            ..
        } => Some(*offset),
        _ => None,
    }
}

const ALL_COMPARISONS: [Mnemonic; 18] = [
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

/// Whether the value at `value`, which the copy at `save` follows, is an
/// index scaled to bits that only reaches AR1: the copy is then the folded
/// function of the element's value, `L L#16; *D; ..; CLR; A L 68.1; SAVE;
/// L 0; TAK; LAR1; TAK; T LW [AR1,P#0.0]` for `va[ix] :=
/// DINT_TO_INT(DINT#0)`, staged after the copy, `L 3; TAK; T LD 70; ..;
/// LAR1 LD 70` for `DINT_TO_INT(DINT#3) + ix`, or before it in
/// unoptimized code, `*D; ..; T LD 70; CLR; A L 68.1; SAVE; L 0; LAR1 LD
/// 70` (oracle lift548 FC13180, FC13183, FC13181). A store that is not
/// the cell LAR1 reads ends the statement first.
pub(super) fn scales_index(
    instructions: &[Instr],
    dropped: &[bool],
    value: usize,
    save: usize,
) -> bool {
    if !is(&instructions[value], mn!("*D")) {
        return false;
    }
    let kept = |range: std::ops::Range<usize>| {
        range
            .filter(|&index| !dropped[index])
            .map(|index| &instructions[index])
    };
    let staged_before = kept(value + 1..save)
        .find(|instruction| is(instruction, mn!("T")))
        .map(local_offset);
    let mut stores = Vec::new();
    let mut after = kept(save + 1..instructions.len()).peekable();
    while let Some(instruction) = after.next() {
        // Unoptimized code stages a value and loads it back, `MOD; T LW
        // 38; L LW 38; LAR1 LD 34; T LW [AR1,P#22.0]` for `arrv[kidx] :=
        // ABS(10) MOD n`: no end of the statement (the pairwise fuzzer,
        // seed 40's FB20010). A loop's head between them is the end, `L 1;
        // T #kidx; A7d5: L #kidx; L 4; <=I` (seed 28's FC20056).
        let landing = |next: &Instr| {
            instructions
                .iter()
                .any(|jump| jump.jump_target() == Some(next.offset as i64))
        };
        if is(instruction, mn!("T"))
            && after.peek().is_some_and(|next| {
                is(next, mn!("L")) && next.operand() == instruction.operand() && !landing(next)
            })
        {
            after.next();
            continue;
        }
        // A condition's jump or the block's end ends the statement before
        // a template's `LAR1` of the next, `*D; ..; T #n; CLR; A L 20.1;
        // SAVE; L #w; L #v; ==I; JCN A7d7; ..; BEU; A7d7: L 2; L #x; LAR1`
        // for `n := DINT_TO_INT(d * DINT#70000); IF w = v THEN RETURN;
        // END_IF; v := v AND SHL(IN := x, N := 2)` (the pairwise fuzzer,
        // seed 55's FB20042).
        if [mn!("JCN"), mn!("BEU"), mn!("BE")]
            .iter()
            .any(|&mnemonic| is(instruction, mnemonic))
        {
            return false;
        }
        // A comparison takes the product: it is no index, `*D; ..; CLR; A
        // L 36.1; SAVE; L LD 38; TAK; ==D; = #tmpbo10; ..; *D; LAR1` for
        // `DINT_TO_TOD(a) = DINT_TO_TOD(b * b); x := arr[k - 1]` (oracle
        // fz1126s1681 FC21473).
        if ALL_COMPARISONS
            .iter()
            .any(|&mnemonic| is(instruction, mnemonic))
        {
            return false;
        }
        if is(instruction, mn!("LAR1")) {
            let cell = local_offset(instruction);
            return match cell {
                None => instruction.operand().is_none() && stores.is_empty(),
                Some(_) => {
                    stores.iter().all(|&stored| stored == cell)
                        && (staged_before == Some(cell) || !stores.is_empty())
                }
            };
        }
        if is(instruction, mn!("T")) {
            stores.push(local_offset(instruction));
        }
    }
    false
}

/// Whether an indirect operand of `instructions` reads the local cell at
/// `offset`, `OPN DB [LW 22]`: the cell stages an address.
pub(super) fn read_indirectly(instructions: &[Instr], offset: u16) -> bool {
    instructions.iter().any(|instruction| match instruction.operand() {
        Some(Operand::MemoryIndirect { via, .. }) => matches!(
            **via,
            Operand::Local { offset: cell, .. } | Operand::Cell { area: Area::L, offset: cell, .. }
                if cell == offset
        ),
        _ => false,
    })
}

/// Whether the store at `store` stages an actual: a local cell the next
/// call passes by its address, `T LW 10; .. UC FC 13106 {P#L 10.0, ..}`,
/// with no store kept between them but the other actuals', each to
/// another cell the call passes. A TEMP the call is passed by its own
/// address is stored by statements before it, `T #b; ..; T DBW [AR1,
/// P#0.0]; ..; T #b; ..; UC` (found on a corpus block).
pub(super) fn stages_actual(instructions: &[Instr], dropped: &[bool], store: usize) -> bool {
    let Some(offset) = local_offset(&instructions[store]) else {
        return false;
    };
    let mut between = Vec::new();
    for (instruction, _) in instructions[store + 1..]
        .iter()
        .zip(&dropped[store + 1..])
        .filter(|(_, dropped)| !**dropped)
    {
        if let InstrKind::BlockCall { parameters, .. } = &instruction.kind {
            return passes(parameters, offset)
                && between.iter().all(|&other| {
                    local_offset(other)
                        .is_some_and(|cell| cell != offset && passes(parameters, cell))
                });
        }
        if is(instruction, mn!("T")) || is(instruction, mn!("=")) {
            between.push(instruction);
        }
    }
    false
}

/// Whether `at` gives a value a conversion without code may recast: a
/// variable, an integer sum, difference or product.
pub(super) fn recastable(at: &Instr) -> bool {
    const SUMS: [Mnemonic; 6] = [
        mn!("+I"),
        mn!("-I"),
        mn!("*I"),
        mn!("+D"),
        mn!("-D"),
        mn!("*D"),
    ];
    let variable = is(at, mn!("L")) && constant(at).is_none();
    variable || SUMS.iter().any(|&operation| is(at, operation))
}

/// Whether the copy ending at `save` after the store `store` is an inner
/// conversion's whose value unoptimized code stages in an undeclared cell
/// and loads back: `L LW 22; T LW 22; CLR; A L 20.1; SAVE; L LW 22; T #ti;
/// CLR; A L 20.1; SAVE` for `ti := WORD_TO_INT(INT_TO_WORD(ix + 1))`, `L
/// #ix; T LW 22; A L 20.1; SAVE; L LW 22; PUSH` for `tb :=
/// WORD_TO_BYTE(INT_TO_WORD(ix))` (oracle lift541 FC13139, FC13140).
pub(super) fn restages(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
) -> bool {
    let reload = (save + 1..instructions.len()).find(|&index| !dropped[index]);
    let at = &instructions[store];
    is(at, mn!("T"))
        && local_offset(at).is_some()
        && reload.is_some_and(|reload| {
            is(&instructions[reload], mn!("L")) && instructions[reload].operand() == at.operand()
        })
}

/// Whether the copy ending at `save` after the store `store` is the inner
/// conversion's of a left operand unoptimized code stages and holds in its
/// cell while the right one, an element at a variable index, computes its
/// address in other cells: `L #x; T LW 2; A L 0.1; SAVE; L LW 2; T LW 2; CLR;
/// A L 0.1; SAVE; L #k; ITD; T LD 4; ..; T LD 4; L LW 2; LAR1 LD 4; OPN DB
/// 39900; L DBW [AR1,P#0.0]; +I` for `WORD_TO_INT(INT_TO_WORD(x)) +
/// DB39900.arr[k]` (oracle lrt1205 FC39905). The cell is read once, after
/// the address's `T`, and written by nothing before.
pub(super) fn held_while_addressed(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
) -> bool {
    let at = &instructions[store];
    if !is(at, mn!("T")) || local_offset(at).is_none() {
        return false;
    }
    // the staged value is a variable, not a constant a later rule folds
    let origin = instructions[..store]
        .iter()
        .rev()
        .find(|load| is(load, mn!("L")) && load.operand() != at.operand());
    if origin.is_none_or(|load| constant(load).is_some()) {
        return false;
    }
    let kept = || (save + 1..instructions.len()).filter(|&index| !dropped[index]);
    let writes = |index: usize| {
        is(&instructions[index], mn!("T")) && instructions[index].operand() == at.operand()
    };
    let Some(reload) = kept().find(|&index| {
        is(&instructions[index], mn!("L")) && instructions[index].operand() == at.operand()
    }) else {
        return false;
    };
    // the right operand's code goes before the reload, whose operation or
    // address (`LAR1`) follows, or the right one's own staged cell
    // (`T LW 4; L LW 2; L LW 4; +I`, oracle lrt1205 FC40097)
    let follows = |next: &Instr| {
        [
            mn!("LAR1"),
            mn!("+I"),
            mn!("-I"),
            mn!("*I"),
            mn!("<I"),
            mn!("L"),
        ]
        .iter()
        .any(|&m| is(next, m))
    };
    // only loads, the index's integer arithmetic and its OK-flag copies lie
    // between: a call or a conversion there is another shape
    const BETWEEN: [Mnemonic; 15] = [
        mn!("L"),
        mn!("T"),
        mn!("ITD"),
        mn!("TAK"),
        mn!("OPN"),
        mn!("LAR1"),
        mn!("+D"),
        mn!("-D"),
        mn!("*D"),
        mn!("+I"),
        mn!("JO"),
        mn!("JU"),
        mn!("CLR"),
        mn!("="),
        mn!("A"),
    ];
    kept()
        .take_while(|&index| index < reload)
        .all(|index| !writes(index) && BETWEEN.iter().any(|&m| is(&instructions[index], m)))
        && kept()
            .find(|&index| index > reload)
            .is_some_and(|next| follows(&instructions[next]))
        && kept().next().is_some_and(|first| {
            let first = &instructions[first];
            (is(first, mn!("L")) && constant(first).is_none()) || is(first, mn!("OPN"))
        })
}

/// Whether the store at `store` writes an element whose address goes to
/// AR1 right before it, `L #kidx; TAK; LAR1; TAK; T LW [AR1,P#20.0]` for
/// `arrv[kidx] := kidx` (oracle lift483 FC11226), or from its staged cell
/// in unoptimized code, `L #ix; LAR1 LD 20; T LW [AR1,P#0.0]` (oracle
/// lift560 FC13273).
pub(super) fn stores_element(instructions: &[Instr], store: usize) -> bool {
    match &instructions[..store] {
        [.., ar1, swap] if is(swap, mn!("TAK")) => is(ar1, mn!("LAR1")),
        [.., ar1] => is(ar1, mn!("LAR1")),
        [] => false,
    }
}

/// Whether the instruction at `value` is an operation: not a load, and
/// not the negation that ends ABS, which copies the flag as its function
/// does, `TAK; JC I009; NEGI; ..; I009: T LW 30; CLR; A L 26.1; SAVE; L LW
/// 30; L 10; *I` for `ABS(kidx) * 10` (found on lift508 FB11846). A
/// negation of its own is one, `NEGD; ..; T LD 2; CLR; A L 0.1; SAVE; L LD
/// 2; L L#2; *D` for `-ind * INT_TO_DINT(2)` (oracle lift628 FC1206).
pub(super) fn operation(instructions: &[Instr], value: usize) -> bool {
    const NEGATIONS: [Mnemonic; 3] = [mn!("NEGI"), mn!("NEGD"), mn!("NEGR")];
    let at = &instructions[value];
    let ends_abs = NEGATIONS.iter().any(|&negation| is(at, negation))
        && value
            .checked_sub(1)
            .is_some_and(|before| is(&instructions[before], mn!("JC")));
    plain_value(at) && !is(at, mn!("L")) && !ends_abs
}

/// Whether `at` gives a value no function does, a load or an operation; a
/// word logic with a constant is a template's mask, SHL's `AD DW#16#FFFF`
/// (lift140 FC 3529), which owns the copy after it: unoptimized code
/// stages the result, `AD DW#16#FFFF; T LW 34; CLR; A L 28.1; SAVE; L 2;
/// L LW 34` for `SHL(IN := SHL(IN := w, N := 5), N := 2)` (oracle lift526
/// FC12996).
pub(super) fn plain_value(at: &Instr) -> bool {
    let plain = PLAIN_VALUES.iter().any(|&operation| is(at, operation));
    let masks = !is(at, mn!("L")) && at.operand().is_some();
    plain && !masks
}

/// Whether the copy ending at `save` after the store `store` is a folded
/// function's of the constant unoptimized code loads before the staged
/// operand it loads back: `+R; JO ..; T LD 22; CLR; A L 20.1; SAVE; L
/// 7.000000e+00; L LD 22; +R` for `INT_TO_REAL(3) + (r + r) +
/// INT_TO_REAL(4)` (oracle lift545 FC13167).
pub(super) fn stages_operand(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
) -> bool {
    let mut kept = (save + 1..instructions.len()).filter(|&index| !dropped[index]);
    let at = &instructions[store];
    let (Some(constant), Some(reload)) = (kept.next(), kept.next()) else {
        return false;
    };
    is(at, mn!("T"))
        && local_offset(at).is_some()
        && is(&instructions[constant], mn!("L"))
        && self::constant(&instructions[constant]).is_some()
        && is(&instructions[reload], mn!("L"))
        && instructions[reload].operand() == at.operand()
}

/// Whether the copy ending at `save` after the store `store` is the
/// conversion's of a right operand unoptimized code stages and loads back
/// after the left one it staged before: `-D; ..; T LD 40; L #rec.d; T LD
/// 48; CLR; A L 36.1; SAVE; L LD 40; L LD 48; -D` for `(t - T#2M) -
/// DINT_TO_TIME(rec.d)` (the pairwise fuzzer, seed 65's FB20226), the
/// left one a variable, `L #tva; T LD 2; A L 0.1; SAVE; L #dva; L LD 2;
/// *D` for `dva * TIME_TO_DINT(tva)` (oracle lift672 FC14402). A
/// constant loaded first is [`stages_operand`]'s.
pub(super) fn stages_right(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
) -> bool {
    let mut kept = (save + 1..instructions.len()).filter(|&index| !dropped[index]);
    let at = &instructions[store];
    let (Some(left), Some(reload)) = (kept.next(), kept.next()) else {
        return false;
    };
    is(at, mn!("T"))
        && local_offset(at).is_some()
        && is(&instructions[left], mn!("L"))
        && constant(&instructions[left]).is_none()
        && instructions[left].operand() != at.operand()
        && is(&instructions[reload], mn!("L"))
        && instructions[reload].operand() == at.operand()
}

/// Whether the copy ending at `save` after the store `store` is the
/// conversion's of the left one of two operands unoptimized code stages
/// one after the other, before it loads both back: `L #kda; T LD 24; A L
/// 22.1; SAVE; L #kdb; T LD 28; CLR; A L 22.1; SAVE; L LD 24; L LD 28; +D`
/// for `DINT_TO_TIME(kda) + DINT_TO_TIME(kdb)` (oracle lift697 FC15523,
/// FC15524, FC15531, FC15532). The right one's copy is [`stages_right`]'s.
pub(super) fn stages_first(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
    flag: &Operand,
) -> bool {
    // The next copy, kept until its turn, is no instruction of the operands,
    // nor is the DB a member's load opens, `OPN DB 39400; L DBD 0; T LD 6`
    // for `DINT_TO_TIME(a) + DINT_TO_TIME(DB39400.m)` (oracle lstg1204
    // FC39421).
    let copying = |at: &Instr| {
        is(at, mn!("CLR"))
            || is(at, mn!("SAVE"))
            || is(at, mn!("OPN"))
            || is(at, mn!("A")) && at.operand() == Some(flag)
    };
    let mut kept = (save + 1..instructions.len())
        .filter(|&index| !dropped[index] && !copying(&instructions[index]));
    let at = &instructions[store];
    let Some(load) = kept.next() else {
        return false;
    };
    // An element's value is read through AR1 after its index is staged, `L
    // #slot_in; ITD; T LD 6; ..; LAR1 LD 6; OPN DB 39400; L DBD [AR1,P#0.0];
    // T LD 6`: the right one is stored where that read ends (oracle lstg1204
    // FC39437).
    let mut kept = kept.peekable();
    let Some(second) = kept.next() else {
        return false;
    };
    let second = match () {
        _ if is(&instructions[second], mn!("T")) => second,
        _ => {
            let read = std::iter::once(second).chain(kept.by_ref()).find(|&at| {
                is(&instructions[at], mn!("L"))
                    && matches!(
                        instructions[at].operand(),
                        Some(Operand::RegisterIndirect { .. })
                    )
            });
            match read.and_then(|_| kept.next()) {
                Some(store) => store,
                None => return false,
            }
        }
    };
    let second = &instructions[second];
    let variable = |at: &Instr| is(at, mn!("L")) && constant(at).is_none();
    // The two reloads, in the order of the stores, close the staging.
    let reloads = kept
        .by_ref()
        .take(2)
        .map(|index| &instructions[index])
        .collect::<Vec<_>>();
    is(at, mn!("T"))
        && local_offset(at).is_some()
        && variable(&instructions[load])
        && instructions[load].operand() != at.operand()
        && is(second, mn!("T"))
        && local_offset(second).is_some()
        && second.operand() != at.operand()
        && matches!(
            reloads.as_slice(),
            [first, last]
                if is(first, mn!("L")) && first.operand() == at.operand()
                    && is(last, mn!("L")) && last.operand() == second.operand()
        )
}

/// Whether the copy ending at `save` after the store `store` is the
/// conversion's of the left operand of a DINT sum or difference that
/// unoptimized code stages and holds while the right operand is computed,
/// whatever its code (a quotient, a product, a call) or a comparison's: the
/// cell is read once, after the right operand's own staged cell was written, `L #kx; T
/// LD 56; A L 54.1; SAVE; L L#1; L #kx; /D; T LD 60; UC FC 20004 {..}; L LD
/// 66; T LD 60; A L 54.1; SAVE; L LD 56; L LD 60; +D` for
/// `DINT_TO_TIME(kx) + DINT_TO_TIME(FC20004(a := DINT#1 / kx))` (oracle fz1125s1601
/// FC21310, FC20295, FB21068), `T LD 36; L LD 36; T LD 36; CLR; A L 34.1;
/// SAVE; L #inti4; T LD 46; ..; L LD 36; L LD 46; <=D` (fz1126s1641
/// FB20901). A right operand that writes no cell of its own is
/// [`stages_operand`]'s.
pub(super) fn stages_across(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
) -> bool {
    let at = &instructions[store];
    let (true, Some(cell)) = (is(at, mn!("T")), local_offset(at)) else {
        return false;
    };
    let kept: Vec<usize> = (save + 1..instructions.len())
        .filter(|&index| !dropped[index])
        .collect();
    let writes = |index: usize, cell: u16| {
        is(&instructions[index], mn!("T")) && local_offset(&instructions[index]) == Some(cell)
    };
    let Some(reload) = kept.iter().position(|&index| {
        is(&instructions[index], mn!("L")) && local_offset(&instructions[index]) == Some(cell)
    }) else {
        return false;
    };
    let (between, after) = kept.split_at(reload);
    // `L cell; L cell2; +D`, the second cell the right operand's staging.
    let [_, other, operation, ..] = after else {
        return false;
    };
    let other_cell = local_offset(&instructions[*other]).filter(|&other| other != cell);
    let takes = [
        mn!("+D"),
        mn!("-D"),
        mn!("==D"),
        mn!("<>D"),
        mn!(">D"),
        mn!("<D"),
        mn!(">=D"),
        mn!("<=D"),
    ];
    !between.is_empty()
        && !between.iter().any(|&index| writes(index, cell))
        && is(&instructions[*other], mn!("L"))
        && other_cell.is_some_and(|other| between.iter().any(|&index| writes(index, other)))
        && takes.iter().any(|&op| is(&instructions[*operation], op))
}

/// Whether the copy ending at `save` after the store `store` is a folded
/// function's of the constant unoptimized code loads after the left
/// operand it stages and loads back: `/I; T LW 14; A L 12.1; SAVE; L LW 14;
/// L 1; -I` for `ti := (arrv[ix] / arrv[3]) - DINT_TO_INT(DINT#1)` and
/// `*I; ..; L LW 14; L 2; +I` for `.. + DINT_TO_INT(DINT#2)` (oracle
/// lift559 FC13263, FC13265, FC13269; the same without
/// Scl_CreateDebugInfo, FC13264). A conversion of the staged value loads
/// it back and stages it again before its copy, `/I; T LW 14; L LW 14; T
/// LW 14; A L 12.1; SAVE` (FC13266, FC13267). A variable loaded back where
/// a jump lands, a WHILE's head, is a statement of its own (lift480
/// FC11171).
pub(super) fn stages_left(
    instructions: &[Instr],
    dropped: &[bool],
    store: usize,
    save: usize,
) -> bool {
    let at = &instructions[store];
    let restaged = store.checked_sub(1).is_some_and(|before| {
        let before = &instructions[before];
        is(before, mn!("L")) && before.operand() == at.operand()
    });
    let mut kept = (save + 1..instructions.len()).filter(|&index| !dropped[index]);
    let (Some(reload), Some(constant)) = (kept.next(), kept.next()) else {
        return false;
    };
    is(at, mn!("T"))
        && local_offset(at).is_some()
        && !restaged
        && is(&instructions[reload], mn!("L"))
        && instructions[reload].operand() == at.operand()
        && !instructions
            .iter()
            .any(|jump| jumps_to(jump, &instructions[reload]))
        && is(&instructions[constant], mn!("L"))
        && self::constant(&instructions[constant]).is_some()
}

/// Whether a narrowing taken out between `value` and `copy` owns the copy:
/// `+D; ..; PUSH; AD DW#16#FFFF8000; ..; TAK; CLR; A L 0.1; SAVE; T #w`
/// for `INT_TO_WORD(DINT_TO_INT(a + 1))` (oracle lift530 FC13048), and
/// staged in unoptimized code, `L #d; PUSH; ..; TAK; T LW 26; CLR; A L
/// 24.1; SAVE; L LW 26` for `DINT_TO_INT(d)` (lift480 FC11197).
pub(super) fn narrowed_between(instructions: &[Instr], value: usize, copy: &Copy) -> bool {
    instructions[value + 1..copy.start]
        .iter()
        .any(|instruction| is(instruction, mn!("PUSH")))
}

/// Whether the copy `copy` right after the variable, sum or product at
/// `value` is an inner conversion's ([`FlagHint::Recast`](super::FlagHint::Recast)): the value's
/// store or a narrowing's check comes right after it, `L #ix; SAVE;
/// PUSH; AW W#16#FF00` for `WORD_TO_BYTE(INT_TO_WORD(ix))` (oracle
/// lift540 FC13129).
pub(super) fn recasts(
    instructions: &[Instr],
    value: usize,
    copy: &Copy,
    store: Option<usize>,
    flag: &Operand,
) -> bool {
    let recastable = recastable(&instructions[value]);
    let narrowed = narrowed_between(instructions, value, copy);
    // Before a store the copy is the inner conversion's only when the
    // outermost copies after that store; a single conversion may copy before
    // its store, `L #rec.mdint; CLR; A L 32.1; SAVE; T #rec.mdword` for
    // `DINT_TO_DWORD(rec.mdint)` (oracle lift489 FC11339, compiled with
    // Scl_CreateDebugInfo).
    let after = copy.save + 2;
    let copied_after_store = instructions.get(after).is_some_and(|i| is(i, mn!("SAVE")))
        || instructions.get(after).is_some_and(|i| is(i, mn!("CLR")))
            && instructions
                .get(after + 1)
                .is_some_and(|i| is(i, mn!("A")) && i.operand() == Some(flag));
    // A comparison of the recast value with the one before it: `T #w; SAVE;
    // L #i; SAVE; ==I` for `IF w = INT_TO_WORD(i)` (lift509 FC11867).
    const COMPARISONS: [Mnemonic; 12] = [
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
    ];
    let next = instructions.get(copy.save + 1);
    if masked_copy(instructions, value, copy, next, copied_after_store) {
        return true;
    }
    // A DINT operation's value an operation after it takes, whose copy is
    // the value's conversion (`operand_follows`).
    // ROUND's, TRUNC's or a widening's value copies once for itself first,
    // `RND; ..; CLR; A L 36.1; SAVE; SAVE; L #a` (oracle cdur1125a FB31157,
    // FC31206), `ITD; CLR; A L 38.1; SAVE; SAVE; L LD 40; TAK; -D` (FB31113).
    let operation = [mn!("+D"), mn!("-D"), mn!("*D"), mn!("/D"), mn!("MOD")]
        .iter()
        .any(|&op| is(&instructions[value], op));
    let function = [mn!("RND"), mn!("TRUNC"), mn!("ITD")]
        .iter()
        .any(|&op| is(&instructions[value], op));
    let second = copy.start > 0 && is(&instructions[copy.start - 1], mn!("SAVE"));
    if (operation || function && second)
        && store.is_none()
        && operand_follows(instructions, copy.save + 1, flag)
    {
        return true;
    }
    recastable
        && !narrowed
        && (loaded_operand(instructions, value, copy, store)
            || outer_before_element(instructions, copy)
            || product(instructions, value, copy, flag)
            || next.is_some_and(|next| {
                is(next, mn!("T")) && copied_after_store
                    || is(next, mn!("PUSH"))
                    // A negation's own copy comes after it, `NEGD; JO ..; T
                    // #o; CLR; A L 48.1; SAVE`, so one before it is the
                    // loaded value's conversion, `L #inti4; A L 48.1; SAVE;
                    // NEGD` for `-TIME_TO_DINT(inti4)` (fz1126s1681 FC21300
                    // against its recompile of `TIME_TO_DINT(-inti4)`).
                    || is(next, mn!("NEGI"))
                    || is(next, mn!("NEGD"))
                    || COMPARISONS.iter().any(|&operation| is(next, operation))
            }))
}

/// A store to an element takes all the copies before its address, the
/// outermost one's last, `L #ix; CLR; A L 18.1; SAVE; SAVE; TAK; LAR1;
/// TAK; T LW [AR1,P#0.0]` for `arrv[ix] := WORD_TO_INT(INT_TO_WORD(ix))`
/// (oracle lift561 FC13275).
/// With a constant index the store follows the copies, `+I; CLR; A L 6.1;
/// SAVE; SAVE; T #arr[2]` for `arr[2] := WORD_TO_INT(INT_TO_WORD(t + 1))`
/// (oracle lift633c FC1312, FC1313).
fn outer_before_element(instructions: &[Instr], copy: &Copy) -> bool {
    match instructions.get(copy.save + 1..copy.save + 6) {
        Some([outer, store, ..]) if is(outer, mn!("SAVE")) && is(store, mn!("T")) => true,
        Some([outer, swap, ar1, back, store]) => {
            is(outer, mn!("SAVE"))
                && [swap, ar1, back, store]
                    .iter()
                    .zip([mn!("TAK"), mn!("LAR1"), mn!("TAK"), mn!("T")])
                    .all(|(instruction, mnemonic)| is(instruction, mnemonic))
        }
        _ => false,
    }
}

/// A TIME operand of a DINT product, TIME_TO_DINT's, copies right after its
/// load, evaluated first or second: `L #tva; SAVE; L #dva; *D` for
/// `TIME_TO_DINT(tva) * dva` and `dva * TIME_TO_DINT(tva)`, `RND; ..; L
/// #tva; SAVE; *D` for `ROUND(rva) * TIME_TO_DINT(tva)`, where
/// `TIME_TO_DINT(tva * dva)` copies after its store (oracle lift672
/// FC14390-FC14394; the pairwise fuzzer, seed 67's FB20020).
/// A DINT operand of a sum or difference likewise, DINT_TO_TIME's, the other
/// one copied too or not, `L #kda; SAVE; L #kdb; SAVE; +D` for
/// `DINT_TO_TIME(kda) + DINT_TO_TIME(kdb)`, where `DINT_TO_TIME(kda + kdb)`
/// copies after `+D` (oracle lift697 FC15521-FC15530; the pairwise fuzzer,
/// seed 222's FC20309).
fn product(instructions: &[Instr], value: usize, copy: &Copy, flag: &Operand) -> bool {
    let multiplied = |at: usize| {
        instructions.get(at).is_some_and(|i| {
            [mn!("*D"), mn!("+D"), mn!("-D")]
                .iter()
                .any(|&op| is(i, op))
        })
    };
    let copied_at = |at: usize| match instructions.get(at..at + 3) {
        Some([save, ..]) if is(save, mn!("SAVE")) => Some(at + 1),
        Some([clear, and, save])
            if is(clear, mn!("CLR"))
                && is(and, mn!("A"))
                && and.operand() == Some(flag)
                && is(save, mn!("SAVE")) =>
        {
            Some(at + 3)
        }
        _ => None,
    };
    let right_loaded = instructions
        .get(copy.save + 1)
        .is_some_and(|i| is(i, mn!("L")));
    if held_across_call(instructions, value, copy) {
        return true;
    }
    is(&instructions[value], mn!("L"))
        && (multiplied(copy.save + 1)
            || right_loaded
                && (multiplied(copy.save + 2)
                    || copied_at(copy.save + 2).is_some_and(|op| {
                        instructions[op].mnemonic() != Some(mn!("*D")) && multiplied(op)
                    })))
}

/// A DINT operand of a sum or difference beside a call's value, each copied
/// after its own load: the left one, a function's, is evaluated first and
/// held across the call in a cell the right one's reload swaps back, `L #ka;
/// SAVE; L #kb; T LD 2; TAK; T LD 6; TAK; UC FC 25104 {P#L 2.0, P#L 10.0}; L
/// LD 10; A L 0.1; SAVE; L LD 6; TAK; -D` for `DINT_TO_TIME(ka) -
/// DINT_TO_TIME(FC25104(amount_in := kb))` (oracle lift808 FC25135), where
/// `DINT_TO_TIME(ka - FC25104(amount_in := kb))` calls first and loads
/// `ka` after (rc808 FC25135).
fn held_across_call(instructions: &[Instr], value: usize, copy: &Copy) -> bool {
    let variable = |at: &Instr| is(at, mn!("L")) && constant(at).is_none();
    if !variable(&instructions[value]) {
        return false;
    }
    let call = |at: usize| matches!(instructions[at].kind, InstrKind::BlockCall { .. });
    let call_before = value.checked_sub(1).is_some_and(call);
    // The right one: the call's value, then the left one swapped back.
    if call_before
        && held_cell(instructions, value - 1)
            .is_some_and(|cell| reloads_held(instructions, copy.save + 1, cell))
    {
        return true;
    }
    // An FB's call restores AR2 before its value, and a computed left one
    // is held from before the actuals' code: `-D; JO ..; CLR; A L 34.1;
    // SAVE; L #b; TAK; T LD 36; TAK; L #a; -D; ..; T LD 40; TAR2 LD 44; UC
    // FC 20004 {P#L 40.0, P#L 48.0}; LAR2 LD 44; L LD 48; A L 34.1; SAVE; L
    // LD 36; TAK; -D` for `DINT_TO_TIME(a - 1) - DINT_TO_TIME(FC20004(a :=
    // b - a))`, which without the copy compiles as `DINT_TO_TIME(a - 1 -
    // FC20004(..))` (oracle cdur1125a FB31028, FB31212, recompiled in
    // cdur1125c_r); an FC's actual staged and copied before the call, `T LD
    // 48; CLR; A L 42.1; SAVE; UC` (FC31050).
    let restored = value
        .checked_sub(2)
        .is_some_and(|before| call(before) && is(&instructions[before + 1], mn!("LAR2")));
    if restored || call_before {
        let Some(cell) = instructions.get(copy.save + 1).and_then(Instr::operand) else {
            return false;
        };
        let held = instructions[..value].windows(3).any(|window| {
            matches!(window, [swap, hold, back]
                if is(swap, mn!("TAK"))
                    && is(hold, mn!("T"))
                    && local_offset(hold).is_some()
                    && hold.operand() == Some(cell)
                    && is(back, mn!("TAK")))
        });
        return held && reloads_held(instructions, copy.save + 1, cell);
    }
    // The left one: only the call's actuals staged before the call.
    let Some(call) = (copy.save + 1..instructions.len())
        .find(|&at| matches!(instructions[at].kind, InstrKind::BlockCall { .. }))
    else {
        return false;
    };
    let staging = |at: &Instr| variable(at) || is(at, mn!("T")) && local_offset(at).is_some();
    let Some(cell) = held_cell(instructions, call) else {
        return false;
    };
    // The right one's value and its copy, `L LD 10; A L 0.1; SAVE`, or a
    // lone `SAVE` where RLO holds the flag.
    let reload = match instructions.get(call + 1..call + 4) {
        Some([result, save, ..]) if variable(result) && is(save, mn!("SAVE")) => call + 3,
        Some([result, and, save])
            if variable(result) && is(and, mn!("A")) && is(save, mn!("SAVE")) =>
        {
            call + 4
        }
        _ => return false,
    };
    call >= copy.save + 4
        && instructions[copy.save + 1..call - 3].iter().all(staging)
        && reloads_held(instructions, reload, cell)
}

/// Whether the code from `at` on is the right operand of a DINT sum or
/// difference whose left one, a value just computed and copied, ACCU1
/// holds: a variable loaded, copied or not, `+D; ..; CLR; A L 38.1; SAVE;
/// L #rec.mdint; SAVE; +D` for `DINT_TO_TIME(a + b) +
/// DINT_TO_TIME(rec.mdint)`, or the spill of the left one reloaded,
/// `*D; ..; CLR; A L 34.1; SAVE; L LD 36; +D` for its right operand
/// `DINT_TO_TIME(c * c)`; a composite one holds the left in a cell,
/// `-D; ..; CLR; A L 34.1; SAVE; L #c; TAK; T LD 36; TAK; ..; L LD 36;
/// +D`. A DINT operation's value copies nothing there: `a + b + rec.mdint`
/// is `+D; JO ..; L #rec.mdint; +D` (oracle cdur1125a FB31180, FB31178,
/// FB31193 and the same lifted without the conversions, recompiled in
/// cdur1125a_r). A widening or ROUND's value copies once for itself and
/// once more for the conversion, `RND; ..; CLR; A L 36.1; SAVE; SAVE; L
/// #a; TAK; T LD 38` (FB31157, `copied_again`).
pub(super) fn operand_follows(instructions: &[Instr], at: usize, flag: &Operand) -> bool {
    let copied = |at: usize| match instructions.get(at..at + 3) {
        Some([clear, and, save])
            if is(clear, mn!("CLR"))
                && is(and, mn!("A"))
                && and.operand() == Some(flag)
                && is(save, mn!("SAVE")) =>
        {
            at + 3
        }
        Some([save, ..]) if is(save, mn!("SAVE")) => at + 1,
        _ => at,
    };
    let consumed = |at: usize| {
        let at = copied(at);
        let at = at + usize::from(instructions.get(at).is_some_and(|i| is(i, mn!("TAK"))));
        // A comparison takes the value the same way, `*D; ..; CLR; A L 36.1;
        // SAVE; L LD 38; TAK; ==D` for `DINT_TO_TOD(a) = DINT_TO_TOD(b * b)`
        // (oracle fz1126s1681 FC21473).
        instructions.get(at).is_some_and(|i| {
            [
                mn!("+D"),
                mn!("-D"),
                mn!("==D"),
                mn!("<>D"),
                mn!(">D"),
                mn!("<D"),
                mn!(">=D"),
                mn!("<=D"),
            ]
            .iter()
            .any(|&op| is(i, op))
        })
    };
    // A DATE is a word: its operands' copies and spills are DINT_TO_DATE's
    // (`exec::arith`'s `date_sub`), `T LW 22; ..; L LW 22; TAK; -D`.
    let dint = |i: &Instr| {
        !matches!(i.operand(), Some(Operand::Cell { area: Area::L, .. }))
            || stored_width(i) == Some(4)
    };
    // A DINT constant's copy is its folded widening's, `ITD; SAVE; SAVE; L
    // L#5; +D` for `INT_TO_DINT(x) + INT_TO_DINT(5)` (oracle lift532
    // FC13061): the copy before it tells no conversion. One that starts the
    // right one's code with the left one held does, `RND; ..; SAVE; SAVE; L
    // L#5; TAK; T LD 42; TAK; L #b; -D` for `DINT_TO_TIME(ROUND(r)) -
    // DINT_TO_TIME(FC20004(a := DINT#5 - b))` (cdur1125a FB31036, FB31187).
    let dint_constant = |i: &Instr| {
        matches!(
            i.operand(),
            Some(Operand::Const(Constant::Dint(_) | Constant::Int(_)))
        )
    };
    // A global DB's cell after its DB opened, `OPN DB 1; L DBD 4` (FC31206).
    let at = at + usize::from(instructions.get(at).is_some_and(|i| is(i, mn!("OPN"))));
    if !instructions
        .get(at)
        .is_some_and(|i| is(i, mn!("L")) && dint(i))
    {
        return false;
    }
    if consumed(at + 1) {
        return !dint_constant(&instructions[at]);
    }
    // The right one's first loads, widened or after its DB opened, then the
    // left one held: `L #kidx; ITD; TAK; T LD 40; TAK`, `L #b; OPN DB 1;
    // TAK; T LD 38; TAK` (FB31113, FB31190).
    let mut swap = at + 1;
    while instructions
        .get(swap)
        .is_some_and(|i| is(i, mn!("ITD")) || is(i, mn!("OPN")))
    {
        swap += 1;
    }
    let cell = match instructions.get(swap..swap + 3) {
        Some([there, hold, back])
            if is(there, mn!("TAK"))
                && is(hold, mn!("T"))
                && is(back, mn!("TAK"))
                && local_offset(hold).is_some()
                && dint(hold) =>
        {
            hold.operand()
        }
        _ => return false,
    };
    (swap + 3..instructions.len()).any(|reload| {
        is(&instructions[reload], mn!("L"))
            && instructions[reload].operand() == cell
            && consumed(reload + 1)
    })
}

/// The local cell `TAK; T LD 6; TAK` right before the call at `call` holds
/// ACCU2 in across it.
fn held_cell(instructions: &[Instr], call: usize) -> Option<&Operand> {
    match instructions.get(call.checked_sub(3)?..call)? {
        [swap, hold, back]
            if is(swap, mn!("TAK")) && is(hold, mn!("T")) && is(back, mn!("TAK")) =>
        {
            local_offset(hold).and(hold.operand())
        }
        _ => None,
    }
}

/// Whether the held `cell` is swapped back at `at` as the left operand of a
/// DINT sum or difference, `L LD 6; TAK; -D`.
fn reloads_held(instructions: &[Instr], at: usize, cell: &Operand) -> bool {
    match instructions.get(at..at + 3) {
        Some([reload, swap, operation]) => {
            is(reload, mn!("L"))
                && reload.operand() == Some(cell)
                && is(swap, mn!("TAK"))
                && [mn!("+D"), mn!("-D")].iter().any(|&op| is(operation, op))
        }
        _ => false,
    }
}

/// A byte's mask copies before its store as the inner BYTE_TO_CHAR, whose
/// outer conversion copies after: `AD DW#16#FF; SAVE; T #ina; SAVE` for
/// `CHAR_TO_INT(BYTE_TO_CHAR(bxa))`, where the outer BYTE_TO_CHAR copies
/// after the store, `L #cxa; SAVE; AD DW#16#FF; T #cya; SAVE` for
/// `BYTE_TO_CHAR(CHAR_TO_BYTE(cxa))` (oracle lift672 FC14410-FC14414).
/// An INT's mask likewise as INT_TO_CHAR, `AW W#16#FF; CLR; A L 14.2; SAVE;
/// T #oxb; SAVE` for `CHAR_TO_BYTE(INT_TO_CHAR(i))`, where INT_TO_BYTE
/// copies after its store (oracle lift678 FC14762 vs FC14732).
fn masked_copy(
    instructions: &[Instr],
    value: usize,
    copy: &Copy,
    next: Option<&Instr>,
    copied_after_store: bool,
) -> bool {
    let byte_mask = is(&instructions[value], mn!("AD"))
        && matches!(constant(&instructions[value]), Some(Constant::Dword(0xFF)))
        || is(&instructions[value], mn!("AW"))
            && matches!(constant(&instructions[value]), Some(Constant::Word(0xFF)));
    // A STRUCT member takes both before its store, `AD DW#16#FF; SAVE;
    // SAVE; T #rec.mint` (oracle lift674 FC14476).
    let both_before = next.is_some_and(|next| is(next, mn!("SAVE")))
        && instructions
            .get(copy.save + 2)
            .is_some_and(|i| is(i, mn!("T")));
    // Right after the mask: after its store the copy is a single
    // conversion's, `AW W#16#FF; T #sxb; CLR; A L 14.2; SAVE; T #oxb` for
    // `sxb := INT_TO_BYTE(i); oxb := sxb` (lift678 FB14779).
    byte_mask
        && copy.start == value + 1
        && (next.is_some_and(|next| is(next, mn!("T"))) && copied_after_store || both_before)
}

/// A copy that follows an array element's load with nothing between is that
/// operand's conversion: SCL writes the OK flag's copy for each conversion
/// without code, and a compare of two converted operands has no store for it
/// to belong to, `L DBW [AR1,P#0.0]; CLR; A L 8.1; SAVE; L #n; ..; L DBW
/// [AR1,P#0.0]; CLR; A L 8.1; SAVE; ..; <>I` for `INT_TO_WORD(DB1.a[n].st)
/// <> INT_TO_WORD(DB2.a[n].st)` (oracle lift611 FC13870). The element is read
/// through AR1; the same comparison with the conversions on the index stores
/// the value first, so its copies sit after a store, not after the load (`T
/// #n; SAVE; SAVE; ITD`, FC13869). A copy with no store before it is the
/// comparison's own; a stored element is another conversion's, `rec.mbyte :=
/// INT_TO_BYTE(arrv[kidx])` (oracle fz1119n871 FC20589), and an absolute `L
/// DB1.DBW 0` keeps its own reading
/// ([`FlagHint::AbsoluteWord`](super::FlagHint::AbsoluteWord)), `n := DB1.p +
/// 1` (lift612 FC13874, FC13875).
/// The element is read as a WORD: a DWORD one is the value's own store,
/// `rec.mdword := indw5` (oracle fz1119n887 FB20415).
fn loaded_operand(instructions: &[Instr], value: usize, copy: &Copy, store: Option<usize>) -> bool {
    store.is_none()
        && copy.start == value + 1
        && matches!(
            instructions[value].operand(),
            Some(Operand::RegisterIndirect {
                width: Width::Word,
                ..
            })
        )
}

/// Whether the index the bounds check `check` (its indexes, in order)
/// tests may still be used after it. The index is followed through the
/// accumulators from the check's first bound, `L L#1; >=D`, where it is
/// in ACCU1: scaled, swapped and staged in cells (`T LD 22; ..; LAR1 LD
/// 22`, oracle lift653 FC1616; `TAK; T LD 2; TAK` for an element read
/// again, lift141 FC3537). It is dead when a load pushes it out of ACCU2,
/// or the block ends, and no cell it was stored in is read or passed
/// before it is written again: `-D; L L#16; *D; L 0; T #iy` for `iy := 0
/// MOD av[ki]` (lift653 FC1654), `*D; L #outre8; TAK; T LD 36; ..; T LD
/// 36` (the pairwise fuzzer, seed 39's FB20030). A pointer built of it
/// for an ANY actual, `*D; L L#96; +D; L 0; T LW 6; TAK; T LD 8` (lift219
/// FC3863), stays used, as does anything the walk does not model but
/// the error exits taken out. `TAR2` loads like `L`, `*D; L 0; T #oxi;
/// TAK; TAR2; +D; L #ixi` for `oxi := arv[ixi] * 0` with
/// Scl_MonitorArrayLimits (oracle lift680 FB14900, FB14902), and a jump
/// landing ends the statement that held it, `*D; L 0; T #outin11; TAK; T
/// LD 32; TAK; A7d3: CLR` (the pairwise fuzzer, seed 83's FB20085).
pub(super) fn index_used(instructions: &[Instr], dropped: &[bool], check: &[usize]) -> bool {
    let Some(start) = index_start(instructions, check) else {
        return true;
    };
    let mut cells = index_cells(instructions, start);
    // Where the index is: 1 in ACCU1, 2 in ACCU2.
    let mut accumulator = 1;
    let landings: BTreeSet<i64> = instructions
        .iter()
        .zip(dropped)
        .filter(|(_, dropped)| !**dropped)
        .filter_map(|(instruction, _)| instruction.jump_target())
        .collect();
    for (at, instruction) in instructions.iter().enumerate().skip(start) {
        if at > start && landings.contains(&(instruction.offset as i64)) {
            return read_later(instructions, &cells, at);
        }
        match effect(instruction, &cells) {
            Effect::Holds => accumulator = 1,
            Effect::Loads if accumulator == 2 => return read_later(instructions, &cells, at),
            Effect::Loads => accumulator = 2,
            Effect::Stages if accumulator == 1 => {
                if local_offset(instruction).is_none() {
                    return true;
                }
                cells.push(instruction);
            }
            Effect::Stages => {}
            Effect::Swaps => accumulator = 3 - accumulator,
            Effect::Computes => accumulator = 1,
            Effect::End => return read_later(instructions, &cells, at),
            Effect::Leaves if !dropped[at] => return read_anywhere(instructions, &cells),
            Effect::Other if !dropped[at] => return true,
            Effect::Leaves | Effect::Other | Effect::Nothing => {}
        }
    }
    // Without a network table the decoder strips the closing `BE`.
    read_later(instructions, &cells, instructions.len())
}

/// What an instruction does to the index the walk follows.
enum Effect {
    /// A load of a cell the index was staged in: it is back in ACCU1.
    Holds,
    /// A load or a `TAR1`/`TAR2` that reads: it pushes the index into ACCU2.
    Loads,
    /// A store into a local cell, which holds the index if it is in ACCU1.
    Stages,
    /// A `TAK`, which swaps the accumulators.
    Swaps,
    /// An arithmetic operation, which leaves its result in ACCU1.
    Computes,
    /// The block's end.
    End,
    /// A `JU`: the statement ends and the code goes on at its target,
    /// a loop's head before it or a branch's end after it.
    Leaves,
    /// Anything the walk does not model.
    Other,
    /// An instruction the checks took out, and one that leaves both
    /// accumulators as they were: the rest of the RLO's own work.
    Nothing,
}

fn effect(instruction: &Instr, cells: &[&Instr]) -> Effect {
    let reads_address_register = (is(instruction, mn!("TAR1")) || is(instruction, mn!("TAR2")))
        && instruction.operand().is_none();
    let saves_address_register = (is(instruction, mn!("TAR1")) || is(instruction, mn!("TAR2")))
        && instruction.operand().is_some();
    let arithmetic = [
        mn!("+D"),
        mn!("-D"),
        mn!("*D"),
        mn!("+I"),
        mn!("-I"),
        mn!("*I"),
    ];
    let neutral = [
        mn!("CLR"),
        mn!("SAVE"),
        mn!("="),
        mn!("A"),
        mn!("ITD"),
        mn!(">=D"),
        mn!("<=D"),
        mn!(">=I"),
        mn!("<=I"),
    ];
    if is(instruction, mn!("L")) && holds(cells, instruction) {
        Effect::Holds
    } else if is(instruction, mn!("L")) || reads_address_register {
        Effect::Loads
    } else if is(instruction, mn!("T")) {
        Effect::Stages
    } else if is(instruction, mn!("TAK")) {
        Effect::Swaps
    } else if arithmetic
        .iter()
        .any(|operation| is(instruction, *operation))
    {
        Effect::Computes
    } else if is(instruction, mn!("BE")) || is(instruction, mn!("BEU")) {
        Effect::End
    } else if is(instruction, mn!("JU")) {
        Effect::Leaves
    } else if !saves_address_register
        && !neutral.iter().any(|operation| is(instruction, *operation))
    {
        Effect::Other
    } else {
        Effect::Nothing
    }
}

/// The cells the check's index may have been staged in before it: the load
/// of an unoptimized code's cell right before the check's first bound.
fn index_cells(instructions: &[Instr], start: usize) -> Vec<&Instr> {
    let mut cells = Vec::new();
    // Unoptimized code tests the index reloaded from its cell.
    if let Some(reload) = start.checked_sub(1).map(|at| &instructions[at])
        && is(reload, mn!("L"))
        && local_offset(reload).is_some()
    {
        cells.push(reload);
    }
    cells
}

/// The index the bounds check `check` tests first, at the `L L#1` of its
/// lower bound.
fn index_start(instructions: &[Instr], check: &[usize]) -> Option<usize> {
    let start = check.iter().position(|&at| {
        is(&instructions[at], mn!("L"))
            && matches!(constant(&instructions[at]), Some(Constant::Dint(_)))
    })?;
    Some(check[start])
}

/// Whether a cell the walk staged the index in is read or passed from
/// `from` on; a store into it is no read.
fn read_later(instructions: &[Instr], cells: &[&Instr], from: usize) -> bool {
    cells.iter().any(|cell| {
        for later in &instructions[from..] {
            if let InstrKind::BlockCall { parameters, .. } = &later.kind
                && local_offset(cell).is_some_and(|offset| passes(parameters, offset))
            {
                return true;
            }
            if later.operand() == cell.operand() {
                return !is(later, mn!("T"));
            }
        }
        false
    })
}

/// Whether a cell the walk staged the index in is read or passed anywhere in
/// the block: after a `JU` the code goes on at its target, a WHILE's head
/// that runs the body again (oracle lift808 FB25127, `T LD 2; JU A7d0`),
/// so no order of the code tells which reads come after.
fn read_anywhere(instructions: &[Instr], cells: &[&Instr]) -> bool {
    cells.iter().any(|cell| {
        instructions.iter().any(|later| {
            let passed = matches!(&later.kind, InstrKind::BlockCall { parameters, .. }
                if local_offset(cell).is_some_and(|offset| passes(parameters, offset)));
            passed || later.operand() == cell.operand() && !is(later, mn!("T"))
        })
    })
}

/// Whether `instruction` names one of the cells the walk staged the index in.
fn holds(cells: &[&Instr], instruction: &Instr) -> bool {
    cells
        .iter()
        .any(|cell| cell.operand() == instruction.operand())
}

/// The constant a dead index's element was folded into, and the bounds
/// its check tests ([`FoldedElement`]): after the check the index is
/// scaled, `L L#1; -D; L L#16; *D`, unoptimized code staging each step,
/// `T LD 22; L LD 22`, then the 0 is loaded and stored. An array of
/// the instance adds its address, `TAR2; +D`, before the store for `arv[ixi]
/// * 0 + 0` (oracle pr1123s FB23629) or after it, `TAK; TAR2; +D`, for
/// `arv[ixi] * 0`; one set aside in a cell is none (seed 83's FB20085).
pub(super) fn folded_element(
    instructions: &[Instr],
    dropped: &[bool],
    check: &[usize],
) -> Option<(usize, FoldedElement)> {
    let (lower, upper, before) = element_bounds(instructions, check)?;
    let kept: Vec<usize> = (check.last()? + 1..instructions.len())
        .filter(|&at| !dropped[at])
        .collect();
    let mut cells: Vec<&Operand> = element_cells(instructions, before);
    let (at, added_before) = walk_index(instructions, &kept, &mut cells);
    let next = |offset: usize| kept.get(at + offset).map(|&index| &instructions[index]);
    let zero = next(0).is_some_and(|load| {
        is(load, mn!("L")) && matches!(constant(load), Some(Constant::Int(0) | Constant::Dint(0)))
    });
    let stored = next(1).is_some_and(|store| is(store, mn!("T")));
    if !zero || !stored {
        return None;
    }
    let instance = instance_address(instructions, &kept, at, added_before)?;
    Some((
        kept[at],
        FoldedElement {
            lower,
            upper,
            instance,
        },
    ))
}

/// The index's lower and upper bound, from the constants the check loads
/// before `>=D` and `<=D`, with the index of the `>=D`'s constant: the
/// staged index is the load before it ([`element_cells`]).
fn element_bounds(instructions: &[Instr], check: &[usize]) -> Option<(i32, i32, usize)> {
    let bound = |compare: Mnemonic| {
        let at = *check.iter().find(|&&at| is(&instructions[at], compare))? - 1;
        match constant(instructions.get(at)?)? {
            Constant::Dint(bound) => Some((*bound, at)),
            _ => None,
        }
    };
    let (lower, at) = bound(mn!(">=D"))?;
    let (upper, _) = bound(mn!("<=D"))?;
    Some((lower, upper, at))
}

/// The lower and upper bound the check `check` (its indexes, in order)
/// compares the index with: the constant each comparison finds in ACCU1, the
/// check's last load before it. The open logic chain may be saved between,
/// `L L#1; = L 40.2; >=D` (the pairwise fuzzer, seed 263's FC20098), which
/// [`element_bounds`] does not read.
pub(super) fn checked_bounds(instructions: &[Instr], check: &[usize]) -> Option<(i32, i32)> {
    let bound = |compare: Mnemonic| {
        let at = check
            .iter()
            .position(|&at| is(&instructions[at], compare))?;
        let load = check[..at]
            .iter()
            .rev()
            .map(|&at| &instructions[at])
            .find(|instruction| is(instruction, mn!("L")))?;
        match constant(load)? {
            Constant::Dint(bound) => Some(*bound),
            _ => None,
        }
    };
    Some((bound(mn!(">=D"))?, bound(mn!("<=D"))?))
}

/// The cells the check's index was reloaded from, an unoptimized code's
/// stage of it: the load before the lower bound's constant.
fn element_cells(instructions: &[Instr], before: usize) -> Vec<&Operand> {
    let reload = before.checked_sub(1).map(|at| &instructions[at]);
    match reload {
        Some(reload) if is(reload, mn!("L")) && local_offset(reload).is_some() => {
            reload.operand().into_iter().collect()
        }
        _ => Vec::new(),
    }
}

/// The index's scaling and staging after the check, up to the 0 it is
/// folded into; the cells it was staged in, and whether the pointer already
/// got the instance's address (`TAR2; +D`).
fn walk_index<'a>(
    instructions: &'a [Instr],
    kept: &[usize],
    cells: &mut Vec<&'a Operand>,
) -> (usize, bool) {
    let mut at = 0;
    let mut added_before = false;
    while let Some(&index) = kept.get(at) {
        let instruction = &instructions[index];
        let base = is(instruction, mn!("TAR2"))
            && instruction.operand().is_none()
            && kept
                .get(at + 1)
                .is_some_and(|&next| is(&instructions[next], mn!("+D")));
        if base {
            added_before = true;
            at += 1;
            continue;
        }
        let arithmetic = |instruction: &Instr| {
            [mn!("-D"), mn!("+D"), mn!("*D")]
                .iter()
                .any(|&operation| is(instruction, operation))
        };
        // A DINT constant scales only as an operand: a folded DINT element
        // is `L L#0` itself (oracle pr1123p FC23627).
        let scales = arithmetic(instruction)
            || is(instruction, mn!("L"))
                && matches!(constant(instruction), Some(Constant::Dint(_)))
                && kept
                    .get(at + 1)
                    .is_some_and(|&next| arithmetic(&instructions[next]));
        let staged = is(instruction, mn!("T")) && local_offset(instruction).is_some();
        let reloaded = is(instruction, mn!("L"))
            && instruction
                .operand()
                .is_some_and(|cell| cells.contains(&cell));
        if !(scales || staged || reloaded) {
            break;
        }
        if staged {
            cells.extend(instruction.operand());
        }
        at += 1;
    }
    (at, added_before)
}

/// Where the pointer to the folded element gets the instance's address
/// (`TAR2; +D`): before the store ([`instance_address`]'s walk saw it), or
/// after it (lift680 FB14900), the pointer set aside in a cell and swapped
/// back inside an IF or before a call (pr1123p FC23635, FC23639; fz1119n83
/// FB20085). `None` where the order cannot be read.
fn instance_address(
    instructions: &[Instr],
    kept: &[usize],
    at: usize,
    added_before: bool,
) -> Option<InstanceAddress> {
    let next = |offset: usize| kept.get(at + offset).map(|&index| &instructions[index]);
    let after = match (next(2), next(3), next(4)) {
        (Some(swap), Some(base), Some(add))
            if is(swap, mn!("TAK"))
                && is(base, mn!("TAR2"))
                && base.operand().is_none()
                && is(add, mn!("+D")) =>
        {
            true
        }
        (Some(swap), Some(aside), Some(back))
            if is(swap, mn!("TAK"))
                && is(aside, mn!("T"))
                && local_offset(aside).is_some()
                && is(back, mn!("TAK")) =>
        {
            false
        }
        (Some(swap), _, _) if is(swap, mn!("TAK")) => return None,
        _ => false,
    };
    match (added_before, after) {
        (false, false) => Some(InstanceAddress::None),
        (true, false) => Some(InstanceAddress::BeforeStore),
        (false, true) => Some(InstanceAddress::AfterStore),
        (true, true) => None,
    }
}

/// Whether a call's list passes the local cell at byte `offset`.
pub(super) fn passes(parameters: &Option<Vec<ParamDescriptor>>, offset: u16) -> bool {
    parameters.iter().flatten().any(|parameter| {
        matches!(parameter, ParamDescriptor::Pointer { area: ParamArea::L | ParamArea::V, bit_address }
            if *bit_address == 8 * u32::from(offset))
    })
}

/// The conversions SCL also makes without a function.
pub(super) const WIDENINGS: [Mnemonic; 2] = [mn!("ITD"), mn!("DTR")];

/// The values no function gives: a load, an arithmetic or a word logic
/// operation. A store of one copies the flag only for a conversion
/// without code (INT_TO_WORD) or a fold after it (oracle lift531).
const PLAIN_VALUES: [Mnemonic; 22] = [
    mn!("L"),
    mn!("+I"),
    mn!("-I"),
    mn!("*I"),
    mn!("/I"),
    mn!("+D"),
    mn!("-D"),
    mn!("*D"),
    mn!("/D"),
    mn!("MOD"),
    mn!("+R"),
    mn!("-R"),
    mn!("/R"),
    mn!("NEGI"),
    mn!("NEGD"),
    mn!("NEGR"),
    mn!("AW"),
    mn!("OW"),
    mn!("XOW"),
    mn!("AD"),
    mn!("OD"),
    mn!("XOD"),
];

/// The offset of the constant loaded right after the copies of the flag
/// at `copy`, if one is.
pub(super) fn loaded_next(instructions: &[Instr], copy: usize, flag: &Operand) -> Option<usize> {
    let next = instructions[copy + 1..].iter().find(|instruction| {
        !(is(instruction, mn!("SAVE"))
            || is(instruction, mn!("CLR"))
            || is(instruction, mn!("A")) && instruction.operand() == Some(flag))
    })?;
    (is(next, mn!("L")) && constant(next).is_some()).then_some(next.offset)
}

/// The offset of a constant loaded right after the copies of the flag at
/// `copy` and stored as this statement's value ends, with no instruction
/// between: the next statement's folded function, where a constant that
/// follows only to be **operated on** is this statement's own operand.
/// `XOD; T #tmpdw15; SAVE; L 10; T DB20003.DBW 0` for `tmpdw15 := a XOR b;
/// FB(a := ABS(10))` (oracle pr1123j FC23162, FC23164, FC23167) against
/// `XOW; SAVE; L 1; +I` for `WORD_TO_INT(wa XOR wb) + 1` (lift567 FC13312).
/// The bytes a store writes into the cell it names, from the cell's own
/// width; `None` for an operand whose width the code does not carry.
pub(super) fn stored_width(instruction: &Instr) -> Option<usize> {
    match instruction.operand()? {
        Operand::Cell { width, .. } | Operand::Local { width, .. } => bytes(*width),
        _ => None,
    }
}

fn bytes(width: Width) -> Option<usize> {
    match width {
        // A bit is no value a word logic narrows into: a `T #b` of its
        // result is a coercion, not the conversion the rule looks for, and
        // the width says nothing about how many bytes were cut.
        Width::Bit => None,
        Width::Byte => Some(1),
        Width::Word => Some(2),
        Width::Dword => Some(4),
    }
}

pub(super) fn stored_next(instructions: &[Instr], copy: usize, flag: &Operand) -> Option<usize> {
    let constant = loaded_next(instructions, copy, flag)?;
    let at = instructions
        .iter()
        .position(|next| next.offset == constant)?;
    let next = instructions[at + 1..]
        .iter()
        .find(|next| !(is(next, mn!("SAVE")) || is(next, mn!("CLR"))));

    // A store to a global DB opens it first, `OPN DB 20003; T DBW 0`, which
    // no `T` of its own has.
    next.filter(|next| is(next, mn!("T")) || is(next, mn!("OPN")))
        .map(|_| constant)
}

/// The offset of the constant loaded after a call's result that a copy
/// of the flag right after the call may be the fold of: `UC FC 13321;
/// A L 16.1; SAVE; L LW 18; L 2; *I` for `oi := FC13321(..) *
/// DINT_TO_INT(DINT#2)`, the same code as a conversion of the result
/// without code, `WORD_TO_INT(fw(..)) * 2` (oracle lift569 FC13323).
/// Only the result's type tells them apart ([`FlagHint::SharedCopy`](super::FlagHint::SharedCopy)).
pub(super) fn call_constant(
    instructions: &[Instr],
    value: usize,
    copy: usize,
    flag: &Operand,
) -> Option<usize> {
    if !is(&instructions[value], mn!("UC")) && !is(&instructions[value], mn!("CC")) {
        return None;
    }
    let mut next = instructions[copy + 1..].iter().filter(|instruction| {
        !(is(instruction, mn!("SAVE"))
            || is(instruction, mn!("CLR"))
            || is(instruction, mn!("A")) && instruction.operand() == Some(flag))
    });
    let result = next.next()?;
    let constant = next.next()?;
    let reloads = is(result, mn!("L")) && local_offset(result).is_some();
    (reloads && is(constant, mn!("L")) && self::constant(constant).is_some())
        .then_some(constant.offset)
}

/// The offset of the constant a copy of the flag right after an
/// operation's value is the fold of: the constant loaded next and combined
/// with the value by an operation on the same type, `XOW; SAVE; L W#16#1;
/// AW` for `(wa XOR wb) AND INT_TO_WORD(1)`, `-R; A L 0.1; SAVE; L
/// 3.000000e+00; /R` for `(ra - rb) / INT_TO_REAL(3)`, where a conversion
/// of the value copies before an operation on another type, `XOW; SAVE; L
/// 1; +I` for `WORD_TO_INT(wa XOR wb) + 1` (oracle lift567 FC13309-FC13314,
/// lift568 FC13315-FC13319; lift507 FC11799, lift526 FC12981). A
/// negation computes in its type alike, `NEGD; JO ..; CLR; A L 28.1; SAVE;
/// L L#2; *D` for `-d * INT_TO_DINT(2)` (oracle lift628 FC1202).
/// The operations of each type, by rows: WORD, DWORD, INT, DINT, REAL.
const TYPES: [[Mnemonic; 5]; 5] = [
    [mn!("AW"), mn!("OW"), mn!("XOW"), mn!("XOW"), mn!("XOW")],
    [mn!("AD"), mn!("OD"), mn!("XOD"), mn!("XOD"), mn!("XOD")],
    [mn!("+I"), mn!("-I"), mn!("*I"), mn!("/I"), mn!("NEGI")],
    [mn!("+D"), mn!("-D"), mn!("*D"), mn!("/D"), mn!("NEGD")],
    [mn!("+R"), mn!("-R"), mn!("*R"), mn!("/R"), mn!("NEGR")],
];

pub(super) fn operation_constant(
    instructions: &[Instr],
    value: usize,
    copy: usize,
    flag: &Operand,
) -> Option<usize> {
    // A word logic with a constant is a mask ([`plain_value`]), WORD_TO_BYTE's
    // after its range check, which owns the copy: `I007: AW W#16#FF; CLR; A
    // L 0.1; SAVE; L B#16#80; XOW` for `16#80 XOR WORD_TO_BYTE(kw)` (oracle
    // lift694 FC15310-FC15319; the pairwise fuzzer, seed 189's FC20271).
    if word_mask(&instructions[value]) {
        return None;
    }
    let constant = loaded_next(instructions, copy, flag)?;
    let at = instructions
        .iter()
        .position(|instruction| instruction.offset == constant)?;
    let combined = operation_type(instructions, at + 1)?;
    (operation_type(instructions, value) == Some(combined)).then_some(constant)
}

/// `AW`, `OW`, `XOW`, `AD`, `OD`, `XOD` with a constant operand.
fn word_mask(instruction: &Instr) -> bool {
    instruction.operand().is_some()
        && [
            mn!("AW"),
            mn!("OW"),
            mn!("XOW"),
            mn!("AD"),
            mn!("OD"),
            mn!("XOD"),
        ]
        .into_iter()
        .any(|mnemonic| is(instruction, mnemonic))
}

/// The row of `operation_constant`'s types the operation at `at` computes
/// in; an INT MOD after its widening, `*I; ..; SAVE; L 7; ITD; TAK; ITD;
/// TAK; MOD` for `(t * -5) MOD ABS(7)` (oracle lift633 FC1265, the pairwise
/// fuzzer found it).
fn operation_type(instructions: &[Instr], at: usize) -> Option<usize> {
    const WIDENING: [Mnemonic; 4] = [mn!("ITD"), mn!("TAK"), mn!("ITD"), mn!("TAK")];
    let widened = instructions
        .get(at..at + WIDENING.len())
        .is_some_and(|window| {
            window
                .iter()
                .zip(WIDENING)
                .all(|(instruction, mnemonic)| is(instruction, mnemonic))
        });
    let at = if widened { at + WIDENING.len() } else { at };
    let instruction = instructions.get(at)?;
    if is(instruction, mn!("MOD")) {
        return Some(mod_type(instructions, at));
    }
    TYPES
        .iter()
        .position(|family| family.iter().any(|&m| is(instruction, m)))
}

/// The row of `operation_constant`'s types a MOD computes in: an INT MOD
/// widens both operands to a DINT MOD, `L #ix; L 255; ITD; TAK; ITD; TAK;
/// MOD` (oracle lift579 FC13401, FC13402), a DINT MOD takes them as they
/// are (lift580 FC13409-FC13411).
fn mod_type(instructions: &[Instr], value: usize) -> usize {
    const INT: usize = 2;
    const DINT: usize = 3;
    let widened = value >= 4
        && [mn!("ITD"), mn!("TAK"), mn!("ITD"), mn!("TAK")]
            .iter()
            .zip(&instructions[value - 4..value])
            .all(|(&mnemonic, instruction)| is(instruction, mnemonic));
    if widened { INT } else { DINT }
}

/// Whether the folded constant at `constant`, whose copy is at `copy`,
/// is written before the operand the code loads first: the compiler
/// copies the flag for a fold where the source has the function and
/// loads the constant last, so code between the copies and the constant
/// other than loads is the other operand's, `SAVE; L #x; SAVE; L
/// W#16#FF` for `INT_TO_WORD(255) OR INT_TO_WORD(x)`, `SAVE; L #r; NEGR;
/// L -5.0; +R` for `INT_TO_REAL(-5) + -r` (oracle lift500 FC11576,
/// lift502 FB11655). Loads alone tell nothing: `y = INT_TO_DINT(3)` is
/// `SAVE; L #y; L L#3; ==D` (lift500 FC11571), either order the same, and
/// neither does the `OPN DB n` the compiler writes in front of the load
/// whose DB it opens: the open is no code of its own, `CLR; A L 10.1;
/// SAVE; OPN DB 20000; L DBD 14; L DW#16#5; AD` for `DB20000.gdword AND
/// DINT_TO_DWORD(DINT#5)` (the pairwise fuzzer, seed 728's FB20079; the
/// same statement with the DB open already, `L DW#16#5; L DBD 14; AD`,
/// is fz1119n327's FB20171).
pub(super) fn written_first(
    instructions: &[Instr],
    copy: usize,
    constant: usize,
    flag: &Operand,
) -> bool {
    let copies = |instruction: &Instr| {
        is(instruction, mn!("SAVE"))
            || is(instruction, mn!("CLR"))
            || is(instruction, mn!("A")) && instruction.operand() == Some(flag)
    };
    let window: Vec<&Instr> = instructions[copy + 1..]
        .iter()
        .skip_while(|instruction| copies(instruction))
        .take_while(|instruction| instruction.offset != constant)
        .collect();
    // The open gives the load right after it, so the two code one operand.
    let loading = |at: usize| {
        is(window[at], mn!("L"))
            || is(window[at], mn!("OPN"))
                && window.get(at + 1).is_some_and(|next| is(next, mn!("L")))
    };
    (0..window.len()).any(|at| !loading(at))
}

/// Whether only loads, stores, widenings, word logic and copies of RLO
/// to BR lie before the block's end, which saves RLO: none of them
/// touches RLO, `A7d2: CLR; A L 38.1; SAVE; L W#16#A; L #w; OW; T #t;
/// SAVE; BE` (oracle lift501 FC11620), or a DB opened for a store, `DTR;
/// SAVE; T DB11160.DBD 8; SAVE; BE` (lift480 FC11191).
pub(super) fn feeds_end(rest: &[Instr]) -> bool {
    // Without a network table the decoder strips the block's closing `BE`,
    // so the end of the instructions is the end as well.
    let end = rest
        .iter()
        .position(|instruction| is(instruction, mn!("BE")) || is(instruction, mn!("BEU")))
        .unwrap_or(rest.len());
    end > 0
        && rest[..end].iter().all(|instruction| {
            [
                mn!("L"),
                mn!("T"),
                mn!("OPN"),
                mn!("ITD"),
                mn!("DTR"),
                mn!("SAVE"),
                mn!("AW"),
                mn!("OW"),
                mn!("XOW"),
                mn!("AD"),
                mn!("OD"),
                mn!("XOD"),
            ]
            .iter()
            .any(|&m| is(instruction, m))
        })
        && is(&rest[end - 1], mn!("SAVE"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{InstrKind, Mnemonic};

    fn op(offset: usize, mnemonic: Mnemonic, operand: Option<Operand>) -> Instr {
        Instr {
            offset,
            bytes: vec![0, 0],
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        }
    }

    fn flag() -> Operand {
        Operand::Bit {
            area: Area::L,
            byte: 20,
            bit: 1,
        }
    }

    /// The constant a copy may be folded into: the one stored right after it,
    /// `XOD; T #tmpdw15; SAVE; L 10; T DB20003.DBW 0` (oracle pr1123j
    /// FC23162), and none when the value is still operated on, `XOW; SAVE;
    /// L 1; +I` (lift567 FC13312).
    #[test]
    fn stored_next_tells_a_stored_constant_from_an_operand() {
        let copy = 2;
        let stored = vec![
            op(0x0204, mn!("XOD"), None),
            op(
                0x0206,
                mn!("T"),
                Some(Operand::Local {
                    width: Width::Dword,
                    offset: 14,
                }),
            ),
            op(0x020a, mn!("SAVE"), None),
            op(0x020c, mn!("L"), Some(Operand::Const(Constant::Int(10)))),
            op(
                0x0210,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 0,
                }),
            ),
        ];
        assert_eq!(stored_next(&stored, copy, &flag()), Some(0x020c));
        let operated = vec![
            op(0x0010, mn!("XOW"), None),
            op(0x0012, mn!("SAVE"), None),
            op(0x0014, mn!("L"), Some(Operand::Const(Constant::Int(1)))),
            op(0x0018, mn!("+I"), None),
        ];
        assert_eq!(stored_next(&operated, copy, &flag()), None);
    }
}
