//! The hints of `Scl_SetOKFlag`'s checks applied to the steps: conversions
//! without code, folded constants and the copies a store or a call shares
//! with them, narrowings and recasts.

use crate::{
    checks::{FlagHint, FlagHints},
    error::{Reason, Unsupported},
    frame::Frame,
    machine::{
        Arith, BitCell, Bits, CallSite, Cell, Convert, Literal, Located, Logic, Num, Pass, Place,
        Space, Step, Through, Ty,
    },
};
use sclbench_mc7::{Section, Width};
use std::collections::{BTreeMap, BTreeSet};

/// The conversions the checks of `Scl_SetOKFlag` tell apart. Templates
/// are fused before, so an `ITD` of `MOD` is no widening; its fused step
/// keeps the `ITD`'s offset but is no conversion.
pub(super) fn apply_flag_hints(steps: &mut [Located], hints: &FlagHints) {
    for located in steps {
        located.step = match (&located.step, hints.get(&located.offset)) {
            (Step::Convert(Convert::Round), Some(FlagHint::ExplicitRealToInt)) => {
                Step::Convert(Convert::RealToInt)
            }
            (
                Step::Convert(convert @ (Convert::IntToDInt | Convert::DIntToReal)),
                Some(FlagHint::ImplicitWidening),
            ) => Step::Widen(*convert),
            (
                Step::Arith {
                    op: Arith::Mul,
                    ty: Num::Real,
                },
                Some(FlagHint::Square),
            ) => Step::Square,
            _ => continue,
        };
    }
}

/// The jump that tests the RLO a function's store left, with the OK option
/// off, reads ENO: a read of ENO's variable goes in before it, as the `A BR`
/// the source's `IF ENO` has with the option (oracle lblk1204h FC37527,
/// FC37530, .. FC37551).
fn eno_leftovers(mut steps: Vec<Located>, hints: &FlagHints, frame: &Frame<'_>) -> Vec<Located> {
    let Some(eno) = frame.eno() else {
        return steps;
    };
    for (&offset, _) in hints
        .iter()
        .filter(|(_, hint)| **hint == FlagHint::EnoLeftover)
    {
        if let Some(at) = steps.iter().position(|located| located.offset == offset) {
            let read = Located {
                offset,
                step: Step::Logic {
                    op: Logic::And,
                    negate: false,
                    cell: BitCell::Var(eno),
                },
            };
            steps.insert(at, read);
        }
    }
    steps
}

/// The flag copy a function's ENO read is, `CLR; A flag; SAVE` read right
/// away by a jump, `NOT; JCN` or a store ([`FlagHint::EnoRead`]): the flag
/// it tests is the source's ENO, the way `A BR` after the debug option's
/// copy is (oracle lblk1204f FC37312-FC37323 against their sources; mega11
/// FC225). The flag read is ENO's variable; a copy with no flag read
/// before its `SAVE` is refused.
fn eno_reads(
    mut steps: Vec<Located>,
    hints: &FlagHints,
    frame: &Frame<'_>,
) -> Result<Vec<Located>, Unsupported> {
    let Some((flag, eno)) = frame.flag().zip(frame.eno()) else {
        return Ok(steps);
    };
    for (&offset, _) in hints.iter().filter(|(_, hint)| **hint == FlagHint::EnoRead) {
        let save = steps.iter().position(|located| located.offset == offset);
        let read = save.and_then(|at| at.checked_sub(1)).filter(|&before| {
            matches!(
                steps[before].step,
                Step::Logic { cell: BitCell::Var(var), .. } if var == flag
            )
        });
        let Some(read) = read else {
            return Err(Unsupported::at(offset, Reason::EnoSaved));
        };
        if let Step::Logic { cell, .. } = &mut steps[read].step {
            *cell = BitCell::Var(eno);
        }
    }
    Ok(steps)
}

/// A constant whose conversion SCL folded ([`FlagHint::Folded`]) as the
/// conversion of one of the type it comes from: INT_TO_DINT(3) for `L
/// L#3`, DINT_TO_INT(5) for `L 5`, DINT_TO_REAL(2) for `L 2.0`,
/// INT_TO_WORD(255) for `L W#16#FF` (oracle lift500 FC11570-FC11576),
/// DINT_TO_DWORD(4) for `L DW#16#4` (lift526 FC12996). A
/// constant no such function gives stays as it is. The end's `SAVE` of
/// the bounds checks' flag ([`FlagHint::SavesFlag`]) saves TRUE.
pub(super) fn unfold_constants(
    steps: Vec<Located>,
    hints: &FlagHints,
    frame: &Frame<'_>,
) -> Result<Vec<Located>, Unsupported> {
    let unplaced = hints.iter().find_map(|(&offset, hint)| match hint {
        FlagHint::Unplaced { copies } => Some((offset, *copies)),
        _ => None,
    });
    let steps = match unplaced {
        Some((offset, copies)) => identity_folded(steps, offset, copies, frame)
            .ok_or_else(|| Unsupported::at(offset, Reason::UnownedFlagCopy))?,
        None => steps,
    };
    if let Some((&offset, _)) = hints.iter().find(|(_, hint)| **hint == FlagHint::DeadIndex) {
        return Err(Unsupported::at(offset, Reason::ArrayIndex));
    }
    let steps = eno_leftovers(eno_reads(steps, hints, frame)?, hints, frame);
    let owners = shared_owners(&steps, hints, frame);
    let mut unfolded = Vec::with_capacity(steps.len());
    // A folded constant stored and stored again with nothing loaded between
    // is the second store's value as it stands: its function copied the
    // flag once, for the first, `SAVE; L 1; T #rec.mint; T #kidx` for
    // `rec.mint := DINT_TO_INT(DINT#1 MOD rec.mdint); FOR kidx := 1 TO ..`
    // (oracle lift628 FC1201). A variable ACCU1
    // still holds after its store ([`Frame::held_after_store`]) is the
    // value execution names, which copies nothing, `tw :=
    // INT_TO_WORD(255); ow := tw` (lift573 FC13355).
    let mut held: Option<(Literal, bool)> = None;
    for (at, located) in steps.iter().cloned().enumerate() {
        held = match (held, &located.step) {
            (Some((_, false)), Step::Transfer(Cell::Var(var))) if frame.held_after_store(*var) => {
                None
            }
            (Some((literal, false)), Step::Transfer(_)) => Some((literal, true)),
            (Some((literal, true)), Step::Transfer(_)) => {
                unfolded.push(Located {
                    offset: located.offset,
                    step: Step::LoadConst(literal),
                });
                None
            }
            _ => None,
        };
        if let (Step::LoadConst(_), Some(&FlagHint::FoldedElement(element))) =
            (&located.step, hints.get(&located.offset))
        {
            let offset = located.offset;
            unfolded.push(located);
            unfolded.push(Located {
                offset,
                step: Step::FoldedElement(element),
            });
            continue;
        }
        if located.step == Step::Save && hints.get(&located.offset) == Some(&FlagHint::SavesFlag) {
            unfolded.push(Located {
                offset: located.offset,
                step: Step::Set,
            });
            unfolded.push(located);
            continue;
        }
        let folded = matches!(hints.get(&located.offset), Some(FlagHint::Folded { .. }));
        let (functions, first) = match hints.get(&located.offset) {
            Some(&FlagHint::Folded { functions, first }) => (functions, first),
            Some(&FlagHint::SharedCopy {
                store,
                functions,
                first,
            }) => match owners.get(&store) {
                Some(&owned) => (functions + u8::from(owned), owned && first),
                None => return Err(Unsupported::at(located.offset, Reason::SharedCopy)),
            },
            _ => (0, false),
        };
        let Step::LoadConst(literal) = &located.step else {
            unfolded.push(located);
            continue;
        };
        if functions == 1 && builds_char_string(&steps[at..]) {
            let offset = located.offset;
            unfolded.push(located);
            unfolded.push(Located {
                offset,
                step: Step::CharToString,
            });
            continue;
        }
        if functions == 0 {
            unfolded.push(located);
            continue;
        }
        // Innermost first: the last function found converts the stored
        // value.
        let original = literal;
        let mut literal = *literal;
        held = Some((literal, false));
        let mut converts = Vec::new();
        // A folded BYTE or CHAR is one `L B#16#..` literal: the variable it
        // is stored to tells which (oracle lift702 FC15623-FC15634; the
        // pairwise fuzzer, seed 238's FC20313).
        let stored = match steps.get(at + 1) {
            Some(Located {
                step: Step::Transfer(Cell::Var(var)),
                ..
            }) => frame.value_ty(*var),
            _ => None,
        };
        for _ in 0..functions {
            let Some((source, convert)) =
                folded_byte(literal, stored.as_ref()).or_else(|| folded_source(literal))
            else {
                break;
            };
            literal = source;
            converts.push(convert);
        }
        let offset = located.offset;
        // A copy no conversion explains is a function whose result the code
        // holds only as this constant: `SAVE; SAVE; L -8.623036e-01` for
        // `COS(INT_TO_REAL(255))` (oracle lift529 FC13037), `SAVE; SAVE; L
        // 1.570796e+00` for `ASIN(0.5) + ACOS(0.5)` (mega upload FC86). The
        // value is all the code keeps of it; ABS of a value it leaves as it
        // is folds to the same store and copies the flag once (pr1123j
        // FC23162 `a := ABS(10)` against FC23164 `a := 10`,
        // `night/done/task-u1-4.md` §8), so one ABS per copy gives the
        // bytes back. A constant ABS would change keeps its copies unsaid,
        // and so does one copied before the operand loaded ahead of it,
        // which ABS where the constant stands would not copy there. A copy
        // after a store the types gave the constant ([`FlagHint::SharedCopy`])
        // may be the stored value's conversion the text writes anyway: `T
        // #tmpdires; CLR; A L 44.2; SAVE; L #tmpre11; L 1.500000e+00; /R`
        // for `tmpdires := TIME_TO_DINT(..); rec.mreal := tmpre11 / 1.5`
        // (the pairwise fuzzer, seed 1601's FC21202). A value loaded or
        // negated right before may take them as a conversion without code
        // the text writes by the order of the code alone, `L DB20000.DBD 8;
        // CLR; A L 22.1; SAVE; SAVE; L 1.500000e+00; TAK; T LD 24; TAK` for
        // `DWORD_TO_REAL(REAL_TO_DWORD(DB20000.greal)) + (1.5 * outre9)`
        // with Scl_CreateDebugInfo (seed 1641's FC20872, recompiled equal
        // with the constant bare; FC21215 after a NEGR, seed 1681's
        // FB20313); the evidence is a value an operation computed, ATAN's
        // in FC86, the square's in FB78.
        let unsaid = usize::from(functions).saturating_sub(converts.len());
        let abs = match *original {
            Literal::Int(v) if v >= 0 => Some(Num::Int),
            Literal::DInt(v) if v >= 0 => Some(Num::DInt),
            Literal::Real(bits) if bits >> 31 == 0 && f32::from_bits(bits).is_finite() => {
                Some(Num::Real)
            }
            _ => None,
        };
        unfolded.push(Located {
            offset,
            step: Step::LoadConst(literal),
        });
        unfolded.extend(converts.into_iter().rev().map(|convert| Located {
            offset,
            step: Step::Convert(convert),
        }));
        let loaded = at
            .checked_sub(1)
            .is_some_and(|before| matches!(steps[before].step, Step::Load(_) | Step::Negate(_)));
        if let Some(num) = abs.filter(|_| folded && !first && !loaded) {
            unfolded.extend((0..unsaid).map(|_| Located {
                offset,
                step: Step::FoldedAbs(num),
            }));
        }
        if first {
            unfolded.push(Located {
                offset,
                step: Step::WrittenFirst,
            });
        }
    }
    Ok(unfolded)
}

/// Whether the steps build a STRING[1]: a header word of length 1 stored
/// into a STRING or the scratch area, then one byte of character. SCL
/// builds `CHAR_TO_STRING('z')` as `L W#16#101; T LW n; L B#16#7A; T LB
/// n+2`, the code of the literal `'z'`, and the conversion's copy of the
/// flag before it is all that tells them apart (oracle lq25a FC50001,
/// FC50005, FC50017; lchs1205 FC39722, FC39762).
fn builds_char_string(steps: &[Located]) -> bool {
    let header = matches!(
        steps.first().map(|located| &located.step),
        Some(Step::LoadConst(Literal::Bits {
            bits: Bits::Word,
            value
        })) if value & 0xFF == 1 && value >> 8 != 0
    );
    let stored = matches!(
        steps.get(1).map(|located| &located.step),
        Some(Step::Transfer(Cell::Text(_) | Cell::Scratch { .. }))
    );
    let character = matches!(
        steps.get(2).map(|located| &located.step),
        Some(Step::LoadConst(Literal::Bits {
            bits: Bits::Byte,
            ..
        }))
    );
    header && stored && character
}

/// A value copied to a variable of its own type right after a copy of the
/// OK flag no constant takes: the operand of an operation the compiler folded
/// away because its other operand is the operation's identity, `SAVE; L
/// #dva; T #yd` for `yd := dva OR DINT_TO_DWORD(DINT#0)`. A plain `yd :=
/// dva` has no such copy (oracle lfold1204b FC39628-FC39631 against
/// FC39600-FC39623: DWORD, WORD, DINT and REAL, OR, XOR, AND, `+ 0`, `- 0`,
/// `* 1`, `/ 1`, either side, a constant function that converts or shifts,
/// all the same code; lift728 FC16391-FC16405, lift656 FB14066, lift544
/// FC13160). The source's own constant function cannot be recovered from
/// the bytes, so the shortest identity of the type stands for it: OR with a
/// converted 0 for a bit string, `+` a converted 0 for a number. The
/// copy stands before the first operand whichever side the fold is on, so
/// the first operand of a binary operation carries it too, `SAVE; L #ixi;
/// L #iyi; +I` for both `(ixi + 0) + iyi` and `ixi + (iyi + 0)` (oracle
/// lfold1205 FC39722, FC39723 and the same for `*`, `=`, DINT and REAL),
/// and an INT widened afterwards, `SAVE; L #ixi; ITD; DTR` for
/// `INT_TO_REAL(ixi + 0)` (FC39717-FC39719).
fn identity_folded(
    steps: Vec<Located>,
    copy: usize,
    copies: u8,
    frame: &Frame<'_>,
) -> Option<Vec<Located>> {
    let at = steps.iter().position(|located| located.offset > copy)?;
    let Located {
        offset,
        step: Step::Load(Cell::Var(from)),
    } = steps.get(at)?
    else {
        return None;
    };
    let (zero, converts, operation) = identity_of(frame.value_ty(*from)?, copies)?;
    let offset = *offset;
    let wrapped = std::iter::once(Step::LoadConst(zero))
        .chain(converts.into_iter().map(Step::Convert))
        .chain([operation])
        .map(|step| Located { offset, step });
    let mut folded = steps;
    folded.splice(at + 1..at + 1, wrapped);
    Some(folded)
}

/// The identity of a type written with as many conversion functions as
/// the code has copies: each folded function copies the flag once, so `SAVE;
/// SAVE; L #ixi` for `ixi + WORD_TO_INT(SHR(IN := W#16#1, N := 3))` is two
/// (oracle lfold1205 FC39700, lift544 FC13162; lfold1205c FC40200-FC40415:
/// 3, 4 and 5 copies for as many nested functions). The conversion that
/// reaches the type comes last, and each further one goes before it from
/// the other of INT and DINT.
fn identity_of(ty: Ty, copies: u8) -> Option<(Literal, Vec<Convert>, Step)> {
    let (last, from, operation) = match ty {
        Ty::Bits(Bits::DWord) => (Convert::DIntToDWord, Num::DInt, bit_or(Width::Dword)),
        Ty::Bits(Bits::Word) => (Convert::IntToWord, Num::Int, bit_or(Width::Word)),
        Ty::Num(Num::Int) => (Convert::DIntToInt, Num::DInt, sum(Num::Int)),
        Ty::Num(Num::DInt) => (Convert::IntToDInt, Num::Int, sum(Num::DInt)),
        Ty::Num(Num::Real) => (Convert::DIntToReal, Num::DInt, sum(Num::Real)),
        _ => return None,
    };
    if copies == 0 {
        return None;
    }
    let mut converts = vec![last];
    let mut source = from;
    for _ in 1..copies {
        let (convert, before) = match source {
            Num::Int => (Convert::DIntToInt, Num::DInt),
            _ => (Convert::IntToDInt, Num::Int),
        };
        converts.insert(0, convert);
        source = before;
    }
    let zero = match source {
        Num::Int => Literal::Int(0),
        _ => Literal::DInt(0),
    };
    Some((zero, converts, operation))
}

fn bit_or(width: Width) -> Step {
    Step::BitLogic {
        op: Logic::Or,
        width,
    }
}

fn sum(ty: Num) -> Step {
    Step::Arith { op: Arith::Add, ty }
}

/// The conversions without code of a variable ACCU1 still holds after
/// its store that the copies after it tell ([`FlagHint::HeldConversions`]),
/// placed right after the store for the next step to take: one from the
/// stored type to the type that step converts from, `T #pw; SAVE; SAVE;
/// ITD` for `pw := INT_TO_WORD(n); x := a[WORD_TO_INT(pw)].r` (oracle
/// lift610 FC13863, FC13865, FC13866). Any other copies are refused, as
/// before, for a folded function no text gives.
pub(super) fn held_conversions(
    steps: Vec<Located>,
    hints: &FlagHints,
    frame: &Frame<'_>,
) -> Result<Vec<Located>, Unsupported> {
    // A store fused into another step places nothing: refused, as the
    // copies would be lost.
    for (&store, hint) in hints {
        if let FlagHint::HeldConversions { copy, .. } = *hint
            && !steps.iter().any(|located| located.offset == store)
        {
            return Err(Unsupported::at(copy, Reason::HeldFlagCopies));
        }
    }
    let mut placed = Vec::with_capacity(steps.len());
    for (at, located) in steps.iter().enumerate() {
        placed.push(located.clone());
        let Some(&FlagHint::HeldConversions { functions, copy }) = hints.get(&located.offset)
        else {
            continue;
        };
        let refused = || Unsupported::at(copy, Reason::HeldFlagCopies);
        let Step::Transfer(Cell::Var(var)) = located.step else {
            return Err(refused());
        };
        if closes_block(&steps[at + 1..])
            && functions == 1
            && word_identity(&mut placed, var, frame)
        {
            continue;
        }
        // A copy right after the store whose statement loads a variable is
        // the next statement's opener, not a conversion of the held value:
        // the store already carries its conversion, `TAK; T #tmpinres; CLR;
        // A L 30.1; SAVE; SAVE; L #rec.mdword; T #rec.mdword` for
        // `tmpinres := DINT_TO_INT(tmpdi13 + tmpdi13); rec.mdword :=
        // rec.mdword OR DINT_TO_DWORD(DINT#0)` (the pairwise fuzzer, seed
        // 391's FC20539, where the OR 0 the optimizer folded away leaves
        // the self-store; seed 551's FC20444, `SAVE; L #arrv[1]`). Only a
        // conversion after the copy makes it the held value's (oracle
        // lift539 FC13124).
        let taken = match steps.get(at + 1).map(|next| &next.step) {
            Some(Step::Convert(convert) | Step::Widen(convert)) => convert.from(),
            Some(Step::Load(_) | Step::Transfer(_)) => {
                placed.extend(steps[at + 1..].iter().cloned());
                return Ok(placed);
            }
            _ => return Err(refused()),
        };
        let stored = frame
            .value_ty(var)
            .filter(|_| frame.held_after_store(var))
            .ok_or_else(refused)?;
        // An INT stored where the next step wants an INT converts nothing:
        // its copies are a round trip through WORD, `a[WORD_TO_INT(
        // INT_TO_WORD(n))]` after `n := DB.p` for an INT member, whose two
        // conversions have no code and both copy after the store (oracle
        // pr1123c FC23127, FC23128 with two copies; the pair as a value in
        // lift539 FC13124). One conversion the code folds needs a type it
        // changes, so a round trip is the only reading; any other type
        // stored as itself has no evidence and stays refused.
        if stored == taken {
            if stored != Ty::Num(Num::Int) || functions > 2 {
                return Err(refused());
            }
            placed.push(Located {
                offset: located.offset,
                step: Step::Convert(Convert::IntToWord),
            });
            placed.push(Located {
                offset: located.offset,
                step: Step::Convert(Convert::WordToInt),
            });
            continue;
        }
        let convert = Convert::implicit(stored, taken)
            .ok()
            .flatten()
            .filter(|_| functions == 1)
            .ok_or_else(refused)?;
        placed.push(Located {
            offset: located.offset,
            step: Step::Convert(convert),
        });
    }
    Ok(placed)
}

/// An INT stored as a WORD by the block's last statement with one copy more
/// than the plain conversion has: `L #ixi; T #yw; SAVE; SAVE; SAVE` for `yw
/// := INT_TO_WORD(ixi) OR INT_TO_WORD(0)`, where `yw := INT_TO_WORD(ixi)` has
/// two (oracle lfold1205 FC39708 against FC39712; OR and XOR give the same
/// code, as for every identity fold, so the OR stands). The fold's copy
/// comes after the store here, not before the load as a constant on the left
/// has it (FC39710).
/// Whether only the end of the block follows: its flag test, `SAVE` and `BE`.
fn closes_block(rest: &[Located]) -> bool {
    rest.iter().all(|located| {
        matches!(
            located.step,
            Step::Set | Step::Clr | Step::Save | Step::End | Step::Logic { .. }
        )
    })
}

fn word_identity(placed: &mut Vec<Located>, var: usize, frame: &Frame<'_>) -> bool {
    if frame.value_ty(var) != Some(Ty::Bits(Bits::Word)) {
        return false;
    }
    let [.., load, store] = placed.as_slice() else {
        return false;
    };
    let Step::Load(Cell::Var(from)) = load.step else {
        return false;
    };
    if frame.value_ty(from) != Some(Ty::Num(Num::Int)) {
        return false;
    }
    let offset = store.offset;
    let at = placed.len() - 1;
    let wrapped = [
        Step::Convert(Convert::IntToWord),
        Step::LoadConst(Literal::Int(0)),
        Step::Convert(Convert::IntToWord),
        bit_or(Width::Word),
    ]
    .map(|step| Located { offset, step });
    placed.splice(at..at, wrapped);
    true
}

/// For each store a copy of the flag follows that a fold in the next
/// statement could own as well ([`FlagHint::SharedCopy`]): whether the
/// fold owns it. A value stored as its own type converts nothing, so the
/// copy is the fold's, `x := x + 2; w := INT_TO_WORD(7) OR w`; stored as
/// another type it is the conversion's without code, `w :=
/// INT_TO_WORD(x + 2)` (oracle lift531 FC13050, FC13049); a TEMP is told
/// the same way, `tw := wv; tx := DINT_TO_DWORD(DINT#5 - DINT#1)` (oracle
/// lift546 FC13171). A store to a TEMP or a scratch cell whose type is not
/// known keeps the copy as the store's, as before a TEMP was asked:
/// unoptimized code stages a value there, `L LW 22; T LW 22; CLR; A L
/// 20.1; SAVE` (lift541 FC13139). Left out otherwise when a type is not
/// known.
fn shared_owners(steps: &[Located], hints: &FlagHints, frame: &Frame<'_>) -> BTreeMap<usize, bool> {
    let mut owners = stored_owners(steps, hints, frame);
    for (constant, store) in hints.iter().filter_map(|(&constant, hint)| match *hint {
        FlagHint::SharedCopy { store, .. } => Some((constant, store)),
        _ => None,
    }) {
        if let Some(owned) = call_owner(steps, constant, store) {
            owners.entry(store).or_insert(owned);
        }
    }
    owners
}

/// Whether the fold of the constant at `constant` owns the copy after the
/// call at `call`: when the call's result has the constant's type, no
/// conversion of it is there, `oi := FC13321(..) * DINT_TO_INT(DINT#2)`
/// for an INT result (oracle lift569 FC13323).
fn call_owner(steps: &[Located], constant: usize, call: usize) -> Option<bool> {
    let Step::Call(site) = &steps
        .iter()
        .rev()
        .find(|located| located.offset <= call)?
        .step
    else {
        return None;
    };
    let result = site.params.iter().find_map(|param| match param.pass {
        Pass::Value { kind, .. } if param.section == Section::Return => kind.value(),
        _ => None,
    })?;
    let Step::LoadConst(literal) = steps
        .iter()
        .find(|located| located.offset == constant)?
        .step
    else {
        return None;
    };
    Some(result == literal.ty())
}

fn stored_owners(steps: &[Located], hints: &FlagHints, frame: &Frame<'_>) -> BTreeMap<usize, bool> {
    let stores: BTreeSet<usize> = hints
        .values()
        .filter_map(|hint| match *hint {
            FlagHint::SharedCopy { store, .. } => Some(store),
            _ => None,
        })
        .collect();
    steps
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| stores.contains(&pair[1].offset))
        .filter_map(|(index, pair)| {
            let (before, store) = (&pair[0], &pair[1]);
            if is_dead_scratch(steps, store) || is_element(store) {
                return Some((store.offset, true));
            }
            let local = is_temp_store(store, frame);
            let stored = store_ty(steps, index, store, frame);
            // Word logic stored narrower is the logic of two narrowed
            // operands, which converts nothing, and the copy after it is
            // the next statement's fold, not the logic's own narrowing:
            // `L LB 7; OW; T #b; SAVE; L DW#16#3E8` for `b :=
            // WORD_TO_BYTE(wa) OR WORD_TO_BYTE(wb); dw :=
            // DINT_TO_DWORD(DINT#1000) AND 16#FFFF` (oracle lift677
            // FC14671, FC14672). With Scl_SetOKFlag a narrowing's copy is
            // inside its own check, `TAK; JZ I008; CLR; = L 10.2; I008: AW
            // W#16#FF; CLR; A L 10.2; SAVE` before the second operand's
            // `L LB 11`, so a `SAVE` after the store cannot be one (probe
            // pr1123o FC23507 against FC23508, the same source without the
            // option).
            if let Step::BitLogic { width, .. } = before.step
                && matches!(
                    (width, stored),
                    (Width::Word | Width::Dword, Some(Ty::Bits(Bits::Byte)))
                        | (Width::Dword, Some(Ty::Bits(Bits::Word)))
                )
            {
                return Some((store.offset, true));
            }
            let value = value_ty(&steps[..=index], hints, frame);
            match (value, stored) {
                (Some(value), Some(stored)) => Some((store.offset, value == stored)),
                _ => local.then_some((store.offset, false)),
            }
        })
        .collect()
}

/// Whether the store at `store` writes a scratch cell no step reads: a dead
/// store, the copy after it the next statement's fold, `T LD 26; A L 20.1;
/// SAVE; L LW 24; L 0; /I` for `kidx := FC11861(..) /
/// DINT_TO_INT(DINT#0)` (lift509 FC11891, unoptimized, with
/// Scl_CreateDebugInfo).
fn is_dead_scratch(steps: &[Located], store: &Located) -> bool {
    let Step::Transfer(Cell::Scratch { offset, width }) = store.step else {
        return false;
    };
    !steps
        .iter()
        .any(|located| reads_scratch(&located.step, (offset, offset + bytes(width))))
}

/// An element takes all its value's copies before its store, so the copy
/// after it is the fold's, `T #arr[2]; SAVE; L W#16#3` (oracle lift633c
/// FC1311, FC1312; lift561 FC13275, by AR1).
fn is_element(store: &Located) -> bool {
    matches!(store.step, Step::Transfer(Cell::Element(_)))
}

/// Whether the store writes a temporary, of the block's own or an element of
/// a TEMP array, or a scratch cell.
fn is_temp_store(store: &Located, frame: &Frame<'_>) -> bool {
    match store.step {
        Step::Transfer(Cell::Var(var)) => frame.section(var) == Section::Temp,
        // An element of a TEMP array, `T #arrv[1]` (oracle lift562 FC13280).
        Step::Transfer(Cell::Element(element)) => frame.section(element.array) == Section::Temp,
        Step::Transfer(Cell::Scratch { .. }) => true,
        _ => false,
    }
}

/// The type of the value the store at `store` writes: a variable's own, an
/// element's kind, or the type a staged value gets after it.
fn store_ty(steps: &[Located], index: usize, store: &Located, frame: &Frame<'_>) -> Option<Ty> {
    match store.step {
        Step::Transfer(Cell::Var(var)) => frame.value_ty(var),
        Step::Transfer(Cell::Element(element)) => frame
            .array(element.array)
            .and_then(|layout| layout.kind()?.value()),
        Step::Transfer(Cell::Scratch { offset, .. }) => staged_ty(&steps[index + 2..], offset),
        _ => None,
    }
}

/// The type of the value the last of `steps` leaves in ACCU1 for the
/// store at `at` of a staged value: a narrowing's check taken out between
/// ([`FlagHint::Narrowed`], whose step comes later) stages an INT, and its
/// copy goes before the reload, `L LD 34; PUSH; AD DW#16#FFFF8000; ..;
/// TAK; T LW 34; SAVE; L LW 34; T #arr[2]; SAVE; L W#16#3` for `arr[2] :=
/// DINT_TO_INT(d MOD e); w := INT_TO_WORD(3)`: the copy after the store
/// is the fold's (oracle lift633 FC1261, FC1262; the pairwise fuzzer found
/// it). Stored as it is, the value is the narrowing's DINT, whose copy
/// comes after the store, `TAK; T #o; SAVE; SAVE; L 0` for `o :=
/// DINT_TO_INT(..); p := ABS(0)` (fz1117s18 FC20004).
fn value_before(steps: &[Located], at: usize, hints: &FlagHints, frame: &Frame<'_>) -> Option<Ty> {
    let last = steps.last()?.offset;
    let narrowed = hints
        .range(last + 1..at)
        .any(|(_, hint)| *hint == FlagHint::Narrowed);
    if narrowed {
        return Some(Ty::Num(Num::Int));
    }
    value_ty(steps, hints, frame)
}

/// The type of the value the last of `steps` leaves in ACCU1, where it
/// tells one. Unoptimized code stages a statement's value in a scratch
/// cell and loads it back for the store, `*R; T LD 36; L LD 36; T
/// DB11630.DBD 8` (oracle lift502 FC11660): the reload has the type of
/// the value staged there. A value staged again from the same cell, `T
/// LW 4; L LW 4; T LW 4`, is recast by an inner conversion without code
/// ([`FlagHint::Recast`]) and has its type, WORD for `DB13347.gword :=
/// INT_TO_WORD(ix + 1)` (oracle lift573 FC13354), INT for `ti :=
/// WORD_TO_INT(INT_TO_WORD(ix + 1))` (lift541 FC13139). A cell a call
/// wrote last holds the formal's type, `UC FC 11531; ..; L LW 30; T
/// DB11530.DBW 2` for an INT result (lift499 FB11554).
fn value_ty(steps: &[Located], hints: &FlagHints, frame: &Frame<'_>) -> Option<Ty> {
    let (last, _) = steps.split_last()?;
    // An INT's mask copied before its store is INT_TO_CHAR ([`recast`]),
    // whose outer conversion copies after the store, `AW W#16#FF; CLR; A L
    // 14.2; SAVE; T #oxb; SAVE` for `oxb := CHAR_TO_BYTE(INT_TO_CHAR(i))`
    // (oracle lift678 FC14762, FB14776, FC14747); INT_TO_CHAR alone copies
    // after the store only (FC14752). So that copy is the outer one's and
    // not a fold in the next statement, `..; T #outby13; SAVE; L 1; T
    // DB20003.DBW 0` for `outby13 := CHAR_TO_BYTE(INT_TO_CHAR(inin1));
    // FB20002.DB20003(a := tmpin19 / tmpin19)` (the pairwise fuzzer, seed
    // 1137's FC21057).
    if hints.get(&last.offset) == Some(&FlagHint::Recast)
        && last.step
            == (Step::Mask {
                width: Width::Word,
                ones: 0xFF,
            })
    {
        return Some(Ty::Char);
    }
    // The copy INT_TO_CHAR takes before the store, `AW W#16#FF; CLR; A L
    // 0.1; SAVE; T #outby; SAVE; L 15` for `outby :=
    // CHAR_TO_BYTE(INT_TO_CHAR(i)); t := 15` with Scl_SetOKFlag (oracle
    // lshc1204 FC39604, FC39610; staged through LB, FC39625-FC39634): the
    // mask is the recast's, and the copy after the store the outer one's.
    if let [
        ..,
        Located {
            step:
                Step::Mask {
                    width: Width::Word,
                    ones: 0xFF,
                },
            offset: mask,
        },
        Located {
            step: Step::Clr, ..
        },
        Located {
            step: Step::Logic { op: Logic::And, .. },
            ..
        },
    ] = steps
        && hints.get(mask) == Some(&FlagHint::Recast)
    {
        return Some(Ty::Char);
    }
    let ty = plain_ty(steps, hints, frame)?;
    // A value an inner conversion recast before its store has that
    // conversion's type, `-D; CLR; A L 20.1; SAVE; T #td; SAVE; L L#1; +D`
    // for `td := DWORD_TO_DINT(DINT_TO_DWORD(dv - 1)); td := td + 1`
    // (oracle lift539 FC13136): the copy after the store is the outer one's.
    match (hints.get(&last.offset), &last.step) {
        (Some(FlagHint::Recast), Step::Arith { .. } | Step::Load(Cell::Var(_))) => {
            recast_of(ty).map(|convert| convert.spec().to)
        }
        _ => Some(ty),
    }
}

/// The type of the value the last of `steps` leaves in ACCU1, before a
/// recast of its own.
fn plain_ty(steps: &[Located], hints: &FlagHints, frame: &Frame<'_>) -> Option<Ty> {
    let (last, before) = steps.split_last()?;
    match last.step {
        Step::Load(Cell::Var(var)) => frame.value_ty(var),
        // `L #arrv[4]; T #statwo14; A L 36.1; SAVE; L #rec.mdword; L
        // DW#16#10000; AD` for `statwo14 := INT_TO_WORD(arrv[4]); outdw5 :=
        // rec.mdword AND DW#16#10000`: the INT stored in a WORD, the copy
        // after is INT_TO_WORD's (the pairwise fuzzer, seed 1471's FB20194).
        // An element of another DB read through AR1 has the type of its
        // width only, WORD for an ARRAY OF INT, which would give the copy
        // of its INT_TO_WORD to the next statement's fold (a real
        // project's FC, lift gate).
        Step::Load(Cell::Element(element)) if element.absolute.is_none() => frame
            .array(element.array)
            .and_then(|layout| layout.kind()?.value()),
        Step::Load(Cell::Scratch { offset, width }) => {
            staged_value(before, (offset, width), hints, frame)
        }
        // A word of a STRING's characters is the WORD element of the view
        // the source reads it through (oracle lat1204b FC35575).
        Step::Load(Cell::Text(text))
            if matches!(
                text.part,
                crate::machine::TextPart::Chars {
                    width: Width::Word,
                    ..
                }
            ) =>
        {
            Some(Ty::Bits(Bits::Word))
        }
        // Opening the DB of the store leaves ACCU1 as it is.
        Step::OpenDb { .. } => value_ty(before, hints, frame),
        Step::Arith {
            op: Arith::Add | Arith::Sub,
            ty: Num::DInt,
        } if recast_spill(before, hints) => Some(Ty::Time(crate::machine::Temporal::Time)),
        _ => written_ty(&last.step),
    }
}

/// Whether an operand of the sum or difference after `before`, the right
/// one the spill's `TAK` brings back, is one the OK flag's copy recast: a
/// DINT recast is a DWORD, which SCL adds to nothing, so the operation is of TIMEs (as execution reads it,
/// [`crate::exec`]'s DINT_TO_TIME of both) and its store into a DINT is
/// TIME_TO_DINT, whose copy comes after the store: `L #ka; L #r; TRUNC;
/// TAK; T LD 22; TAK; ..; CLR; A L 20.1; SAVE; SAVE; L LD 22; +D; ..; T
/// #d; CLR; A L 20.1; SAVE; L 18; T #i` for `d :=
/// TIME_TO_DINT(DINT_TO_TIME(ka) + DINT_TO_TIME(TRUNC(r))); i := 18` (the
/// pairwise fuzzer, seed 1641's FB21405), not the fold of an INT 18.
fn recast_spill(before: &[Located], hints: &FlagHints) -> bool {
    match before {
        [
            ..,
            Located {
                step: Step::Swap, ..
            },
            Located {
                step: Step::Transfer(Cell::Scratch { offset, .. }),
                ..
            },
            back,
            Located {
                step: Step::Load(Cell::Scratch { offset: reload, .. }),
                offset: loaded,
            },
        ] => {
            // The copy after the spill's TAK is a recast's, or, where the
            // pair is read as a sum of two TIMEs ([`FlagHint::Codeless`]
            // beside the reloaded operand, oracle fz1126s1641 FB21405 with
            // the pair rule of 850799a), the right operand's copy between
            // the TAK and the reload.
            let copied = hints.get(&back.offset) == Some(&FlagHint::Recast)
                || hints.range(back.offset..*loaded).any(|(_, hint)| {
                    *hint == FlagHint::Codeless(crate::machine::CodelessCopy::Beside)
                });
            back.step == Step::Swap && copied && offset == reload
        }
        _ => false,
    }
}

/// The type a step leaves in ACCU1 by itself, whatever its operands were.
fn written_ty(step: &Step) -> Option<Ty> {
    match *step {
        Step::LoadConst(literal) => Some(literal.ty()),
        Step::Arith { ty, .. } | Step::Negate(ty) => Some(Ty::Num(ty)),
        // `ITD; A L 30.1; SAVE; T #statdw20; SAVE; L 3` for `statdw20 :=
        // DINT_TO_DWORD(INT_TO_DINT(outin8)); .. FC20001(a := 3, ..)`: the
        // DINT stored in a DWORD, the copy after is DINT_TO_DWORD's (the
        // pairwise fuzzer, seed 46's FB20040).
        Step::Convert(convert) | Step::Widen(convert) => Some(convert.spec().to),
        // DATE minus DATE is a TIME: stored in a DINT, the copy after the
        // store is TIME_TO_DINT's, not the fold of a constant the next
        // statement starts with, `T #outdi9; CLR; A L 18.1; SAVE; L B#16#1`
        // for `outdi9 := TIME_TO_DINT(DINT_TO_DATE(a) - DINT_TO_DATE(b));
        // DB20000.gbyte := ..` (oracle fz1126s1641 FC21511, FC20716).
        Step::DateSub => Some(Ty::Time(crate::machine::Temporal::Time)),
        Step::BitLogic { width, .. } => Bits::of_width(width).map(Ty::Bits),
        // A BYTE widened by its mask converts as the CHAR or WORD it goes
        // for: `L #b; AD DW#16#FF; CLR; A L 30.1; SAVE; T #si; SAVE; L 10`
        // for `si := CHAR_TO_INT(BYTE_TO_CHAR(b)); inst(a := 10 / k)`, the
        // copy after the store CHAR_TO_INT's (the pairwise fuzzer, seed
        // 134's FB20627).
        Step::Mask {
            width: Width::Dword,
            ones: 0xFF,
        } => Some(Ty::Widened(Bits::Byte)),
        // A shift's template ends at its own label, after the jumps of its
        // range check, `I013: T LW 16; ..; L LW 16; T DB20000.DBW 12` for
        // `DB20000.gword := SHR(IN := w, N := 3)` (the pairwise fuzzer,
        // seed 27's FB20004, unoptimized).
        Step::Shift { bits, .. } => Some(Ty::Bits(bits)),
        _ => None,
    }
}

/// The type of the value staged at the scratch cell `cell` before the last
/// of `before`: the call's formal when a call wrote it, else the value
/// written there.
fn staged_value(
    before: &[Located],
    (offset, width): (u16, Width),
    hints: &FlagHints,
    frame: &Frame<'_>,
) -> Option<Ty> {
    let written = before.iter().rposition(|located| match &located.step {
        Step::Transfer(cell) => *cell == Cell::Scratch { offset, width },
        Step::Call(_) => true,
        _ => false,
    })?;
    let value = &before[..written];
    match &before[written].step {
        Step::Call(site) => passed_ty(site, offset),
        _ => {
            let Some(ty) = value_before(value, before[written].offset, hints, frame) else {
                // INT_TO_CHAR's mask staged in a temp first (debug info on),
                // `AW W#16#FF; T LB 1; CLR; A L 0.1; SAVE; L LB 1; T #outby`
                // (oracle lshc1204 FC39625-FC39628, FC39631-FC39634): a Char,
                // when nothing else types the mask.
                let copied = matches!(
                    before.get(written + 1),
                    None | Some(Located {
                        step: Step::Clr,
                        ..
                    })
                );
                return match value.last() {
                    Some(Located {
                        step:
                            Step::Mask {
                                width: Width::Word,
                                ones: 0xFF,
                            },
                        ..
                    }) if copied && width == Width::Byte => Some(Ty::Char),
                    _ => None,
                };
            };
            match hints.get(&before[written].offset) {
                Some(FlagHint::Recast) => recast_of(ty).map(|convert| convert.spec().to),
                _ => Some(ty),
            }
        }
    }
}

/// The type of the value `step` loads from the cell the call right before
/// it, `before`, returned it in.
fn returned_ty(before: Option<&Located>, step: &Step) -> Option<Ty> {
    match (&before?.step, step) {
        (Step::Call(site), Step::Load(Cell::Scratch { offset, .. })) => passed_ty(site, *offset),
        _ => None,
    }
}

/// Whether `step` reads scratch bytes `stored` (from, to): a load, a
/// call's staged actual or pointer, a spilled AR1 or AR2.
fn reads_scratch(step: &Step, stored: (u16, u16)) -> bool {
    let overlaps = |from: u16, len: u16| from < stored.1 && stored.0 < from.saturating_add(len);
    // A staged ANY takes ten bytes, the widest staging; a value placed for
    // an ANY is no wider than a double word.
    let place = |place: &Place| match *place {
        Place::Cell(Cell::Scratch { offset, width }) => overlaps(offset, bytes(width)),
        Place::ScratchValue { offset, .. } => overlaps(offset, 4),
        Place::Bit(BitCell::Scratch { byte, .. }) => overlaps(byte, 1),
        _ => false,
    };
    match step {
        Step::Load(Cell::Scratch { offset, width }) => overlaps(*offset, bytes(*width)),
        Step::Logic {
            cell: BitCell::Scratch { byte, .. },
            ..
        } => overlaps(*byte, 1),
        Step::LoadAr1 { spill: Some(spill) } | Step::RestoreAr2(spill) => overlaps(*spill, 4),
        Step::Call(site) => site.params.iter().any(|param| match &param.pass {
            Pass::Value { place: at, .. } => place(at),
            Pass::Reference { scratch, .. } | Pass::Any { scratch } | Pass::Pointer { scratch } => {
                overlaps(*scratch, 10)
            }
            _ => false,
        }),
        _ => false,
    }
}

fn bytes(width: Width) -> u16 {
    match width {
        Width::Bit | Width::Byte => 1,
        Width::Word => 2,
        Width::Dword => 4,
    }
}

/// The type of the actual staged at scratch byte `offset`: its formal's,
/// by the next call that passes the cell (oracle lift537 FC13110, `ia :=
/// ix + 1` staged in `LW 10` for an INT formal).
fn staged_ty(steps: &[Located], offset: u16) -> Option<Ty> {
    let site = steps.iter().find_map(|located| match &located.step {
        Step::Call(site) => Some(site),
        _ => None,
    })?;
    passed_ty(site, offset)
}

/// The type of the formal `site` passes by value in scratch byte `offset`.
fn passed_ty(site: &CallSite, offset: u16) -> Option<Ty> {
    site.params.iter().find_map(|param| match param.pass {
        Pass::Value {
            kind,
            place: Place::Cell(Cell::Scratch { offset: staged, .. }),
        } if staged == offset => kind.value(),
        _ => None,
    })
}

/// The steps with DINT_TO_INT where a narrowing check was taken out
/// ([`FlagHint::Narrowed`]), and the narrowing to WORD where a WORD mask
/// was ([`FlagHint::Worded`]): its `TAK` is gone, the step after it finds
/// the narrowed value in ACCU1. DINT_TO_TOD goes where its range check was
/// ([`FlagHint::DayTime`]), in front of the instruction after the check's
/// exit: unoptimized code stages the value there, `I008: T LD 30; CLR; A L
/// 28.1; SAVE; ..; L LD 30` for `DINT_TO_TOD(outdi8) - ..` (oracle
/// cdur1125a FC31209), where optimized code goes on with the copy.
pub(super) fn narrow(steps: Vec<Located>, hints: &FlagHints) -> Vec<Located> {
    let mut pending = hints
        .iter()
        .filter_map(|(&offset, hint)| match hint {
            FlagHint::Narrowed => Some((offset, Step::Convert(Convert::DIntToInt))),
            FlagHint::Worded => Some((offset, Step::Narrow(Ty::Bits(Bits::Word)))),
            FlagHint::DayTime => Some((offset, Step::Convert(Convert::DIntToTod))),
            FlagHint::Codeless(copy) => Some((offset, Step::Codeless(*copy))),
            _ => None,
        })
        .peekable();
    let mut narrowed = Vec::with_capacity(steps.len());
    for located in steps {
        // DINT_TO_TOD goes before the instruction after its exit as well:
        // unoptimized code stages its value there, `I008: T LD 2` for
        // `DINT_TO_TOD(kx) < ..` (oracle cc1125a FC26576, FC26596).
        let due = |(offset, step): &(usize, Step)| {
            *offset < located.offset
                || *offset == located.offset && matches!(step, Step::Convert(Convert::DIntToTod))
        };
        while let Some((offset, step)) = pending.next_if(due) {
            narrowed.push(Located { offset, step });
        }
        narrowed.push(located);
    }
    narrowed
}

/// The steps with the inner conversion of a chain after the values it
/// recasts ([`FlagHint::Recast`]): INT_TO_WORD after an INT, DINT_TO_DWORD
/// after a DINT, WORD_TO_INT after a WORD, so the outer one is named
/// from the type it converts (oracle lift539 FC13122-FC13124, lift540
/// FC13129-FC13136). Another value stays as it is. Unoptimized code
/// stages the inner one's value in an undeclared cell: its conversion
/// goes before that store (lift541 FC13139, FC13140), typed by the value
/// before it, or by the variable the cell is stored into next when a
/// conversion without code goes there: `DB1.t := DINT_TO_TIME(a MOD b)` is
/// `MOD; T LD 42; L LD 42; T LD 42; L LD 42; T DBD 20` (the pairwise
/// fuzzer, seed 65's FB20155).
pub(super) fn recast(steps: Vec<Located>, hints: &FlagHints, frame: &Frame<'_>) -> Vec<Located> {
    let mut recast = Vec::with_capacity(steps.len());
    let mut last: Option<Ty> = None;
    // Whether `last` is an arithmetic's, whose own type does not tell a
    // TIME's `+D` from a DINT's.
    let mut last_arith = false;
    // The cells an arithmetic's value is staged in unrecast, and whether
    // ACCU1 holds one reloaded: a stored member stages it twice, `-D; T LD
    // 30; L LD 30; T LD 30; CLR; A L 28.1; SAVE; L LD 30; T DBD 4` for
    // `DB20000.gdint := TIME_TO_DINT(.. - ..)` (oracle cdur1125a FC31209).
    let mut arith_cells: BTreeSet<u16> = BTreeSet::new();
    let mut reloaded_arith = false;
    let mut staged: BTreeMap<u16, Ty> = BTreeMap::new();
    let stored: Vec<Option<Ty>> = (0..steps.len())
        .map(|at| stored_ty(&steps[at..], frame))
        .collect();
    let direct: Vec<Option<Ty>> = (0..steps.len())
        .map(|at| direct_store(&steps[at..], frame))
        .collect();
    // Whether a DWORD scratch cell a DINT is staged into only ever goes on
    // to a byte mask, `T LD 8; L LD 8; T LD 8; L LD 8; AD DW#16#FF`: the
    // mask names the conversion, so the DINT needs no link in front of it
    // (see the transfer arm below).
    let masked_byte: Vec<bool> = (0..steps.len())
        .map(|at| match steps[at].step {
            Step::Transfer(Cell::Scratch { offset: cell, .. }) => {
                reaches_byte_mask(&steps[at + 1..], cell)
            }
            _ => false,
        })
        .collect();
    // Whether a cell is staged again before its value is used: each stage
    // is a conversion without code of its own, `/D; T LD 32; L LD 32; T LD
    // 32; SAVE; L LD 32; T LD 32; SAVE; L LD 32; L #indi14; -D` for
    // `DWORD_TO_DINT(DINT_TO_DWORD(tmpdires / 0)) - indi14` (the pairwise
    // fuzzer, seed 1601's FC20602), so the reloaded arithmetic's is the
    // first of them and not the one its use names.
    let restaged: Vec<bool> = (0..steps.len())
        .map(|at| restaged_cell(&steps[at..]))
        .collect();
    // Whether the step after one is a recast's store: a call's result
    // loaded only to be staged again for a conversion has the type the call
    // returns, though no cell holds it yet, `UC FC 20004 {..}; L LD 50; T
    // LD 46; A L 34.1; SAVE; L LD 36; L LD 46; -D` for `DINT_TO_TIME(..) -
    // DINT_TO_TIME(FC20004(..))` (oracle fz1126s1641 FB20901).
    let recast_next: Vec<bool> = (0..steps.len())
        .map(|at| {
            steps.get(at + 1).is_some_and(|next| {
                matches!(next.step, Step::Transfer(Cell::Scratch { .. }))
                    && hints.get(&next.offset) == Some(&FlagHint::Recast)
            })
        })
        .collect();
    for (at, located) in steps.into_iter().enumerate() {
        let hinted = hints.get(&located.offset) == Some(&FlagHint::Recast);
        let offset = located.offset;
        let value = match &located.step {
            Step::Arith { ty, .. } | Step::Negate(ty) => Some(Ty::Num(*ty)),
            Step::Load(Cell::Var(var)) => frame.value_ty(*var),
            // `L LW [AR1,P#8.0]; T LW 26; L LW 26; T LW 26` for
            // `WORD_TO_INT(INT_TO_WORD(av[ki]))` (oracle lift662 FC14171).
            Step::Load(Cell::Element(element)) => frame
                .array(element.array)
                .and_then(|layout| layout.kind()?.value()),
            Step::Load(Cell::Scratch { offset, .. }) => staged.get(offset).copied(),
            Step::LoadConst(literal) => Some(literal.ty()),
            Step::Convert(convert) => Some(convert.spec().to),
            Step::Widen(convert) if hinted => Some(convert.spec().to),
            Step::Mask {
                width: Width::Dword,
                ones: 0xFF,
            } => Some(Ty::Widened(Bits::Byte)),
            _ => None,
        };
        // A call's value its own copy recasts, `UC FC 25104 {..}; L LD 10; A
        // L 0.1; SAVE` beside the other operand held across the call
        // (oracle lift808 FC25135).
        let returned = (hinted || recast_next[at])
            .then(|| returned_ty(recast.last(), &located.step))
            .flatten();
        let value = value.or(returned);
        if let Step::Transfer(Cell::Scratch {
            offset: cell,
            width,
        }) = located.step
        {
            // A DINT staged in a word is narrowed, `L #d; T LW 34; L LW 34;
            // T LW 34` for `INT_TO_WORD(DINT_TO_INT(d))` without the OK flag
            // (oracle lift483 FC11240).
            let convert = last.and_then(|ty| match (ty, width) {
                // A DINT the narrowing check did not touch, staged in the word
                // of its own use, is that use's DINT_TO_WORD and not an
                // INT: `DB20000.gword := DINT_TO_WORD(TIME_TO_DINT(t))`
                // unoptimized is `L #t; T LD 8; L LD 8; T LD 8; L LD 8; T LW
                // 8; L LW 8; T DBW 12`, one word stage, against the two of
                // the source's own `INT_TO_WORD(DINT_TO_INT(..))` (`L #t; ..;
                // T LW 8; L LW 8; T LW 8; L LW 8; T DBW 12`); narrowing here
                // instead adds the INT_TO_WORD the source does not have and
                // the block recompiles differently (oracle lift745f FC16807,
                // FC16808, FC16847, FC16848, the four of thirty rc1121zg read
                // different).
                (Ty::Num(Num::DInt), Width::Word)
                    if !hinted && stored[at] == Some(Ty::Bits(Bits::Word)) =>
                {
                    Some(Step::Convert(Convert::DIntToWord))
                }
                _ if !hinted => None,
                (Ty::Num(Num::DInt), Width::Word) => Some(Step::Convert(Convert::DIntToInt)),
                // A REAL staged by a conversion without code went to its
                // bits, `L #kr; T LD 2; A L 0.1; SAVE; L LD 2; T LD 2; CLR; A L
                // 0.1; SAVE; L LD 2; L #ks; -R` for
                // `DWORD_TO_REAL(REAL_TO_DWORD(kr)) - ks` unoptimized (oracle
                // cc1125a FC26661, FC26664).
                (Ty::Num(Num::Real), Width::Dword) => Some(Step::Convert(Convert::RealToDWord)),
                // An arithmetic's result is of the type its use takes:
                // `+D; T LD 2; L LD 2; T LD 2; L #dv; L LD 2; -D` for `dv -
                // TIME_TO_DINT(tv + tv)` (oracle lift671 FC14354).
                (Ty::Num(Num::DInt), _)
                    if (last_arith || reloaded_arith && !restaged[at])
                        && let Some(to) = stored[at] =>
                {
                    Some(Step::Recast {
                        to,
                        otherwise: recast_into(ty, Some(to)),
                    })
                }
                (Ty::Num(Num::DInt), Width::Dword) if masked_byte[at] => None,
                // A widened BYTE staged in a word and restaged there goes
                // to an INT as BYTE_TO_INT alone, `AD DW#16#FF; T LW 18; L
                // LW 18; T LW 18; L LW 18; T DBW 0` (the mega upload's
                // FB314, recompiled from CHAR_TO_INT(BYTE_TO_CHAR(..)) to
                // a byte stage first, `T LB 17; L LB 17; T LW 18`).
                (Ty::Widened(Bits::Byte), Width::Word) if stored[at] == Some(Ty::Num(Num::Int)) => {
                    Some(Step::Convert(Convert::ByteToInt))
                }
                _ => recast_into(ty, stored[at]).map(Step::Convert),
            });
            let unrecast = convert.is_none();
            if let Some(step) = convert {
                last = match &step {
                    Step::Convert(convert) => Some(convert.spec().to),
                    Step::Recast { to, .. } => Some(*to),
                    _ => last,
                };
                recast.push(Located { offset, step });
            }
            // A widened BYTE staged in a byte is the CHAR it went for, as the
            // machine stages it: `rec.mint := CHAR_TO_INT(BYTE_TO_CHAR(b))`
            // unoptimized with debug info is `AD DW#16#FF; T LB 31; L LB 31;
            // T LW 32; L LW 32; T #rec.mint` (the pairwise fuzzer, seed 74's
            // FC20132).
            let last = match (last, width) {
                (Some(Ty::Widened(Bits::Byte)), Width::Byte) => Some(Ty::Char),
                _ => last,
            };
            match last {
                Some(ty) => staged.insert(cell, ty),
                None => staged.remove(&cell),
            };
            if unrecast && last_arith {
                arith_cells.insert(cell);
            } else {
                arith_cells.remove(&cell);
            }
            recast.push(located);
            continue;
        }
        last_arith = matches!(located.step, Step::Arith { .. } | Step::Negate(_));
        reloaded_arith = matches!(located.step,
            Step::Load(Cell::Scratch { offset, .. }) if arith_cells.contains(&offset));
        // An element's load converts only where the flag copy says a
        // conversion without code followed it: `L DBW [AR1,P#0.0]; CLR; A L
        // 8.1; SAVE` for `INT_TO_WORD(DB1.a[n].st)` (oracle lift611
        // FC13870), not the `INT_TO_BYTE(arrv[kidx])` whose own byte mask
        // names it (fz1119n871 FC20589).
        let loads = last_arith
            || returned.is_some()
            || matches!(located.step, Step::Load(Cell::Var(_)) | Step::Mask { .. })
            || hinted && matches!(located.step, Step::Load(Cell::Element(_)))
            // ROUND's, TRUNC's or a widening's value an operation takes, its
            // second copy a conversion's, `RND; ..; CLR; A L 36.1; SAVE; SAVE;
            // L #a; TAK; T LD 38` (oracle cdur1125a FB31157; copies.rs
            // `operand_follows`).
            || hinted
                && matches!(
                    located.step,
                    Step::Convert(Convert::Round | Convert::Trunc | Convert::IntToDInt)
                        | Step::Widen(Convert::IntToDInt)
                );
        let masked = matches!(located.step, Step::Mask { .. });
        // An INT's mask that copies as an inner conversion is INT_TO_CHAR,
        // its outer one follows from the use (oracle lift678 FC14762).
        let char_mask = hinted
            && matches!(
                located.step,
                Step::Mask {
                    width: Width::Word,
                    ones: 0xFF
                }
            );
        recast.push(located);
        last = value;
        if char_mask {
            recast.push(Located {
                offset,
                step: Step::Recast {
                    to: Ty::Char,
                    otherwise: None,
                },
            });
            last = Some(Ty::Char);
            continue;
        }
        let used = stored.get(at + 1).copied().flatten().or_else(|| {
            masked
                .then(|| direct.get(at + 1).copied().flatten())
                .flatten()
        });
        if let Some(convert) = value
            .filter(|_| hinted && loads)
            .and_then(|ty| recast_into(ty, used))
        {
            recast.push(Located {
                offset,
                step: Step::Convert(convert),
            });
            last = Some(convert.spec().to);
        }
    }
    recast
}

/// The kept constant a word logic's copy of the flag stands for: `L DW#16#1;
/// L #d; AD; SAVE; OD` is `(16#1 AND d) OR DINT_TO_DWORD(DINT#1)`, the folded
/// conversion's result being the constant ACCU2 still held after the first
/// operation (oracle lift630 FC1221, FC1222, FB1223, FB1224; seed 11's
/// FB20047). The function is written back as the load and the conversion it
/// folded, DINT_TO_DWORD of a DINT and INT_TO_WORD of an INT, as the source
/// of all five has it. A first operand that is no constant leaves the copy to
/// [`unowned_logic_copies`].
pub(super) fn kept_constant_logic(steps: &mut Vec<Located>, hints: &FlagHints) {
    let mut inserts = Vec::new();
    for at in 2..steps.len() {
        let Step::BitLogic { width, .. } = steps[at].step else {
            continue;
        };
        if hints.get(&steps[at].offset) != Some(&FlagHint::LogicCopy) {
            continue;
        }
        let Step::LoadConst(Literal::Bits { value, .. }) = steps[at - 2].step else {
            continue;
        };
        if !matches!(steps[at - 1].step, Step::Load(_)) {
            continue;
        }
        let mut next = at + 1;
        while matches!(steps.get(next).map(|s| &s.step), Some(Step::Save)) {
            next += 1;
        }
        let Some(Step::BitLogic { width: second, .. }) = steps.get(next).map(|s| s.step.clone())
        else {
            continue;
        };
        let (literal, convert) = match (width, second) {
            (Width::Dword, Width::Dword) => (Literal::DInt(value as i32), Convert::DIntToDWord),
            (Width::Word, Width::Word) => (Literal::Int(value as u16 as i16), Convert::IntToWord),
            _ => continue,
        };
        inserts.push((next, steps[next].offset, literal, convert));
    }
    for (at, offset, literal, convert) in inserts.into_iter().rev() {
        steps.insert(
            at,
            Located {
                offset,
                step: Step::Convert(convert),
            },
        );
        steps.insert(
            at,
            Located {
                offset,
                step: Step::LoadConst(literal),
            },
        );
    }
}

/// A word logic operation's copy of the flag ([`FlagHint::LogicCopy`])
/// with its value stored as the bit string it is: no conversion owns the
/// copy, a function folded away does, `OW; T #ow; SAVE` for `ow := (wa OR
/// wb) OR SHR(IN := 16#1, N := 4)` (oracle lift627 FC1191, FB1192), and
/// no text gives it. Stored as an INT or a DINT, the conversion's. So
/// when the next word logic of its width takes it: the constant combined
/// with it may be the one ACCU2 kept, `L DW#16#1; L #d; AD; SAVE; OD` for
/// `(16#1 AND d) OR DINT_TO_DWORD(DINT#1)` (oracle lift630 FC1221).
pub(super) fn unowned_logic_copies(
    steps: &[Located],
    hints: &FlagHints,
    frame: &Frame<'_>,
) -> Result<(), Unsupported> {
    for (at, located) in steps.iter().enumerate() {
        let Step::BitLogic { width, .. } = located.step else {
            continue;
        };
        if hints.get(&located.offset) != Some(&FlagHint::LogicCopy) {
            continue;
        }
        let bits = match width {
            Width::Word => Bits::Word,
            Width::Dword => Bits::DWord,
            _ => continue,
        };
        let taken = steps[at + 1..]
            .iter()
            .find(|next| !matches!(next.step, Step::Save))
            .and_then(|next| match next.step {
                Step::Transfer(Cell::Var(var)) => frame.value_ty(var),
                Step::BitLogic { width: next, .. } if next == width => Some(Ty::Bits(bits)),
                _ => None,
            });
        // The logic's value stored into a WORD and straight on into an INT
        // is WORD_TO_INT of the first: the two copies after the stores are
        // the logic's and the conversion's, `OW; T #w; T #RET_VAL; SAVE;
        // SAVE` for `w := hiw OR BYTE_TO_WORD(bb); RET_VAL :=
        // WORD_TO_INT(w)` with optimization and no debug info (oracle
        // ltxt1204 FC39101, FC39109, FC39125; unoptimized code reloads `w`
        // and copies the same twice).
        if stored_on_as_int(&steps[at + 1..], frame) {
            continue;
        }
        // A BYTE the logic of two BYTEs goes to takes no conversion
        // without code either, `OW; T #rec.mbyte; SAVE; L DW#16#3E8` for
        // `rec.mbyte := WORD_TO_BYTE(wa) OR WORD_TO_BYTE(wb); dw :=
        // DINT_TO_DWORD(DINT#1000)` (oracle lift677 FC14675; seed 79's
        // FC20117).
        if matches!(taken, Some(Ty::Bits(_))) {
            return Err(Unsupported::at(
                located.offset,
                Reason::FlagCopyAfterBitsStore,
            ));
        }
    }
    Ok(())
}

/// Whether the steps open with a store and a second store of the same
/// value into an INT variable.
fn stored_on_as_int(steps: &[Located], frame: &Frame<'_>) -> bool {
    matches!(
        steps,
        [
            Located { step: Step::Transfer(Cell::Var(_)), .. },
            Located { step: Step::Transfer(Cell::Var(into)), .. },
            ..
        ] if frame.value_ty(*into) == Some(Ty::Num(Num::Int))
    )
}

/// The steps with each load of an INT member of a global DB that a copy
/// of the flag alone follows ([`FlagHint::AbsoluteWord`]) read as
/// WORD_TO_INT of the DB's absolute word, where the value is used as an
/// INT: stored into an INT, `n := WORD_TO_INT(DB1.DW[0])`, or added as
/// one, `WORD_TO_INT(DB1.DW[0]) + 1` (oracle lift612 FC13874-FC13876).
/// Used as a WORD the copy is INT_TO_WORD's, `w := INT_TO_WORD(DB1.n)`
/// has the same code.
pub(super) fn absolute_words(
    steps: Vec<Located>,
    hints: &FlagHints,
    frame: &Frame<'_>,
) -> Vec<Located> {
    let int = Some(Ty::Num(Num::Int));
    let mut read = Vec::with_capacity(steps.len());
    for (at, located) in steps.iter().enumerate() {
        // A copy the store right after the load takes for the value it
        // holds ([`FlagHint::HeldConversions`]) is no absolute read's: the
        // load is the DB member the source names, `n := DB.p` with the
        // index `a[WORD_TO_INT(INT_TO_WORD(n))]` copying twice there
        // (oracle pr1123c FC23127 against FC23128, FC23129, where the
        // absolute read keeps a copy of its own).
        let explained = steps
            .get(at + 1)
            .filter(|next| matches!(next.step, Step::Transfer(Cell::Var(_))))
            .is_some_and(|next| {
                matches!(
                    hints.get(&next.offset),
                    Some(FlagHint::HeldConversions { .. })
                )
            });
        let absolute = match located.step {
            Step::Load(Cell::Var(var))
                if !explained
                    && hints.get(&located.offset) == Some(&FlagHint::AbsoluteWord)
                    && frame.value_ty(var) == int
                    && used_as_int(&steps[at + 1..], frame) =>
            {
                frame.data_byte(var)
            }
            _ => None,
        };
        let Some((db, byte)) = absolute else {
            read.push(located.clone());
            continue;
        };
        read.push(Located {
            offset: located.offset,
            step: Step::Load(Cell::Through(Through {
                space: Space::Db(db),
                width: Width::Word,
                byte,
                bit: 0,
                indexed: false,
            })),
        });
        read.push(Located {
            offset: located.offset,
            step: Step::Convert(Convert::WordToInt),
        });
    }
    read
}

/// Whether the steps after a load use its value as an INT: they store it
/// into an INT variable, or load one operand and take the INT sum,
/// difference or product.
fn used_as_int(after: &[Located], frame: &Frame<'_>) -> bool {
    let int = Some(Ty::Num(Num::Int));
    let int_operation = |step: &Step| matches!(step, Step::Arith { ty: Num::Int, .. });
    match after {
        [first, ..] if matches!(first.step, Step::Transfer(Cell::Var(var)) if frame.value_ty(var) == int) => {
            true
        }
        [first, ..] if int_operation(&first.step) => true,
        [operand, operation, ..] => {
            matches!(operand.step, Step::Load(_) | Step::LoadConst(_))
                && int_operation(&operation.step)
        }
        _ => false,
    }
}

/// The type a value staged in a scratch cell, the first of `steps`, is
/// used as when the cell is loaded back, staged there again, and stored
/// into a variable or taken by an arithmetic with one: the copies of the OK
/// flag and the DB the store opens do not use it, `T LD 40; CLR; A L 36.1; SAVE; L LD
/// 40; L DB1.DBD 20; -D` for `DINT_TO_TIME(d) - DB1.t` (the pairwise fuzzer,
/// seed 65's FB20226).
fn stored_ty(steps: &[Located], frame: &Frame<'_>) -> Option<Ty> {
    let (first, rest) = steps.split_first()?;
    let Step::Transfer(cell @ Cell::Scratch { .. }) = &first.step else {
        return None;
    };
    let at = rest.iter().position(|located| match &located.step {
        Step::Transfer(again) | Step::Load(again) => again != cell,
        Step::Clr | Step::Save | Step::Logic { .. } | Step::OpenDb { .. } => false,
        _ => true,
    })?;
    // The other operand loaded before the cell's reload is the right one
    // too: `T LD 2; L LD 2; T LD 2; L #dv; L LD 2; -D` for `dv -
    // TIME_TO_DINT(tv + tv)` (oracle lift671 FC14354).
    let next: Vec<&Step> = rest[at..]
        .iter()
        .take(3)
        .map(|located| &located.step)
        .collect();
    match next[..] {
        [Step::Transfer(Cell::Var(var)), ..]
        | [
            Step::Load(Cell::Var(var)),
            Step::Arith { .. } | Step::Compare { .. },
            ..,
        ] => frame.value_ty(*var),
        // A comparison with a variable the same, `T LW 8; L #inwo26; L LW
        // 8; ==I` for `inwo26 = DINT_TO_WORD(TIME_TO_DINT(t))`: the word
        // stage of a DINT is its DINT_TO_WORD, where the source's own
        // `INT_TO_WORD(DINT_TO_INT(..))` stages the word twice (oracle
        // lift745b FC16867, FC16868 against FC16887, FC16888).
        [
            Step::Load(Cell::Var(var)),
            Step::Load(again),
            Step::Arith { .. } | Step::Compare { .. },
        ] if again == cell => frame.value_ty(*var),
        // A bit string constant's the same, `T LW 2; L W#16#F0F0; L LW 2;
        // ==I` and `T LW 2; L LW 2; L W#16#F0F0; ==I` for the two sides of
        // `W#16#F0F0 = DINT_TO_WORD(TIME_TO_DINT(t))` (oracle pr1124f
        // FC24400-FC24407). A number's is not: `T LW 2; L 1; L LW 2; ==I`
        // is a CASE's label beside its selector, `CASE BYTE_TO_INT(b)`
        // (lift163 FC3659).
        [
            Step::LoadConst(literal @ Literal::Bits { .. }),
            Step::Arith { .. } | Step::Compare { .. },
            ..,
        ] => Some(literal.ty()),
        [
            Step::LoadConst(literal @ Literal::Bits { .. }),
            Step::Load(again),
            Step::Arith { .. } | Step::Compare { .. },
        ] if again == cell => Some(literal.ty()),
        _ => None,
    }
}

/// The type of the variable the value is stored into right after its
/// copies of the flag.
fn direct_store(steps: &[Located], frame: &Frame<'_>) -> Option<Ty> {
    match steps
        .iter()
        .find(|next| !matches!(next.step, Step::Save))?
        .step
    {
        Step::Transfer(Cell::Var(var)) => frame.value_ty(var),
        _ => None,
    }
}

/// Whether the scratch cell the first of `steps` writes is written again
/// before anything but its own reloads and the flag's copies.
fn restaged_cell(steps: &[Located]) -> bool {
    let Some((first, rest)) = steps.split_first() else {
        return false;
    };
    let Step::Transfer(cell @ Cell::Scratch { .. }) = &first.step else {
        return false;
    };
    rest.iter()
        .take_while(|located| match &located.step {
            Step::Load(again) => again == cell,
            Step::Transfer(again) => again == cell,
            Step::Clr | Step::Save | Step::Logic { .. } | Step::OpenDb { .. } => true,
            _ => false,
        })
        .any(|located| located.step == Step::Transfer(*cell))
}

/// Whether what `steps` does after a DWORD scratch cell `cell` was written
/// leads to a byte mask, following the cell through its own loads and
/// re-stagings, `L LD 8; T LD 8; L LD 8; AD DW#16#FF`.
fn reaches_byte_mask(steps: &[Located], cell: u16) -> bool {
    let mut staged = false;
    for located in steps {
        match &located.step {
            Step::Load(Cell::Scratch { offset, .. }) if *offset == cell => staged = true,
            Step::Transfer(Cell::Scratch { offset, .. }) if *offset == cell && staged => {}
            Step::Mask {
                width: Width::Dword,
                ones: 0xFF,
            } if staged => return true,
            _ => return false,
        }
    }
    false
}

/// The conversion without code that recasts a value of type `ty` staged
/// for a use of type `used`, or the one a value of its type goes through.
fn recast_into(ty: Ty, used: Option<Ty>) -> Option<Convert> {
    // A byte's mask stored as a WORD copies as its own BYTE_TO_WORD,
    // `AW W#16#FF; ..; SAVE; AD DW#16#FF; SAVE; T #w` for `w :=
    // BYTE_TO_WORD(INT_TO_BYTE(n))` (oracle lift501 FB11624); stored as
    // an INT, as the inner BYTE_TO_CHAR of CHAR_TO_INT (lift672 FC14414).
    if ty == Ty::Widened(Bits::Byte) {
        return (used == Some(Ty::Num(Num::Int))).then_some(Convert::ByteToChar);
    }
    match used.map(|to| Convert::implicit(ty, to)) {
        Some(Ok(Some(convert))) => Some(convert),
        _ => recast_of(ty),
    }
}

/// The conversion without code that recasts a value of type `ty`.
fn recast_of(ty: Ty) -> Option<Convert> {
    match ty {
        Ty::Num(Num::Int) => Some(Convert::IntToWord),
        Ty::Num(Num::DInt) => Some(Convert::DIntToDWord),
        Ty::Bits(Bits::Word) => Some(Convert::WordToInt),
        // A product of DINTs only (lift672 FC14390).
        Ty::Time(crate::machine::Temporal::Time) => Some(Convert::TimeToDInt),
        _ => None,
    }
}

/// The constant a function converts to `literal`, and the function.
fn folded_source(literal: Literal) -> Option<(Literal, Convert)> {
    match literal {
        Literal::DInt(value) => match i16::try_from(value) {
            Ok(value) => Some((Literal::Int(value), Convert::IntToDInt)),
            // Past an INT the REAL ROUND folds: `ROUND(-100000.0)` and
            // `-DINT#1000 * ROUND(100.0)` are both `SAVE; L L#-100000`
            // (oracle lift673 FC14440-FC14444; the pairwise fuzzer, seed
            // 73's FC20090). Exact for |value| < 2^24.
            Err(_) if value.unsigned_abs() < 1 << 24 => {
                Some((Literal::Real((value as f32).to_bits()), Convert::Round))
            }
            Err(_) => None,
        },
        Literal::Int(value) => Some((Literal::DInt(value.into()), Convert::DIntToInt)),
        Literal::Real(bits) => {
            let value = f32::from_bits(bits);
            // Exact for |value| < 2^24: the single holds every such integer.
            let whole = value.fract() == 0.0 && value.abs() < 16_777_216.0;
            whole.then_some((Literal::DInt(value as i32), Convert::DIntToReal))
        }
        // A negative INT keeps its bits, `L W#16#FFFF` for `INT_TO_WORD(-1)`
        // (oracle lift549 FC13189).
        Literal::Bits {
            bits: Bits::Word,
            value,
        } => Some((
            Literal::Int(u16::try_from(value).ok()?.cast_signed()),
            Convert::IntToWord,
        )),
        // `L DW#16#4` for `DINT_TO_DWORD(DINT#5 - DINT#1)` (oracle lift526
        // FC12996); a negative DINT keeps its bits, `L DW#16#FFFFFFFB` for
        // `DINT_TO_DWORD(-DINT#5)` (the pairwise fuzzer, seed 47's FB20010).
        Literal::Bits {
            bits: Bits::DWord,
            value,
        } => Some((Literal::DInt(value.cast_signed()), Convert::DIntToDWord)),
        // DINT_TO_TIME takes no code, so its copy is all the code keeps of
        // it: `+D; SAVE; L T#5MS` for `DINT_TO_TIME(ixd) + DINT_TO_TIME(DINT#5)`
        // (oracle lift678 FC14817, the checked run's FC14816/FC14818; the
        // pairwise fuzzer, seed 1076's FC20216, `DINT_TO_TIME(DINT#0 /
        // outdi9)`). The millis of the TIME literal are the DINT it was made
        // from.
        Literal::Time(millis) => Some((Literal::DInt(millis), Convert::DIntToTime)),
        _ => None,
    }
}

/// The INT a folded `L B#16#..` stored to a CHAR or a BYTE was converted
/// from, `INT_TO_CHAR(0)` for `BYTE_TO_CHAR(b XOR b)`.
fn folded_byte(literal: Literal, stored: Option<&Ty>) -> Option<(Literal, Convert)> {
    let Literal::Bits {
        bits: Bits::Byte,
        value,
    } = literal
    else {
        return None;
    };
    let convert = match stored? {
        Ty::Char => Convert::IntToChar,
        Ty::Bits(Bits::Byte) => Convert::IntToByte,
        _ => return None,
    };
    Some((Literal::Int(i16::from(u8::try_from(value).ok()?)), convert))
}

/// The flag cell a [`Step::BcdCheck`] clears is read right after it, `CLR; A
/// L0.2; A L0.1; SD T 10`: the call's S is the RLO before the check and the
/// flag, which is TRUE unless the value is no BCD number. The call has no
/// such input, so the read of the flag is dropped, and a flag cell that is
/// not the frame's is no check.
pub(super) fn checked_values(
    steps: Vec<Located>,
    frame: &Frame<'_>,
) -> Result<Vec<Located>, Unsupported> {
    let mut kept: Vec<Located> = Vec::with_capacity(steps.len());
    let mut after = 0;
    let mut flag = None;
    for located in steps {
        after += 1;
        if let Step::BcdCheck { flag: cell, .. } = located.step {
            if Some(cell) != frame.flag() {
                return Err(Unsupported::at(located.offset, Reason::Template));
            }
            flag = Some(cell);
            after = 0;
        }
        let read = matches!(
            (&located.step, flag),
            (Step::Logic { op: Logic::And, negate: false, cell: BitCell::Var(var) }, Some(cell))
                if *var == cell
        );
        let previous = kept.last().map(|before| &before.step);
        if read && after == 3 && matches!(previous, Some(Step::Logic { .. })) {
            flag = None;
            continue;
        }
        kept.push(located);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::CodelessCopy;

    fn at(offset: usize, step: Step) -> Located {
        Located { offset, step }
    }

    /// Offsets of fz1126s1641 FB21405 (`L #inre19; TRUNC; TAK; T LD 22; TAK;
    /// ..; SAVE; SAVE; L LD 22; +D`): the spill's copy is a recast's, or the
    /// right operand's beside copy of the pair rule.
    #[test]
    fn recast_spill_rows() {
        let cell = Cell::Scratch {
            offset: 22,
            width: Width::Dword,
        };
        let steps = [
            at(256, Step::Convert(Convert::Trunc)),
            at(258, Step::Swap),
            at(260, Step::Transfer(cell)),
            at(264, Step::Swap),
            at(290, Step::Load(cell)),
        ];
        let rows: [(FlagHints, bool); 4] = [
            (FlagHints::from([(264, FlagHint::Recast)]), true),
            (
                FlagHints::from([(288, FlagHint::Codeless(CodelessCopy::Beside))]),
                true,
            ),
            // a beside copy after the reload belongs to the next operand
            (
                FlagHints::from([(300, FlagHint::Codeless(CodelessCopy::Beside))]),
                false,
            ),
            (FlagHints::new(), false),
        ];
        for (hints, want) in rows {
            assert_eq!(recast_spill(&steps, &hints), want, "{hints:?}");
        }
    }
}
