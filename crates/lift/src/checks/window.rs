//! A subscript's bounds check found by what it does, not by its
//! instructions: a window of code that ANDs the OK flag with comparisons
//! of a DINT with constants, and whose removal leaves everything the code
//! reads after it as it was. The compiler writes the check in more than
//! one shape (with optimization, `L L#1; >=D; A L 0.1; = L 0.1; TAK; ..`,
//! lift141 FC 3531; without, through a bit of its own and a reloaded cell,
//! lift511 FC11951); each is one window the proof accepts.
//!
//! The proof runs the window twice from one symbolic state, once whole and
//! once with only its holes (stores to cells that stay live, such as the
//! open logic chain the compiler saves before the check, `L L#1; = L 0.2;
//! >=D`, lift143 FC 3561), and asks that ACCU1, ACCU2, RLO with /FC, the
//! condition codes and every cell come out equal, or be dead after the
//! window. The flag itself is the option's: the pragma restores what the
//! check did to it. A store to the flag that is not `flag AND bound` is
//! not a check (`OK := a >= b` of the source stays).

use super::{PROLOGUE, is};
use sclbench_mc7::{
    Area, Constant, Instr, InstrKind, Mnemonic, Operand, ParamArea, ParamDescriptor, Width, mn,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The longest window: the unoptimized check is 14 instructions.
const SPAN: usize = 16;

/// The bounds checks of `instructions`, each the indexes it drops.
pub(super) fn bounds_checks(instructions: &[Instr], flag: &Operand) -> Vec<Vec<usize>> {
    let code = Code::new(instructions);
    let mut checks = Vec::new();
    let mut covered = 0;
    for (anchor, store) in instructions.iter().enumerate().skip(PROLOGUE) {
        if anchor < covered || !is(store, mn!("=")) || store.operand() != Some(flag) {
            continue;
        }
        if let Some(window) = code.widest(anchor, flag) {
            covered = window.end;
            checks.push(window.dropped);
        }
    }
    checks
}

/// A window the proof accepted: its end and the indexes it drops.
struct Proven {
    end: usize,
    dropped: Vec<usize>,
}

struct Code<'i> {
    instructions: &'i [Instr],
    /// Instruction index by offset, for jump targets.
    index: BTreeMap<i64, usize>,
    /// Indexes a jump lands on.
    landings: Vec<bool>,
    /// /FC before each instruction.
    chains: Vec<Chain>,
}

impl<'i> Code<'i> {
    fn new(instructions: &'i [Instr]) -> Self {
        let index: BTreeMap<i64, usize> = instructions
            .iter()
            .enumerate()
            .map(|(at, instruction)| (instruction.offset as i64, at))
            .collect();
        let mut landings = vec![false; instructions.len()];
        for target in instructions.iter().filter_map(Instr::jump_target) {
            if let Some(&at) = index.get(&target) {
                landings[at] = true;
            }
        }
        let mut code = Code {
            instructions,
            index,
            landings,
            chains: Vec::new(),
        };
        code.chains = code.chains();
        code
    }

    /// The window around `anchor` that drops the most instructions, the
    /// earliest of equals.
    fn widest(&self, anchor: usize, flag: &Operand) -> Option<Proven> {
        let first = anchor.saturating_sub(SPAN - 1).max(PROLOGUE);
        let mut best: Option<Proven> = None;
        for start in first..=anchor {
            let last = (start + SPAN).min(self.instructions.len());
            for end in anchor + 1..=last {
                let Some(dropped) = self.prove(start..end, flag) else {
                    continue;
                };
                if best
                    .as_ref()
                    .is_none_or(|b| dropped.len() > b.dropped.len())
                {
                    best = Some(Proven { end, dropped });
                }
            }
        }
        best
    }

    /// The indexes `window` drops when the proof holds.
    fn prove(&self, window: Range<usize>, flag: &Operand) -> Option<Vec<usize>> {
        let code = &self.instructions[window.clone()];
        if !code.iter().all(in_window)
            || self.landings[window.start + 1..window.end].contains(&true)
        {
            return None;
        }
        let holes: Vec<bool> = code
            .iter()
            .map(|instruction| {
                is(instruction, mn!("="))
                    && instruction
                        .operand()
                        .is_some_and(|cell| cell != flag && !self.cell_dead(window.end, cell))
            })
            .collect();
        let start = State::new(self.chains[window.start]);
        let mut whole = start.clone();
        let mut stores = 0;
        for instruction in code {
            stores += usize::from(whole.step(instruction, flag)?);
        }
        let mut kept = start;
        for (instruction, _) in code.iter().zip(&holes).filter(|(_, hole)| **hole) {
            kept.step(instruction, flag)?;
        }
        (stores > 0 && self.same(&whole, &kept, window.end, flag)).then(|| {
            window
                .zip(holes)
                .filter(|(_, hole)| !hole)
                .map(|(at, _)| at)
                .collect()
        })
    }

    /// Whether the code from `at` on cannot tell `whole` from `kept`.
    fn same(&self, whole: &State, kept: &State, at: usize, flag: &Operand) -> bool {
        whole.matches(kept, self, at, flag)
    }

    /// /FC before each instruction on every path that reaches it, unknown
    /// where paths disagree or an instruction sets it in a way the walk
    /// does not follow; the block starts with /FC 0.
    fn chains(&self) -> Vec<Chain> {
        let mut chains: Vec<Option<Chain>> = vec![None; self.instructions.len()];
        self.walk_chains(&mut chains, 0, Chain::Closed);
        // Code no path reaches, a branch whose condition SCL folded to
        // FALSE, `JU A7d6; L #kidx; ITD; L L#1; >=D; A L 28.1; ..`, still has
        // its subscripts checked, from the /FC its source position had
        // (the pairwise fuzzer, seed 62's FB20044). A RETURN's `BEU` before
        // it leaves /FC 0 (STL manual, the status word of BEU), as the JCN
        // past the RETURN does where the next statement starts: `A L 28.1;
        // SAVE; BEU; JU A7d2; L #kidx; ITD; L L#1; >=D` for `IF c THEN
        // RETURN; END_IF; IF inwo3 <> (inwo3 OR inwo3) THEN arrv[kidx] :=
        // ..` (the pairwise fuzzer, seed 1190's FC21571).
        for at in 1..self.instructions.len() {
            if chains[at].is_some() {
                continue;
            }
            let before = &self.instructions[at - 1];
            let chain = match chains[at - 1] {
                Some(chain) if is(before, mn!("JU")) => chain,
                Some(_) if is(before, mn!("BEU")) => Chain::Closed,
                _ => continue,
            };
            self.walk_chains(&mut chains, at, chain);
        }
        chains
            .into_iter()
            .map(|chain| chain.unwrap_or(Chain::Unknown))
            .collect()
    }

    fn walk_chains(&self, chains: &mut [Option<Chain>], from: usize, chain: Chain) {
        let mut work = vec![(from, chain)];
        while let Some((at, chain)) = work.pop() {
            let Some(slot) = chains.get_mut(at) else {
                continue;
            };
            let joined = match *slot {
                None => chain,
                Some(known) if known == chain => continue,
                Some(Chain::Unknown) => continue,
                Some(_) => Chain::Unknown,
            };
            *slot = Some(joined);
            let instruction = &self.instructions[at];
            let after = match instruction.mnemonic() {
                // A call writes /FC 0 (STL manual, the status word of UC,
                // CC and CALL), and the callee's BE leaves it 0 again.
                _ if calls(instruction) => Chain::Closed,
                Some(mnemonic) => match chain_effect(mnemonic) {
                    Some(chain) => chain,
                    None if neutral(mnemonic)
                        || status_jump(mnemonic)
                        || mnemonic == mn!("SAVE") =>
                    {
                        joined
                    }
                    None => Chain::Unknown,
                },
                None => Chain::Unknown,
            };
            // A computed jump's targets are unknown: the walk stops there,
            // and what follows keeps the chains of its other paths.
            if let Some(next) = self.successors(at) {
                work.extend(next.into_iter().map(|next| (next, after)));
            }
        }
    }

    /// Which of ACCU1 and ACCU2 as they are at `at` some path reads before
    /// it replaces them.
    fn accus_live(&self, at: usize) -> [bool; 2] {
        // Which value of `at` each accumulator holds: 0 ACCU1, 1 ACCU2.
        let mut work = vec![(at, [Some(0), Some(1)])];
        let mut seen = BTreeSet::new();
        let mut live = [false; 2];
        let read = |slot: Option<usize>, live: &mut [bool; 2]| {
            if let Some(slot) = slot {
                live[slot] = true;
            }
        };
        while let Some((at, mut holds)) = work.pop() {
            let Some(instruction) = self.instructions.get(at) else {
                continue;
            };
            if holds == [None, None] || !seen.insert((at, holds)) {
                continue;
            }
            let effect = match instruction.mnemonic() {
                Some(mnemonic) if control(mnemonic) => Accu::None,
                Some(mnemonic) => accu_use(mnemonic, instruction.operand().is_some()),
                None => Accu::Unknown,
            };
            match effect {
                Accu::Push => holds = [None, holds[0]],
                Accu::Read1 => read(holds[0], &mut live),
                Accu::Swap => holds.swap(0, 1),
                Accu::Copy2 => holds[1] = holds[0],
                Accu::Copy1 => holds[0] = holds[1],
                Accu::Unary => {
                    read(holds[0], &mut live);
                    holds[0] = None;
                }
                Accu::Binary => {
                    read(holds[0], &mut live);
                    read(holds[1], &mut live);
                    holds[0] = None;
                }
                Accu::None => {}
                Accu::Unknown => {
                    holds.into_iter().for_each(|slot| read(slot, &mut live));
                    continue;
                }
            }
            match self.successors(at) {
                Some(next) => work.extend(next.into_iter().map(|next| (next, holds))),
                None => holds.into_iter().for_each(|slot| read(slot, &mut live)),
            }
        }
        live
    }

    /// Whether RLO and /FC at `at` are replaced on every path before
    /// anything reads them: a chain that starts anew, `CLR`/`SET`, the end
    /// of the block. When RLO holds the flag after the check (`saves_flag`),
    /// a call hands it over, and the end's lone `SAVE` copies it to BR, as
    /// the prologue's `SET; SAVE` does: the option's ENO, which the pragma
    /// restores (oracle lift502 FB11632, [`super::FlagHint::SavesFlag`]).
    fn rlo_dead(&self, at: usize, chains: [Chain; 2], saves_flag: bool) -> bool {
        let ends = |at: usize| {
            self.instructions
                .get(at)
                .is_none_or(|end| matches!(end.mnemonic(), Some(mn!("BE") | mn!("BEU"))))
        };
        self.every_path(at, |at, instruction| {
            let Some(mnemonic) = instruction.mnemonic() else {
                return Path::Live;
            };
            match mnemonic {
                // A call starts the callee's chain (/FC 0). The RLO it hands
                // over is the flag the check left, and the lifted source,
                // compiled with the option again, leaves it there again
                // (oracle lift219 FC 3863: `<=D; A L 0.1; = L 0.1; ..; UC
                // FC 3859`).
                _ if calls(instruction) && saves_flag => Path::Dead,
                mn!("CLR") | mn!("SET") | mn!("BE") | mn!("BEU") => Path::Dead,
                mn!("SAVE") if ends(at + 1) && saves_flag => Path::Dead,
                _ if first_check(mnemonic) && chains == [Chain::Closed; 2] => Path::Dead,
                _ if neutral(mnemonic) || status_jump(mnemonic) => Path::Next,
                _ => Path::Live,
            }
        })
    }

    /// Whether CC0/CC1 at `at` are written on every path before anything
    /// reads them.
    fn codes_dead(&self, at: usize) -> bool {
        self.every_path(at, |_, instruction| {
            let Some(mnemonic) = instruction.mnemonic() else {
                return Path::Live;
            };
            let reads = matches!(instruction.operand(), Some(Operand::Status(_)))
                || matches!(
                    mnemonic,
                    mn!("JZ")
                        | mn!("JN")
                        | mn!("JP")
                        | mn!("JM")
                        | mn!("JPZ")
                        | mn!("JMZ")
                        | mn!("JUO")
                        | mn!("JBI")
                        | mn!("JNBI")
                );
            if reads {
                Path::Live
            } else if writes_codes(mnemonic) {
                Path::Dead
            } else if !matches!(accu_use(mnemonic, false), Accu::Unknown) || control(mnemonic) {
                Path::Next
            } else {
                Path::Live
            }
        })
    }

    /// Whether every path from `at` writes `cell` before it reads any of
    /// its bytes; only a local cell can be dead.
    fn cell_dead(&self, at: usize, cell: &Operand) -> bool {
        let Some(bits) = local_bits(cell) else {
            return false;
        };
        self.every_path(at, |_, instruction| self.cell_use(instruction, cell, &bits))
    }

    /// Whether every path from `at` reaches a `Dead` verdict, or the end
    /// of the code, before a `Live` one.
    fn every_path(&self, at: usize, verdict: impl Fn(usize, &Instr) -> Path) -> bool {
        let mut seen = vec![false; self.instructions.len()];
        let mut work = vec![at];
        while let Some(at) = work.pop() {
            let Some(instruction) = self.instructions.get(at) else {
                continue; // The end of the code.
            };
            if std::mem::replace(&mut seen[at], true) {
                continue;
            }
            match verdict(at, instruction) {
                Path::Dead => continue,
                Path::Live => return false,
                Path::Next => {}
            }
            match self.successors(at) {
                Some(next) => work.extend(next),
                None => return false,
            }
        }
        true
    }

    fn cell_use(&self, instruction: &Instr, cell: &Operand, bits: &Range<u32>) -> Path {
        if let InstrKind::BlockCall { parameters, .. } = &instruction.kind {
            return if passes(parameters.as_deref(), bits) {
                Path::Live
            } else {
                Path::Next
            };
        }
        let Some(mnemonic) = instruction.mnemonic() else {
            return Path::Live; // A call macro, unknown bytes.
        };
        match instruction.operand() {
            Some(operand) if operand == cell && matches!(mnemonic, mn!("=") | mn!("T")) => {
                Path::Dead
            }
            Some(operand) if may_reach(operand, bits) => Path::Live,
            _ => Path::Next,
        }
    }

    /// The indexes control goes to after `at`; `None` where it is unknown.
    fn successors(&self, at: usize) -> Option<Vec<usize>> {
        let instruction = &self.instructions[at];
        // A call returns to the next instruction, as a CC that does not
        // call goes on to it.
        if calls(instruction) {
            return Some(vec![at + 1]);
        }
        let mnemonic = instruction.mnemonic()?;
        let target = || {
            let target = instruction.jump_target()?;
            self.index.get(&target).copied()
        };
        Some(match mnemonic {
            mn!("BE") | mn!("BEU") => Vec::new(),
            mn!("JU") => vec![target()?],
            mn!("JL") => return None,
            _ if instruction.jump().is_some() => vec![target()?, at + 1],
            _ => vec![at + 1],
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Chain {
    /// /FC = 0: the next logic operation starts a chain.
    Closed,
    Open,
    Unknown,
}

/// A value of the symbolic run. Equal values are equal on every input;
/// unequal ones may still be.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Value {
    /// What a place held before the window.
    Before(Place),
    Const(Constant),
    Compare(Mnemonic, Box<Value>, Box<Value>),
    /// An open chain ANDed with an operand.
    And(Box<Value>, Box<Value>),
    Not(Box<Value>),
    /// RLO after an `A` on a chain whose /FC is unknown.
    Unknown(usize),
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Place {
    Accu1,
    Accu2,
    Rlo,
    Codes,
    Cell(Operand),
}

#[derive(Clone)]
struct State {
    accu1: Value,
    accu2: Value,
    rlo: Value,
    chain: Chain,
    codes: Value,
    cells: Vec<(Operand, Value)>,
    fresh: usize,
}

impl State {
    fn new(chain: Chain) -> Self {
        State {
            accu1: Value::Before(Place::Accu1),
            accu2: Value::Before(Place::Accu2),
            rlo: Value::Before(Place::Rlo),
            chain,
            codes: Value::Before(Place::Codes),
            cells: Vec::new(),
            fresh: 0,
        }
    }

    /// Whether the code from `at` on cannot tell this state from `other`.
    fn matches(&self, other: &State, code: &Code, at: usize, flag: &Operand) -> bool {
        let accus = code.accus_live(at);
        let accu = |live: bool, a: &Value, b: &Value| a == b || !live;
        let saves_flag = self.rlo == self.read(flag);
        let logic = (self.rlo == other.rlo && self.chain == other.chain)
            || code.rlo_dead(at, [self.chain, other.chain], saves_flag);
        let codes = self.codes == other.codes || code.codes_dead(at);
        let cells = self.cells.iter().chain(&other.cells).all(|(cell, _)| {
            cell == flag || self.read(cell) == other.read(cell) || code.cell_dead(at, cell)
        });
        accu(accus[0], &self.accu1, &other.accu1)
            && accu(accus[1], &self.accu2, &other.accu2)
            && logic
            && codes
            && cells
    }

    fn read(&self, cell: &Operand) -> Value {
        self.cells
            .iter()
            .rev()
            .find(|(written, _)| written == cell)
            .map_or_else(
                || Value::Before(Place::Cell(cell.clone())),
                |(_, value)| value.clone(),
            )
    }

    /// Runs one instruction of the window; `Some(true)` for a store of
    /// `flag AND bound` to the flag, `None` for one the proof cannot run or
    /// a store to the flag of anything else.
    fn step(&mut self, instruction: &Instr, flag: &Operand) -> Option<bool> {
        let mnemonic = instruction.mnemonic()?;
        let operand = instruction.operand();
        match mnemonic {
            mn!("L") => {
                let value = match operand? {
                    Operand::Const(constant) => Value::Const(*constant),
                    cell => self.read(cell),
                };
                self.accu2 = std::mem::replace(&mut self.accu1, value);
            }
            mn!("TAK") => std::mem::swap(&mut self.accu1, &mut self.accu2),
            mn!("A") | mn!("AN") => {
                let mut value = self.read(operand?);
                if mnemonic == mn!("AN") {
                    value = Value::Not(Box::new(value));
                }
                self.and(value);
            }
            mn!("=") => {
                let cell = operand?.clone();
                let bound = cell == *flag;
                if bound && !self.ands_bound(flag) {
                    return None;
                }
                self.cells.push((cell, self.rlo.clone()));
                self.chain = Chain::Closed;
                return Some(bound);
            }
            op => {
                let compared = Value::Compare(
                    op,
                    Box::new(self.accu2.clone()),
                    Box::new(self.accu1.clone()),
                );
                self.codes = compared.clone();
                self.and(compared);
            }
        }
        Some(false)
    }

    fn and(&mut self, value: Value) {
        self.rlo = match self.chain {
            Chain::Closed => value,
            Chain::Open => Value::And(Box::new(self.rlo.clone()), Box::new(value)),
            Chain::Unknown => {
                self.fresh += 1;
                Value::Unknown(self.fresh)
            }
        };
        self.chain = Chain::Open;
    }

    /// Whether RLO is the flag ANDed with a comparison of a DINT with a
    /// DINT constant.
    fn ands_bound(&self, flag: &Operand) -> bool {
        let Value::And(left, right) = &self.rlo else {
            return false;
        };
        let flag = self.read(flag);
        let bound = |value: &Value| match value {
            Value::Compare(compare, left, right) => {
                matches!(compare, mn!(">=D") | mn!("<=D") | mn!(">D") | mn!("<D"))
                    && [left, right]
                        .iter()
                        .any(|side| matches!(***side, Value::Const(Constant::Dint(_))))
            }
            _ => false,
        };
        (**right == flag && bound(left)) || (**left == flag && bound(right))
    }
}

/// The instructions a window may hold: loads, `TAK`, comparisons of DINTs
/// and `A`/`AN`/`=` on bits.
fn in_window(instruction: &Instr) -> bool {
    let Some(mnemonic) = instruction.mnemonic() else {
        return false;
    };
    let operand = instruction.operand();
    match mnemonic {
        mn!("L") => matches!(
            operand,
            Some(Operand::Const(Constant::Dint(_)) | Operand::Local { .. } | Operand::Cell { .. })
        ),
        mn!("A") | mn!("AN") | mn!("=") => matches!(operand, Some(Operand::Bit { .. })),
        mn!("TAK") => true,
        mn!(">=D") | mn!("<=D") | mn!(">D") | mn!("<D") => operand.is_none(),
        _ => false,
    }
}

/// The bit addresses of a local cell.
fn local_bits(cell: &Operand) -> Option<Range<u32>> {
    match cell {
        Operand::Bit {
            area: Area::L,
            byte,
            bit,
        } => {
            let at = 8 * u32::from(*byte) + u32::from(*bit);
            Some(at..at + 1)
        }
        Operand::Local { width, offset }
        | Operand::Cell {
            area: Area::L,
            width,
            offset,
        } => {
            let at = 8 * u32::from(*offset);
            Some(at..at + width_bits(*width))
        }
        _ => None,
    }
}

fn width_bits(width: Width) -> u32 {
    match width {
        Width::Bit => 1,
        Width::Byte => 8,
        Width::Word => 16,
        Width::Dword => 32,
    }
}

/// Whether `operand` may read or write any of `bits` of L, a cell of the
/// compiler's own (the flag, a spilled bit, a staged subscript). Those
/// come after the declared temporaries, which the source reaches by name
/// (the names pass names them) and by element, `L LW [AR1,P#26.0]` for
/// `arrv[kidx]` (oracle lift511 FC11951); a pointer to the cell, `P#L
/// 34.0`, reaches it.
fn may_reach(operand: &Operand, bits: &Range<u32>) -> bool {
    match operand {
        Operand::MemoryIndirect { via, .. } => may_reach(via, bits),
        Operand::InRegister { inner, .. } => may_reach(inner, bits),
        Operand::Pointer {
            area: Some(Area::L),
            byte,
            bit,
        } => bits.contains(&(8 * byte + u32::from(*bit))),
        Operand::PointerTo(inner) => may_reach(inner, bits),
        Operand::Any { pointer, .. } => may_reach(pointer, bits),
        cell => local_bits(cell).is_some_and(|cell| cell.start < bits.end && bits.start < cell.end),
    }
}

/// Whether a call's parameter list points into `bits` of the caller's
/// locals: the callee reaches them through it alone (an FB's instance DB
/// holds its own copies). The SCL compiler stages actuals in V, the
/// caller's L (`87 00 00 10` is `P#L 2.0`, SCL FB 998), each actual in a
/// cell of its own: a pointer that starts in another cell does not reach
/// into the compiler's bits.
fn passes(parameters: Option<&[ParamDescriptor]>, bits: &Range<u32>) -> bool {
    parameters
        .unwrap_or_default()
        .iter()
        .any(|parameter| match parameter {
            ParamDescriptor::Pointer {
                area: ParamArea::L | ParamArea::V,
                bit_address,
            } => bits.contains(bit_address),
            _ => false,
        })
}

/// What an instruction on a path does to what a liveness walk follows.
enum Path {
    /// Replaces it unread.
    Dead,
    /// May read it.
    Live,
    Next,
}

/// What an instruction does to the accumulators.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Accu {
    Push,
    Read1,
    Swap,
    /// `PUSH`: ACCU1 to ACCU2.
    Copy2,
    /// `POP`: ACCU2 to ACCU1.
    Copy1,
    /// Reads ACCU1 and replaces it.
    Unary,
    /// Reads both and replaces ACCU1.
    Binary,
    None,
    Unknown,
}

pub(crate) fn accu_use(mnemonic: Mnemonic, operand: bool) -> Accu {
    match mnemonic {
        mn!("L") => Accu::Push,
        mn!("T") => Accu::Read1,
        mn!("TAK") => Accu::Swap,
        mn!("PUSH") => Accu::Copy2,
        mn!("POP") => Accu::Copy1,
        mn!("+I")
        | mn!("-I")
        | mn!("*I")
        | mn!("/I")
        | mn!("+D")
        | mn!("-D")
        | mn!("*D")
        | mn!("/D")
        | mn!("MOD")
        | mn!("+R")
        | mn!("-R")
        | mn!("*R")
        | mn!("/R") => Accu::Binary,
        mn!("AW") | mn!("OW") | mn!("XOW") | mn!("AD") | mn!("OD") | mn!("XOD") => {
            if operand {
                Accu::Unary
            } else {
                Accu::Binary
            }
        }
        _ if compare(mnemonic) => Accu::Binary,
        // A shift by a count in ACCU2's low byte, or by its operand.
        _ if shift(mnemonic) => {
            if operand {
                Accu::Unary
            } else {
                Accu::Binary
            }
        }
        mn!("ITD")
        | mn!("DTR")
        | mn!("ITB")
        | mn!("BTI")
        | mn!("BTD")
        | mn!("DTB")
        | mn!("INVI")
        | mn!("INVD")
        | mn!("NEGI")
        | mn!("NEGD")
        | mn!("NEGR")
        | mn!("RND")
        | mn!("RND+")
        | mn!("RND-")
        | mn!("TRUNC")
        | mn!("CAW")
        | mn!("CAD")
        | mn!("ABS")
        | mn!("SQR")
        | mn!("SQRT")
        | mn!("EXP")
        | mn!("LN")
        | mn!("SIN")
        | mn!("COS")
        | mn!("TAN")
        | mn!("ASIN")
        | mn!("ACOS")
        | mn!("ATAN")
        | mn!("+") => Accu::Unary,
        _ if logic_op(mnemonic) => Accu::None,
        mn!("=") | mn!("S") | mn!("R") | mn!("CLR") | mn!("SET") | mn!("SAVE") | mn!("NOT") => {
            Accu::None
        }
        mn!("LAR1") | mn!("LAR2") | mn!("+AR1") | mn!("+AR2") if !operand => Accu::Read1,
        mn!("TAR1") | mn!("TAR2") if !operand => Accu::Unknown,
        _ if registers(mnemonic) => Accu::None,
        _ => Accu::Unknown,
    }
}

fn compare(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        mn!(">I")
            | mn!("<I")
            | mn!("<>I")
            | mn!("==I")
            | mn!(">=I")
            | mn!("<=I")
            | mn!(">D")
            | mn!("<D")
            | mn!("<>D")
            | mn!("==D")
            | mn!(">=D")
            | mn!("<=D")
            | mn!(">R")
            | mn!("<R")
            | mn!("<>R")
            | mn!("==R")
            | mn!(">=R")
            | mn!("<=R")
    )
}

fn logic_op(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        mn!("A") | mn!("AN") | mn!("O") | mn!("ON") | mn!("X") | mn!("XN")
    )
}

/// The operations that start a chain where /FC is 0 and go on with it
/// where it is 1.
fn first_check(mnemonic: Mnemonic) -> bool {
    logic_op(mnemonic)
        || compare(mnemonic)
        || matches!(
            mnemonic,
            mn!("A(") | mn!("AN(") | mn!("O(") | mn!("ON(") | mn!("X(") | mn!("XN(")
        )
}

/// Jumps that neither read nor write the accumulators, RLO or /FC.
fn status_jump(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        mn!("JU")
            | mn!("JO")
            | mn!("JOS")
            | mn!("JZ")
            | mn!("JN")
            | mn!("JP")
            | mn!("JM")
            | mn!("JPZ")
            | mn!("JMZ")
            | mn!("JUO")
            | mn!("JBI")
            | mn!("JNBI")
    )
}

/// Control flow the accumulator walk follows without an effect: the
/// status jumps, and the RLO jumps, which set /FC but leave ACCU1/ACCU2.
fn control(mnemonic: Mnemonic) -> bool {
    status_jump(mnemonic)
        || matches!(
            mnemonic,
            mn!("JC") | mn!("JCN") | mn!("JCB") | mn!("JNB") | mn!("BE") | mn!("BEU")
        )
}

/// /FC after an instruction that sets it.
fn calls(instruction: &Instr) -> bool {
    matches!(
        instruction.kind,
        InstrKind::BlockCall { .. } | InstrKind::Call(_)
    )
}

fn chain_effect(mnemonic: Mnemonic) -> Option<Chain> {
    match mnemonic {
        mn!("=")
        | mn!("S")
        | mn!("R")
        | mn!("CLR")
        | mn!("SET")
        | mn!("JC")
        | mn!("JCN")
        | mn!("JCB")
        | mn!("JNB")
        | mn!("FP")
        | mn!("FN") => Some(Chain::Closed),
        _ if first_check(mnemonic) => Some(Chain::Open),
        _ => None,
    }
}

/// Operations that neither read nor write RLO, /FC and BR, and fall
/// through: the accumulator and register work, with the shifts and the
/// REAL functions, which set CC0, CC1, OV and OS alone.
pub(crate) fn neutral(mnemonic: Mnemonic) -> bool {
    let accumulators = matches!(
        accu_use(mnemonic, false),
        Accu::Push
            | Accu::Read1
            | Accu::Swap
            | Accu::Copy1
            | Accu::Copy2
            | Accu::Unary
            | Accu::Binary
    );
    (accumulators && !compare(mnemonic)) || registers(mnemonic)
}

/// Operations on the address and DB registers alone (with an operand; the
/// ones without read or write ACCU1).
fn registers(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        mn!("OPN")
            | mn!("CDB")
            | mn!("LAR1")
            | mn!("LAR2")
            | mn!("TAR1")
            | mn!("TAR2")
            | mn!("CAR")
            | mn!("+AR1")
            | mn!("+AR2")
            | mn!("NOP 0")
            | mn!("NOP 1")
    )
}

pub(crate) fn shift(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        mn!("SSI")
            | mn!("SSD")
            | mn!("SLW")
            | mn!("SRW")
            | mn!("SLD")
            | mn!("SRD")
            | mn!("RLD")
            | mn!("RRD")
            | mn!("RLDA")
            | mn!("RRDA")
    )
}

/// Whether an instruction writes CC0 and CC1.
fn writes_codes(mnemonic: Mnemonic) -> bool {
    compare(mnemonic)
        || shift(mnemonic)
        || matches!(
            mnemonic,
            mn!("+I")
                | mn!("-I")
                | mn!("*I")
                | mn!("/I")
                | mn!("+D")
                | mn!("-D")
                | mn!("*D")
                | mn!("/D")
                | mn!("MOD")
                | mn!("+R")
                | mn!("-R")
                | mn!("*R")
                | mn!("/R")
                | mn!("NEGI")
                | mn!("NEGD")
                | mn!("AW")
                | mn!("OW")
                | mn!("XOW")
                | mn!("AD")
                | mn!("OD")
                | mn!("XOD")
        )
}

#[cfg(test)]
mod tests;
