//! The signs, what each tells and the reading that weighs them.
//!
//! Part of [`super`], which weighs every sign this finds.

use sclbench_mc7::{Interface, Width};

/// A shape of the code that tells `Scl_CreateDebugInfo`: each shows the
/// option on but [`DebugSign::SubtractedBound`], which shows it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DebugSign {
    /// A load right before a call, `L #c; UC FC 3884` for `cnt := c`
    /// (oracle lift223 FC 3886): of the 1670 blocks the oracle compiled, 8
    /// with the option have it and none without, which pass every value
    /// through the parameter list. A BOOL actual is read with `A` as a
    /// word's with `L`, `A #actual; UC FC 9101` (lift376 FC9100), and an FB
    /// saves AR2 between the load and the call, `L #t; TAR2 LD 18; UC FC
    /// 11460` for a TEMP actual the call is passed a pointer to (lift495
    /// FB11463, FB11464 without the option).
    LoadBeforeCall,
    /// The load of an ANY's actual right before its header, `L DB3883.DBW
    /// 14; L DW#16#10040001; T LD 18` (oracle lift226 FC 3898): the next
    /// load pushes it out of ACCU2 unused. Of 1857 oracle blocks, 17 of the
    /// 25 with the option have it and none of the 1832 without; a BOOL's
    /// is an `A`, `A #items[2]; L DW#16#10010001` (lift379 FC9400; of 2657
    /// blocks, 5 of the 173 with the option, none of the 2484 without).
    LoadBeforeAnyHeader,
    /// A load twice in a row before a store or another load, the dead
    /// reload of a call's result before the next statement loads it, `L
    /// #res; L #res; T #RET_VAL` (oracle lift230h FC 3914), `UC "LEN"; L
    /// #len1; L #len1; L #num; >I` (lift240h FB 3956): followed by a load,
    /// 3 of 40 oracle blocks with the option, none of the 1865 without. A
    /// reload of what a statement stored, `T #x; L #x` (lift222 FC 3879),
    /// does not tell: the code of `Scl_OptimizeObjectCode:='n'` reloads
    /// too (lift219 FC 3862).
    DoubleLoad,
    /// A reload of a variable the compiler holds in ACCU1 after its store
    /// (`Frame::held_after_store`), with nothing or only bit logic between:
    /// `T #sx; A #bb; A #bc; X #ba; = #bo; L #sx` for `sx := sx + 2; bo :=
    /// ba XOR (bb AND bc); oi := sx` (oracle lift577 FB13385-FB13388, a
    /// static; lift578 FC13393 and FC13397, a TEMP, the second with a BOOL
    /// TEMP written between); the optimized code without the option uses
    /// ACCU1 (FB13389-FB13392, FC13394, FC13398, FB13400). A STRUCT
    /// member is loaded again either way (lift578 FB13395, FB13396), and
    /// the unoptimized code reloads every variable. A comparison's second
    /// operand stays in ACCU1 too, past the comparison and a conditional
    /// jump: `L #sa; L #sb; <>I; JCN A7d0; L #sb; T #sa` for `IF sa <> sb
    /// THEN sa := sb` in an FB with the option, `JCN A7d0; T #sa` without,
    /// so with DINTs, REALs, `<`, another target and the result stored
    /// first, `bo := sa <> sb; sc := sb` (oracle lift591 FB13570-FB13591);
    /// an FC's in/out is loaded again either way (FC13568-FC13589). So
    /// is a load stored into another variable, `L #sa; T #sb; L #sa` for
    /// `sb := sa; r := sa MOD 7` with the option, `T #sb; L 7` without
    /// (oracle lift624b FC1161-FB1164). The
    /// lifter reads it, which knows the variables ([`kept_reload`]).
    KeptReload,
    /// The read of a call's output right after it ([`dead_reads`], oracle
    /// lift235h FB 3941).
    OutputRead,
    /// The accumulators swapped back and forth before a DINT division of a
    /// widened INT, `TRUNC; L #i; ITD; TAK; TAK; /D` (oracle lift480
    /// FB11165): of the 3451 optimized oracle blocks, 6 of the 198 with the
    /// option and none of the 3253 without.
    SwappedBack,
    /// A word logic's left operand taken back from ACCU2 for the next word
    /// logic, `L #x; L DW#16#FFFF; AD; TAK; OD` for `x OR (x AND
    /// 16#FFFF)` or `(x AND 16#FFFF) OR x`, which the code without the
    /// option has as `AD; OD` (oracle lift682 FC14930-FC14932 against
    /// FC14937-FC14939; the pairwise fuzzer, seed 89's FB20202): in the
    /// oracle runs only with the option.
    SharedSwap,
    /// A swap before a sum or a product of the value a store left in
    /// ACCU1 and a conversion's argument, `T #tm; L #dv; TAK; *I` for
    /// `tm * DINT_TO_INT(dv)` and `DINT_TO_INT(dv) * tm` alike: without the
    /// option both are `T #tm; L #dv; *I` (oracle lift724b FC16199-FC16201
    /// against FC16203-FC16205; the pairwise fuzzer, seed 748's FC20206,
    /// with bit logic between the store and the load).
    HeldSwap,
    /// The actuals of a call's outputs reloaded right after it, which the
    /// load of an output's staged cell pushes out of the accumulators
    /// unused: `UC FC 11321 {..P#L 50.0..}; LAR2 LD 46; L #tmpdi9; L LW 50;
    /// T #statin14` (oracle lift489 FB11323), and the function value's with
    /// an output's, `UC FC 11471 {..}; L #tmpin13; L #tmpdi11; L LW 26; T
    /// #outin5` (lift496 FC11476, lift498 FC11521). Of the 3505 optimized
    /// oracle blocks, 8 of the 210 with the option have it and none of the
    /// 3295 without, nor any of the 26 unoptimized ones.
    ReloadedActual,
    /// The reloaded actual stored in a cell nothing reads, `UC FC 1600
    /// {.., P#L 4.0, ..}; LAR2 LD 30; L #td; T LD 36; L LW 34; T #iy` for
    /// `iy := FC1600(.., o := td, ..)`, where the code without the option
    /// goes on with `L LW 34` (oracle lift653 FB1642, FC1644 against
    /// FB1647, FC1649; the pairwise fuzzer, seed 38's FB20003), also
    /// optimized for a STRUCT member's, `L #rec.mdint; T LD 16` (lift677
    /// FC14653, FB14661 against FC14654, FB14662; seed 82's FB20121).
    RestagedActual,
    /// An actual staged in the cell an FB then saves AR2 over before the
    /// call, `L #arrv[4]; T LW 38; TAR2 LD 38` (oracle lift492 FB11420,
    /// lift495 FB11461 for a TEMP actual the call is passed a pointer to):
    /// the store is dead. Of the 3521 optimized oracle blocks, 3 of the 221
    /// with the option have it and none of the 3300 without.
    ClobberedStage,
    /// A variable loaded and stored in a staging cell — one past the
    /// block's declared TEMPs — that the call right after it is not
    /// passed, in the code compiled without optimisation: `L #tv; T LW
    /// 16; UC FC 13100 {P#L 10.0, P#L 12.0, P#L 6.0, P#L 0.0, P#L 4.0}`
    /// for `io := tv`, where the code without the option calls at once
    /// (oracle lift536 FC13101-FC13104, recompiled as liftgate5280). Of
    /// the 4127 unoptimized oracle blocks, 149 of the 1434 with the option
    /// have it and none of the 2693 without (`tools/debug_signs.py`);
    /// optimized code stages such cells without the option too (28
    /// blocks), so it is not read there.
    /// A store into a declared TEMP is a statement's own assignment, not
    /// a stage of the call's actual, `L #inti4; T #tmpti17; UC FC 20001
    /// {P#L 20.0, P#L 4.0, ..}` for `tmpti17 := inti4; tmpinres :=
    /// FC20001(..)`; the store names the TEMP, so the sign reads the
    /// block's TEMP layout (`Temps` below; the pairwise fuzzer, seed
    /// 1191's FC20545).
    UnpassedStage,
    /// A local passed to a call by its own address and also copied into
    /// another cell the call is passed, which the call writes: `L #tmpin8;
    /// T LW 16; UC FC 11591 {P#L 10.0, P#L 12.0, P#L 16.0, P#L 18.0, P#L
    /// 4.0}` for `rec.mint := FC11591(.., io := tmpin8)`, where LW 16 is
    /// the RET_VAL and L 4.0 is `tmpin8` (oracle lift501 FC11622); the code
    /// without the option has no such copy (recompiled as liftgate5341).
    DeadCopyIn,
    /// An IF's JCN skips a `JU` to a `CLR` that only it reaches and that
    /// falls into the `JU`'s target, `JCN A7d4; JU A7d5; A7d4: CLR; A7d5: L
    /// #kidx` for `IF a XOR b THEN CONTINUE; END_IF` at the end of a FOR's
    /// body (oracle lift511 FB11963), where the code without the option
    /// jumps there directly. Of the 4623 oracle blocks, 15 of the 332 with
    /// the option and none of the 4291 without.
    ClearedSkip,
    /// A `CLR` after a `BEU` or a forward `JU`, which only one jump reaches
    /// and which falls into the target of another, `JCN A7d5; A L
    /// 4.1; SAVE; BEU; A7d5: CLR; A7d0: L 1` for `5: IF NOT ib THEN
    /// RETURN; END_IF;` as a CASE's last arm (oracle lift556 FC13248,
    /// FC13250; lift502 FC11661): the code without the option jumps to
    /// `A7d0` (FC13247, FC13249).
    ClearedLanding,
    /// A `CLR` where an IF ends, falling into the head of a WHILE or a
    /// REPEAT after it: `JCN A7d0; A #bb; = #bo; A7d0: CLR; A7d1: L #im`
    /// for `IF ba THEN bo := bb; END_IF; WHILE im < 10 DO ..`, also after
    /// ELSIF (oracle lift587 FC13478-FB13493, lift586 FB13473, FB13475):
    /// the code without the option jumps to the loop's head. A CASE's end
    /// there has the `CLR` either way (FC13498-FB13501), and so has a
    /// FOR's exit, after the FOR's `JU` back (lift140 FC3525). Likewise
    /// into a CASE's end without a `CLR` of its own, `A7d4: CLR; A7d0: L
    /// 4` for an IF with ELSIF as a CASE's only branch, and where a WHILE
    /// in the ELSIF ends the IF, after its `JU` back (lift677 FC14683,
    /// FC14677 against FC14684, FC14678; the pairwise fuzzer, seeds 79
    /// and 81: FC20042, FC20106).
    ClearedHead,
    /// A `CLR` where an IF in a CASE's last branch ends, right before the
    /// `CLR` of the CASE's end: `JCN A7d5; L 1; T #oi; A7d5: CLR; A7d0:
    /// CLR` for `2: IF bb THEN oi := 1; END_IF;` before `END_CASE`, also
    /// after ELSIF, in the ELSE and for an IF in an IF there (oracle
    /// lift592 FC13593, FB13595, FC13597, FB13599, FC13601, FB13603,
    /// FC13609, FB13611): the code without the option jumps to the CASE's
    /// end. An IF in another branch jumps there either way
    /// (FC13604-FB13607), so does a plain IF at the block's end
    /// (FC13612-FB13615), and a CASE's end before an IF's lands one `CLR`
    /// each either way (lift583 FC13426).
    StackedClear,
    /// A product with a constant 0 or a remainder by a constant 1, whose
    /// value is the constant 0: the optimized code folds them unless the
    /// option is on, `b + a * 0` is `L #a; L 0; *I; L #b; +I` with it and
    /// `L #b` without (oracle lift487 FC11290, FC11299; also `0 * a`, `a
    /// MOD 1` and their DINT forms; `a * 1`, `a + 0`, `a - 0` and `a / 1`
    /// fold either way). The code compiled without optimisation folds them
    /// as well, `rv := 0 * dv` is `L L#0; L #dv; *D; T #rv` with the option
    /// and `L L#0; T #rv` without (oracle lift536 FC13090, recompiled as
    /// liftgate5280): of the 121 unoptimized oracle blocks, 6 of the 33
    /// with the option have it and none of the 88 without. A REAL product
    /// with 0.0 is kept the same way (lift564, lift565; lift502 FB11667),
    /// also with its zero left in ACCU2 while the other operand is spilled
    /// (lift648 FC1481-FC1488).
    KeptZero,
    /// An identity kept after a computed operand, `+I; L 0; +I`, `L 0; -D`,
    /// `L 1.000000e+00; *R`, `L 1; /I` for `0 + (a + b)`, `(a + b) - 0`,
    /// `1.0 * (a + b)`, `(a + b) / 1`, either side: with the option all of
    /// INT, DINT and REAL in an FC and an FB, the OK flag set or not (oracle
    /// lift621 FC1121-FB1132), folded without it, optimized or not (lift620
    /// FC1101-FC1112). An identity on a block's own variable alone is
    /// folded either way, `0 + xa` is `L #xa`, a TEMP and an input alike;
    /// on a global DB member it is kept with the option, `L DB1170.DBD 4;
    /// L L#0; +D` for `DB1170.gdint + DINT#0`, `+I`, `+R` and `*D` too, in
    /// an FC and an FB (oracle lift625b FC1173, FB1174; folded in FC1171,
    /// FB1172). The fuzzer found both: a block with the option and only
    /// `0.0 + (e)` or `DINT_TO_INT(DB.gdint + DINT#0)` to show it
    /// recompiled without them. A word logic identity alike, `(wa AND wb)
    /// OR W#16#0`, `XOR` and `AND W#16#FFFF`, DWORD too; unoptimized code
    /// keeps them all with the option and stages the computed operand
    /// first, `AW; T LW 2; L LW 2; L W#16#0; OW` (oracle lift655
    /// FC14015-FC14024, FC14043-FC14052; folded without it, FC14001-FC14010,
    /// FC14029-FC14038; `wa OR W#16#0` either way, FC14027; the pairwise
    /// fuzzer found it, seed 45's FB20011).
    KeptIdentity,
    /// A bit an optimized FB assigned read again for the next statement,
    /// its source or its target, `A #xa; = #xq; L #wa; T #wt; A #xa` for
    /// `xq := xa; wt := wa; xq := xa AND xb`: without the option the
    /// RLO is spilled and reused, `= #xq; L #wa; T #wt; = L 2.2; A L 2.2;
    /// A #xb` (oracle lift658 FB14111-FB14120; lift657 FB14098, FB14102).
    /// An FC reads its formal again either way (lift657 FC14081-FC14096),
    /// and so does an FB a combination, `A #xa; A #xb; = #xq; ..; A #xa;
    /// A #xb` (lift658 FB14121, FB14122). The lifter reads it, which knows
    /// the instance's bits ([`reloaded_bit`]).
    ReloadedBit,
    /// A subscript's lower bound of zero added before the element's step,
    /// `ITD; L L#0; +D; L L#16; *D` (oracle lift221 FC 3875, FB 3877): the
    /// optimized code leaves a zero bound out (FC 3874, FB 3876).
    ZeroBound,
    /// A BOOL's step of 1 multiplied, `L L#1; *D` (oracle lift221 FC 3875):
    /// the optimized code leaves it out. It follows the bound, `ITD; L
    /// L#-5; +D; L L#1; *D` for `z[i]` of `ARRAY[5..20] OF BOOL`, which may
    /// also be subtracted, `ITD; L L#1; -D; L L#1; *D; L L#0; +D` of
    /// `ARRAY[1..20] OF BOOL` (oracle lift614 FB967, FB968, FC971; lift613
    /// FB953), or a multi-dimensional array's constant bit, `L L#16; *D; L
    /// L#7; +D; L L#1; *D` for `v[i, 7]` of `ARRAY[1..6, 0..15] OF BOOL`
    /// (lift613 FB951): without the option none of them has it (lift614
    /// FB976-FB980, lift613 FB955).
    StepOne,
    /// A lower bound below zero added before a step, `ITD; L L#-1; +D; L
    /// L#16; *D`: the option adds a bound as its negation, the optimized
    /// code subtracts it. Of a multi-dimensional array it may also be
    /// constant subscripts folded with the bound, scaled by the
    /// dimension's bits, `a[idx, 1]` of `ARRAY[1..3, 1..1] OF INT`, where
    /// the option scales by the elements of the inner dimensions and then
    /// by the element, `.. L L#1; *D; L L#0; +D; L L#16; *D` (oracle
    /// lift386 FC9804; lift376 FC9106, `items[idx, 2]`, `ITD; L L#-1; +D; L
    /// L#2; *D`): the lifter confirms it by the arrays it indexes.
    /// Unoptimized code stages the widened subscript and loads it back
    /// after the bound, `ITD; T LD 14; L L#-1; L LD 14; +D; ..; T LD 14; L
    /// LD 14; L L#16; *D`, where the code without the option subtracts,
    /// `ITD; T LD 14; L LD 14; L L#1; -D` (oracle lift559 FC13263, FC13264).
    NegativeBound,
    /// A subtracted bound, `ITD; L L#1; -D`, which tells the optimized
    /// code: of the 2657 oracle blocks, 347 of the 2484 without the option
    /// have it and none of the 173 with it, but where a step of 1 follows
    /// it ([`DebugSign::StepOne`]). The optimized code adds only
    /// the positive constant it folds constant subscripts into, `ITD; L
    /// L#2; +D; L L#16; *D` for `t[1, i]` of `ARRAY[0..1, 0..1]` (lift35
    /// FC 2305), or, for a BOOL, a constant without a step after it, `ITD;
    /// L L#-1; +D` for `tb[1, x]` (lift145 FC 3581); a sum at a lower bound
    /// may be zero or below, `g[1, idx]` of `ARRAY[1..2, 1..3]` as `ITD; L
    /// L#-1; +D; L L#64; *D` (lift389 FC9836).
    SubtractedBound,
    /// Jumps of the body's templates that only the option leaves
    /// unthreaded, read by the lifter rather than by the checks: the
    /// structure fits the code with the option and not without it (oracle
    /// lift513 FC12902, lift492 FC11408; lift501, lift505, lift511 too,
    /// each compiled with the option). Reported so that `debug_signs.py`
    /// holds it against the oracle's options like the others.
    UnthreadedJumps,
    /// A formal's AND, OR, XOR or subtraction with itself, read by the
    /// lifter of the lifted body: the code without the option folds it to
    /// the formal or to 0, `wv AND
    /// wv` in an FC computed as `L #wv; L #wv; AW` (oracle lift551
    /// FC13200-FC13205; folded without the option, lift550 FC13196,
    /// FC13197), `(wv AND wv)` in an FB as `L #wv; PUSH; AW` (lift551
    /// FB13207, lift508 FB11827; folded without, FB13206). A global DB's
    /// word or a TEMP STRUCT's member is computed without the option too,
    /// `L DB1.DBD 14; L DBD 14; AD` (lift447 FC10392), and so is a
    /// conversion's, `DINT_TO_DWORD(d) OR DINT_TO_DWORD(d)` (lift477
    /// FB11044, lift492 FC11428). `dv - dv`, `wv XOR wv` and `rv - rv`
    /// are `L #dv; L #dv; -D` with the option, `L #dv; PUSH; -D` in an
    /// optimized FB, and `L L#0` without it, optimized or not (oracle
    /// lift555 FC13235-FB13242, lift557 FC13251-FB13254). So are `(dx MOD
    /// dx)` and `(dx / dx)`, `L #dx; PUSH; MOD` in an FB with or without
    /// the parentheses, `L L#0` and `L L#1` without the option (oracle
    /// lift581 FB13412-FC13415, FB13416; lift582 FC13420-FB13422; lift509
    /// FB11872). A TEMP's too, unlike its STRUCT's member: `tw AND tw` is
    /// `L #tw; PUSH; AW` with the option in an FC and an FB, with or
    /// without the parentheses, and folded without it, optimized or not
    /// (oracle lift585 FC13440-FB13471, lift584 FC13429-FC13439; lift504
    /// FC11712).
    SelfOperation,
    /// A comparison of a value with itself that the option computed through
    /// ACCU2, `L #kv; PUSH; <I` for `kb := kv < kv` (oracle lift800 FB19117),
    /// where the code without the option loads the operand again (lift802
    /// FB19127 against FB19128) or is byte-identical (FC19103/FC19104). The
    /// four ordered comparisons reach this one; `=` and `<>` are
    /// [`DebugSign::SelfOperation`]'s already.
    PushedSelf,
    /// A comparison with TRUE, read by the lifter of the lifted body: an
    /// element's or a member's `= TRUE` stays a comparison with the option,
    /// spilled when the other operand is composite too, `sx[32] = TRUE AND
    /// sy[1] = TRUE` is `A #sx[32]; = L 0.2; A #sy[1]; A L 0.2`, and folded
    /// to `A #sx[32]; A #sy[1]` without it (oracle lift596 FB13675,
    /// FB13683; lift597 FB13688-FB13708). The lifter writes `= TRUE` only
    /// for optimized code ([`crate::exec`]); the TEMPs of an FC are bits of
    /// L too, so the code alone does not tell a spill from a TEMP (lift12
    /// FC1976, lift120 FC3366).
    ComparedTrue,
    /// A stored value the option carried in ACCU2 and took back with `TAK`
    /// for a commutative operation, `T #kv; L #kyc; BTI; TAK; +I` for `kv :=
    /// WORD_BCD_TO_INT(kxs); kr := kv + WORD_BCD_TO_INT(kyc)`; without the
    /// option the `TAK` is absent (oracle lift802 FB18645, FB18646). The
    /// lifter reads it, which knows whether the store's target is a variable
    /// the compiler holds: an FC's formal is not (see [`kept_reload`]).
    TakenForCommutative,
    /// A comparison's operand taken from ACCU2 by `TAK` instead of being
    /// loaded again, `T #kv; L #ky; TAK; ==R` (oracle lift801 FB18943).
    TakenForComparison,
    /// A comparison of two operands whose left one a comparison of the same
    /// operator has already loaded, which the option keeps in ACCU1 for the
    /// second comparison instead of loading it again: `L #kx; L #ky; ==R; =
    /// #kb; L #kx; TAK; ==R` against `L #kx; L #ky; ==R; = #kb; L #kx; L #ky;
    /// ==R` for `kb := kx = ky; kc := NOT (kx = ky)` (oracle lift802 FB19149
    /// against FB19150, lift801 FB19139 against FB19140). The stored result
    /// of the first comparison is no anchor: this is no `TAK` out of ACCU2
    /// after a store ([`DebugSign::TakenForComparison`]), but the left
    /// operand the comparison left there. Six blocks show it, all with the
    /// option and none of the 4291 without: lift800 FB19153, lift801
    /// FB19133, FB19139, FB19151, lift802 FB19131, FB19149.
    RecomputedOperand,
    /// A comparison's left operand taken back from ACCU2 for the next
    /// statement's store, `==I; = #ob; TAK; T #sw`, where the code without
    /// the option loads it again ([`super::words::taken_back`]).
    TakenBack,
    /// The returned temp of a call loaded again and dropped at the end of
    /// the block ([`super::calls::dead_result_load`]).
    DeadResultLoad,
    /// `SAVE; CLR; A BR; JCN` ([`super::calls::cleared_branch_test`]).
    ClearedBranchTest,
}

impl DebugSign {
    /// The sign as reports and scripts name it.
    pub fn name(self) -> &'static str {
        match self {
            DebugSign::LoadBeforeCall => "load_before_call",
            DebugSign::LoadBeforeAnyHeader => "load_before_any_header",
            DebugSign::DoubleLoad => "double_load",
            DebugSign::KeptReload => "kept_reload",
            DebugSign::OutputRead => "output_read",
            DebugSign::SwappedBack => "swapped_back",
            DebugSign::SharedSwap => "shared_swap",
            DebugSign::HeldSwap => "held_swap",
            DebugSign::ReloadedActual => "reloaded_actual",
            DebugSign::RestagedActual => "restaged_actual",
            DebugSign::ClobberedStage => "clobbered_stage",
            DebugSign::UnpassedStage => "unpassed_stage",
            DebugSign::DeadCopyIn => "dead_copy_in",
            DebugSign::ClearedSkip => "cleared_skip",
            DebugSign::ClearedLanding => "cleared_landing",
            DebugSign::ClearedHead => "cleared_head",
            DebugSign::StackedClear => "stacked_clear",
            DebugSign::KeptZero => "kept_zero",
            DebugSign::KeptIdentity => "kept_identity",
            DebugSign::ReloadedBit => "reloaded_bit",
            DebugSign::ZeroBound => "zero_bound",
            DebugSign::StepOne => "step_one",
            DebugSign::NegativeBound => "negative_bound",
            DebugSign::SubtractedBound => "subtracted_bound",
            DebugSign::UnthreadedJumps => "unthreaded_jumps",
            DebugSign::SelfOperation => "self_operation",
            DebugSign::PushedSelf => "pushed_self",
            DebugSign::ComparedTrue => "compared_true",
            DebugSign::TakenForCommutative => "taken_for_commutative",
            DebugSign::TakenForComparison => "taken_for_comparison",
            DebugSign::RecomputedOperand => "recomputed_operand",
            DebugSign::TakenBack => "taken_back",
            DebugSign::DeadResultLoad => "dead_result_load",
            DebugSign::ClearedBranchTest => "cleared_branch_test",
        }
    }

    /// A load or store the optimized code leaves out: it outweighs a
    /// subtracted bound.
    pub(super) fn kept(self) -> bool {
        !matches!(
            self,
            DebugSign::ZeroBound
                | DebugSign::StepOne
                | DebugSign::NegativeBound
                | DebugSign::SubtractedBound
        )
    }
}

/// The code a reading looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    Optimized,
    Unoptimized,
    /// The code without the checks, read again ([`Reading::or_stripped`]).
    Stripped,
    /// The same of unoptimized code, which tells no more than the other
    /// stripped reading (and not the BR test: FC37578-FC37580 of lblk1204h
    /// compiled without the option and without debug have it).
    StrippedUnoptimized,
}

impl Code {
    /// Whether `sign` tells in this code: a staged actual the call is not
    /// passed only without optimisation (the optimized code without the
    /// option has it, lift229 FC3906 among 28 oracle blocks), and a kept
    /// zero not where the checks are taken out.
    pub(super) fn tells(self, sign: DebugSign) -> bool {
        match sign {
            DebugSign::UnpassedStage => self == Code::Unoptimized,
            DebugSign::ClearedBranchTest => {
                !matches!(self, Code::Unoptimized | Code::StrippedUnoptimized)
            }
            DebugSign::KeptZero | DebugSign::KeptIdentity => {
                !matches!(self, Code::Stripped | Code::StrippedUnoptimized)
            }
            // the unoptimized code keeps a zero bound and a step of 1 of
            // an index, `ITD; L L#0; +D; L L#1; *D` (ZeroBound, StepOne)
            _ => true,
        }
    }
}

/// A sign at the offset of the first instruction of its first occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoundSign {
    pub sign: DebugSign,
    pub offset: usize,
}

/// What the signs tell of the option, as the lifter starts from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugVerdict {
    Shown,
    Absent,
    /// No sign either way: the lifted source leaves the option out, as
    /// for `Absent`.
    Unknown,
    /// Only by lower bounds below zero ([`DebugSign::NegativeBound`]): the
    /// lifter confirms them by the arrays they index.
    Indexed,
}

/// The verdict on `Scl_CreateDebugInfo` and the signs it rests on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugEvidence {
    pub verdict: DebugVerdict,
    pub signs: Vec<FoundSign>,
}

/// What the code tells of `Scl_CreateDebugInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DebugInfo {
    Absent,
    Shown,
    Unknown,
    /// Only by lower bounds below zero added to indexes scaled by `steps`:
    /// shown unless each scales a dimension of a multi-dimensional array.
    Indexed {
        steps: Vec<i32>,
    },
}

impl DebugInfo {
    /// Whether the lifted source says the option.
    pub(crate) fn told(&self) -> bool {
        matches!(self, DebugInfo::Shown | DebugInfo::Indexed { .. })
    }
}

/// The signs a code shows and what they tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) info: DebugInfo,
    pub(crate) signs: Vec<FoundSign>,
}

impl Reading {
    /// The steps of the indexes the option rests on alone.
    pub(crate) fn steps(&self) -> &[i32] {
        match &self.info {
            DebugInfo::Indexed { steps } => steps,
            _ => &[],
        }
    }

    /// This reading, or, where it does not tell the option, the reading
    /// of the code without the checks: they come between a subscript's
    /// widening and its bound, `L #i; ITD; <bounds check>; L L#-1; +D; L
    /// L#16; *D` (oracle lift492 FC11416) or `+D; JO c; ..; L L#16; *D`
    /// (lift489 FB11323), and the scaled bound shows the option only
    /// without them. The signs are those of both.
    pub(crate) fn or_stripped(self, stripped: Reading) -> Reading {
        let mut signs = self.signs;
        for found in stripped.signs {
            if !signs.iter().any(|known| known.sign == found.sign) {
                signs.push(found);
            }
        }
        let info = match (self.info, stripped.info) {
            (told, _) if told.told() => told,
            (DebugInfo::Absent, DebugInfo::Unknown) => DebugInfo::Absent,
            (_, info) => info,
        };
        Reading { info, signs }
    }

    pub(crate) fn evidence(&self) -> DebugEvidence {
        let verdict = match self.info {
            DebugInfo::Absent => DebugVerdict::Absent,
            DebugInfo::Shown => DebugVerdict::Shown,
            DebugInfo::Unknown => DebugVerdict::Unknown,
            DebugInfo::Indexed { .. } => DebugVerdict::Indexed,
        };
        DebugEvidence {
            verdict,
            signs: self.signs.clone(),
        }
    }
}

/// The block's declared TEMPs, by the bytes each occupies in L: what tells
/// a statement's store into a TEMP, `T #tmpti17`, from a staging cell
/// past them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Temps {
    pub(super) bytes: std::collections::BTreeSet<u16>,
}

impl Temps {
    /// The TEMPs of `iface`, or nothing where its record gave no layout: a
    /// block without them knows no TEMP, so no store is one.
    pub(crate) fn of(iface: &Interface) -> Temps {
        let bytes = iface
            .locals()
            .into_iter()
            .flatten()
            .flat_map(|slot| slot.byte..slot.end.max(slot.byte.saturating_add(1)))
            .collect();
        Temps { bytes }
    }

    /// Whether a store of `width` at `offset` writes a declared TEMP. A
    /// cell wider than the TEMP there (`T LD 14` over a TIME) still names
    /// it, and every byte of the store is the declaration's, so a cell
    /// running across two TEMPs names neither. A BOOL is a `Bit` operand
    /// with a bit number, which [`local_offset`] does not give, so a bit
    /// width is never a declared cell here.
    pub(super) fn holds(&self, offset: u16, width: Width) -> bool {
        let size = match width {
            Width::Bit => return false,
            Width::Byte => 1,
            Width::Word => 2,
            Width::Dword => 4,
        };
        (offset..offset.saturating_add(size)).all(|byte| self.bytes.contains(&byte))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::debug::test_support::*;

    use sclbench_mc7::{Interface, Width};

    /// The TEMPs a block declares are the bytes its record lays them out
    /// in: a store there is the statement's own, and a store past them a
    /// staging cell. FC20545's record places `tmpti17` in L 14..18, `kidx`
    /// in L 20..22 and `tmpinres` in L 26..28, and its OK flag and spills
    /// follow from L 28.
    #[test]
    fn the_record_lays_out_the_declared_temps() {
        let temps = Temps::of(&Interface::from_ssbpart(&FC20545_SSB));
        for (byte, width, declared) in [
            (14, Width::Dword, true),  // tmpti17 : TIME
            (20, Width::Word, true),   // kidx : INT
            (26, Width::Word, true),   // tmpinres : INT
            (16, Width::Dword, false), // across three TEMPs
            (28, Width::Word, false),  // the OK flag past them
            (14, Width::Bit, false),   // no BOOL packs L 14.0
        ] {
            assert_eq!(temps.holds(byte, width), declared, "L {byte} {width:?}");
        }
        // a record that gave no layout declares nothing, so no store is a
        // TEMP: the sign then reads the code alone
        assert!(!Temps::of(&Interface::default()).holds(14, Width::Dword));
    }
}
