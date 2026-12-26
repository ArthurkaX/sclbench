//! Where a copied block's code reaches a DB, and which DB it leaves open
//! or passes at each call, for `build` to tell whether an edit moving a
//! DB's variables leaves the copy, or a copy it calls, reading others
//! (docs/DESIGN.md "Edits"). Unlike the listing's `db_accesses`, nothing is
//! left out: what the code does not show is said so, and a DB the block was
//! entered with, or a BLOCK_DB formal, is said apart, for the build to take
//! from the callers.

use super::{Cell, direct, qualified};
use sclbench_mc7::{
    AddressRegister, Area, BlockKind, Call, CallTarget, DataType, IndirectTarget, Instr, InstrKind,
    Jump, Label, Mnemonic, Operand, Register, Width,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The two registers a block reaches a DB through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::project) enum DbRegister {
    Db,
    Di,
}

/// A DB a register may hold where the code reaches one, as the code shows
/// it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::project) enum InDb {
    /// `OPN DB 15`, or an access naming it (`L DB15.DBW 4` leaves it open).
    Number(u16),
    /// The register as the block was entered: the DB the caller left open
    /// (STL FCs read it so: `OPN DB 220; UC FC 5`, and FC5 `L DBW 18`), the
    /// DI of an FC's caller, an FB's own instance (or the DB its caller
    /// opened in DI before `UC FB n`).
    AtEntry(DbRegister),
    /// `OPN #dbp`, `OPN DB [#dbp]`: the DB a caller passes for a BLOCK_DB
    /// formal.
    Formal(String),
    /// What the code does not show: `OPN DB [LW 4]`, an area-crossing
    /// pointer (`W [AR1,P#0.0]`), an instruction not decoded.
    NotKnown,
}

/// A place a block's code reaches a DB at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct DbReach {
    pub db: InDb,
    /// The bits reached, counted from the DB's start; `None` when the code
    /// computes the address (`DBW [AR1,P#0.0]`, `DBW [MD 4]`), takes it
    /// (`P#DB20.DBX 4.0`), passes the DB on whole (a BLOCK_DB actual, a
    /// STRUCT actual) or reads its length (`L DBLG`).
    pub bits: Option<Range<usize>>,
    /// The operand as the listing shows it, for the report.
    pub shown: String,
}

/// The block a call enters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) enum Callee {
    /// `FC5`, `FB203`, as the build names its inputs.
    Block(String),
    /// A multi-instance (`CALL #STAT3`): the FB its declaration names.
    Multi,
    /// `UC FC [LW 4]`: a block the code does not show.
    Indirect,
}

/// A call and the DBs it enters the callee with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct CallSite {
    pub callee: Callee,
    /// What the callee's DB register may hold at its entry.
    pub db: BTreeSet<InDb>,
    /// What its DI register may hold.
    pub di: BTreeSet<InDb>,
    /// The DBs passed whole: a BLOCK_DB actual, a formal passed on.
    pub passed: BTreeSet<InDb>,
}

/// What a block's code shows of the DBs it reaches and the calls it makes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::project) struct Code {
    pub reaches: Vec<DbReach>,
    pub calls: Vec<CallSite>,
}

/// What a block's code is read with.
pub(in crate::project) struct Entry<'a> {
    /// An FB: its DI register holds its own instance, whose accesses
    /// through AR2 are no DB reached here (an edit moving them is of the
    /// FB, not a copy).
    pub instance: bool,
    /// Its BLOCK_DB formals, by name.
    pub block_dbs: &'a BTreeSet<String>,
}

/// What the two registers may hold at one place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Regs {
    db: BTreeSet<InDb>,
    di: BTreeSet<InDb>,
}

impl Regs {
    fn extend(&mut self, more: &Regs) {
        self.db.extend(more.db.iter().cloned());
        self.di.extend(more.di.iter().cloned());
    }
}

fn one(db: InDb) -> BTreeSet<InDb> {
    BTreeSet::from([db])
}

fn with(set: &BTreeSet<InDb>, more: &BTreeSet<InDb>) -> BTreeSet<InDb> {
    set.union(more).cloned().collect()
}

/// Every place `instructions` reach a DB at, in their order, and the calls.
/// The registers are followed as `db_accesses` follows them, but across
/// network starts (the CPU keeps them there) and over the jumps: at a jump
/// label each holds what it holds at every jump there and, unless the
/// instruction before ends the way (`JU`, `BE`, `BEU`), what it holds
/// there, to a fixpoint; each `JU` of a jump list holds what its `JL`
/// leaves (`mc7` flow/cfg.rs: the `JL` jumps to every entry); in a block
/// with an instruction not decoded, which may jump to any, each holds one
/// not known too; a jump the listing does not resolve to a label
/// adds the entry's and one not known at every label. A CALL macro
/// changes them as its frame does (`mc7` frames/fc.rs and fb.rs): an FC's
/// staging and copy-back may open the DBs of its actuals, which the callee
/// is entered with and the caller is left with; an FB's swaps the registers
/// (`CDB`, `OPN DI inst`), so the callee is entered with the caller's DI in
/// DB and the caller is left with the instance in DB and in DI with its own
/// DI or an actual's DB; a multi-instance's opens the caller's own instance
/// again, and leaves it or an actual's DB in both. A bare `UC`/`CC` keeps them.
pub(in crate::project) fn db_reaches(instructions: &[Instr], entry: &Entry<'_>) -> Code {
    let resolved = jumps_resolved(instructions);
    let mut at_labels = BTreeMap::new();
    loop {
        let mut tracker = Tracker::new(entry, false);
        let found = tracker.run(instructions, &at_labels, resolved);
        if found == at_labels {
            break;
        }
        at_labels = found;
    }
    let mut tracker = Tracker::new(entry, true);
    tracker.run(instructions, &at_labels, resolved);
    Code {
        reaches: tracker.reaches,
        calls: tracker.calls,
    }
}

/// Whether every jump names a label some instruction carries.
fn jumps_resolved(instructions: &[Instr]) -> bool {
    let labels: BTreeSet<&Label> = (instructions.iter())
        .filter_map(|i| i.label.as_ref())
        .flat_map(|labels| labels.names())
        .collect();
    (instructions.iter().filter_map(Instr::jump)).all(|jump| match jump {
        Jump::Label(label) => labels.contains(label),
        Jump::Relative { .. } => false,
    })
}

struct Tracker<'a> {
    entry: &'a Entry<'a>,
    regs: Regs,
    /// Only the last round over the code keeps what it finds.
    recording: bool,
    reaches: Vec<DbReach>,
    calls: Vec<CallSite>,
}

impl<'a> Tracker<'a> {
    fn new(entry: &'a Entry<'a>, recording: bool) -> Self {
        Tracker {
            entry,
            regs: Regs {
                db: one(InDb::AtEntry(DbRegister::Db)),
                di: one(InDb::AtEntry(DbRegister::Di)),
            },
            recording,
            reaches: Vec::new(),
            calls: Vec::new(),
        }
    }

    /// One round over the code, the registers at each label taken from
    /// `at_labels`; what they hold at each jump, by label.
    fn run(
        &mut self,
        instructions: &[Instr],
        at_labels: &BTreeMap<Label, Regs>,
        resolved: bool,
    ) -> BTreeMap<Label, Regs> {
        let mut found: BTreeMap<Label, Regs> = BTreeMap::new();
        let mut reached = true;
        // a jump list's own label and what its `JL` leaves open: each `JU`
        // after it up to that label is an entry the `JL` jumps to
        let mut list: Option<(Label, Regs)> = None;
        // an instruction not decoded may be a jump to any instruction, with
        // a DB not known open in either register
        let undecoded = (instructions.iter()).any(|i| matches!(i.kind, InstrKind::Unknown));
        for instr in instructions {
            let entry = (list.as_ref())
                .filter(|(end, _)| instr.mnemonic() == Some(Mnemonic::Ju) && !carries(instr, end))
                .map(|(_, regs)| regs.clone());
            match entry {
                Some(regs) => self.regs = regs,
                None => {
                    list = None;
                    if !reached {
                        // no way in but a jump to its label
                        self.regs = Regs::default();
                    }
                }
            }
            if undecoded {
                self.regs.db.insert(InDb::NotKnown);
                self.regs.di.insert(InDb::NotKnown);
            }
            if let Some(labels) = &instr.label {
                for jumped in labels.names().filter_map(|label| at_labels.get(label)) {
                    self.regs.extend(jumped);
                }
                if !resolved {
                    self.regs.extend(&Regs {
                        db: BTreeSet::from([InDb::AtEntry(DbRegister::Db), InDb::NotKnown]),
                        di: BTreeSet::from([InDb::AtEntry(DbRegister::Di), InDb::NotKnown]),
                    });
                }
            }
            self.step(instr);
            if let Some(Jump::Label(label)) = instr.jump() {
                found.entry(label.clone()).or_default().extend(&self.regs);
                if instr.mnemonic() == Some(Mnemonic::Jl) {
                    list = Some((label.clone(), self.regs.clone()));
                }
            }
            reached = !matches!(
                instr.mnemonic(),
                Some(Mnemonic::Ju | Mnemonic::Be | Mnemonic::Beu)
            );
        }
        found
    }

    fn step(&mut self, instr: &Instr) {
        match &instr.kind {
            InstrKind::Op { mnemonic, operand } => {
                if let Some(operand) = operand.as_ref().filter(|_| *mnemonic != Mnemonic::Opn) {
                    self.reach(operand, false);
                }
                self.after(*mnemonic, operand.as_ref());
            }
            InstrKind::Call(call) => self.call(call),
            InstrKind::BlockCall { block, .. } => {
                let callee = match block {
                    Operand::Block { kind, number } => Callee::Block(format!("{kind}{number}")),
                    _ => Callee::Indirect,
                };
                let (db, di) = (self.regs.db.clone(), self.regs.di.clone());
                self.site(callee, db, di, BTreeSet::new());
            }
            InstrKind::Unknown => {
                self.regs.db = one(InDb::NotKnown);
                self.regs.di = one(InDb::NotKnown);
                self.fixed(
                    InDb::NotKnown,
                    None,
                    "an instruction not decoded".to_owned(),
                );
            }
        }
    }

    fn site(
        &mut self,
        callee: Callee,
        db: BTreeSet<InDb>,
        di: BTreeSet<InDb>,
        passed: BTreeSet<InDb>,
    ) {
        if self.recording {
            self.calls.push(CallSite {
                callee,
                db,
                di,
                passed,
            });
        }
    }

    fn set(&mut self, register: DbRegister, value: InDb) {
        match register {
            DbRegister::Db => self.regs.db = one(value),
            DbRegister::Di => self.regs.di = one(value),
        }
    }

    /// The registers after an operation on `operand`.
    fn after(&mut self, mnemonic: Mnemonic, operand: Option<&Operand>) {
        let register = |kind: &BlockKind| match kind {
            BlockKind::Db => Some(DbRegister::Db),
            BlockKind::Di => Some(DbRegister::Di),
            _ => None,
        };
        let opened = match (mnemonic, operand) {
            (Mnemonic::Opn, Some(Operand::Block { kind, number })) => {
                register(kind).map(|r| (r, InDb::Number(*number)))
            }
            // `OPN #dbp` (FC: `FB D8`), `OPN DI #dbp` (`FB D9`)
            (
                Mnemonic::Opn,
                Some(
                    formal @ (Operand::Symbol(_)
                    | Operand::Composite { .. }
                    | Operand::Parameter(_)),
                ),
            ) => Some((DbRegister::Db, InDb::Formal(formal_name(formal)))),
            (Mnemonic::Opn, Some(Operand::InRegister { kind, inner })) => {
                let held = match inner.as_ref() {
                    formal @ (Operand::Symbol(_)
                    | Operand::Composite { .. }
                    | Operand::Parameter(_)) => InDb::Formal(formal_name(formal)),
                    _ => InDb::NotKnown,
                };
                register(kind).map(|r| (r, held))
            }
            // `OPN DB [#dbp]`: an FB's BLOCK_DB formal, held in its instance;
            // any other cell (`OPN DB [LW 4]`) holds a number computed
            (
                Mnemonic::Opn,
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(kind),
                    via,
                }),
            ) => {
                let held = match via.as_ref() {
                    Operand::Symbol(name) if self.entry.block_dbs.contains(name) => {
                        InDb::Formal(name.clone())
                    }
                    Operand::Composite { root, suffix }
                        if suffix.is_empty() && self.entry.block_dbs.contains(root) =>
                    {
                        InDb::Formal(root.clone())
                    }
                    _ => InDb::NotKnown,
                };
                register(kind).map(|r| (r, held))
            }
            (Mnemonic::Opn, _) => None,
            (Mnemonic::Cdb, _) => {
                std::mem::swap(&mut self.regs.db, &mut self.regs.di);
                return;
            }
            (_, Some(operand)) => {
                if let Some(touched) = qualified(operand) {
                    self.regs.db = one(InDb::Number(touched.address.db));
                }
                return;
            }
            (_, None) => return,
        };
        match opened {
            Some((register, held)) => self.set(register, held),
            // an `OPN` of a block the listing does not name
            None => {
                self.regs.db = one(InDb::NotKnown);
                self.regs.di = one(InDb::NotKnown);
            }
        }
    }

    /// A CALL macro: the DBs its actuals name, the DBs it passes whole, and
    /// the registers it enters the callee with and leaves the caller with
    /// (see [`db_reaches`]).
    fn call(&mut self, call: &Call) {
        let mut named = BTreeSet::new();
        let mut passed = BTreeSet::new();
        for arg in &call.args {
            self.reach(&arg.actual, true);
            if let Some(touched) = qualified(&arg.actual) {
                named.insert(InDb::Number(touched.address.db));
            }
            match &arg.actual {
                Operand::Block {
                    kind: BlockKind::Db,
                    number,
                } => {
                    passed.insert(InDb::Number(*number));
                }
                formal @ (Operand::Symbol(_)
                | Operand::Composite { .. }
                | Operand::Parameter(_))
                    if self.entry.block_dbs.contains(&formal_name(formal)) =>
                {
                    passed.insert(InDb::Formal(formal_name(formal)));
                }
                _ => {}
            }
        }
        let Regs { db, di } = self.regs.clone();
        match &call.target {
            CallTarget::Block { kind, number } => {
                let callee = Callee::Block(format!("{kind}{number}"));
                self.site(callee, with(&db, &named), di, passed);
                self.regs.db = with(&db, &named);
            }
            CallTarget::Instance {
                kind,
                number,
                db: instance,
            } => {
                let callee = Callee::Block(format!("{kind}{number}"));
                let opened = one(InDb::Number(*instance));
                self.site(callee, with(&di, &named), opened.clone(), passed);
                self.regs.db = with(&opened, &named);
                // the frame swaps the registers back (`CDB`) after its
                // copy-back, which may have opened an actual's DB in DB
                self.regs.di = with(&di, &named);
            }
            CallTarget::Formal { kind, number, name } => {
                let callee = Callee::Block(format!("{kind}{number}"));
                let opened = one(InDb::Formal(name.clone()));
                self.site(callee, with(&di, &named), opened.clone(), passed);
                self.regs.db = with(&opened, &named);
                self.regs.di = with(&di, &named);
            }
            CallTarget::Local(_) => {
                self.site(Callee::Multi, with(&di, &named), di.clone(), passed);
                // `CDB` after the copy-back too, as an FB's frame
                self.regs.db = with(&di, &named);
                self.regs.di = with(&di, &named);
            }
        }
    }

    fn fixed(&mut self, db: InDb, bits: Option<Range<usize>>, shown: String) {
        if self.recording {
            self.reaches.push(DbReach { db, bits, shown });
        }
    }

    /// A reach through what `register` holds: one in a DB the code names is
    /// shown with it (`DB220.DBW 4`).
    fn through(&mut self, register: DbRegister, cell: Option<Cell>, operand: &Operand) {
        if !self.recording {
            return;
        }
        let bits = cell.map(|cell| {
            let start = usize::from(cell.byte) * 8 + usize::from(cell.bit);
            start..start + bits_of(cell.width)
        });
        for db in self.values(register, operand) {
            let shown = match (&db, cell) {
                (InDb::Number(number), Some(cell)) => cell.of(*number).operand().to_string(),
                _ => operand.to_string(),
            };
            let bits = bits.clone();
            self.reaches.push(DbReach { db, bits, shown });
        }
    }

    /// Where `operand` reaches a DB; `actual`: an actual of a call, where a
    /// DB named whole is passed on.
    fn reach(&mut self, operand: &Operand, actual: bool) {
        if let Some(touched) = qualified(operand) {
            let address = touched.address;
            let start = usize::from(address.byte) * 8 + usize::from(address.bit);
            let bits = start..start + bits_of(address.width);
            let shown = address.operand().to_string();
            return self.fixed(InDb::Number(address.db), Some(bits), shown);
        }
        let shown = operand.to_string();
        match operand {
            Operand::Any { pointer, ty, count } => match any_span(pointer, *ty, *count) {
                Some((db, bits)) => self.fixed(InDb::Number(db), bits, shown),
                None => self.reach(pointer, actual),
            },
            Operand::PointerTo(inner) => match inner.as_ref() {
                Operand::Qualified { db, .. } => self.fixed(InDb::Number(*db), None, shown),
                inner => {
                    if let Some(pointer) = bare_pointer(inner) {
                        self.reach(&pointer, actual);
                    }
                }
            },
            // `P#DBX 4.0`: an address in the DB open where it is used
            Operand::Pointer {
                area: Some(area @ (Area::Db | Area::Di)),
                ..
            } => self.through(register_of(*area), None, operand),
            Operand::DbMember { db, .. } => self.fixed(InDb::Number(*db), None, shown),
            Operand::Block {
                kind: BlockKind::Db,
                number,
            } if actual => self.fixed(InDb::Number(*number), None, shown),
            Operand::Register(Register::Dblg | Register::Dbno) => {
                self.through(DbRegister::Db, None, operand);
            }
            Operand::Register(Register::Dilg | Register::Dino) => {
                self.through(DbRegister::Di, None, operand);
            }
            // the pointer in the register says the area: any DB
            Operand::RegisterIndirect { area: None, .. } => self.fixed(InDb::NotKnown, None, shown),
            Operand::RegisterIndirect {
                area: Some(area @ (Area::Db | Area::Di)),
                ..
            }
            | Operand::MemoryIndirect {
                target: IndirectTarget::Area(area @ (Area::Db | Area::Di), _),
                ..
            } => self.through(register_of(*area), None, operand),
            _ => {
                if let Some(cell) = direct(operand, Area::Db) {
                    self.through(DbRegister::Db, Some(cell), operand);
                } else if let Some(cell) = direct(operand, Area::Di) {
                    self.through(DbRegister::Di, Some(cell), operand);
                }
            }
        }
    }

    /// What a register may hold where `operand` reads it. An FB's DI at
    /// entry is left out where the operand reads its instance wherever it
    /// lies (`DIW [AR2,P#4.0]` of a multi-instance, `L DINO`); an absolute
    /// `DIW 4` reads what came in, which a caller doing `OPN DI 220; UC FB 5`
    /// makes a global DB (the build reads an FB's own instance only when it
    /// moves).
    fn values(&self, register: DbRegister, operand: &Operand) -> BTreeSet<InDb> {
        let mut set = match register {
            DbRegister::Db => self.regs.db.clone(),
            DbRegister::Di => self.regs.di.clone(),
        };
        if register == DbRegister::Di && self.entry.instance && wherever(operand) {
            set.remove(&InDb::AtEntry(DbRegister::Di));
        }
        set
    }
}

/// Whether `operand` reads an FB's instance wherever it lies: through AR2,
/// which a multi-instance's frame points at its part, or its number.
fn wherever(operand: &Operand) -> bool {
    matches!(
        operand,
        Operand::RegisterIndirect {
            register: AddressRegister::Ar2,
            ..
        } | Operand::Register(Register::Dino | Register::Dilg)
    )
}

/// Whether `instr` carries label `label`.
fn carries(instr: &Instr, label: &Label) -> bool {
    (instr.label.as_ref()).is_some_and(|labels| labels.names().any(|name| name == label))
}

fn register_of(area: Area) -> DbRegister {
    match area {
        Area::Di => DbRegister::Di,
        _ => DbRegister::Db,
    }
}

fn bits_of(width: Width) -> usize {
    match width {
        Width::Bit => 1,
        Width::Byte => 8,
        Width::Word => 16,
        Width::Dword => 32,
    }
}

/// A formal's name as the block's own code names it, without `#`.
fn formal_name(operand: &Operand) -> String {
    match operand {
        Operand::Symbol(name) => name.clone(),
        other => other.to_string().trim_start_matches('#').to_owned(),
    }
}

/// `P#DBX 4.0` as a pointer of its own, for an ANY or a `P#` of a bare
/// DB or DI address.
fn bare_pointer(inner: &Operand) -> Option<Operand> {
    let cell = direct(inner, Area::Db)
        .map(|cell| (Area::Db, cell))
        .or_else(|| direct(inner, Area::Di).map(|cell| (Area::Di, cell)))?;
    let (area, Cell { byte, bit, .. }) = cell;
    Some(Operand::Pointer {
        area: Some(area),
        byte: u32::from(byte),
        bit,
    })
}

/// The DB and the bits an ANY actual of `count` elements points at in it
/// (`P#DB15.DBX 4.0 BYTE 10`); a span whose length the type does not give
/// (a STRING, a DATE_AND_TIME) is not known from its start on.
fn any_span(pointer: &Operand, ty: DataType, count: u16) -> Option<(u16, Option<Range<usize>>)> {
    let Operand::PointerTo(inner) = pointer else {
        return None;
    };
    let Operand::Qualified { db, inner } = inner.as_ref() else {
        return None;
    };
    let cell = direct(inner, Area::Db)?;
    let element = match ty {
        DataType::Bool => Some(1),
        ty => ty.load_width().map(bits_of),
    };
    let start = usize::from(cell.byte) * 8 + usize::from(cell.bit);
    Some((
        *db,
        element.map(|bits| start..start + bits * usize::from(count)),
    ))
}

#[cfg(test)]
mod tests;
