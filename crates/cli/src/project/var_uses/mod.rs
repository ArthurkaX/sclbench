//! How often code reads and writes each variable of an FC or FB, for
//! `vars`: a variable no code touches is one an agent need not name, and
//! one only written, or only read, says something of what it is.
//!
//! The block's own code is counted on its lifted SCL
//! ([`sclbench_lift::Block::accesses`]), or, when it does not lift, on its
//! STL, whose typed operands name the block's variables. An FB's formals
//! and statics are counted again where other code reaches them: through
//! its instance DBs, as `context` lists those uses, and where it is a
//! multi-instance, through the FB holding it and that FB's instance DBs
//! ([`others`]). A count is a lower
//! bound where code the count cannot see into may touch a variable: an
//! address taken (`P##x`), an access through a register, an instruction
//! not decoded.

use super::{
    core::naming::Names,
    core::naming::plain_path,
    core::subblocks::{code_subblock, network_table},
    core::variable::{Scope, Variable},
    db::code::program::Program,
    interfaces::{declaration_texts, udt_texts_for_project},
    lift::lift_ast,
    stl::{FormalSections, Selection},
};
use crate::{exit::Failure, symbols::SymbolTable};
use sclbench_lift::{Flow, ReadWrite};
use sclbench_mc7::{
    AddressRegister, Area, Call, CallTarget, DecodedCode, Instr, InstrKind, Interface, LocalSlot,
    Mnemonic, Operand, ParamArea, ParamDescriptor, Section, Width,
};
use sclbench_s7p::{Block, BlockType};
use std::collections::BTreeMap;

mod formals;
mod links;
mod others;

pub use links::FormalLinks;

/// How often code reads and writes a variable; `at_least` when code the
/// count cannot see into may touch it more.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub rw: ReadWrite,
    pub at_least: bool,
}

impl Count {
    fn add(&mut self, rw: ReadWrite, at_least: bool) {
        self.rw.add(rw);
        self.at_least |= at_least;
    }

    /// Whether code may touch the variable: counted, or not known not to.
    fn touched(self) -> bool {
        !self.rw.is_zero() || self.at_least
    }
}

/// How a using block sorts: by kind, then number.
type UserKey = (String, u32);

/// The accesses of one variable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VarUse {
    /// By the block's own code; `None` when the block has no code to count.
    pub own: Option<Count>,
    /// By other code: blocks through the FB's instance DBs, the FBs
    /// holding it as a multi-instance and the users of their instance
    /// DBs; `None` for an FC's
    /// variables and an FB's TEMPs, which no instance holds.
    pub others: Option<Count>,
    /// No code reads or writes it, nor a member of it, nor a STRUCT it is
    /// in: counted exactly, and every count zero.
    pub unused: bool,
}

/// The accesses of each variable of `list`, the variables of FC or FB
/// `block` under `names`, in the same order.
pub fn var_uses(
    scope: &Scope,
    block: &str,
    names: &Names,
    list: &[Variable],
) -> Result<Vec<VarUse>, Failure> {
    with_sources(scope, names, |sources| sources.block_uses(block, list))
}

/// The blocks that touch a DB's member: they write it, read it, or may
/// touch it unseen (an address computed, the DB passed whole).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Users {
    pub writers: Vec<String>,
    pub readers: Vec<String>,
    pub maybe: Vec<String>,
}

/// The accesses of each member of `list`, the members of DB `db` under
/// `names`, by the blocks using the DB: counted as an FB's variables are
/// counted through its instance DBs (`others`; a DB has no code of its
/// own), with the blocks that write, read or may touch each.
pub fn db_uses(
    scope: &Scope,
    db: u16,
    names: &Names,
    list: &[Variable],
) -> Result<Vec<(VarUse, Users)>, Failure> {
    with_sources(scope, names, |sources| {
        sources.db_uses(db, list, &sources.formal_links())
    })
}

/// [`db_uses`] with the formals callers point into DBs ([`formal_links`])
/// worked out once for all the DBs.
pub fn db_uses_linked(
    scope: &Scope,
    db: u16,
    names: &Names,
    list: &[Variable],
    links: &FormalLinks,
) -> Result<Vec<(VarUse, Users)>, Failure> {
    with_sources(scope, names, |sources| sources.db_uses(db, list, links))
}

/// The formals of FBs that STL callers point at members of DBs, found in
/// the code of every block.
pub fn formal_links(scope: &Scope, names: &Names) -> Result<FormalLinks, Failure> {
    with_sources(scope, names, |sources| sources.formal_links())
}

/// What a program view holds open already, for counting without reading
/// the project again.
pub struct Parts<'a> {
    pub blocks: &'a [Block],
    pub udts: &'a BTreeMap<u16, String>,
    pub texts: &'a BTreeMap<String, String>,
    pub table: &'a SymbolTable,
    pub names: &'a Names,
}

/// Which variables of each `(block, list)` no code touches ([`VarUse::unused`]),
/// by its index in the list: FCs and FBs counted as [`var_uses`] counts them,
/// global DBs (`DB5`) as [`db_uses`] does, any other block with none unused.
pub fn unused_of(parts: &Parts<'_>, lists: &[(&str, &[Variable])]) -> Vec<Vec<bool>> {
    let sources = Sources::of(parts);
    let none = FormalLinks::none();
    lists
        .iter()
        .map(|(block, list)| {
            let found = match db_number(block) {
                Some(db) => sources
                    .db_uses(db, list, &none)
                    .into_iter()
                    .map(|(u, _)| u)
                    .collect(),
                None => sources.block_uses(block, list),
            };
            found.iter().map(|u| u.unused).collect()
        })
        .collect()
}

/// The number of a DB named like `DB5`.
fn db_number(block: &str) -> Option<u16> {
    let digits = block
        .strip_prefix("DB")
        .or_else(|| block.strip_prefix("db"))?;
    digits.parse().ok()
}

/// Each member's total count and users from the counts of `per_user`,
/// each by member index of a list of `members`.
fn by_member(members: usize, per_user: &[(String, Vec<Count>)]) -> (Vec<Count>, Vec<Users>) {
    let mut totals = vec![Count::default(); members];
    let mut users = vec![Users::default(); members];
    for (user, counts) in per_user {
        for ((total, who), count) in totals.iter_mut().zip(&mut users).zip(counts) {
            total.add(count.rw, count.at_least);
            let lists = [
                (count.rw.writes > 0, &mut who.writers),
                (count.rw.reads > 0, &mut who.readers),
                (count.rw.is_zero() && count.at_least, &mut who.maybe),
            ];
            for (touches, list) in lists {
                if touches {
                    list.push(user.clone());
                }
            }
        }
    }
    (totals, users)
}

/// `f` on what counting reads of `scope`'s program.
fn with_sources<T>(
    scope: &Scope,
    names: &Names,
    f: impl FnOnce(&Sources<'_>) -> T,
) -> Result<T, Failure> {
    let blocks = super::project_blocks(&scope.project, Some(&scope.program))?;
    let udts = udt_texts_for_project(&scope.project, Some(&scope.program), None)?;
    let texts = declaration_texts(&blocks, &udts);
    let table = SymbolTable::for_project(&scope.project);
    let parts = Parts {
        blocks: &blocks,
        udts: &udts,
        texts: &texts,
        table: &table,
        names,
    };
    Ok(f(&Sources::of(&parts)))
}

/// What counting reads of the program.
struct Sources<'a> {
    blocks: &'a [Block],
    program: Program<'a>,
    selection: Selection<'a>,
    table: &'a SymbolTable,
    names: &'a Names,
}

/// The counts of each variable of a list, by its index there.
struct Tally<'a> {
    list: &'a [Variable],
    counts: Vec<Count>,
}

impl<'a> Tally<'a> {
    fn new(list: &'a [Variable]) -> Self {
        Tally {
            list,
            counts: vec![Count::default(); list.len()],
        }
    }

    /// One access of the variable `path` names by the name `key` gives.
    fn add(&mut self, path: &str, key: Key, rw: ReadWrite, at_least: bool) {
        if let Some(index) = deepest(self.list, path, key) {
            self.counts[index].add(rw, at_least);
        }
    }

    /// Code that may touch any variable unseen.
    fn all_at_least(&mut self) {
        self.at_least_where(|_| true);
    }

    /// Code that may touch the variables `which` selects unseen.
    fn at_least_where(&mut self, which: impl Fn(&Variable) -> bool) {
        for (count, v) in self.counts.iter_mut().zip(self.list) {
            count.at_least |= which(v);
        }
    }
}

/// Which name of a variable a path is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    /// The name shown, the layer's: the lifted SCL's and the STL's.
    Shown,
    /// The positional name: a DB layout's.
    Positional,
}

impl Key {
    fn of(self, v: &Variable) -> &str {
        match self {
            Key::Shown => &v.name,
            Key::Positional => &v.var,
        }
    }
}

/// The variable of `list` a path without indices names: the deepest one it
/// is or lies in. A member's access counts for the member listed, a
/// multi-instance's member's for the instance, which lists none.
fn deepest(list: &[Variable], path: &str, key: Key) -> Option<usize> {
    deepest_where(list, key, |name| {
        path == name
            || path
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('.'))
    })
}

/// The variable of `list` a composite formal member names: the path
/// `root` + `suffix` compared with a variable's name without joining them.
fn deepest_parts(list: &[Variable], root: &str, suffix: &str, key: Key) -> Option<usize> {
    deepest_where(list, key, |name| path_has_name(root, suffix, name))
}

fn deepest_where(list: &[Variable], key: Key, matches: impl Fn(&str) -> bool) -> Option<usize> {
    list.iter()
        .enumerate()
        .filter(|(_, v)| !v.is_symbol())
        .filter(|(_, v)| matches(key.of(v)))
        .max_by_key(|(_, v)| key.of(v).len())
        .map(|(index, _)| index)
}

/// Whether the path `root` + `suffix` is `name` or lies inside it, with a
/// `.` after `name`; compared character by character, never joined.
fn path_has_name(root: &str, suffix: &str, name: &str) -> bool {
    let mut path = root.chars().chain(suffix.chars());
    for expected in name.chars() {
        if path.next() != Some(expected) {
            return false;
        }
    }
    match path.next() {
        None => true,
        Some(next) => next == '.',
    }
}

/// What an STL operation does to the variable it names: `=`, `T`, `S`,
/// `R` and `TARn` write it, an edge check reads and writes its memory
/// bit, the rest read it.
fn op_flow(mnemonic: Mnemonic) -> Flow {
    match mnemonic {
        Mnemonic::Assign | Mnemonic::T | Mnemonic::S | Mnemonic::R => Flow::Out,
        Mnemonic::Tar1 | Mnemonic::Tar2 => Flow::Out,
        Mnemonic::EdgeP | Mnemonic::EdgeN => Flow::InOut,
        _ => Flow::In,
    }
}

/// How an actual passed to a formal of `section` is accessed; `None`
/// for a section that is no formal's.
fn section_flow(section: Section) -> Option<Flow> {
    match section {
        Section::In => Some(Flow::In),
        Section::Out | Section::Return => Some(Flow::Out),
        Section::InOut => Some(Flow::InOut),
        Section::Stat | Section::Temp | Section::Other(_) => None,
    }
}

/// How each actual of `call` is accessed, by the callee's formal; `None`
/// where the callee or the formal is not known. `caller` holds the
/// multi-instances a local call names.
fn arg_flows(call: &Call, caller: &Interface, known: &dyn FormalSections) -> Vec<Option<Flow>> {
    let callee = match &call.target {
        CallTarget::Block { kind, number }
        | CallTarget::Instance { kind, number, .. }
        | CallTarget::Formal { kind, number, .. } => Some((*kind, *number)),
        CallTarget::Local(name) => multi_instance(caller, name),
    };
    call.args
        .iter()
        .map(|arg| {
            let (kind, number) = callee?;
            section_flow(known.formal_section(kind, number, &arg.formal)?)
        })
        .collect()
}

/// The block of multi-instance `name` (`STAT0`, `#STAT0`) of `caller`.
fn multi_instance(caller: &Interface, name: &str) -> Option<(sclbench_mc7::BlockKind, u16)> {
    let name = name.trim_start_matches('#');
    let index = caller.declarations().iter().position(|d| d.name == name)?;
    let instance = caller.multi_instance_of(index)?;
    Some((instance.block.kind, instance.block.number))
}

impl<'a> Sources<'a> {
    fn of(parts: &Parts<'a>) -> Self {
        Sources {
            blocks: parts.blocks,
            program: Program::new(parts.blocks, parts.udts, parts.texts, parts.names),
            selection: Selection::new(parts.blocks, parts.udts, parts.table, parts.names),
            table: parts.table,
            names: parts.names,
        }
    }

    /// [`var_uses`] over these sources.
    fn block_uses(&self, block: &str, list: &[Variable]) -> Vec<VarUse> {
        let Some(b) = super::find_block(self.blocks, block) else {
            return vec![VarUse::default(); list.len()];
        };
        if !matches!(b.kind, BlockType::Fc | BlockType::Fb) {
            return vec![VarUse::default(); list.len()];
        }
        let own = self.own(b, list);
        let others = match (b.kind, u16::try_from(b.number)) {
            (BlockType::Fb, Ok(fb)) => Some(self.others(fb, list)),
            _ => None,
        };
        uses(list, own.as_deref(), others.as_deref())
    }

    /// [`db_uses`] over these sources.
    fn db_uses(&self, db: u16, list: &[Variable], links: &FormalLinks) -> Vec<(VarUse, Users)> {
        let mut found = self.db_users(db, list);
        let layout = self.selection.db_layout(db);
        found.extend(links.users_of(db, list, layout.as_deref()));
        found.sort_by(|(a, ..), (b, ..)| a.cmp(b));
        let per_user: Vec<_> = found
            .into_iter()
            .map(|(_, user, counts)| (user, counts))
            .collect();
        let (totals, users) = by_member(list.len(), &per_user);
        let nobody = vec![Count::default(); list.len()];
        let found = uses(list, Some(&nobody), Some(&totals))
            .into_iter()
            .map(|u| VarUse { own: None, ..u });
        found.zip(users).collect()
    }
}

impl Sources<'_> {
    /// The own counts of `b`'s variables: on its lifted SCL, else on its
    /// STL; `None` for a block without code.
    fn own(&self, b: &Block, list: &[Variable]) -> Option<Vec<Count>> {
        if let Ok(ast) = lift_ast(b, &self.program) {
            return Some(lifted_counts(&ast.accesses(), &ast.name, list));
        }
        let (decoded, interface) = self.decoded(b)?;
        let fb = b.kind == BlockType::Fb;
        let mut stl = OwnStl::new(list, &interface, &self.selection, fb);
        decoded
            .instructions
            .iter()
            .for_each(|instr| stl.instr(instr));
        Some(stl.tally.counts)
    }

    /// Block `b`'s code decoded as `project stl` decodes it, with the
    /// interface it was decoded against.
    fn decoded(&self, b: &Block) -> Option<(DecodedCode, Interface)> {
        let s = code_subblock(b)?;
        let interface = self.selection.interface(b, s);
        let table = network_table(b, s);
        let decoded = self.selection.decode(&s.code, &interface, table.as_ref());
        Some((decoded, interface))
    }
}

/// The counts of the variables of `list` in a lifted block's
/// `accesses`; `function` is the block's name, under which an FC
/// assigns its result.
fn lifted_counts(
    accesses: &BTreeMap<String, ReadWrite>,
    function: &str,
    list: &[Variable],
) -> Vec<Count> {
    let mut tally = Tally::new(list);
    for (path, rw) in accesses {
        let index = match path == function {
            true => list.iter().position(|v| v.section == "RETURN"),
            false => deepest(list, path, Key::Shown),
        };
        if let Some(index) = index {
            tally.counts[index].add(*rw, false);
        }
    }
    tally.counts
}

/// The block's own variables as its STL reaches them: by name, or by
/// address in its local data and its instance.
struct OwnStl<'a, 'l> {
    tally: Tally<'l>,
    iface: &'a Interface,
    known: &'a dyn FormalSections,
    /// The TEMPs in L; `None` when the record does not lay them out.
    locals: Option<Vec<LocalSlot>>,
    /// The formals and statics in an FB's instance; none for an FC.
    instance: Vec<LocalSlot>,
}

impl<'a, 'l> OwnStl<'a, 'l> {
    fn counts(&self) -> &[Count] {
        &self.tally.counts
    }

    fn new(
        list: &'l [Variable],
        iface: &'a Interface,
        known: &'a dyn FormalSections,
        fb: bool,
    ) -> Self {
        OwnStl {
            tally: Tally::new(list),
            iface,
            known,
            locals: iface.locals(),
            instance: if fb { iface.instance() } else { Vec::new() },
        }
    }

    fn instr(&mut self, instr: &Instr) {
        match &instr.kind {
            InstrKind::Op {
                mnemonic,
                operand: Some(operand),
            } => self.operand(operand, Some(op_flow(*mnemonic)), false),
            InstrKind::Op { operand: None, .. } => {}
            InstrKind::Call(call) => {
                if let CallTarget::Local(name) = &call.target {
                    // the instance's data is read and written by the call
                    self.operand(&Operand::Symbol(name.clone()), Some(Flow::InOut), false);
                }
                let flows = arg_flows(call, self.iface, self.known);
                for (arg, flow) in call.args.iter().zip(flows) {
                    self.operand(&arg.actual, flow, false);
                }
            }
            // the actuals of a parameter list no frame folds are addresses,
            // passed to formals whose direction the list does not say
            InstrKind::BlockCall { parameters, .. } => {
                for parameter in parameters.iter().flatten() {
                    if let ParamDescriptor::Pointer { area, bit_address } = *parameter {
                        let byte = u16::try_from(bit_address / 8).unwrap_or(u16::MAX);
                        match area {
                            ParamArea::L | ParamArea::V => self.local(byte, 1, None),
                            ParamArea::Di => self.in_instance(byte, 1, None),
                            _ => {}
                        }
                    }
                }
            }
            InstrKind::Unknown => self.tally.all_at_least(),
        }
    }

    /// The access of a variable `operand` names, made as `flow` says
    /// (unknown: read, and maybe more); `pointed` when only its address is
    /// taken, so what is done with it is not seen.
    fn operand(&mut self, operand: &Operand, flow: Option<Flow>, pointed: bool) {
        match operand {
            Operand::Symbol(path) => self.named(path, flow, pointed),
            Operand::Composite { root, suffix } => self.named_parts(root, suffix, flow, pointed),
            Operand::PointerTo(inner) | Operand::Any { pointer: inner, .. } => {
                self.operand(inner, flow, true);
            }
            Operand::InRegister { inner, .. } => self.operand(inner, flow, pointed),
            Operand::MemoryIndirect { via, .. } => self.operand(via, Some(Flow::In), pointed),
            Operand::Local { width, offset }
            | Operand::Cell {
                area: Area::L,
                width,
                offset,
            } => self.local(*offset, bytes(*width), flow.filter(|_| !pointed)),
            Operand::Bit {
                area: Area::L,
                byte,
                ..
            } => self.local(*byte, 1, flow.filter(|_| !pointed)),
            Operand::Cell {
                area: Area::Di,
                width,
                offset,
            } => self.in_instance(*offset, bytes(*width), flow.filter(|_| !pointed)),
            Operand::Bit {
                area: Area::Di,
                byte,
                ..
            } => self.in_instance(*byte, 1, flow.filter(|_| !pointed)),
            Operand::Pointer {
                area: Some(area @ (Area::L | Area::Di)),
                byte,
                ..
            } => {
                let byte = u16::try_from(*byte / 8).unwrap_or(u16::MAX);
                match area {
                    Area::L => self.local(byte, 1, None),
                    _ => self.in_instance(byte, 1, None),
                }
            }
            Operand::RegisterIndirect {
                area,
                register,
                width,
                byte,
                ..
            } => {
                self.indirect(*area, *register, bytes(*width), *byte, flow);
            }
            _ => {}
        }
    }

    fn named(&mut self, path: &str, flow: Option<Flow>, pointed: bool) {
        let path = path.trim_start_matches('#');
        let Some(index) = deepest(self.tally.list, &plain_path(path), Key::Shown) else {
            return;
        };
        self.count_named(index, flow, pointed);
    }

    fn named_parts(&mut self, root: &str, suffix: &str, flow: Option<Flow>, pointed: bool) {
        let Some(index) = deepest_parts(self.tally.list, root, suffix, Key::Shown) else {
            return;
        };
        self.count_named(index, flow, pointed);
    }

    fn count_named(&mut self, index: usize, flow: Option<Flow>, pointed: bool) {
        // a TIMER or COUNTER parameter holds the number of the one the
        // operation works on: it is read
        let flow = match self.tally.list[index].ty.as_str() {
            "TIMER" | "COUNTER" => Some(Flow::In),
            _ => flow,
        };
        let rw = ReadWrite::of(flow.unwrap_or(Flow::In));
        self.tally.counts[index].add(rw, pointed || flow.is_none());
    }

    /// `DIX [AR2,P#12.0]` is byte 12 of the FB's instance, AR2 holding
    /// where it starts; through AR1, or any other area, the register may
    /// point anywhere in the area it names.
    fn indirect(
        &mut self,
        area: Option<Area>,
        register: AddressRegister,
        size: u16,
        byte: u16,
        flow: Option<Flow>,
    ) {
        match (area, register) {
            (Some(Area::Di), AddressRegister::Ar2) => self.in_instance(byte, size, flow),
            (Some(Area::Di), _) => self.tally.at_least_where(|v| v.section != "VAR_TEMP"),
            (Some(Area::L), _) => self.tally.at_least_where(|v| v.section == "VAR_TEMP"),
            (None, _) => self.tally.all_at_least(),
            _ => {}
        }
    }

    /// An access by address of `size` bytes at `byte` of the local data:
    /// part of the TEMPs there, so counted as a lower bound (`None`: an
    /// address taken, not counted); none there is a cell the compiler
    /// stages values in. Without the TEMPs' layout any TEMP may be there.
    fn local(&mut self, byte: u16, size: u16, flow: Option<Flow>) {
        match self.locals.take() {
            Some(slots) => {
                self.at_slots(&slots, byte, size, flow);
                self.locals = Some(slots);
            }
            None => self.tally.at_least_where(|v| v.section == "VAR_TEMP"),
        }
    }

    /// As [`OwnStl::local`], in the FB's instance.
    fn in_instance(&mut self, byte: u16, size: u16, flow: Option<Flow>) {
        let slots = std::mem::take(&mut self.instance);
        self.at_slots(&slots, byte, size, flow);
        self.instance = slots;
    }

    fn at_slots(&mut self, slots: &[LocalSlot], byte: u16, size: u16, flow: Option<Flow>) {
        let end = byte.saturating_add(size);
        let rw = flow.map(ReadWrite::of).unwrap_or_default();
        for slot in slots {
            let slot_end = slot.end.max(slot.byte + 1);
            if slot.byte < end && byte < slot_end {
                self.tally.add(&slot.name, Key::Shown, rw, true);
            }
        }
    }
}

/// The bytes an access of `width` takes.
fn bytes(width: Width) -> u16 {
    match width {
        Width::Bit | Width::Byte => 1,
        Width::Word => 2,
        Width::Dword => 4,
    }
}

/// The uses of each variable from its counts. Only an FB's formals and
/// statics have others' counts: a TEMP lies in no instance.
fn uses(list: &[Variable], own: Option<&[Count]>, others: Option<&[Count]>) -> Vec<VarUse> {
    let found = list
        .iter()
        .enumerate()
        .map(|(index, v)| VarUse {
            own: own.map(|counts| counts[index]),
            others: others
                .filter(|_| !matches!(v.section, "VAR_TEMP" | "RETURN"))
                .map(|counts| counts[index]),
            unused: false,
        })
        .collect::<Vec<_>>();
    let touched = |index: usize| {
        let u = &found[index];
        u.own.is_none_or(Count::touched) || u.others.is_some_and(Count::touched)
    };
    list.iter()
        .enumerate()
        .map(|(index, v)| {
            let related = list.iter().enumerate().filter(|(_, other)| {
                other.var == v.var || nested(&other.var, &v.var) || nested(&v.var, &other.var)
            });
            VarUse {
                unused: !v.is_symbol() && !related.into_iter().any(|(at, _)| touched(at)),
                ..found[index]
            }
        })
        .collect()
}

/// Whether `inner` is a member of `outer` at any depth.
fn nested(inner: &str, outer: &str) -> bool {
    inner
        .strip_prefix(outer)
        .is_some_and(|rest| rest.starts_with('.'))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use sclbench_mc7::BlockKind;

    /// A variable of `section` (`VAR_INPUT`, ..) named `name`, its
    /// positional name `var`.
    pub(super) fn variable(var: &str, section: &'static str, name: &str, ty: &str) -> Variable {
        Variable {
            var: var.to_owned(),
            section,
            declared: name.to_owned(),
            name: name.to_owned(),
            ty: ty.to_owned(),
            named_by: None,
        }
    }

    pub(super) fn rw(reads: usize, writes: usize) -> ReadWrite {
        ReadWrite { reads, writes }
    }

    pub(super) fn exact(reads: usize, writes: usize) -> Count {
        Count {
            rw: rw(reads, writes),
            at_least: false,
        }
    }

    pub(super) fn bound(reads: usize, writes: usize) -> Count {
        Count {
            rw: rw(reads, writes),
            at_least: true,
        }
    }

    /// A member's users are the blocks whose own counts touch it: a write,
    /// a read, or only a bound (an address computed).
    #[test]
    fn a_db_member_names_its_writers_and_readers() {
        let per_user = [
            (
                "FC2".to_owned(),
                vec![exact(1, 1), exact(0, 0), bound(0, 0)],
            ),
            (
                "FB10".to_owned(),
                vec![exact(2, 0), exact(0, 0), exact(0, 3)],
            ),
        ];
        let (totals, users) = by_member(3, &per_user);
        assert_eq!(totals, [exact(3, 1), exact(0, 0), bound(0, 3)]);
        let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            users,
            [
                Users {
                    writers: names(&["FC2"]),
                    readers: names(&["FC2", "FB10"]),
                    maybe: vec![],
                },
                Users::default(),
                Users {
                    writers: names(&["FB10"]),
                    readers: vec![],
                    maybe: names(&["FC2"]),
                },
            ]
        );
    }

    /// An FB of an INPUT, a STRUCT static with two members, a
    /// multi-instance, a TIMER input and a TEMP.
    pub(super) fn fb_list() -> Vec<Variable> {
        vec![
            variable("IN0", "VAR_INPUT", "start", "BOOL"),
            variable("IN1", "VAR_INPUT", "tmr", "TIMER"),
            variable("STAT2", "VAR", "rec", "STRUCT"),
            variable("STAT2.STAT3", "VAR", "rec.speed", "INT"),
            variable("STAT2.STAT4", "VAR", "rec.mode", "INT"),
            variable("STAT5", "VAR", "drive", "FB 20"),
            variable("TEMP6", "VAR_TEMP", "i", "INT"),
        ]
    }

    pub(super) fn accesses(rows: &[(&str, ReadWrite)]) -> BTreeMap<String, ReadWrite> {
        rows.iter().map(|(p, c)| ((*p).to_owned(), *c)).collect()
    }

    #[test]
    fn a_path_names_the_deepest_variable_listed() {
        let list = fb_list();
        // (path, key, variable)
        let cases = [
            ("rec.speed", Key::Shown, Some("STAT2.STAT3")),
            ("rec", Key::Shown, Some("STAT2")),
            ("rec.other", Key::Shown, Some("STAT2")),
            // a multi-instance lists no members: they count for it
            ("drive.OUT1", Key::Shown, Some("STAT5")),
            ("STAT2.STAT4", Key::Positional, Some("STAT2.STAT4")),
            ("STAT2.STAT4", Key::Shown, None),
            ("recx", Key::Shown, None),
            ("M2.0", Key::Shown, None),
        ];
        for (path, key, want) in cases {
            let got = deepest(&list, path, key).map(|i| list[i].var.as_str());
            assert_eq!(got, want, "{path}");
        }
    }

    #[test]
    fn a_lifted_function_assigns_its_result_under_its_name() {
        let list = vec![
            variable("IN0", "VAR_INPUT", "x", "INT"),
            variable("RET_VAL", "RETURN", "RET_VAL", "INT"),
        ];
        let found = accesses(&[("FC7", rw(0, 2)), ("x", rw(3, 0)), ("M2.0", rw(1, 0))]);
        assert_eq!(
            lifted_counts(&found, "FC7", &list),
            [exact(3, 0), exact(0, 2)]
        );
    }

    fn op(mnemonic: Mnemonic, operand: Operand) -> Instr {
        Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Op {
                mnemonic,
                operand: Some(operand),
            },
        }
    }

    fn call(kind: BlockKind, number: u16, args: &[(&str, Operand)]) -> Instr {
        let args = args
            .iter()
            .map(|(formal, actual)| sclbench_mc7::Argument {
                formal: (*formal).to_owned(),
                actual: actual.clone(),
            })
            .collect();
        Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Call(Call {
                target: CallTarget::Block { kind, number },
                args,
                form: sclbench_mc7::CallForm::Parameters,
            }),
        }
    }

    fn symbol(name: &str) -> Operand {
        Operand::Symbol(name.to_owned())
    }

    /// `A #start; FP #rec.mode; = #rec.speed; T #i; SD #tmr; L P##drive`,
    /// then SFC 1 (READ_CLK: RET_VAL, CDT out) writing two variables, SFC 0
    /// (SET_CLK: PDT in) reading one and an FC the program lacks passed
    /// one, whose direction is not known.
    #[test]
    fn the_stl_counts_by_operation_and_formal() {
        let list = fb_list();
        let iface = Interface::default();
        let known = sclbench_mc7::Blocks::default();
        let mut stl = OwnStl::new(&list, &iface, &known, true);
        let code = [
            op(Mnemonic::A, symbol("start")),
            op(Mnemonic::EdgeP, symbol("rec.mode")),
            op(Mnemonic::Assign, symbol("rec.speed")),
            op(Mnemonic::T, symbol("#i")),
            op(Mnemonic::Sd, symbol("tmr")),
            op(Mnemonic::R, symbol("tmr")),
            op(Mnemonic::L, Operand::PointerTo(Box::new(symbol("drive")))),
            call(
                BlockKind::Sfc,
                1,
                &[("RET_VAL", symbol("i")), ("CDT", symbol("rec"))],
            ),
            call(BlockKind::Sfc, 0, &[("PDT", symbol("rec"))]),
            call(BlockKind::Fc, 99, &[("IN0", symbol("start"))]),
        ];
        code.iter().for_each(|instr| stl.instr(instr));
        let want = [
            bound(2, 0),
            exact(2, 0),
            exact(1, 1),
            exact(0, 1),
            exact(1, 1),
            bound(1, 0),
            exact(0, 2),
        ];
        assert_eq!(stl.tally.counts, want);
        stl.instr(&Instr {
            offset: 0,
            bytes: Vec::new(),
            label: None,
            kind: InstrKind::Unknown,
        });
        assert!(stl.tally.counts.iter().all(|c| c.at_least));
    }

    /// A raw cell is counted for the declaration it lies in, as a lower
    /// bound; one past every declaration is the compiler's and counts for
    /// none. Without a layout any TEMP may be there.
    #[test]
    fn a_raw_local_cell_counts_for_the_temp_there() {
        let list = fb_list();
        let iface = Interface::default();
        let known = sclbench_mc7::Blocks::default();
        let mut stl = OwnStl::new(&list, &iface, &known, false);
        stl.locals = Some(vec![LocalSlot {
            name: "i".to_owned(),
            ty: sclbench_mc7::DataType::Int,
            byte: 2,
            bit: None,
            end: 4,
        }]);
        let cell = |offset| Operand::Cell {
            area: Area::L,
            width: Width::Byte,
            offset,
        };
        stl.instr(&op(Mnemonic::L, cell(3)));
        stl.instr(&op(Mnemonic::T, cell(8)));
        assert_eq!(stl.tally.counts[6], bound(1, 0));
        assert_eq!(stl.tally.counts[..6], [Count::default(); 6]);
        stl.locals = None;
        stl.instr(&op(Mnemonic::T, cell(8)));
        assert_eq!(stl.tally.counts[6], bound(1, 0));
        assert!(!stl.tally.counts[0].at_least);
    }

    /// Unused: no access to it, to a member of it or to the STRUCT it is
    /// in, every count exact. A TEMP has no others' count.
    #[test]
    fn unused_is_what_no_code_may_touch() {
        let list = fb_list();
        // (variable, own, others)
        let own = [
            exact(0, 0),
            bound(0, 0),
            exact(0, 0),
            exact(0, 1),
            exact(0, 0),
            exact(0, 0),
            exact(0, 0),
        ];
        let others = [Count::default(); 7];
        let got = uses(&list, Some(&own), Some(&others));
        let unused = got.iter().map(|u| u.unused).collect::<Vec<_>>();
        // rec.mode is a sibling of a member used: unused itself
        assert_eq!(unused, [true, false, false, false, true, true, true]);
        assert!(got[6].others.is_none() && got[0].others.is_some());
        // the STRUCT passed whole: its members may be used
        let mut whole = own;
        whole[3] = exact(0, 0);
        whole[2] = exact(1, 0);
        let got = uses(&list, Some(&whole), Some(&others));
        assert!(!got[4].unused && !got[3].unused);
        // no code to count: nothing is known unused
        let got = uses(&list, None, Some(&others));
        assert!(got.iter().all(|u| !u.unused && u.own.is_none()));
        // read by another block through the instance
        let mut read = others;
        read[5] = exact(1, 0);
        let got = uses(&list, Some(&own), Some(&read));
        assert!(!got[5].unused);
    }
}
