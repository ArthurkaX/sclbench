//! The counts of an FB's variables by code other than its own: the blocks
//! reaching them through one of its instance DBs, by name (`DB47.speed`)
//! or by address (`DB47.DW[2]`, `L DB47.DBW 2`) resolved by the DB's
//! layout; and, where the FB is a multi-instance of another FB (`drive :
//! FB 10`), that FB's own code (`drive.speed`) and the blocks reaching
//! the variables through its instance DBs (`DB50.drive.speed`,
//! `DB50.DW[8]`), at any depth of nesting.

use super::{
    Count, Key, OwnStl, Sources, Tally, UserKey, arg_flows, lifted_counts, nested, op_flow,
};
use crate::project::{
    core::naming::plain_path,
    core::subblocks::{code_subblock, network_table},
    core::variable::Variable,
    db::db_layout::{Access, DbLayout, Location},
    db::scl_members::{DbNames, constant_access},
    globals::symbols_of,
    interfaces::block_interface,
    lift::lift_ast,
    stl::stl_members::{Reach, db_accesses},
};
use sclbench_lift::{Absolute, Expr, Flow, ReadWrite};
use sclbench_mc7::{BlockKind, CallTarget, DbAddress, InstrKind, Interface};
use sclbench_s7p::{Block, BlockType};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// The layout of a DB by its number, when it has one.
type Layouts<'a> = dyn Fn(u16) -> Option<Rc<DbLayout>> + 'a;

/// The FB's variables in another FB's statics: under multi-instance
/// `positional` of FB `holder` (`STAT3`, `STAT1.STAT3` a level deeper),
/// which its code shows as `shown`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Embedding {
    holder: u16,
    positional: String,
    shown: String,
}

/// An instance DB holding the FB's variables: under `positional` (a DB
/// layout's path), which code shows as `shown`; both empty in an instance
/// DB of the FB itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Home {
    pub db: u16,
    pub positional: String,
    pub shown: String,
}

/// Nesting deeper is not followed, and a cycle, which no compiled project
/// has, ends here.
const DEPTH: usize = 8;

/// Every multi-instance of FB `fb` at any depth, from the multi-instances
/// `direct` gives by the FB they are of.
fn embeddings(fb: u16, direct: &BTreeMap<u16, Vec<Embedding>>) -> Vec<Embedding> {
    let mut found = Vec::new();
    let itself = Embedding {
        holder: fb,
        positional: String::new(),
        shown: String::new(),
    };
    let mut open = vec![(itself, 0)];
    while let Some((inner, depth)) = open.pop() {
        if depth == DEPTH {
            continue;
        }
        for outer in direct.get(&inner.holder).into_iter().flatten() {
            let e = Embedding {
                holder: outer.holder,
                positional: joined(&outer.positional, &inner.positional),
                shown: joined(&outer.shown, &inner.shown),
            };
            open.push((e.clone(), depth + 1));
            found.push(e);
        }
    }
    found.sort_by(|a, b| (a.holder, &a.positional).cmp(&(b.holder, &b.positional)));
    found
}

fn joined(outer: &str, inner: &str) -> String {
    match inner.is_empty() {
        true => outer.to_owned(),
        false => format!("{outer}.{inner}"),
    }
}

/// `list` under multi-instance `e`: the instance itself first, then each
/// variable of `list` in its order, its names under the instance's.
fn rerooted(list: &[Variable], e: &Embedding) -> Vec<Variable> {
    let instance = Variable {
        var: e.positional.clone(),
        section: "VAR",
        declared: e.shown.clone(),
        name: e.shown.clone(),
        ty: String::new(),
        named_by: None,
    };
    let members = list.iter().map(|v| Variable {
        var: format!("{}.{}", e.positional, v.var),
        name: format!("{}.{}", e.shown, v.name),
        ..v.clone()
    });
    std::iter::once(instance).chain(members).collect()
}

/// Adds the counts made on a [`rerooted`] list: each member's to its
/// variable. The instance itself is read and written by each of its
/// `calls`, which pass the formals the FB's own code then works on; any
/// other access of it touches it whole, so any variable may be touched.
fn add_rerooted(tally: &mut Tally<'_>, counts: &[Count], calls: usize) {
    let Some((instance, members)) = counts.split_first() else {
        return;
    };
    for (count, member) in tally.counts.iter_mut().zip(members) {
        count.add(member.rw, member.at_least);
    }
    let called = ReadWrite {
        reads: calls,
        writes: calls,
    };
    if instance.at_least || instance.rw != called {
        tally.all_at_least();
    }
}

impl Home {
    /// An access to the DB's member at positional `path`: to the FB's
    /// variable there when it lies in this home; a member holding the home
    /// whole may touch any variable.
    fn add(&self, path: &str, rw: ReadWrite, at_least: bool, tally: &mut Tally<'_>) {
        if self.positional.is_empty() {
            tally.add(path, Key::Positional, rw, at_least);
            return;
        }
        let member = path
            .strip_prefix(self.positional.as_str())
            .and_then(|rest| rest.strip_prefix('.'));
        match member {
            Some(member) => tally.add(member, Key::Positional, rw, at_least),
            None if path == self.positional || nested(&self.positional, path) => {
                tally.all_at_least();
            }
            None => {}
        }
    }
}

/// An access to `access` of a DB laid out as `layout`, for the FB's
/// variables at `homes` in it: the member there counted, one the access
/// is part of or each it spans as a lower bound. Without a layout any
/// variable may be there.
pub(super) fn located(
    layout: Option<&DbLayout>,
    access: Access,
    rw: ReadWrite,
    homes: &[&Home],
    tally: &mut Tally<'_>,
) {
    let Some(layout) = layout else {
        tally.all_at_least();
        return;
    };
    let (members, rw, at_least) = match layout.locate(access) {
        Location::Whole(member) => (vec![member], rw, false),
        Location::PartOf(member) => (vec![member], rw, true),
        Location::Spans { parts, .. } => (parts, ReadWrite::default(), true),
        Location::Padding { .. } | Location::Outside => return,
    };
    for home in homes {
        for member in &members {
            home.add(&plain_path(&member.positional), rw, at_least, tally);
        }
    }
}

/// The accesses of a lifted user's `accesses` to the members of an
/// instance DB written as one of `prefixes` (`DB47`, `"line_data"`,
/// `DB50.drive`): by the member's name shown, else by its positional
/// one, as a DB layout keeps an upload's. The prefix alone is the whole
/// instance passed on: any member may be touched.
fn through_instances(
    accesses: &BTreeMap<String, ReadWrite>,
    prefixes: &[String],
    tally: &mut Tally<'_>,
) {
    for (path, rw) in accesses {
        for prefix in prefixes {
            let Some(rest) = path.strip_prefix(prefix.as_str()) else {
                continue;
            };
            match rest.strip_prefix('.') {
                Some(member) if super::deepest(tally.list, member, Key::Shown).is_some() => {
                    tally.add(member, Key::Shown, *rw, false);
                }
                Some(member) => tally.add(member, Key::Positional, *rw, false),
                None if rest.is_empty() => tally.all_at_least(),
                None => {}
            }
        }
    }
}

/// `accesses` without the read of the DB's name each of `absolute` makes
/// (`DB47` of `DB47.DW[2]`): the access is counted by its address.
fn without_absolute(
    mut accesses: BTreeMap<String, ReadWrite>,
    absolute: &[Absolute<'_>],
) -> BTreeMap<String, ReadWrite> {
    for a in absolute {
        let Expr::Var(name) = a.db else {
            continue;
        };
        if let Some(rw) = accesses.get_mut(name) {
            rw.reads = rw.reads.saturating_sub(1);
            if rw.is_zero() {
                accesses.remove(name);
            }
        }
    }
    accesses
}

/// Any access in `accesses` of a whole that holds one of `prefixes`: of
/// the DB (`DB50`, passed on as a BLOCK_DB) or of the instance (`DB50.drive`):
/// any variable in it may be touched.
fn wholes(accesses: &BTreeMap<String, ReadWrite>, prefixes: &[String], tally: &mut Tally<'_>) {
    let whole = accesses
        .keys()
        .any(|path| prefixes.iter().any(|p| p == path || nested(p, path)));
    if whole {
        tally.all_at_least();
    }
}

/// The accesses of a lifted user, `accesses` and `absolute`, to the FB's
/// variables at `homes`: by name through each home's DB, as `dbs` names
/// it, and by address through the DB's layout; an address computed may be
/// any variable's.
fn lifted_user(
    accesses: BTreeMap<String, ReadWrite>,
    absolute: &[Absolute<'_>],
    homes: &[Home],
    dbs: &DbNames,
    layouts: &Layouts<'_>,
    tally: &mut Tally<'_>,
) {
    let accesses = without_absolute(accesses, absolute);
    let mut prefixes = Vec::new();
    for home in homes {
        for db in dbs.written(home.db) {
            match home.positional.is_empty() {
                true => prefixes.push(db),
                false => {
                    prefixes.push(format!("{db}.{}", home.shown));
                    prefixes.push(format!("{db}.{}", home.positional));
                }
            }
        }
    }
    prefixes.sort();
    prefixes.dedup();
    wholes(&accesses, &prefixes, tally);
    through_instances(&accesses, &prefixes, tally);
    for a in absolute {
        let Some(db) = dbs.db(a.db) else {
            continue;
        };
        let here = homes.iter().filter(|h| h.db == db).collect::<Vec<_>>();
        if here.is_empty() {
            continue;
        }
        match constant_access(a.width, a.subscripts) {
            Some(access) => located(layouts(db).as_deref(), access, a.access, &here, tally),
            None => tally.all_at_least(),
        }
    }
}

impl Sources<'_> {
    /// The counts of FB `fb`'s variables by the code of the FBs holding it
    /// as a multi-instance and by the blocks using the instance DBs holding
    /// it: the lifted SCL of the blocks that lift, the STL of the rest.
    pub(super) fn others(&self, fb: u16, list: &[Variable]) -> Vec<Count> {
        let embeddings = embeddings(fb, &self.direct_embeddings());
        let homes = self.homes(fb, &embeddings);
        let mut tally = Tally::new(list);
        let holders = embeddings.iter().map(|e| e.holder).collect::<BTreeSet<_>>();
        for holder in holders {
            let here = embeddings.iter().filter(|e| e.holder == holder);
            self.holder_code(holder, &here.collect::<Vec<_>>(), &mut tally);
        }
        let dbs = DbNames::of(self.names);
        for user in self.users(&homes) {
            if let Some(b) = crate::project::find_block(self.blocks, &user) {
                self.user(b, &homes, &dbs, &mut tally);
            }
        }
        tally.counts
    }

    /// The counts of the members `list` of DB `db` by each block using
    /// the DB: one tally per user, so a member's writers and readers can be
    /// named, with the block's sort key (kind, number).
    pub(super) fn db_users(
        &self,
        db: u16,
        list: &[Variable],
    ) -> Vec<(UserKey, String, Vec<Count>)> {
        let homes = [Home {
            db,
            positional: String::new(),
            shown: String::new(),
        }];
        let dbs = DbNames::of(self.names);
        self.users(&homes)
            .into_iter()
            .filter_map(|user| {
                let b = crate::project::find_block(self.blocks, &user)?;
                let mut tally = Tally::new(list);
                self.user(b, &homes, &dbs, &mut tally);
                Some(((b.kind.to_string(), b.number), user, tally.counts))
            })
            .collect()
    }

    /// The accesses of user `b` to the DBs of `homes`: on its lifted SCL,
    /// else on its STL.
    fn user(&self, b: &Block, homes: &[Home], dbs: &DbNames, tally: &mut Tally<'_>) {
        let lifted = matches!(b.kind, BlockType::Fc | BlockType::Fb)
            .then(|| lift_ast(b, &self.program).ok())
            .flatten();
        match lifted {
            Some(ast) => {
                let layouts = |db| self.selection.db_layout(db);
                let absolute = ast.absolute_accesses();
                lifted_user(ast.accesses(), &absolute, homes, dbs, &layouts, tally);
            }
            None => self.stl_user(b, homes, tally),
        }
    }

    /// The multi-instances of the program's FBs, by the FB they are of.
    fn direct_embeddings(&self) -> BTreeMap<u16, Vec<Embedding>> {
        let mut found: BTreeMap<u16, Vec<Embedding>> = BTreeMap::new();
        for b in self.blocks.iter().filter(|b| b.kind == BlockType::Fb) {
            let (Some(s), Ok(holder)) = (code_subblock(b), u16::try_from(b.number)) else {
                continue;
            };
            let positional = Interface::from_ssbpart(&s.interface);
            let inner = (0..positional.declarations().len())
                .filter_map(|index| {
                    let m = positional.multi_instance_of(index)?;
                    (m.block.kind == BlockKind::Fb).then_some((index, m.block.number))
                })
                .collect::<Vec<_>>();
            if inner.is_empty() {
                continue;
            }
            let named = block_interface(b, s, self.selection.udts, self.names);
            for (index, number) in inner {
                let var = &positional.declarations()[index].name;
                let shown = named.declarations().get(index).map_or(var, |d| &d.name);
                found.entry(number).or_default().push(Embedding {
                    holder,
                    positional: var.clone(),
                    shown: shown.clone(),
                });
            }
        }
        found
    }

    /// The instance DBs of FB `fb` and of the FBs holding it, each with
    /// where the FB's variables lie in it.
    fn homes(&self, fb: u16, embeddings: &[Embedding]) -> Vec<Home> {
        use sclbench_lift::Program as _;
        let dbs = self
            .blocks
            .iter()
            .filter(|b| b.kind == BlockType::Db)
            .filter_map(|b| u16::try_from(b.number).ok());
        let mut homes = Vec::new();
        for db in dbs {
            let Some(of) = self.program.instance_fb(db) else {
                continue;
            };
            if of == fb {
                homes.push(Home {
                    db,
                    positional: String::new(),
                    shown: String::new(),
                });
            }
            homes.extend(embeddings.iter().filter(|e| e.holder == of).map(|e| Home {
                db,
                positional: e.positional.clone(),
                shown: e.shown.clone(),
            }));
        }
        homes
    }

    /// The blocks using one of the DBs of `homes`.
    fn users(&self, homes: &[Home]) -> BTreeSet<String> {
        let keys = homes
            .iter()
            .map(|h| format!("DB {}", h.db))
            .collect::<BTreeSet<_>>();
        if keys.is_empty() {
            return BTreeSet::new();
        }
        symbols_of(self.blocks, self.selection.udts, self.table, self.names)
            .into_iter()
            .filter(|s| keys.contains(&s.variable.var))
            .flat_map(|s| s.users.into_iter().map(|u| u.block))
            .collect()
    }

    /// The accesses of FB `holder`'s own code to the FB's variables in its
    /// multi-instances `here`: on its lifted SCL, else on its STL.
    fn holder_code(&self, holder: u16, here: &[&Embedding], tally: &mut Tally<'_>) {
        let found = self.blocks.iter().find(|b| {
            b.kind == BlockType::Fb && u16::try_from(b.number).is_ok_and(|n| n == holder)
        });
        let Some(b) = found else {
            return;
        };
        let list = tally.list;
        if let Ok(ast) = lift_ast(b, &self.program) {
            let (accesses, invokes) = (ast.accesses(), ast.invokes());
            for e in here {
                let counts = lifted_counts(&accesses, &ast.name, &rerooted(list, e));
                let calls = invokes.iter().filter(|i| i.block == e.shown).count();
                add_rerooted(tally, &counts, calls);
            }
            return;
        }
        let Some((decoded, interface)) = self.decoded(b) else {
            tally.all_at_least();
            return;
        };
        for e in here {
            let rerooted = rerooted(list, e);
            let mut stl = OwnStl::new(&rerooted, &interface, &self.selection, true);
            decoded.instructions.iter().for_each(|i| stl.instr(i));
            let calls = decoded.instructions.iter().filter(|i| match &i.kind {
                InstrKind::Call(call) => {
                    matches!(&call.target, CallTarget::Local(n) if n.trim_start_matches('#') == e.shown)
                }
                _ => false,
            });
            add_rerooted(tally, stl.counts(), calls.count());
        }
    }

    /// The accesses a user that does not lift makes to the DBs of `homes`,
    /// by address through the DB's layout.
    fn stl_user(&self, b: &Block, homes: &[Home], tally: &mut Tally<'_>) {
        let Some((decoded, interface)) = self.decoded(b) else {
            return;
        };
        let starts = code_subblock(b)
            .and_then(|s| network_table(b, s))
            .map(|table| table.starts())
            .unwrap_or_default();
        let accesses = db_accesses(&decoded.instructions, &starts);
        for (instr, touched) in decoded.instructions.iter().zip(accesses) {
            match &instr.kind {
                InstrKind::Op { mnemonic, .. } => {
                    if let Some(t) = touched.operand {
                        self.at_address(t.address, op_flow(*mnemonic), homes, tally);
                    }
                    if let Some(reach) = touched.reach {
                        reached(reach, homes, tally);
                    }
                }
                InstrKind::Call(call) => {
                    let flows = arg_flows(call, &interface, &self.selection);
                    for (index, t) in touched.args {
                        let flow = flows.get(index).copied().flatten();
                        self.at_address(t.address, flow.unwrap_or(Flow::In), homes, tally);
                    }
                }
                // `OPN DI 47; UC FB 10` is the FB's call: what it does
                // with its instance are the FB's own accesses
                InstrKind::BlockCall { .. } => {}
                InstrKind::Unknown => tally.all_at_least(),
            }
        }
    }

    /// The access of DB `address` made as `flow`, when the DB is one of
    /// `homes`.
    fn at_address(&self, address: DbAddress, flow: Flow, homes: &[Home], tally: &mut Tally<'_>) {
        let here = homes
            .iter()
            .filter(|h| h.db == address.db)
            .collect::<Vec<_>>();
        if here.is_empty() {
            return;
        }
        let access = Access {
            width: address.width,
            byte: usize::from(address.byte),
            bit: address.bit,
        };
        let layout = self.selection.db_layout(address.db);
        located(layout.as_deref(), access, ReadWrite::of(flow), &here, tally);
    }
}

/// A computed-address access in the DB `reach` names: any variable in the
/// homes in that DB may be touched, in which direction is not told (a
/// bound, as a DB passed whole is). In an unknown DB the register may hold
/// any DB the user opened, so every home is reached.
fn reached(reach: Reach, homes: &[Home], tally: &mut Tally<'_>) {
    let hit = homes
        .iter()
        .any(|home| !matches!(reach, Reach::Db(db) if db != home.db));
    if hit {
        tally.all_at_least();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{
        core::naming::Names,
        db::db_layout::tests::{layout, unnamed},
        var_uses::tests::{accesses, bound, exact, fb_list, rw, variable},
    };
    use sclbench_mc7::Width;

    fn embedding(holder: u16, positional: &str, shown: &str) -> Embedding {
        Embedding {
            holder,
            positional: positional.into(),
            shown: shown.into(),
        }
    }

    /// FB 7 is `drive` in FB 10, which is `line` in FB 12: FB 7 lies in
    /// FB 12's statics at `line.drive`. A cycle ends.
    #[test]
    fn a_multi_instance_is_found_at_every_depth() {
        let direct = BTreeMap::from([
            (7, vec![embedding(10, "STAT3", "drive")]),
            (10, vec![embedding(12, "STAT1", "line")]),
        ]);
        let want = [
            embedding(10, "STAT3", "drive"),
            embedding(12, "STAT1.STAT3", "line.drive"),
        ];
        assert_eq!(embeddings(7, &direct), want);
        let cycle = BTreeMap::from([(7, vec![embedding(7, "STAT0", "me")])]);
        assert_eq!(embeddings(7, &cycle).len(), DEPTH);
    }

    /// FB 10's code reads and writes the FB's variables under its
    /// multi-instance `valve`; a call of the instance is no access of a
    /// variable, any other access of the instance whole may be any.
    #[test]
    fn the_holder_counts_through_its_multi_instance() {
        let list = fb_list();
        let rerooted = rerooted(&list, &embedding(10, "STAT8", "valve"));
        let found = accesses(&[
            ("valve", rw(1, 1)),
            ("valve.rec.speed", rw(2, 0)),
            ("valve.start", rw(0, 1)),
            ("start", rw(5, 5)),
        ]);
        let mut tally = Tally::new(&list);
        add_rerooted(&mut tally, &lifted_counts(&found, "FB10", &rerooted), 1);
        let want = [
            exact(0, 1),
            exact(0, 0),
            exact(0, 0),
            exact(2, 0),
            exact(0, 0),
            exact(0, 0),
            exact(0, 0),
        ];
        assert_eq!(tally.counts, want);
        let passed = accesses(&[("valve", rw(2, 1))]);
        add_rerooted(&mut tally, &lifted_counts(&passed, "FB10", &rerooted), 1);
        assert!(tally.counts.iter().all(|c| c.at_least));
    }

    /// FB 7 (`run` BOOL, `count` INT) as multi-instance `drive` at byte 6
    /// of DB 15, the instance of FB 1: its members, as the layout tests
    /// have it.
    fn fb7() -> (Vec<Variable>, DbLayout, Home) {
        let list = vec![
            variable("IN0", "VAR_INPUT", "run", "BOOL"),
            variable("STAT1", "VAR", "count", "INT"),
        ];
        let bytes = [0x13, 3, 8, 0x15, 7, 0, 0x11, 4, 2, 1, 1, 5, 4, 5, 4];
        let layout = layout(&[0x0a, 1, 0], &bytes, 12, &unnamed());
        let home = Home {
            db: 15,
            positional: "STAT1".into(),
            shown: "drive".into(),
        };
        (list, layout, home)
    }

    #[test]
    fn an_address_in_a_home_counts_for_the_member_there() {
        use Width::{Bit, Byte, Word};
        let (list, layout, home) = fb7();
        let at = |width, byte, bit| Access { width, byte, bit };
        // (access, made, counts of run and count)
        let cases = [
            (at(Bit, 6, 0), rw(1, 0), [exact(1, 0), exact(0, 0)]),
            (at(Word, 8, 0), rw(0, 1), [exact(0, 0), exact(0, 1)]),
            (at(Byte, 9, 0), rw(1, 0), [exact(0, 0), bound(1, 0)]),
            (at(Byte, 7, 0), rw(1, 0), [exact(0, 0), exact(0, 0)]),
            (at(Word, 10, 0), rw(1, 0), [exact(0, 0), exact(0, 0)]),
        ];
        for (access, made, want) in cases {
            let mut tally = Tally::new(&list);
            located(Some(&layout), access, made, &[&home], &mut tally);
            assert_eq!(tally.counts, want, "{access:?}");
        }
        let mut tally = Tally::new(&list);
        located(None, at(Bit, 6, 0), rw(1, 0), &[&home], &mut tally);
        assert_eq!(tally.counts, [bound(0, 0), bound(0, 0)]);
        // the instance whole, or a STRUCT holding it, may be any member
        let mut tally = Tally::new(&list);
        home.add("STAT1", rw(1, 0), false, &mut tally);
        assert_eq!(tally.counts, [bound(0, 0), bound(0, 0)]);
    }

    /// `DB15.drive.run` by name, `DB15.DX[6, 0]` by address: the same
    /// variable. The DB's name each absolute access reads is not the DB
    /// passed whole; a computed address may be any variable.
    #[test]
    fn a_lifted_user_reaches_a_home_by_name_and_by_address() {
        let (list, built, home) = fb7();
        let homes = [home];
        let built = Rc::new(built);
        let layouts = |db| (db == 15).then(|| Rc::clone(&built));
        let dbs = DbNames::of(&Names::default());
        let db = |n: &str| Expr::Var(n.into());
        let (db15, db16) = (db("DB15"), db("DB16"));
        let bit = [Expr::Int(6), Expr::Int(0)];
        let word = [Expr::Int(8)];
        let absolute = |db, width, subscripts, access| Absolute {
            db,
            width,
            subscripts,
            access,
        };
        let found = [
            absolute(&db15, Width::Bit, &bit[..], rw(1, 0)),
            absolute(&db15, Width::Word, &word[..], rw(0, 1)),
            absolute(&db16, Width::Word, &word[..], rw(0, 1)),
        ];
        let named = accesses(&[
            ("DB15", rw(2, 0)),
            ("DB16", rw(1, 0)),
            ("DB15.drive.run", rw(1, 0)),
            ("DB15.STAT1.STAT1", rw(0, 1)),
        ]);
        let mut tally = Tally::new(&list);
        lifted_user(named, &found, &homes, &dbs, &layouts, &mut tally);
        assert_eq!(tally.counts, [exact(2, 0), exact(0, 2)]);
        // `DB15` passed on once more, and an address computed
        let whole = accesses(&[("DB15", rw(1, 0))]);
        let mut tally = Tally::new(&list);
        lifted_user(whole, &[], &homes, &dbs, &layouts, &mut tally);
        assert_eq!(tally.counts, [bound(0, 0), bound(0, 0)]);
        let computed = [db("i")];
        let found = [absolute(&db15, Width::Word, &computed[..], rw(1, 0))];
        let mut tally = Tally::new(&list);
        let read = accesses(&[("DB15", rw(1, 0)), ("i", rw(1, 0))]);
        lifted_user(read, &found, &homes, &dbs, &layouts, &mut tally);
        assert_eq!(tally.counts, [bound(0, 0), bound(0, 0)]);
    }

    /// A computed address in DB 15 may touch any variable of a home in DB
    /// 15 and none in another DB; in an unknown DB it may touch any home's.
    #[test]
    fn a_computed_address_reaches_every_variable_of_its_db() {
        let (list, _, home) = fb7();
        let other = Home {
            db: 16,
            ..home.clone()
        };
        let cases = [
            (Reach::Db(15), vec![home.clone()], true),
            (Reach::Db(16), vec![home.clone()], false),
            (Reach::Db(15), vec![other.clone(), home.clone()], true),
            (Reach::Unknown, vec![other], true),
        ];
        for (reach, homes, touched) in cases {
            let mut tally = Tally::new(&list);
            reached(reach, &homes, &mut tally);
            assert_eq!(tally.counts.iter().all(|c| *c == bound(0, 0)), touched);
            assert_eq!(tally.counts.iter().any(|c| c.at_least), touched);
        }
    }
}
