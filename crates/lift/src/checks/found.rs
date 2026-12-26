use super::codeless::{constant_holds_left, converted_pairs, dated, round_trip};
use super::copies::{
    WIDENINGS, call_constant, checked_bounds, feeds_end, folded_element, held_while_addressed,
    index_used, is_db_cell, loaded_next, loads_db_word, narrowed_between, operand_follows,
    operation, operation_constant, plain_value, read_indirectly, recastable, recasts, restages,
    scales_index, stages_across, stages_actual, stages_first, stages_left, stages_operand,
    stages_right, stored_next, stores_element, word_logic, written_first,
};
use super::exits::error_exit;
use super::window::neutral;
use super::{
    CheckedIndex, Copy, FlagHint, FlagHints, FoldedElement, PROLOGUE, addresses, constant,
    convertible, is, local_offset,
};
use crate::machine::CodelessCopy;
use sclbench_mc7::{Area, BlockKind, Constant, Instr, InstrKind, Mnemonic, Operand, Width, mn};
use std::collections::{BTreeMap, BTreeSet};

/// A copy of the flag after a store a fold could own as well.
struct Shared {
    /// The offset of the constant it would be folded into.
    constant: usize,
    /// The offset of the store.
    store: usize,
}

/// The instructions of the checks found, by index.
pub(super) struct Checks {
    pub(super) dropped: Vec<bool>,
    pub(super) ok_flag: bool,
    pub(super) array_limits: bool,
    real_to_int: BTreeSet<usize>,
    /// The offsets of the narrowing checks' `TAK`s ([`FlagHint::Narrowed`](super::FlagHint::Narrowed)).
    narrowed: BTreeSet<usize>,
    /// The offsets of the WORD masks' `TAK`s ([`FlagHint::Worded`](super::FlagHint::Worded)).
    worded: BTreeSet<usize>,
    /// The offsets after the TIME_OF_DAY range checks ([`FlagHint::DayTime`](super::FlagHint::DayTime)).
    day_time: BTreeSet<usize>,
    /// The offsets of the instructions whose value the flag is copied
    /// after.
    copied: BTreeSet<usize>,
    /// The stores a copy of the flag already followed.
    stored: BTreeSet<usize>,
    /// The offsets of the values an inner conversion recasts ([`FlagHint::Recast`](super::FlagHint::Recast)).
    recast: BTreeSet<usize>,
    /// The offsets of the constants whose conversions SCL folded, with
    /// how many functions each.
    folded: BTreeMap<usize, u8>,
    /// The folded constants the source writes before the operand they
    /// are loaded after ([`FlagHint::Folded`](super::FlagHint::Folded)).
    first: BTreeSet<usize>,
    /// The offsets of the constants a copy after a store may be folded
    /// into, with the offset of that store ([`FlagHint::SharedCopy`](super::FlagHint::SharedCopy)).
    shared: BTreeMap<usize, usize>,
    /// The shared constants written first should the copy be theirs.
    shared_first: BTreeSet<usize>,
    saves_flag: Option<usize>,
    /// The first folded function's copy no constant takes ([`FlagHint::Unplaced`](super::FlagHint::Unplaced)).
    unplaced: Option<usize>,
    /// How many copies went untold, the first's among them: one per folded
    /// function.
    pub(super) unplaced_copies: u8,
    /// The stores whose held value copies conversions no constant takes,
    /// with the offsets of those copies ([`FlagHint::HeldConversions`](super::FlagHint::HeldConversions)).
    held: BTreeMap<usize, Vec<usize>>,
    /// The first bounds check whose index reaches no `LAR1` and no
    /// folded element tells ([`FlagHint::DeadIndex`](super::FlagHint::DeadIndex)).
    dead_index: Option<usize>,
    /// The first copy of the flag that a jump, a `NOT` and a jump or a store
    /// of BR reads: the source's ENO ([`FlagHint::EnoRead`](super::FlagHint::EnoRead)).
    eno_read: Vec<usize>,
    /// The jumps that read the RLO a standard function's store left over:
    /// the source's `IF ENO` without the OK option
    /// ([`FlagHint::EnoLeftover`](super::FlagHint::EnoLeftover)).
    eno_leftover: Vec<usize>,
    /// The constants the elements of dead indexes were folded into, by
    /// offset ([`FlagHint::FoldedElement`](super::FlagHint::FoldedElement)).
    folded_elements: BTreeMap<usize, FoldedElement>,
    /// Every bounds check taken out, in order ([`CheckedIndex`]).
    pub(super) checked: Vec<CheckedIndex>,
    /// The index of the last folded function's `SAVE`.
    last_fold: Option<usize>,
    /// The loads of a DB word a copy follows that nothing else explains
    /// ([`FlagHint::AbsoluteWord`](super::FlagHint::AbsoluteWord)).
    absolute: BTreeSet<usize>,
    /// The word logic operations a copy follows that nothing else
    /// explains ([`FlagHint::LogicCopy`](super::FlagHint::LogicCopy)).
    logic: BTreeSet<usize>,
    /// The loads of call results a copy of the flag follows ([`FlagHint::ConversionCall`](super::FlagHint::ConversionCall)).
    conversion_calls: BTreeSet<usize>,
    /// The copies a conversion without code owns that nothing else tells,
    /// by the offset of the copy's first instruction
    /// ([`FlagHint::Codeless`](super::FlagHint::Codeless)).
    codeless: BTreeMap<usize, CodelessCopy>,
}

impl Checks {
    pub(super) fn find(instructions: &[Instr], flag: &Operand) -> Self {
        let mut checks = Checks {
            dropped: vec![false; instructions.len()],
            ok_flag: false,
            array_limits: false,
            real_to_int: BTreeSet::new(),
            narrowed: BTreeSet::new(),
            worded: BTreeSet::new(),
            day_time: BTreeSet::new(),
            copied: BTreeSet::new(),
            stored: BTreeSet::new(),
            recast: BTreeSet::new(),
            folded: BTreeMap::new(),
            first: BTreeSet::new(),
            shared_first: BTreeSet::new(),
            shared: BTreeMap::new(),
            saves_flag: None,
            unplaced: None,
            unplaced_copies: 0,
            held: BTreeMap::new(),
            dead_index: None,
            eno_read: Vec::new(),
            eno_leftover: Vec::new(),
            folded_elements: BTreeMap::new(),
            checked: Vec::new(),
            last_fold: None,
            absolute: BTreeSet::new(),
            logic: BTreeSet::new(),
            conversion_calls: BTreeSet::new(),
            codeless: BTreeMap::new(),
        };
        for exit in PROLOGUE..instructions.len() {
            if let Some(exit) = error_exit(instructions, exit, flag) {
                checks.drop(exit.dropped);
                checks.real_to_int.extend(exit.real_to_int);
                checks.narrowed.extend(exit.narrowed);
                checks.worded.extend(exit.worded);
                checks.day_time.extend(exit.day_time);
                checks.ok_flag = true;
            }
        }
        for check in super::length::length_checks(instructions, flag) {
            checks.drop(check);
            checks.ok_flag = true;
        }
        checks.eno_read = (PROLOGUE..instructions.len().saturating_sub(1))
            .filter(|&at| {
                let saved = is(&instructions[at], mn!("SAVE"))
                    && !checks.dropped[at]
                    && instructions[at - 1].operand() == Some(flag);
                saved && reads_flag(instructions, at)
            })
            .map(|at| instructions[at].offset)
            .collect();
        for at in PROLOGUE + 1..instructions.len().saturating_sub(1) {
            if checks.dropped[at] || !is(&instructions[at], mn!("T")) {
                continue;
            }
            let Some((jump, saved)) = leftover_jump(instructions, at) else {
                continue;
            };
            // A shift's own instruction is not one the RLO survives by
            // the quiet list; the code before it must be.
            let quiet_until = if is(&instructions[at - 1], mn!("SLD")) {
                at - 1
            } else {
                at
            };
            if !prologue_rlo_left(instructions, quiet_until) {
                continue;
            }
            if let Some(save) = saved {
                // The SAVE is the option's: without Scl_SetOKFlag the jump
                // follows the store directly (lblk1204f FC37315 against
                // lblk1204h FC37527).
                checks.ok_flag = true;
                checks.drop([save]);
            }
            checks.eno_leftover.push(instructions[jump].offset);
        }
        if !checks.ok_flag {
            for offset in entry_rlo_readers(instructions) {
                if !checks.eno_leftover.contains(&offset) {
                    checks.eno_leftover.push(offset);
                }
            }
        }
        let copies = checks.copies(instructions, flag);
        checks.bounds(instructions, flag, &copies);
        checks.saves(instructions, flag, &copies);
        checks.end_after_bounds(instructions);
        checks
    }

    /// Takes out the bounds checks the code without the error exits and
    /// the copies of the flag shows: a copy leaves its chain open, which
    /// the check after it closes (lift139 FC 3518).
    fn bounds(&mut self, instructions: &[Instr], flag: &Operand, copies: &[Copy]) {
        // The proof sees a copy's `CLR` and not its `A flag; SAVE`: the
        // copy is the option's, the chain it opens is not the source's,
        // and the `CLR` still ends whatever RLO came before, as the copy
        // did (oracle lift511 FC11951, a check before a call's copy).
        let mut hidden = self.dropped.clone();
        for copy in copies {
            let opens = (copy.dropped..copy.save).find(|&at| is(&instructions[at], mn!("A")));
            hidden[opens.unwrap_or(copy.save)..=copy.save].fill(true);
        }
        let kept: Vec<usize> = (0..instructions.len()).filter(|&at| !hidden[at]).collect();
        let shown: Vec<Instr> = kept.iter().map(|&at| instructions[at].clone()).collect();
        let mut checks = Vec::new();
        for check in super::window::bounds_checks(&shown, flag) {
            let mut dropped: Vec<usize> = check.into_iter().map(|at| kept[at]).collect();
            dropped.sort_unstable();
            self.drop(dropped.iter().copied());
            self.checked.push(CheckedIndex {
                offset: dropped.last().map_or(0, |&last| instructions[last].offset),
                bounds: checked_bounds(instructions, &dropped),
            });
            checks.push(dropped);
            self.array_limits = true;
        }
        for check in checks
            .iter()
            .filter(|check| !index_used(instructions, &self.dropped, check))
        {
            match folded_element(instructions, &self.dropped, check) {
                Some((at, element)) => {
                    self.folded_elements
                        .insert(instructions[at].offset, element);
                }
                None => {
                    let last = check.last().map(|&last| instructions[last].offset);
                    self.dead_index = self.dead_index.or(last);
                }
            }
        }
    }

    /// The end's lone `SAVE` copies the flag a bounds check just stored
    /// when only accumulator work comes between: `>=D; A L 42.1; = L
    /// 42.1; TAK; L L#4; <=D; A L 42.1; = L 42.1; TAK; ..; LAR1; L LW
    /// [AR1,P#34.0]; ..; T #outin8; SAVE; BE` (oracle lift502 FB11632, a
    /// path into the last statement through `CLR`, another that keeps a
    /// call's BR): [`FlagHint::SavesFlag`](super::FlagHint::SavesFlag).
    /// A REAL function or a shift between keeps the flag in RLO as the
    /// arithmetic does, `..; LAR1; L LW [AR1,P#20.0]; ITD; DTR; LN; T
    /// #outre9; SAVE; BE` for `outre9 := LN(INT_TO_REAL(arrv[kidx]))` (the
    /// pairwise fuzzer, seed 1186's FB21434), as the prologue's flag
    /// through `LN; T #outre3; SAVE; BE` (oracle gf1121a FC21901) and
    /// `SRD 16; T #wv; SAVE; BE` (lift397 FB9911).
    fn end_after_bounds(&mut self, instructions: &[Instr]) {
        // Without a network table the decoder strips the closing `BE`.
        let ends = instructions.last().is_some_and(|last| is(last, mn!("BE")));
        let Some(save_at) = instructions.len().checked_sub(1 + usize::from(ends)) else {
            return;
        };
        let save = &instructions[save_at];
        if !is(save, mn!("SAVE")) || save_at <= PROLOGUE {
            return;
        }
        let Some(check_end) = (PROLOGUE..save_at).rev().find(|&at| self.dropped[at]) else {
            return;
        };
        let landings = self.kept_targets(instructions);
        let quiet = instructions[check_end + 1..save_at]
            .iter()
            .all(|instruction| {
                !landings.contains(&(instruction.offset as i64))
                    && instruction.mnemonic().is_some_and(neutral)
            });
        // the check ends with its store and the `TAK` after it, or with the
        // store alone where the `TAK` stays, `<=D; A L 20.1; = L 20.1; TAK;
        // L L#1; -D; ..; T #tmpdires; SAVE` (the pairwise fuzzer, seed 49's
        // FC20048)
        let stored = is(&instructions[check_end], mn!("="))
            || is(&instructions[check_end - 1], mn!("="))
                && is(&instructions[check_end], mn!("TAK"));
        // With Scl_SetOKFlag the end saves the flag as ENO, bare where the
        // RLO still holds it from a copy: `L #idw; RLD 4; CLR; A L 30.1;
        // SAVE; ..; AD; T #outdw8; SAVE; BE` for `outdw8 := ROL(IN := indw4,
        // N := 4) AND (DW#16#10000 XOR outdw8)` after a division's `JO`
        // left the RLO unknown (the pairwise fuzzer, seed 71's FB20021;
        // oracle lift673 FC14431).
        let copied = self.ok_flag && is(&instructions[check_end], mn!("SAVE"));
        if quiet && (stored && self.array_limits && !self.ok_flag || copied) {
            self.saves_flag = Some(save.offset);
        }
    }

    /// The conversions' copies of the flag to BR, each `SAVE` that does
    /// not end the block with the `CLR; A flag` before it; one a jump that
    /// stays lands on stays.
    fn copies(&self, instructions: &[Instr], flag: &Operand) -> Vec<Copy> {
        let landings = self.kept_targets(instructions);
        let mut copies = Vec::new();
        for at in PROLOGUE..instructions.len().saturating_sub(1) {
            let ends = [mn!("BE"), mn!("BEU")]
                .iter()
                .any(|&end| is(&instructions[at + 1], end));
            if !is(&instructions[at], mn!("SAVE")) || ends || self.dropped[at] {
                continue;
            }
            // RLO holds the flag only where the code put it there: a
            // SAVE right after a bit operation on another operand copies
            // that operation's result, the EN of a call, `A en; SAVE; CLR;
            // A en; JCN m` (megaupl2 FC99), `A BR; SAVE; JCN m` (FC282).
            if let [.., last] = &instructions[..at]
                && [
                    mn!("A"),
                    mn!("AN"),
                    mn!("O"),
                    mn!("ON"),
                    mn!("X"),
                    mn!("XN"),
                    mn!("="),
                ]
                .iter()
                .any(|&logic| is(last, logic))
                && last.operand() != Some(flag)
            {
                continue;
            }
            if en_constant(instructions, at) {
                continue;
            }
            // A jump, a `NOT` before one, or a store of BR right after the
            // copy reads the flag: the source's `IF ENO THEN`, `IF NOT ENO
            // THEN`, `done := ENO` (oracle lblk1204c FC37019, lblk1204f
            // FC37312-FC37323). Dropping the copy would leave them on the
            // value before it, `NOT TRUE`.
            let reads = reads_flag(instructions, at);
            if reads {
                continue;
            }
            let start = match &instructions[at - 2..at] {
                [clear, and]
                    if is(clear, mn!("CLR"))
                        && is(and, mn!("A"))
                        && and.operand() == Some(flag) =>
                {
                    at - 2
                }
                // `A flag; SAVE` where no chain is open: after a store in
                // WORD_TO_BLOCK_DB (lift243 FC 3963, `T LW 4; A L 2.1;
                // SAVE; L #pos`), or after a conditional jump in a FOR
                // body (lift483 FC11230, `<=I; JCN ..; L #t; ITD; A L
                // 30.1; SAVE; T #d`).
                [_, and] if is(and, mn!("A")) && and.operand() == Some(flag) => at - 1,
                _ => at,
            };
            let lands = |index: usize| landings.contains(&(instructions[index].offset as i64));
            // ABS lands on the copy after it, `L W#16#0; >=I; TAK; JC b;
            // NEGI; ..; b: CLR; A L 0.1; SAVE` (oracle lift485 FC11277): the
            // CLR stays for the jump, the chain it opens goes.
            let start = if start < at && is(&instructions[start], mn!("CLR")) && lands(start) {
                start + 1
            } else {
                start
            };
            // The last copy feeds the end's lone `SAVE` when only loads,
            // stores and widenings follow: `CLR; A L 28.1; SAVE; ITD; T
            // #d; SAVE; SAVE; BE` (lift483 FC11226). Its chain stays as
            // the epilogue's, only its `SAVE` goes.
            let dropped = if start < at && feeds_end(&instructions[at + 1..]) {
                at
            } else {
                start
            };
            if !(start..=at).any(lands) {
                copies.push(Copy {
                    start,
                    dropped,
                    save: at,
                });
            }
        }
        copies
    }

    /// Takes the copies out, and tells by each what conversion it follows.
    fn saves(&mut self, instructions: &[Instr], flag: &Operand, copies: &[Copy]) {
        let landings = self.kept_targets(instructions);
        let lands = |index: usize| landings.contains(&(instructions[index].offset as i64));
        let paired = converted_pairs(instructions, flag, copies);
        for (index, copy) in copies.iter().enumerate() {
            self.drop(copy.dropped..=copy.save);
            self.ok_flag = true;
            if self.restaged(instructions, copy, flag)
                || bool_stored_before(instructions, copy.start)
            {
                continue;
            }
            if let Some(&kind) = paired.get(&index) {
                // After a TIME_OF_DAY range check the copy is DINT_TO_TOD's
                // (`FlagHint::DayTime`, oracle lift808 FC25120).
                let offset = instructions[copy.start].offset;
                if !self.day_time.contains(&offset) {
                    self.codeless.insert(offset, kind);
                }
                continue;
            }
            // A REAL ABS copies the flag right after it, past a staged RLO:
            // the copy is ABS's, not a fold of the constant loaded next,
            // `ABS; = L 24.2; A L 24.1; SAVE; L 1.000000e-06; >R` for
            // `.. AND ABS(den) > 0.000001` (mega upload FC81, whose text
            // with the constant bare recompiled equal).
            if let Some(function) = abs_before(instructions, copy.start) {
                self.copied.insert(instructions[function].offset);
            } else if opens_statement(instructions, copy.start, flag, &lands) {
                self.fold(instructions, copy.save, flag);
            } else if let Some(value) = self.copied_after(instructions, copy.start, flag) {
                self.tell_by(instructions, flag, copy, value);
            }
        }
    }

    /// Tells what conversion the copy at `copy` follows, `value` being the
    /// instruction right before its chain.
    fn tell_by(&mut self, instructions: &[Instr], flag: &Operand, copy: &Copy, value: usize) {
        let offset = instructions[value].offset;
        if self.store_owns(instructions, flag, copy, value) {
            return;
        }
        let store = self.store_before(instructions, copy.start, flag);
        if self.copied_again(instructions, flag, copy, store, value) {
            return;
        }
        self.last_resort(instructions, flag, copy, value, offset);
    }

    /// Whether the value's store takes the copy: an element or a scaled
    /// index, a second copy after the same store, or a staged operand.
    fn store_owns(
        &mut self,
        instructions: &[Instr],
        flag: &Operand,
        copy: &Copy,
        value: usize,
    ) -> bool {
        // Each conversion without code copies the flag once, the
        // inner ones before the store and only the outermost after
        // it: `+I; CLR; A L 15.1; SAVE; T #ti; SAVE` for `ti :=
        // WORD_TO_INT(INT_TO_WORD(ix + 1))` (oracle lift539
        // FC13124). A further copy after the same store is the next
        // statement's folded function, `T #tw; CLR; A L 15.1; SAVE;
        // SAVE; L 2.000000e+00` for `tw := INT_TO_WORD(ix + 1); tr
        // := INT_TO_REAL(2)` (FC13125), and so after an actual
        // staged in its call slot (lift537 FC13107).
        let store = self.store_before(instructions, copy.start, flag);
        // A store to an element copies the flag for all its value's
        // conversions before the address goes to AR1, `L #ix; CLR;
        // A L 18.1; SAVE; SAVE; TAK; LAR1; TAK; T LW [AR1,P#0.0]` for
        // `arrv[ix] := WORD_TO_INT(INT_TO_WORD(ix))`, and so in
        // unoptimized code, `SAVE; L LW 24; LAR1 LD 20; T LW
        // [AR1,P#0.0]` (oracle lift561 FC13275-FC13278): a copy after
        // it is the next statement's folded function (lift560
        // FC13270-FC13274, lift483 FC11226).
        let indexed = store.is_some_and(|store| stores_element(instructions, store));
        if indexed || scales_index(instructions, &self.dropped, value, copy.save) {
            self.fold(instructions, copy.save, flag);
            return true;
        }
        // A narrowing's second copy of the same load stages the
        // call's actual, where the store after it writes that actual's
        // cell: `T #outdw11; CLR; A L 28.1; SAVE; PUSH; ..; TAK; CLR;
        // A L 28.1; SAVE; T #inst.a` for `outdw11 :=
        // DINT_TO_DWORD(indi3); inst(a := DINT_TO_INT(indi3))` (the
        // pairwise fuzzer, seed 1231's FB20593). The first copy after
        // the widening is the store's, the one after the narrowing's
        // `TAK` writes the narrowed INT into the call's slot, and the
        // statement has no constant left for a fold to take.
        let re_narrowed = narrowed_between(instructions, value, copy)
            && instructions
                .get(copy.save + 1)
                .is_some_and(|next| is(next, mn!("T")));
        if let Some(store) = store
            && !self.stored.insert(store)
        {
            if !re_narrowed && !self.held_conversion(instructions, store, copy.save, flag) {
                self.fold(instructions, copy.save, flag);
            }
            return true;
        }
        // Only an operation's value is staged for itself: a
        // variable staged before a constant is a conversion's
        // operand and the copy its own, `L DB1.DBD 4; T LD 2; A L
        // 0.1; SAVE; L DW#16#1; L LD 2; XOD` for `16#1 XOR
        // DINT_TO_DWORD(DB1.d)` in unoptimized code (oracle lift622
        // FC1145; the fuzzer found it).
        if operation(instructions, value)
            && store.is_some_and(|store| {
                stages_operand(instructions, &self.dropped, store, copy.save)
                    || stages_left(instructions, &self.dropped, store, copy.save)
            })
        {
            // Both copies of a sum's two constants are the folded one's, the
            // second after the staged operand (oracle lfold1205 FC39869
            // against the optimized FC39749, where `follows` holds; lift545
            // FC13167).
            let staged = store
                .is_some_and(|store| stages_operand(instructions, &self.dropped, store, copy.save));
            self.fold_apart(instructions, copy.save, flag, staged);
            return true;
        }
        if store.is_none()
            && let Some(constant) = operation_constant(instructions, value, copy.save, flag)
        {
            *self.folded.entry(constant).or_default() += 1;
            return true;
        }
        false
    }

    /// Whether the value at `value` was copied before, and what a copy after
    /// its store tells the next statement.
    fn copied_again(
        &mut self,
        instructions: &[Instr],
        flag: &Operand,
        copy: &Copy,
        store: Option<usize>,
        value: usize,
    ) -> bool {
        let offset = instructions[value].offset;
        if !self.copied.contains(&offset) {
            return false;
        }
        // A second copy right after the same value, inside its
        // expression, is the constant's loaded next, written after
        // it: `L #x; SAVE; SAVE; L W#16#FF; OW` for `INT_TO_WORD(x)
        // OR INT_TO_WORD(255)` (oracle lift532 FC13057, FC13061).
        // After the store such a value's copy is its outermost
        // conversion's, whose inner one copied before the store
        // (FC13124), not a fold the types could tell.
        // A store to a global DB takes all the value's copies
        // before it, `TAK; CLR; A L 10.1; SAVE; SAVE; T DB1.DBW 12`
        // for `DB1.w := INT_TO_WORD(DINT_TO_INT(dv))` (oracle lift552
        // FC13212); a copy after it is the next statement's folded
        // function, `T DB1.DBW 2; SAVE; L 0` for `.. ; tj :=
        // DINT_TO_INT(DINT#0)` (FC13209, FC13211, FC13213; lift508
        // FB11827).
        if store.is_some_and(|store| is_db_cell(&instructions[store])) {
            self.fold(instructions, copy.save, flag);
            return true;
        }
        let next = loaded_next(instructions, copy.save, flag);
        // Two copies after a load or an arithmetic, not ROUND's, are a round
        // trip before they are two conversions of a sum's operands, whose
        // right operand copies after its own load (oracle cc1125a FC26114).
        // Over DINT_TO_DATE's mask a DINT literal loaded next is the right
        // operand, not a fold the second copy is for (`codeless::dated`).
        if store.is_none()
            && let Some(first) = round_trip(instructions, flag, copy, value)
            && (next.is_none()
                || dated(instructions, flag, first)
                || constant_holds_left(instructions, copy.save + 1))
        {
            let first = instructions[first].offset;
            // After a TIME_OF_DAY range check the first is DINT_TO_TOD
            // ([`FlagHint::DayTime`](super::FlagHint::DayTime)).
            if !self.day_time.contains(&first) {
                self.codeless.insert(first, CodelessCopy::There);
            }
            self.codeless
                .insert(instructions[copy.start].offset, CodelessCopy::Back);
            return true;
        }
        // A second copy of the same value right after its own, no
        // store between, before the `PUSH` that makes the value
        // both operands: the source has the value converted on
        // either side, `L #x; A L 32.1; SAVE; SAVE; PUSH; +D` for
        // `DINT_TO_TIME(x) + DINT_TO_TIME(x)` (the pairwise fuzzer,
        // seed 735's FB20345), where `x + x` copies the flag once,
        // `L #x; A L 32.1; SAVE; PUSH; +D`. A copy before a
        // constant is the constant's fold instead, `L #x; SAVE;
        // SAVE; L W#16#FF; OW` (oracle lift532 FC13057).
        // So before the right operand of a sum or difference: `RND; ..;
        // CLR; A L 36.1; SAVE; SAVE; L #a; TAK; T LD 38` for
        // `DINT_TO_TIME(ROUND(r)) + DINT_TO_TIME(a - b)`, where ROUND's
        // value copies once (oracle cdur1125a FB31157, recompiled in
        // cdur1125a_r; `operand_follows`).
        // A narrowing's check between the value and these copies owns the
        // first of them (`codeless::dated`), so the second is no
        // conversion of the value on either side.
        let again = store.is_none()
            && !narrowed_between(instructions, value, copy)
            && copy.start > 0
            && is(&instructions[copy.start - 1], mn!("SAVE"))
            && (instructions
                .get(copy.save + 1)
                .is_some_and(|after| is(after, mn!("PUSH")))
                || operand_follows(instructions, copy.save + 1, flag));
        if again {
            self.recast.insert(offset);
            return true;
        }
        match (store, next) {
            (None, Some(constant)) => *self.folded.entry(constant).or_default() += 1,
            // An element takes all its value's copies before its
            // store, the copy after it is the next statement's
            // fold, `TAK; CLR; A L 6.1; SAVE; T #arr[2]; SAVE; L
            // W#16#3` for `arr[2] := DINT_TO_INT(d MOD e); w :=
            // INT_TO_WORD(3)` (oracle lift633c FC1311, FC1312); a
            // variable takes its outermost after it (FC13124):
            // the stored cell tells them apart. A store no copy
            // comes right before takes the one after as its own,
            // a narrowing's, `TAK; T #si; CLR; A L 22.1; SAVE; L
            // 255; +I` for `si := DINT_TO_INT(ROUND(r)); o := (si
            // + 255) MOD o` (oracle lift489 FB11334).
            (Some(store), Some(constant))
                if store > 0 && is(&instructions[store - 1], mn!("SAVE")) =>
            {
                self.shared.insert(constant, instructions[store].offset);
            }
            _ => {}
        }
        true
    }

    /// The copy of a value no earlier copy tells of: a conversion's, a shared
    /// constant's, a DB word's, a word logic's or a folded function's.
    fn last_resort(
        &mut self,
        instructions: &[Instr],
        flag: &Operand,
        copy: &Copy,
        value: usize,
        offset: usize,
    ) {
        let store = self.store_before(instructions, copy.start, flag);
        if recasts(instructions, value, copy, store, flag) {
            self.recast.insert(offset);
        } else if narrowed_between(instructions, value, copy) {
            // The narrowing of the next statement owns it, not the
            // constant after: `L L#2; T #d; PUSH; ..; TAK; T LW 32;
            // CLR; A L 30.1; SAVE; L 1.500000e+00` for `d := 2;
            // FC20001(a := DINT_TO_INT(d), b := 1.5 / r, ..)` (the
            // pairwise fuzzer, seed 25's FC20010).
        } else if let Some(shared) = self.shared_with(instructions, value, copy.save) {
            if written_first(instructions, copy.save, shared.constant, flag) {
                self.shared_first.insert(shared.constant);
            }
            // Two stores that may each own the constant's copy,
            // `OW; T #w; A L 14.2; SAVE; L #d; T LD 16; CLR; A L
            // 14.2; SAVE; L DW#16#3E8; L LD 16; OD` for `w := a OR
            // b; dw := DINT_TO_DWORD(DINT#1000) OR DINT_TO_DWORD(d)`
            // (oracle lift678 FC14838): one store keeps only one,
            // and the other copy went untold, so the block is
            // refused. A store that only stages the operand loaded back after
            // the constant is the conversion of that operand, whose copy the
            // types tell as they do optimized, `L #ixd; SAVE; L DW#16#3E8;
            // OD` (lift678 FC14837, FC14839 against FC14838): the first
            // store's copy is the constant's.
            if store
                .is_some_and(|store| stages_operand(instructions, &self.dropped, store, copy.save))
            {
                return;
            }
            if self
                .shared
                .insert(shared.constant, shared.store)
                .is_some_and(|store| store != shared.store)
            {
                self.unplace(instructions[copy.save].offset);
            }
        } else if store.is_none()
            && let Some(constant) = call_constant(instructions, value, copy.save, flag)
        {
            self.shared.insert(constant, offset);
        } else if store.is_some() && loads_call_result(instructions, value) {
            self.conversion_calls.insert(offset);
            return;
        } else if loads_db_word(&instructions[value]) {
            self.absolute.insert(offset);
        } else if word_logic(&instructions[value]) {
            if self.word_logic_copy(instructions, flag, copy, offset) {
                return;
            }
        } else if store.is_none()
            && stores_flag_after_an_exit(instructions, copy.start, flag)
            && let Some(constant) = stored_constant(instructions, copy.save, flag)
        {
            *self.folded.entry(constant).or_default() += 1;
            return;
        }
        self.copied.insert(offset);
    }
    /// A word logic's value whose copy no conversion follows: the next
    /// statement's folded function, or the logic's own where nothing converts
    /// it.
    fn word_logic_copy(
        &mut self,
        instructions: &[Instr],
        flag: &Operand,
        copy: &Copy,
        offset: usize,
    ) -> bool {
        // The constant after the copy is a **new statement's fold**
        // when it is only stored, `XOD; T #tmpdw15; SAVE; L 10;
        // T DB20003.DBW 0` for `tmpdw15 := a XOR b; FB(a :=
        // ABS(10))` (oracle pr1123j FC23162, FC23164, FC23167;
        // FC21254's byte 516). A constant the logic's own value is
        // still operated on with is *this* statement's — `XOW;
        // SAVE; L 1; +I; ..; T #oi` for `WORD_TO_INT(wa XOR wb) +
        // 1` (oracle lift567 FC13312) — and the copy stays the
        // logic's, and the block refused where nothing converts it,
        // `OW; T #outw; SAVE; L #inwa` (lift627 FC1191).
        // A store narrower than the logic is no conversion without code:
        // WORD_TO_BYTE has code (its mask check, copied on its own), so the
        // copy after the store and before a constant that is only stored is
        // that constant's fold, as for any other store. Compiled both
        // ways, `rec.mbyte := WORD_TO_BYTE(wa OR wb)` and `WORD_TO_BYTE(wa)
        // OR WORD_TO_BYTE(wb)`: `T #rec.mbyte; SAVE; L DW#16#3E8` with
        // `oxdw := DINT_TO_DWORD(DINT#1000)` after it, `T #rec.mbyte; L
        // #iyd_dw` with a variable (oracle lfold1204 FC39200-FC39205,
        // FC39220-FC39223; lift677 FC14669, seed 79's FC20117).
        let folded = stored_next(instructions, copy.save, flag);
        if let Some(constant) = folded {
            *self.folded.entry(constant).or_default() += 1;
            return true;
        }
        self.logic.insert(offset);
        false
    }

    /// Whether `copy` is an inner conversion's whose value unoptimized code
    /// stages and loads back ([`restages`]); it goes before the reload, where
    /// a statement's first copy would, so it is asked first.
    fn restaged(&mut self, instructions: &[Instr], copy: &Copy, flag: &Operand) -> bool {
        let Some(store) = self.store_before(instructions, copy.start, flag) else {
            return false;
        };
        let Some(value) = self.copied_after(instructions, copy.start, flag) else {
            return false;
        };
        // A negation's value is staged for a conversion like a sum's: `NEGD;
        // ..; T LD 38; L LD 38; T LD 38; CLR; A L 36.1; SAVE` for
        // `DINT_TO_TIME(-rec.mdint) - ..` (oracle fz1125s1601 FB21068).
        let negation = [mn!("NEGI"), mn!("NEGD")]
            .iter()
            .any(|&op| is(&instructions[value], op));
        if !(recastable(&instructions[value]) || negation)
            || narrowed_between(instructions, value, copy)
            || !(restages(instructions, &self.dropped, store, copy.save)
                || stages_across(instructions, &self.dropped, store, copy.save)
                || stages_right(instructions, &self.dropped, store, copy.save)
                || stages_first(instructions, &self.dropped, store, copy.save, flag)
                || held_while_addressed(instructions, &self.dropped, store, copy.save))
            || operation(instructions, value)
                && stages_left(instructions, &self.dropped, store, copy.save)
            || !self.stored.insert(store)
        {
            return false;
        }
        self.recast.insert(instructions[store].offset);
        self.copied.insert(instructions[value].offset);
        true
    }

    /// The copy of the flag at `copy`, before a statement's first load,
    /// is a folded conversion's: it goes to the first constant of the
    /// statement not taken yet, before its store or jump, or once all
    /// are to the first again: `TRUNC(INT_TO_REAL(7))` is `SAVE; SAVE; L
    /// L#7; T #d` (oracle lift500 FC11572).
    fn fold(&mut self, instructions: &[Instr], copy: usize, flag: &Operand) {
        self.fold_apart(instructions, copy, flag, false);
    }

    /// [`Self::fold`] where `apart` lets a copy go to a constant that already
    /// has one, with code between them.
    fn fold_apart(&mut self, instructions: &[Instr], copy: usize, flag: &Operand, apart: bool) {
        // Again to a constant taken only right after its copy: copies
        // apart are functions of operands the compiler added up, `SET; =
        // L 20.1; A L 20.1; SAVE; ..; T LD 22; CLR; A L 20.1; SAVE; L
        // 7.000000e+00` for `INT_TO_REAL(3) + (r + r) + INT_TO_REAL(4)`
        // (oracle lift545 FC13167).
        let follows = self
            .last_fold
            .is_some_and(|last| (last + 1..copy).all(|index| copying(&instructions[index], flag)));
        self.last_fold = Some(copy);
        if let Some(offset) = self.pick(instructions, copy)
            && (follows || apart || !self.folded.contains_key(&offset))
        {
            *self.folded.entry(offset).or_default() += 1;
            if written_first(instructions, copy, offset, flag) {
                self.first.insert(offset);
            }
        } else if !self.after_term(instructions, copy, flag) {
            self.unplace(instructions[copy].offset);
        }
    }

    fn unplace(&mut self, offset: usize) {
        self.unplaced = self.unplaced.or(Some(offset));
        self.unplaced_copies = self.unplaced_copies.saturating_add(1);
    }

    /// Whether the further copy at `copy` after the store at `store`, which
    /// no constant of the next statement takes, is a conversion without
    /// code of the value ACCU1 still holds: `L #n; T #pw; SAVE; SAVE; ITD`
    /// for `pw := INT_TO_WORD(n); x := a[WORD_TO_INT(pw)].r`, where `a[n]`
    /// copies once (oracle lift610 FC13863, FC13865, FC13866 against
    /// FC13864). Lowering tells by the types whether one is there.
    fn held_conversion(
        &mut self,
        instructions: &[Instr],
        store: usize,
        copy: usize,
        flag: &Operand,
    ) -> bool {
        if self.pick(instructions, copy).is_some() || self.after_term(instructions, copy, flag) {
            return false;
        }
        self.held
            .entry(instructions[store].offset)
            .or_default()
            .push(instructions[copy].offset);
        true
    }

    /// Whether the copy at `copy` follows a logic term saved in a local bit,
    /// inside a condition whose operands the types tell: `L #ti; = L 20.2;
    /// A L 20.1; SAVE; L #wv; TAK; ==I` for `.. OR wv = INT_TO_WORD(ti)`
    /// (oracle lift542 FC13152). A statement's store of a bit is no term:
    /// `= DBX 0.0; A L 18.1; SAVE; L #kidx; T #outwo8; SAVE` for `..;
    /// outwo8 := INT_TO_WORD(0) XOR INT_TO_WORD(kidx)` copies for a folded
    /// function the code no longer names (the pairwise fuzzer, seed 46's
    /// FB20048).
    fn after_term(&self, instructions: &[Instr], copy: usize, flag: &Operand) -> bool {
        (0..copy)
            .rev()
            .find(|&index| !self.dropped[index] && !copying(&instructions[index], flag))
            .is_some_and(|index| {
                is(&instructions[index], mn!("="))
                    && instructions[index].operand() != Some(flag)
                    && matches!(
                        instructions[index].operand(),
                        Some(Operand::Bit { area: Area::L, .. })
                    )
            })
    }

    /// The constant a fold copied at `copy` goes to ([`Self::fold`]).
    fn pick(&self, instructions: &[Instr], copy: usize) -> Option<usize> {
        let statement = self.statement_after(instructions, copy);
        // An element's address is no operand: `L #kidx; ITD; L L#1; -D; L
        // L#16; *D; LAR1; L LW [AR1,P#14.0]; ..; L 10; TAK; /I` copies for
        // the `10` of `ABS(10) / (arrv[kidx] MOD n)` (the pairwise fuzzer,
        // seed 40's FB20014).
        let constants: Vec<(usize, &Constant)> = statement
            .iter()
            .enumerate()
            .filter(|&(at, instruction)| is(instruction, mn!("L")) && !addresses(&statement, at))
            .filter_map(|(_, instruction)| Some((instruction.offset, constant(instruction)?)))
            .collect();
        let fresh = |(offset, _): &&(usize, &Constant)| !self.folded.contains_key(offset);
        // One a conversion gives first: `INT_TO_WORD(1) XOR (W#16#F0F0 OR
        // w)` copies for the `W#16#1` loaded after `W#16#F0F0` (oracle
        // lift508 FB11824).
        let given = constants
            .iter()
            .filter(fresh)
            .find(|(_, constant)| convertible(constant));
        given
            .or_else(|| constants.iter().find(fresh))
            .or(constants.first())
            .map(|&(offset, _)| offset)
    }

    /// The kept instructions of the statement after the copy at `copy`, up
    /// to its store or jump. A call's actuals staged in local cells, and
    /// the checks taken out, stay in it: `-R; JO ..; T LD 16; L 5; T LW
    /// 20; UC FC ..` for `FC(a := DINT_TO_INT(DINT#5), b := x - y)`
    /// (oracle lift509 FC11865); a store to a local no call follows ends
    /// it, as a FOR's step does (lift507 FC11791), unless the statement
    /// loads that cell back: unoptimized code stages an operand, `+R; JO
    /// ..; T LD 40; L 3.000000e+00; L LD 40; +R` for `INT_TO_REAL(3) +
    /// (a + b)` (lift502 FB11649), and an index for AR1, `*D; T LD 22;
    /// LAR1 LD 22` (lift653 FC1615).
    /// A kept jump landing starts a new statement, so a copy before it
    /// cannot own a constant after it (fz1119n279, the pairwise fuzzer's
    /// FB20318: `T #tmpin16; CLR; A L 22.1; SAVE; A7d4: L #tmpinres; L 22`).
    fn statement_after<'i>(&self, instructions: &'i [Instr], copy: usize) -> Vec<&'i Instr> {
        let landings = self.kept_targets(instructions);
        let kept = instructions[copy + 1..]
            .iter()
            .zip(&self.dropped[copy + 1..])
            .filter(|(instruction, dropped)| !**dropped && !is(instruction, mn!("SAVE")))
            .map(|(instruction, _)| instruction);
        let mut statement: Vec<&Instr> = Vec::new();
        let mut staged = Vec::new();
        for instruction in kept {
            if landings.contains(&(instruction.offset as i64)) {
                break;
            }
            if is(instruction, mn!("UC")) {
                return statement;
            }
            if is(instruction, mn!("T")) && local_offset(instruction).is_some() {
                staged.push(statement.len());
            } else if is(instruction, mn!("T"))
                || is(instruction, mn!("="))
                || instruction.jump_target().is_some()
            {
                break;
            }
            statement.push(instruction);
        }
        let reloaded = |at: usize| {
            statement[at + 1..].iter().any(|later| {
                (is(later, mn!("L")) || is(later, mn!("LAR1")))
                    && later.operand() == statement[at].operand()
            })
        };
        let end = staged.into_iter().find(|&at| !reloaded(at));
        statement.truncate(end.unwrap_or(statement.len()));
        statement
    }

    /// The store kept last before the copy at `copy`, if that is a store.
    /// The chain of a copy that feeds the end's lone `SAVE` is kept, `T
    /// #tw; CLR; A L 15.1; SAVE; SAVE; L 2.000000e+00; T #tr; SAVE; BE`
    /// (oracle lift539 FC13125): it is passed over with the copies.
    fn store_before(&self, instructions: &[Instr], copy: usize, flag: &Operand) -> Option<usize> {
        (0..copy)
            .rev()
            .find(|&index| !self.dropped[index] && !copying(&instructions[index], flag))
            .filter(|&index| is(&instructions[index], mn!("T")))
    }

    /// The instruction a copy of the flag at `copy` follows: right after
    /// a conversion inside an expression (lift139 FC 3518, `ITD; CLR; A
    /// L 0.1; SAVE; +D`), after the store of the statement's value when
    /// the conversion is all of it (lift140 FC 3529, `ITD; T #y; SAVE`),
    /// skipping the checks taken out, and the chain of a copy before the
    /// store kept for the block's end (`feeds_end`), `TAK; CLR; A L 6.1;
    /// SAVE; T #arr[2]; SAVE; L W#16#3; T #w; ..; BE` (oracle lift633c
    /// FC1311). A `CLR` a jump lands on is ABS's end, which owns the copy
    /// (`copies`, lift629r FC20048).
    fn copied_after(&self, instructions: &[Instr], copy: usize, flag: &Operand) -> Option<usize> {
        let landings = self.kept_targets(instructions);
        let chained = |index: usize| {
            copying(&instructions[index], flag)
                && !landings.contains(&(instructions[index].offset as i64))
        };
        let mut kept = (0..copy)
            .rev()
            .filter(|&index| !self.dropped[index] && !chained(index));
        let mut last = kept.next()?;
        // A store to a global DB opens it first, `OPN DB 1; T DBW 2`
        // (oracle lift552 FC13209); a value stored twice is the one loaded
        // before both, `L 5; T #outi; T #outj; SAVE; L L#7` (lift628 FC1201).
        while is(&instructions[last], mn!("T")) {
            let before = kept.next()?;
            last = if is_db_cell(&instructions[last]) && is(&instructions[before], mn!("OPN")) {
                kept.next()?
            } else {
                before
            };
        }
        Some(last)
    }

    /// The constant of the next statement that a copy after the store of
    /// `value` may as well be folded into: a conversion without code
    /// (INT_TO_WORD) copies the flag after the store, `+I; T #w; CLR; A
    /// L 0.1; SAVE` for `w := INT_TO_WORD(x + 2)`, and so does the next
    /// statement's folded one, the same code for `x := x + 2; w :=
    /// INT_TO_WORD(7) OR w` (oracle lift531 FC13049, FC13050). Only the
    /// types tell them apart ([`FlagHint::SharedCopy`](super::FlagHint::SharedCopy)). A value no
    /// function gives, a load or an operation, is asked about; a function's
    /// value (a widening, SQRT, a shift) owns its copy.
    fn shared_with(&self, instructions: &[Instr], value: usize, copy: usize) -> Option<Shared> {
        let mut kept = (value + 1..copy).filter(|&index| !self.dropped[index]);
        let mut store = kept.next()?;
        // A store to a global DB opens it first, `L LD 36; OPN DB 11630;
        // T DBD 8` (as in copied_after).
        if is(&instructions[store], mn!("OPN")) {
            store = kept.next().filter(|&at| is_db_cell(&instructions[at]))?;
        }
        // A store to a local cell stages an operand, `L #dbn; T LW 4` for
        // WORD_TO_BLOCK_DB (lift243 FC 3963).
        // A store to the cell a call passes stages its actual, whose type
        // is the formal's (lift537 FC13110).
        // A declared TEMP shares only a whole copy, `T #tw; CLR; A L 20.1;
        // SAVE; L DW#16#4` (oracle lift546 FC13171); a lone `SAVE` after it
        // is the stored value's conversion, `L DBW 0; T #n; SAVE; ITD` for
        // `n := WORD_TO_INT(DB1.DW[0])` before an index `a[n]` (oracle
        // lift612 FC13874, FlagHint::AbsoluteWord), and a cell an indirect
        // operand reads stages a block number, `T LW 22; A L 20.1; SAVE; ..;
        // OPN DB [LW 22]` (both found on corpus blocks). A lone `SAVE` with
        // another after it is the next statement's folds where RLO still
        // holds the flag, `T #ti; SAVE; SAVE; L DW#16#30` for `ti := ia; od
        // := SHL(IN := DINT_TO_DWORD(DINT#3), N := 4)`, and so after an
        // element, `T #arrv[1]` (oracle lift562 FC13280-FC13284, lift480
        // FC11190).
        let whole = copy > 0 && is(&instructions[copy - 1], mn!("A"))
            || instructions
                .get(copy + 1)
                .is_some_and(|next| is(next, mn!("SAVE")));
        let named = is(&instructions[store], mn!("T"))
            && match local_offset(&instructions[store]) {
                None => true,
                Some(cell) => {
                    whole && !read_indirectly(&instructions[store + 1..], cell)
                        || stages_actual(instructions, &self.dropped, store)
                }
            };
        // A jump that stays lands on a template's end, ABS's `TAK; JC b;
        // NEGI; ..; b: T #i` (oracle lift483 FB11229), which owns the copy.
        // One that lands on the value starts its statement, a loop's exit
        // `JU ..; e: L #dw; T #out; CLR; A L 28.1; SAVE; L DW#16#4` for
        // `out := dw; out := DINT_TO_DWORD(DINT#5 - DINT#1)` (oracle lift526
        // FC12996).
        let landings = self.kept_targets(instructions);
        let template = (value + 1..=store)
            .any(|index| landings.contains(&(instructions[index].offset as i64)));
        if !plain_value(&instructions[value]) || !named || template {
            return None;
        }
        Some(Shared {
            constant: self.pick(instructions, copy)?,
            store: instructions[store].offset,
        })
    }

    /// Where the jumps that stay land.
    fn kept_targets(&self, instructions: &[Instr]) -> BTreeSet<i64> {
        instructions
            .iter()
            .zip(&self.dropped)
            .filter(|(_, dropped)| !**dropped)
            .filter_map(|(instruction, _)| instruction.jump_target())
            .collect()
    }

    fn drop(&mut self, indices: impl IntoIterator<Item = usize>) {
        for index in indices {
            self.dropped[index] = true;
        }
    }

    /// Whether every jump that stays lands on an instruction that stays.
    /// The SAVE of the OK flag that a jump or a store reads right after it:
    /// an ENO read after a function, refused as EnoSaved (oracle lblk1204f).
    pub(super) fn eno_leftover(&self) -> &[usize] {
        &self.eno_leftover
    }

    pub(super) fn eno_read(&self) -> &[usize] {
        &self.eno_read
    }

    pub(super) fn preserves_jump_targets(&self, instructions: &[Instr]) -> bool {
        let landings = self.kept_targets(instructions);
        instructions
            .iter()
            .zip(&self.dropped)
            .filter(|(_, dropped)| **dropped)
            .all(|(instruction, _)| !landings.contains(&(instruction.offset as i64)))
    }
    /// What the checks found tell of the conversions, by the offset of the
    /// instruction each hint sits at.
    pub(super) fn hints(&self, instructions: &[Instr]) -> FlagHints {
        self.scanned_hints(instructions)
            .chain(self.named_hints())
            .collect()
    }

    /// The hints the code around the checks tells: the widenings no copy of
    /// the flag follows ([`FlagHint::ImplicitWidening`]) and a `*R` one
    /// does ([`FlagHint::Square`]).
    fn scanned_hints<'a>(
        &'a self,
        instructions: &'a [Instr],
    ) -> impl Iterator<Item = (usize, FlagHint)> + 'a {
        let implicit = instructions
            .iter()
            .filter(|instruction| {
                self.ok_flag && WIDENINGS.iter().any(|&widen| is(instruction, widen))
            })
            .map(|instruction| instruction.offset)
            .filter(|offset| !self.copied.contains(offset))
            .map(|offset| (offset, FlagHint::ImplicitWidening));
        let squares = instructions
            .iter()
            .filter(|instruction| {
                is(instruction, mn!("*R")) && self.copied.contains(&instruction.offset)
            })
            .map(|instruction| (instruction.offset, FlagHint::Square));
        implicit.chain(squares)
    }

    /// The hints the checks name by offset themselves.
    fn named_hints(&self) -> impl Iterator<Item = (usize, FlagHint)> + '_ {
        let real_to_int = self
            .real_to_int
            .iter()
            .map(|&offset| (offset, FlagHint::ExplicitRealToInt));
        let narrowed = self
            .narrowed
            .iter()
            .map(|&offset| (offset, FlagHint::Narrowed));
        let worded = self.worded.iter().map(|&offset| (offset, FlagHint::Worded));
        let day_time = self
            .day_time
            .iter()
            .map(|&offset| (offset, FlagHint::DayTime));
        let folded = self
            .folded
            .iter()
            .filter(|(offset, _)| !self.shared.contains_key(offset))
            .map(|(&offset, &functions)| {
                let first = self.first.contains(&offset);
                (offset, FlagHint::Folded { functions, first })
            });
        let shared = self.shared.iter().map(|(&offset, &store)| {
            let functions = self.folded.get(&offset).copied().unwrap_or(0);
            let first = self.shared_first.contains(&offset);
            (
                offset,
                FlagHint::SharedCopy {
                    store,
                    functions,
                    first,
                },
            )
        });
        let recast = self.recast.iter().map(|&offset| (offset, FlagHint::Recast));
        let saves_flag = self.saves_flag.map(|offset| (offset, FlagHint::SavesFlag));
        let unplaced = self.unplaced.map(|offset| {
            let copies = self.unplaced_copies;
            (offset, FlagHint::Unplaced { copies })
        });
        let dead_index = self.dead_index.map(|offset| (offset, FlagHint::DeadIndex));
        let eno_read = self
            .eno_read()
            .iter()
            .map(|&offset| (offset, FlagHint::EnoRead));
        let folded_elements = self
            .folded_elements
            .iter()
            .map(|(&offset, &element)| (offset, FlagHint::FoldedElement(element)));
        let held = self.held.iter().map(|(&store, copies)| {
            let functions = u8::try_from(copies.len()).unwrap_or(u8::MAX);
            let copy = copies.first().copied().unwrap_or(store);
            (store, FlagHint::HeldConversions { functions, copy })
        });
        let absolute = self
            .absolute
            .iter()
            .map(|&offset| (offset, FlagHint::AbsoluteWord));
        let logic = self
            .logic
            .iter()
            .map(|&offset| (offset, FlagHint::LogicCopy));
        let conversion_calls = self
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
                self.eno_leftover()
                    .iter()
                    .map(|&offset| (offset, FlagHint::EnoLeftover)),
            )
            .chain(folded_elements)
            .chain(held)
            .chain(absolute)
            .chain(logic)
            .chain(conversion_calls)
            .chain(
                self.codeless
                    .iter()
                    .map(|(&offset, &copy)| (offset, FlagHint::Codeless(copy))),
            )
    }

    #[cfg(test)]
    pub(super) fn folded_map(&self) -> &BTreeMap<usize, u8> {
        &self.folded
    }

    #[cfg(test)]
    pub(super) fn copied_offsets(&self) -> &BTreeSet<usize> {
        &self.copied
    }

    #[cfg(test)]
    pub(super) fn codeless_copies(&self) -> &BTreeMap<usize, CodelessCopy> {
        &self.codeless
    }
}

/// Whether the copies of the flag from `start` open a statement, where
/// no conversion before can own them: right after the prologue, after a
/// jump, or at a landing after a statement's end, `JU ..; A7d0: CLR; A L
/// 0.1; SAVE; L #x; L 4; <I` for `WHILE x < DINT_TO_INT(DINT#4)` (oracle
/// lift500 FC11581). After a store the copy can be the stored
/// conversion's, `L #d; T #i; SAVE` for `i := DINT_TO_INT(d)`, and is
/// left to it.
fn opens_statement(
    instructions: &[Instr],
    start: usize,
    flag: &Operand,
    lands: &impl Fn(usize) -> bool,
) -> bool {
    let mut first = start;
    // Unoptimized code copies each folded function right after the
    // prologue, `SET; = L 20.1; A L 20.1; SAVE; CLR; A L 20.1; SAVE; L
    // #ix` for `WORD_TO_INT(INT_TO_WORD(3)) + (ix + ix)` (oracle lift545
    // FC13170).
    let copy_before = |at: usize| {
        let instruction = &instructions[at];
        is(instruction, mn!("A"))
            && instruction.operand() == Some(flag)
            && is(&instructions[at + 1], mn!("SAVE"))
    };
    while first > PROLOGUE
        && (is(&instructions[first - 1], mn!("SAVE")) && !lands(first)
            || copy_before(first - 1) && !lands(first - 1))
    {
        first -= 1;
    }
    if first >= PROLOGUE + 2
        && is(&instructions[first - 2], mn!("CLR"))
        && is(&instructions[first - 1], mn!("A"))
    {
        first -= 2;
    } else {
        // Nested statements that end together land one CLR each, `= #b;
        // c: CLR; d: CLR; A L 28.1; SAVE; L 1` (lift509 FB11875).
        while first > PROLOGUE && is(&instructions[first - 1], mn!("CLR")) && lands(first - 1) {
            first -= 1;
        }
    }
    // A global DB's load opens it first, `SAVE; OPN DB 11860; L DBD 8`
    // (oracle lift509 FC11865).
    let after = instructions[start..].iter().find(|instruction| {
        ![mn!("SAVE"), mn!("CLR"), mn!("A"), mn!("OPN")]
            .iter()
            .any(|&mnemonic| is(instruction, mnemonic))
    });
    let loads = after.is_some_and(|instruction| is(instruction, mn!("L")));
    // ABS lands on its copy after a NEGI, `b: CLR; A L 0.1; SAVE` (oracle
    // lift485 FC11277), SHR after its error exit, `c: CLR; = L 8.1; b:
    // CLR; A L 8.1; SAVE; L W#16#FF; AW` (lift142h FC 3543): a landing
    // opens one only after a statement's end.
    let before = &instructions[first - 1];
    let stored = is(before, mn!("T")) || is(before, mn!("=")) && before.operand() != Some(flag);
    // A BOOL assignment ends a statement no conversion before owns, `A
    // #b; = #b; A L 14.1; SAVE; ..; L 5` for `b := b; .. a :=
    // DINT_TO_INT(DINT#5)` (oracle lift509 FC11865).
    let assigned = is(before, mn!("=")) && before.operand() != Some(flag);
    let stored = lands(first) && stored || assigned;
    // A variable stored back unchanged converts nothing, `L #w; T #w;
    // CLR; A L 32.1; SAVE; L 7; T LW 34; L 3.000000e+00` for a call with
    // `b := INT_TO_REAL(3)` (oracle lift501 FC11593).
    let restored = first >= PROLOGUE + 2
        && is(before, mn!("T"))
        && is(&instructions[first - 2], mn!("L"))
        && instructions[first - 2].operand() == before.operand();
    // A RETURN ends the statement before a landing, `JCN b; A L 40.1;
    // SAVE; BEU; b: CLR; A L 40.1; SAVE; L 0` for `IF .. THEN RETURN;
    // END_IF; i := DINT_TO_INT(DINT#1000 MOD DINT#5)` (lift499 FC11535).
    let returned = lands(first) && is(before, mn!("BEU"));
    loads && (first == PROLOGUE || stored || restored || returned || before.jump_target().is_some())
}

/// Whether the instruction at `value` loads a call's result: a local word
/// or double word right after the `UC`, or after the `LAR2` an FB restores
/// its instance address with (mega upload FB92, FC291).
fn loads_call_result(instructions: &[Instr], value: usize) -> bool {
    let local = matches!(
        instructions[value].operand(),
        Some(Operand::Local {
            width: Width::Word | Width::Dword,
            ..
        })
    );
    let call = match value.checked_sub(1).map(|at| &instructions[at]) {
        Some(before) if is(before, mn!("LAR2")) => value.checked_sub(2),
        _ => value.checked_sub(1),
    };
    let unconditional = |at: usize| {
        matches!(
            instructions[at].kind,
            InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fc,
                    ..
                },
                ..
            }
        )
    };
    is(&instructions[value], mn!("L")) && local && call.is_some_and(unconditional)
}

/// The ABS right before the copy chain at `start`, past the stores of an
/// RLO staged after it.
fn abs_before(instructions: &[Instr], start: usize) -> Option<usize> {
    (0..start)
        .rev()
        .find(|&at| !is(&instructions[at], mn!("=")))
        .filter(|&at| at + 1 < start && is(&instructions[at], mn!("ABS")))
}

/// Whether the copy chain at `start` follows an error exit's landing (`= L
/// n.1`) whose own operation is no `NEGI`.
///
/// `NEGI` is ABS's sign flip, and the copy after its landing is that
/// template's, not a fold's: `A7dd: L #inin6; L W#16#0; >=I; TAK; JC I020;
/// NEGI; JO I021; JU I020; I021: CLR; = L 32.1; I020: CLR; A L 32.1; SAVE;
/// L 2` for `ABS(inin6) - FC20001(a := 2, ..)` (oracle fz1119n231 FC20520;
/// the same after an `*I`, fz1120s1191 FC21087 `ABS(tmpin18) * FC20001(a :=
/// 0, ..)`). The same chain after a product's `*D` is a folded function's:
/// `I014: L L#16; *D; JO I015; JU I016; I015: CLR; = L 26.1; I016: CLR; A L
/// 26.1; SAVE; L 255` for `FC20001(a := ABS(255), ..)` (fz1119n823 FC20303;
/// the probe's twin, oracle pr1123a FC23230).
fn stores_flag_after_an_exit(instructions: &[Instr], start: usize, flag: &Operand) -> bool {
    let mut kept = instructions[..start]
        .iter()
        .rev()
        .filter(|instruction| !copying(instruction, flag));
    if !kept
        .next()
        .is_some_and(|instruction| is(instruction, mn!("=")) && instruction.operand() == Some(flag))
    {
        return false;
    }
    // Back over the exit's `JU`/`CLR` to the operation the `JO` tests.
    !kept.take(3).any(|instruction| is(instruction, mn!("NEGI")))
}

/// The constant the copy at `copy` is the folded function of: the load right
/// after the copy chain, where the statement stores that constant.
///
/// A statement that opens with a constant copies no flag of its own: `itmp1
/// := ain1 + 255` is `L #ain1; L 255; +I` with no copy where `itmp1 := ain1 +
/// ABS(255)` has one, and `aout1 := 255` is `L 255; T #aout1` (oracle
/// pr1123a FC23218 against FC23227, FC23228, FC23234, FC23239). A constant an
/// operation takes is that operation's own conversion instead, `L L#3; TAK;
/// T LD 30; TAK; L #tmpdi16; *D` for `TRUNC(inre3) / (3 * tmpdi16)` (the
/// pairwise fuzzer, seed 51's FC20045), and `SIN(inre4) +
/// DINT_TO_REAL(DINT#5)` keeps its `L 5` after the `SIN` (oracle lift505
/// FC11765). A constant no conversion gives back names no function, `SAVE;
/// L -5.000000e-01` for `COS(INT_TO_REAL(x))` (pr1123a FC23216 `ABS(-3.5)`
/// is `SAVE; L 3.500000e+00`).
fn stored_constant(instructions: &[Instr], copy: usize, flag: &Operand) -> Option<usize> {
    let loaded = loaded_next(instructions, copy, flag)?;
    let at = instructions
        .iter()
        .position(|instruction| instruction.offset == loaded)?;
    if !convertible(constant(&instructions[at])?) {
        return None;
    }
    let mut rest = instructions[at + 1..]
        .iter()
        .filter(|instruction| !(is(instruction, mn!("SAVE")) || is(instruction, mn!("TAK"))));
    if !is(rest.next()?, mn!("T")) {
        return None;
    }
    (!rest.next().is_some_and(|next| is(next, mn!("L")))).then_some(loaded)
}

/// Whether `instruction` belongs to a chain that copies `flag` to BR.
fn copying(instruction: &Instr, flag: &Operand) -> bool {
    is(instruction, mn!("CLR"))
        || is(instruction, mn!("SAVE"))
        || (is(instruction, mn!("A")) && instruction.operand() == Some(flag))
}

/// The SAVE at `at` is a call's constant EN, not a copy of the flag: RLO
/// = 1 saved right before an FC's `UC`, past an FB's `TAR2` of its
/// instance base, for `EN := TRUE` (`SET; SAVE` with Scl_SetOKFlag, the
/// prologue's RLO bare without: no bit operation since), and `CLR; SAVE;
/// JU m` over the call for `EN := FALSE` (oracle en1128a FC30401, FC30402,
/// FC30409, FC30410, FB30405, FB30406; megaupl2 FC283). A copy reads the
/// flag first, also when loads come between: `CLR; A L 8.1; SAVE; L #dv;
/// DTR; T LD 12; SAVE; UC ..` (lift537 FC13111).
fn en_constant(instructions: &[Instr], at: usize) -> bool {
    let Some(last) = instructions[..at].last() else {
        return false;
    };
    let mut next = at + 1;
    if instructions
        .get(next)
        .is_some_and(|jump| is(jump, mn!("JU")))
    {
        if !is(last, mn!("CLR")) {
            return false;
        }
        next += 1;
    } else if !is(last, mn!("SET")) && instructions[PROLOGUE.min(at)..at].iter().any(touches_rlo) {
        return false;
    }
    let mut after = instructions[next..]
        .iter()
        .filter(|instruction| !is(instruction, mn!("TAR2")));
    let Some(call) = after.next() else {
        return false;
    };
    // A lone SAVE after the flag's store is a folded conversion's copy
    // (lift489 FC11350); only an explicit `SET` makes the RLO an EN.
    if is(call, mn!("L")) {
        return is(last, mn!("SET")) && function_of(call, &mut after);
    }
    matches!(
        &call.kind,
        InstrKind::BlockCall {
            conditional: false,
            block: Operand::Block {
                kind: BlockKind::Fc,
                ..
            },
            ..
        }
    )
}

/// The code after a constant EN's SAVE is a standard function of one REAL,
/// `L #x; SQRT` (also EXP, LN, SIN, COS, TAN, ASIN, ACOS, ATAN, ABS) or SQR,
/// `L #x; L #x; *R` and `L #x; PUSH; *R` (oracle lcall1204 FC31001, FB31003).
fn function_of<'a>(load: &Instr, rest: &mut impl Iterator<Item = &'a Instr>) -> bool {
    let Some(next) = rest.next() else {
        return false;
    };
    let unary = [
        mn!("SQRT"),
        mn!("EXP"),
        mn!("LN"),
        mn!("SIN"),
        mn!("COS"),
        mn!("TAN"),
        mn!("ASIN"),
        mn!("ACOS"),
        mn!("ATAN"),
        mn!("ABS"),
    ];
    if unary.iter().any(|&op| is(next, op)) {
        return true;
    }
    let twice = (is(next, mn!("L")) && next.operand() == load.operand()) || is(next, mn!("PUSH"));
    twice && rest.next().is_some_and(|product| is(product, mn!("*R")))
}

/// Whether `instruction` may leave RLO other than it found it: a bit
/// operation, a comparison, a jump or a call. Loads, stores, arithmetic
/// and conversions do not.
fn touches_rlo(instruction: &Instr) -> bool {
    let Some(mnemonic) = instruction.mnemonic() else {
        return true;
    };
    let text = mnemonic.text();
    matches!(
        text,
        "A" | "AN"
            | "O"
            | "ON"
            | "X"
            | "XN"
            | "="
            | "S"
            | "R"
            | "SET"
            | "CLR"
            | "SAVE"
            | "NOT"
            | "FP"
            | "FN"
            | "A("
            | "AN("
            | "O("
            | "ON("
            | "X("
            | "XN("
            | ")"
    ) || text.starts_with(['=', '<', '>', 'J'])
}

/// Whether the copy at `copy` follows the store of a BYTE_, WORD_ or
/// DWORD_TO_BOOL, `SRW 1; CLR; A <>0; = #x; A L 0.3; SAVE`: the copy is the
/// conversion's own, not a fold of a constant the next statement loads, which
/// `DINT_TO_REAL(i) / 2.0` after it would otherwise take (`DINT_TO_REAL(2)`,
/// oracle lblk1204d FC37107; mega11 FC225).
fn bool_stored_before(instructions: &[Instr], copy: usize) -> bool {
    let Some(start) = copy.checked_sub(4) else {
        return false;
    };
    let [shift, clear, test, store] = &instructions[start..copy] else {
        return false;
    };
    is(shift, mn!("SRW")) && is(clear, mn!("CLR")) && is(test, mn!("A")) && is(store, mn!("="))
}

/// The standard functions whose result a store leaves the RLO behind
/// (oracle lblk1204h: SQRT, LN, EXP, ABS, RND, TRUNC).
const STD_FUNCTIONS: [Mnemonic; 6] = [
    mn!("SQRT"),
    mn!("LN"),
    mn!("EXP"),
    mn!("ABS"),
    mn!("RND"),
    mn!("TRUNC"),
];

/// Whether nothing between the prologue and `at` sets the RLO: loads,
/// stores, conversions and functions only, so the RLO read at `at` is the
/// prologue's `SET`, which a source expression cannot be (a block with
/// logic before it stores that logic's result, lift477 FC11072).
fn prologue_rlo_left(instructions: &[Instr], at: usize) -> bool {
    let quiet = [
        mn!("L"),
        mn!("T"),
        mn!("="),
        mn!("SAVE"),
        mn!("ITD"),
        mn!("DTR"),
    ];
    instructions[PROLOGUE..at].iter().all(|instr| {
        quiet.iter().any(|&known| is(instr, known))
            || STD_FUNCTIONS.iter().any(|&known| is(instr, known))
    })
}

/// The instructions that read the RLO the prologue's `SET` left, with the OK
/// option off: `=`, `JC`, `JCN` and `NOT` while nothing since has set it
/// (loads, stores, conversions, functions and arithmetic do not). The
/// compiler drops the `A BR` of ENO there, so what they read is the source's
/// ENO, not the constant TRUE (oracle lq18a opt=y FC44004-FC44009, lblk1204h
/// FC37527, FC37528). A `NOT`, a jump or any other instruction ends the run:
/// the RLO is no longer the prologue's.
///
/// A bare `=` alone is also what `x := TRUE` compiles to, right after the
/// prologue (oracle lift809 FB25482, real projects), so a run counts only
/// when it holds a read TRUE cannot be: a `NOT` or a jump (an `IF TRUE` is
/// folded away), or a store to a temp bit that the next instruction reads
/// with `A`, `O` or `X` (`TRUE AND b` is folded to `b`). Then every read of
/// the run is ENO. A second store spoils it: `ab := TRUE; cb := ab AND x`
/// and `ab := TRUE; IF ab THEN` compile to the same bare `= #ab; = L 12.2; A
/// L 12.2` and `= #ab; JCN` (oracle lift644 FC1425, FC1430, lift606 FB13813),
/// a temp's store and a staging bit looking alike, so only the first read
/// of the run counts and `done := ENO; IF ENO` (lq18a FC44008) stays refused.
fn entry_rlo_readers(instructions: &[Instr]) -> Vec<usize> {
    let quiet = [
        mn!("L"),
        mn!("T"),
        mn!("ITD"),
        mn!("DTR"),
        mn!("TAK"),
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
        mn!("*R"),
        mn!("/R"),
        mn!("NEGR"),
    ];
    let mut proof = false;
    let mut spoiled = false;
    let mut stores = 0;
    let mut stored: Option<&Operand> = None;
    let mut readers = Vec::new();
    for instr in instructions.iter().skip(PROLOGUE) {
        if is(instr, mn!("=")) {
            readers.push(instr.offset);
            stored = instr.operand().filter(|operand| is_temp_bit(operand));
            stores += 1;
            spoiled |= stores > 1;
        } else if is(instr, mn!("JC")) || is(instr, mn!("JCN")) || is(instr, mn!("NOT")) {
            readers.push(instr.offset);
            proof = true;
            spoiled |= stores > 0;
            break;
        } else if instr.label.is_some()
            || !(quiet.iter().any(|&known| is(instr, known))
                || STD_FUNCTIONS.iter().any(|&known| is(instr, known)))
        {
            let logic = [mn!("A"), mn!("O"), mn!("X")]
                .iter()
                .any(|&read| is(instr, read));
            proof |= logic && stored.is_some() && stored == instr.operand();
            break;
        } else {
            stored = None;
        }
    }
    if proof && !spoiled {
        readers
    } else {
        Vec::new()
    }
}

/// Whether the operand is a bit of the temporaries, `L 0.2`.
fn is_temp_bit(operand: &Operand) -> bool {
    matches!(operand, Operand::Bit { area: Area::L, .. })
}

/// The jump that reads the RLO a store at `at` left, and the `SAVE` between
/// them to take out, for the three shapes of the source's `IF ENO` without a
/// flag copy; each its own guard, so one can be dropped alone:
/// - a standard function's store, `SQRT; T #r; JCN` (SetOK n, oracle
///   lblk1204h FC37527 and every third block);
/// - the store of a plain value, `L #i; T #o; JCN`, the compiler's
///   DINT_TO_INT without a check (SetOK n, lblk1204h FC37539, FC37551);
/// - ABS under SetOK y, which copies no flag: `ABS; T #r; SAVE; JCN`
///   (lbe1204a FC37303; lblk1204f FC37315), and a shift's `SHL`, `SLD 2; T
///   #d2; SAVE; JCN` (lbe1204a FC37307; lblk1204f FC37319).
fn leftover_jump(instructions: &[Instr], at: usize) -> Option<(usize, Option<usize>)> {
    let before = &instructions[at - 1];
    let jumps = |index: usize| {
        instructions
            .get(index)
            .is_some_and(|next| is(next, mn!("JC")) || is(next, mn!("JCN")))
    };
    let after_function = STD_FUNCTIONS.iter().any(|&known| is(before, known));
    let after_load = is(before, mn!("L"));
    if (after_function || after_load) && jumps(at + 1) {
        return Some((at + 1, None));
    }
    let saved_abs = (is(before, mn!("ABS")) || is(before, mn!("SLD")))
        && instructions
            .get(at + 1)
            .is_some_and(|next| is(next, mn!("SAVE")))
        && jumps(at + 2);
    saved_abs.then_some((at + 2, Some(at + 1)))
}

/// Whether the copy of the flag at `at` is read right after it: by a jump,
/// by a `NOT` before one, or by a store of BR. That is the source's `IF ENO
/// THEN`, `IF NOT ENO THEN` or `done := ENO` after a function (oracle
/// lblk1204c FC37019, lblk1204f FC37312-FC37323): dropping the copy would
/// leave the read on the value before it, `NOT TRUE`.
fn reads_flag(instructions: &[Instr], at: usize) -> bool {
    match instructions.get(at + 1..) {
        Some([next, ..]) if is(next, mn!("NOT")) => instructions
            .get(at + 2)
            .is_some_and(|jump| is(jump, mn!("JC")) || is(jump, mn!("JCN"))),
        Some([next, ..]) => [mn!("JC"), mn!("JCN"), mn!("=")]
            .iter()
            .any(|&read| is(next, read)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::{
        BlockKind, InstrKind, Jump, Mnemonic, ParamArea, ParamDescriptor, ParameterRef,
        ParameterSection, Width,
    };

    fn op(offset: usize, mnemonic: Mnemonic, operand: Option<Operand>) -> Instr {
        Instr {
            offset,
            bytes: vec![0, 0],
            label: None,
            kind: InstrKind::Op { mnemonic, operand },
        }
    }

    #[test]
    fn statement_after_stops_at_kept_jump_landing() {
        let local = Operand::Cell {
            area: Area::L,
            width: Width::Word,
            offset: 10,
        };
        let flag = Operand::Bit {
            area: Area::L,
            byte: 22,
            bit: 1,
        };
        let instructions = vec![
            op(
                0,
                mn!("JU"),
                Some(Operand::Jump(Jump::Relative { words: 5 })),
            ),
            op(2, mn!("T"), Some(local.clone())),
            op(4, mn!("CLR"), None),
            op(6, mn!("A"), Some(flag.clone())),
            op(8, mn!("SAVE"), None),
            op(10, mn!("L"), Some(local)),
            op(12, mn!("L"), Some(Operand::Const(Constant::Int(22)))),
            op(14, mn!(">I"), None),
        ];
        let checks = Checks::find(&instructions, &flag);
        assert!(checks.statement_after(&instructions, 4).is_empty());
    }

    /// The pairwise fuzzer, seed 728's FB20079: `outdw9 := DB20000.gdword
    /// AND DINT_TO_DWORD(DINT#5)` is `CLR; A L 10.1; SAVE; OPN DB 20000; L
    /// DBD 14; L DW#16#5; AD`. The constant's copy comes before the DB's
    /// `OPN`, which opens the DB of the load after it, so the DB operand is
    /// loaded first and the constant is the one written first. The same
    /// statement with the DB open already, fz1119n327's FB20171, is `L
    /// DW#16#5; L DBD 14; AD`.
    #[test]
    fn the_open_in_front_of_a_db_load_is_no_operand() {
        let flag = Operand::Bit {
            area: Area::L,
            byte: 10,
            bit: 1,
        };
        let instructions = vec![
            op(0, mn!("CLR"), None),
            op(2, mn!("A"), Some(flag.clone())),
            op(4, mn!("SAVE"), None),
            op(
                6,
                mn!("OPN"),
                Some(Operand::Block {
                    kind: BlockKind::Db,
                    number: 20000,
                }),
            ),
            op(
                8,
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Dword,
                    offset: 14,
                }),
            ),
            op(12, mn!("L"), Some(Operand::Const(Constant::Dword(5)))),
            op(16, mn!("AD"), None),
        ];
        // The load of `DBD 14` is the operand the code loads first, so the
        // constant is written first: no swap.
        assert!(!written_first(&instructions, 2, 12, &flag));
        // Code other than a load between them is the other operand's.
        let mut foreign = instructions.clone();
        foreign[4] = op(8, mn!("ITD"), None);
        foreign[5] = op(
            12,
            mn!("L"),
            Some(Operand::Cell {
                area: Area::Db,
                width: Width::Word,
                offset: 14,
            }),
        );
        assert!(written_first(&foreign, 2, 20, &flag));
    }

    /// A narrowing's second copy of the same load stages the call's actual,
    /// where the store after it writes that actual's cell: the pairwise
    /// fuzzer, seed 1231's FB20593, `outdw11 := DINT_TO_DWORD(indi3); inst(a
    /// := DINT_TO_INT(indi3))` is `L #indi3; T #outdw11; A L 28.1; SAVE;
    /// PUSH; AD DW#16#FFFF8000; JZ b; XOD DW#16#FFFF8000; JZ b; CLR; = L
    /// 28.1; b: TAK; CLR; A L 28.1; SAVE; T #inst.a`. The first copy went to
    /// the store, the second is the narrowing's, and the statement has no
    /// constant left, so the block was refused as FoldedFunction. Without a
    /// constant either way the copy is a fold the text cannot give, as
    /// oracle lift539 FC13125's `T #tw; CLR; A L 15.1; SAVE; SAVE; L
    /// 2.000000e+00` shows for a variable store.
    #[test]
    fn a_narrowings_second_copy_is_not_a_fold() {
        let flag = Operand::Bit {
            area: Area::L,
            byte: 28,
            bit: 1,
        };
        let instructions = narrowing(flag.clone());
        let checks = Checks::find(&instructions, &flag);
        assert!(checks.unplaced.is_none(), "the narrowing's copy is placed");
        assert!(checks.folded.is_empty(), "no constant for a fold");
        // A copy right after a load, no narrowing between, is the next
        // statement's folded function, which no constant here can take, or
        // a conversion of the value held after the store (oracle lift610
        // FC13863): the store at 2 is told, and with no conversion after
        // it lowering refuses the block (oracle lift539 FC13125's `T #tw;
        // CLR; A L 15.1; SAVE; SAVE; L 2.000000e+00` has its constant).
        let plain = vec![
            op(
                0,
                mn!("L"),
                Some(Operand::Parameter(ParameterRef::FcSlot {
                    slot: 3,
                    section: ParameterSection::In,
                })),
            ),
            op(
                2,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 12,
                }),
            ),
            op(4, mn!("A"), Some(flag.clone())),
            op(6, mn!("SAVE"), None),
            op(8, mn!("SAVE"), None),
            op(
                10,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Word,
                    offset: 4,
                }),
            ),
        ];
        let checks = Checks::find(&plain, &flag);
        assert!(checks.folded.is_empty(), "a fold with no constant");
        assert_eq!(checks.held.get(&2), Some(&vec![8]), "the held value's");
    }

    /// `L #indi3; T #outdw11; A L 28.1; SAVE; PUSH; AD DW#16#FFFF8000; JZ
    /// b; XOD DW#16#FFFF8000; JZ b; CLR; = L 28.1; b: TAK; CLR; A L 28.1;
    /// SAVE; T LD 4; UC FB 20002 {P#L 4.0}`, FB20593's `outdw11 :=
    /// DINT_TO_DWORD(indi3); inst(a := DINT_TO_INT(indi3))`.
    fn narrowing(flag: Operand) -> Vec<Instr> {
        let mut instructions = vec![
            op(
                0,
                mn!("L"),
                Some(Operand::Parameter(ParameterRef::FcSlot {
                    slot: 3,
                    section: ParameterSection::In,
                })),
            ),
            op(
                2,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 12,
                }),
            ),
            op(4, mn!("A"), Some(flag.clone())),
            op(6, mn!("SAVE"), None),
            op(8, mn!("PUSH"), None),
            op(
                10,
                mn!("AD"),
                Some(Operand::Const(Constant::Dword(0xFFFF_8000))),
            ),
            op(
                14,
                mn!("JZ"),
                Some(Operand::Jump(Jump::Relative { words: 6 })),
            ),
            op(
                16,
                mn!("XOD"),
                Some(Operand::Const(Constant::Dword(0xFFFF_8000))),
            ),
            op(
                20,
                mn!("JZ"),
                Some(Operand::Jump(Jump::Relative { words: 3 })),
            ),
            op(22, mn!("CLR"), None),
            op(24, mn!("="), Some(flag.clone())),
            op(26, mn!("TAK"), None),
            op(28, mn!("CLR"), None),
            op(30, mn!("A"), Some(flag.clone())),
            op(32, mn!("SAVE"), None),
            op(
                34,
                mn!("T"),
                Some(Operand::Cell {
                    area: Area::L,
                    width: Width::Dword,
                    offset: 4,
                }),
            ),
        ];
        instructions.push(Instr {
            offset: 38,
            bytes: vec![0xfb, 0x83],
            label: None,
            kind: InstrKind::BlockCall {
                conditional: false,
                block: Operand::Block {
                    kind: BlockKind::Fb,
                    number: 20002,
                },
                parameters: Some(vec![ParamDescriptor::Pointer {
                    area: ParamArea::V,
                    bit_address: 32,
                }]),
            },
        });
        instructions
    }

    /// The pairwise fuzzer, seed 735's FB20345: `L #x; A L 32.1; SAVE;
    /// SAVE; PUSH; +D` is `DINT_TO_TIME(x) + DINT_TO_TIME(x)`, the value
    /// converted on either side. `x + x` copies the flag once, `L #x; A L
    /// 32.1; SAVE; PUSH; +D`, and the conversion of the sum copies after
    /// the `+D`. So the lone copy before the `PUSH` is the other
    /// conversion's, not a folded constant.
    #[test]
    fn a_lone_copy_before_the_push_is_the_second_conversion() {
        let flag = Operand::Bit {
            area: Area::L,
            byte: 32,
            bit: 1,
        };
        let instructions = vec![
            op(0, mn!("SET"), None),
            op(2, mn!("SAVE"), None),
            op(4, mn!("="), Some(flag.clone())),
            op(6, mn!("L"), Some(Operand::Const(Constant::Dint(3)))),
            op(8, mn!("A"), Some(flag.clone())),
            op(10, mn!("SAVE"), None),
            op(12, mn!("SAVE"), None),
            op(14, mn!("PUSH"), None),
            op(16, mn!("+D"), None),
        ];
        let checks = Checks::find(&instructions, &flag);
        assert!(checks.recast.contains(&6), "the value's conversion");
        // One copy alone before the `PUSH` is the sum's own, not a second
        // conversion: `L #x; A L 32.1; SAVE; PUSH; +D` for `x + x`.
        let mut once = instructions.clone();
        once.remove(6);
        let checks = Checks::find(&once, &flag);
        assert!(!checks.recast.contains(&6), "a single copy");
    }
}
