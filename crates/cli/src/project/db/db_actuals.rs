//! Member names of a global DB a call passes whole to a STRUCT formal.
//!
//! S7-SCL compiles a call passing a STRUCT actual to a STRUCT formal only
//! when the members are called alike (STEP 7: "Invalid data type" at the
//! actual). A block's own STRUCTs take the formal's names in
//! [`super::code::struct_actuals`]; a member of a global DB is shared by every
//! block that reads it, so its names are the layer's: the names the callee
//! gives are put into the layer (derived, below the user's own) and the
//! DB's source, its values and every lifted access follow. Evidence: the
//! synthetic mega project's upload, where FB 310 passed `DB50.STAT15`
//! (`STAT16`, `STAT17`...) to FB 60's `IO4` (`IO5`, `IO6`...) and STEP 7
//! refused the call. An input of a multi-instance or of an instance DB
//! assigned before its call is the same: `STAT1.IN0 := DB11.STAT0` with
//! FB 50's `IN0` (`IN1`, `IN2`...) and DB 11's `STAT0` (`STAT1`, `STAT2`...)
//! is "Invalid data type" too (holdout B, FB 57).

use super::super::core::naming::{RootName, rename_root};
use super::code::program::Program;
use super::db_source::DbVariable;
use sclbench_lift::{Arg, Block, Expr, Flow};
use sclbench_mc7::{BlockKind, StructMember};
use std::collections::BTreeMap;

/// Member `var` (positional path without indices) of DB `db` is to be
/// called `name`, as member `formal` of the callee is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct DbMemberName {
    pub db: String,
    pub var: String,
    pub name: String,
    pub formal: String,
    /// The block whose call passes the member.
    pub caller: String,
}

/// A name some call asks for that the first one's or the layer's own
/// keeps from being given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct DbConflict {
    pub wanted: DbMemberName,
    /// The name the member keeps, with the formal that gave it.
    pub kept: DbMemberName,
}

/// The names the global DBs' members take from the formals they are
/// passed to whole, in the order the calls are met (`lifted` by block
/// name): the first call to name a member wins.
pub(in crate::project) fn db_member_names(
    lifted: &BTreeMap<String, Block>,
    program: &Program<'_>,
) -> (Vec<DbMemberName>, Vec<DbConflict>) {
    let mut found: Vec<DbMemberName> = Vec::new();
    let mut conflicts = Vec::new();
    for (caller, block) in lifted {
        for invoke in block.invokes() {
            let Some(callee) =
                super::code::struct_actuals::callee_interface(program, block, &invoke.block)
            else {
                continue;
            };
            let formals = callee.struct_members();
            for arg in &invoke.args {
                for mut wanted in names_for(program, &formals, arg, &invoke.block) {
                    wanted.caller.clone_from(caller);
                    settle(wanted, &mut found, &mut conflicts);
                }
            }
        }
        for (target, value) in block.assignments() {
            let Some(InstanceInput {
                interface: callee,
                arg,
                instance,
            }) = instance_input(program, block, target, value)
            else {
                continue;
            };
            let formals = callee.struct_members();
            for mut wanted in names_for(program, &formals, &arg, &instance) {
                wanted.caller.clone_from(caller);
                settle(wanted, &mut found, &mut conflicts);
            }
        }
    }
    (found, conflicts)
}

/// `STAT1.IN0 := value`: the interface of the FB whose instance `STAT1` (a
/// multi-instance, or an instance DB) is, and `value` as the actual of its
/// formal `IN0`, and `STAT1`; none for any other assignment.
struct InstanceInput {
    interface: sclbench_mc7::Interface,
    arg: Arg,
    instance: String,
}

fn instance_input(
    program: &Program<'_>,
    block: &Block,
    target: &Expr,
    value: &Expr,
) -> Option<InstanceInput> {
    let Expr::Var(path) = target else {
        return None;
    };
    let (instance, formal) = path.split_once('.')?;
    if formal.contains(['.', '[']) {
        return None;
    }
    let fb = match super::code::struct_actuals::callee_block(program, block, instance)? {
        (BlockKind::Fb, fb) => fb,
        (BlockKind::Db | BlockKind::Di, db) => sclbench_lift::Program::instance_fb(program, db)?,
        _ => return None,
    };
    let interface = sclbench_lift::Program::interface(program, BlockKind::Fb, fb)?;
    let arg = Arg {
        formal: formal.to_owned(),
        actual: value.clone(),
        flow: Flow::In,
    };
    Some(InstanceInput {
        interface,
        arg,
        instance: instance.to_owned(),
    })
}

fn settle(wanted: DbMemberName, found: &mut Vec<DbMemberName>, conflicts: &mut Vec<DbConflict>) {
    let same = |f: &&DbMemberName| f.db == wanted.db && f.var == wanted.var;
    match found.iter().find(same) {
        None => found.push(wanted),
        Some(first) if first.name == wanted.name => {}
        Some(first) => {
            let kept = first.clone();
            conflicts.push(DbConflict { wanted, kept });
        }
    }
}

/// What one actual asks: nothing unless it is a member of a global DB
/// whose members lie as the formal's.
fn names_for(
    program: &Program<'_>,
    formals: &[StructMember],
    arg: &Arg,
    callee: &str,
) -> Vec<DbMemberName> {
    let Some(path) = super::code::struct_actuals::actual_path(&arg.actual) else {
        return Vec::new();
    };
    let Some((db, rest)) = split_db(program, &path) else {
        return Vec::new();
    };
    // a DB without any name yet has no roots
    let Some(global) = program.global_db(db) else {
        return Vec::new();
    };
    asked(
        db,
        &global.variables,
        &global.roots,
        &rest,
        formals,
        arg,
        callee,
    )
}

/// The four spellings of a member's path the layer and the DB's own
/// names give: positional, declared, and each under the layer's names.
fn shown_forms(v: &DbVariable, roots: &[RootName]) -> [String; 4] {
    let renamed = |path: &str, declared: bool| {
        let mut path = path.to_owned();
        rename_root(&mut path, roots, declared);
        path
    };
    [
        v.positional.clone(),
        v.declared.clone(),
        renamed(&v.positional, false),
        renamed(&v.declared, true),
    ]
}

/// A member of a global DB an actual names: the DB's number and the
/// member's positional path without indices.
pub(in crate::project) struct DbMemberRef {
    pub db: u16,
    pub positional: String,
}

/// The member of a global DB `path` names (`DB50.STAT15`, by symbol too),
/// whichever of its names the path is written in.
pub(in crate::project) fn db_member(program: &Program<'_>, path: &str) -> Option<DbMemberRef> {
    let (db, rest) = split_db(program, path)?;
    let global = program.global_db(db)?;
    let found =
        (global.variables.iter()).find(|v| shown_forms(v, &global.roots).contains(&rest))?;
    Some(DbMemberRef {
        db,
        positional: found.positional.clone(),
    })
}

/// `DB50.STAT15.x` as the DB's number and `STAT15.x`; the DB by number or
/// by its symbol.
fn split_db(program: &Program<'_>, path: &str) -> Option<(u16, String)> {
    let (root, rest) = match path.strip_prefix('"') {
        Some(quoted) => {
            let (symbol, rest) = quoted.split_once('"')?;
            (symbol.to_owned(), rest.strip_prefix('.')?)
        }
        None => {
            let (root, rest) = path.split_once('.')?;
            (root.to_owned(), rest)
        }
    };
    let by_number = root
        .strip_prefix("DB")
        .and_then(|n| n.trim().parse::<u16>().ok());
    let number = by_number.or_else(|| program.db_named(&root))?;
    Some((number, rest.to_owned()))
}

/// The names of the DB's members below the one `rest` names that the
/// formal's differ from, when the two lie alike.
fn asked(
    db: u16,
    variables: &[DbVariable],
    roots: &[RootName],
    rest: &str,
    formals: &[StructMember],
    arg: &Arg,
    callee: &str,
) -> Vec<DbMemberName> {
    let shown = |v: &DbVariable| shown_forms(v, roots);
    let Some(actual) = variables
        .iter()
        .find(|v| shown(v).iter().any(|s| s == rest))
    else {
        return Vec::new();
    };
    let prefix = format!("{}.", actual.positional);
    let below: Vec<(&DbVariable, Vec<&str>)> = variables
        .iter()
        .filter_map(|v| Some((v, v.positional.strip_prefix(&prefix)?.split('.').collect())))
        .collect();
    let formal = formal_nodes(formals, &arg.formal);
    let Some(nodes) = db_nodes(&below) else {
        return Vec::new();
    };
    if nodes.len() != formal.len() || !nodes.iter().zip(&formal).all(|(a, f)| a.0 == f.0) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for ((_, variable), (_, name)) in nodes.iter().zip(&formal) {
        let current = shown(variable)[2]
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_owned();
        if &current == name {
            continue;
        }
        out.push(DbMemberName {
            db: format!("DB{db}"),
            var: variable.positional.clone(),
            name: name.clone(),
            formal: format!("{} of {callee}", arg.formal),
            caller: String::new(),
        });
    }
    out
}

/// The nodes below a formal, by position, with the name each has: every
/// prefix of a member's position names one segment of its path.
fn formal_nodes(formals: &[StructMember], root: &str) -> Vec<(Vec<usize>, String)> {
    let mut nodes: BTreeMap<Vec<usize>, String> = BTreeMap::new();
    for member in formals.iter().filter(|m| m.root == root) {
        let plain = super::super::core::naming::plain_path(&member.path);
        let segments: Vec<&str> = plain.split('.').skip(1).collect();
        if segments.len() != member.position.len() {
            continue;
        }
        for depth in 1..=segments.len() {
            nodes
                .entry(member.position[..depth].to_vec())
                .or_insert_with(|| segments[depth - 1].to_owned());
        }
    }
    nodes.into_iter().collect()
}

/// The nodes below a DB member, by position, with the variable of each:
/// a member's position at each level is its place among the names its
/// parent holds, in storage order.
fn db_nodes<'v>(
    below: &[(&'v DbVariable, Vec<&str>)],
) -> Option<Vec<(Vec<usize>, &'v DbVariable)>> {
    let mut children: BTreeMap<Vec<&str>, Vec<&str>> = BTreeMap::new();
    for (_, segments) in below {
        for depth in 1..=segments.len() {
            let held = children.entry(segments[..depth - 1].to_vec()).or_default();
            if !held.contains(&segments[depth - 1]) {
                held.push(segments[depth - 1]);
            }
        }
    }
    let mut nodes = Vec::new();
    for (variable, segments) in below {
        let position = (1..=segments.len())
            .map(|depth| {
                children
                    .get(&segments[..depth - 1])?
                    .iter()
                    .position(|s| *s == segments[depth - 1])
            })
            .collect::<Option<Vec<_>>>()?;
        nodes.push((position, *variable));
    }
    nodes.sort_by(|a, b| a.0.cmp(&b.0));
    Some(nodes)
}

#[cfg(test)]
mod tests {
    use super::super::db_source::db_variables;
    use super::*;
    use sclbench_mc7::{DataType, MemberSpace};
    use sclbench_s7p::BlockType;
    use sclbench_s7p::{Block, Language, Subblock, SubblockKind};

    /// DB 891 of oracle run cat_esc2 (as in the symbols tests): s : STRUCT
    /// (m : STRUCT (p BOOL)), k INT; without declaration text its members
    /// are `STAT0`, `STAT0.STAT1`, `STAT0.STAT1.STAT2`, `STAT3`.
    fn global_db() -> (Block, Subblock) {
        let interface = vec![
            0x05, 0x7b, 0x03, 0x0d, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 1, 0x11, 4, 1, 1, 4, 5, 4,
        ];
        let code = vec![0; 4];
        let sub = Subblock {
            attributes: 0,

            password: 0,
            kind: SubblockKind::Other(0),
            instance_access: None,
            language: Language::Other(0),
            lengths: [code.len(), interface.len(), 0],
            local_data_length: 0,
            code,
            interface,
            extra: Vec::new(),
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        };
        let block = Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Db,
            number: 50,
            language: Language::Other(0),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![sub.clone()],
        };
        (block, sub)
    }

    fn formal(path: &str, position: &[usize]) -> StructMember {
        StructMember {
            root: path.split('.').next().unwrap_or("").to_owned(),
            position: position.to_vec(),
            path: path.to_owned(),
            named: false,
            space: MemberSpace::Instance,
            byte: 0,
            bit: None,
            ty: DataType::Int,
        }
    }

    fn call(formal: &str) -> Arg {
        Arg {
            formal: formal.to_owned(),
            actual: sclbench_lift::Expr::Var("DB50.STAT0".to_owned()),
            flow: sclbench_lift::Flow::InOut,
        }
    }

    /// `DB50.STAT0` passed to an IN_OUT STRUCT `IO1 : STRUCT (IO2 : STRUCT
    /// (IO3 BOOL))`: the DB's members take the formal's names, and the DB
    /// shows them under those, as its lifted accesses do.
    #[test]
    fn a_db_struct_passed_to_a_formal_takes_its_member_names() {
        let (block, sub) = global_db();
        let variables = db_variables(&block, &sub, &BTreeMap::new());
        let formals = [formal("IO1.IO2", &[0]), formal("IO1.IO2.IO3", &[0, 0])];
        let asks = asked(50, &variables, &[], "STAT0", &formals, &call("IO1"), "FB60");
        let want = [
            ("STAT0.STAT1", "IO2", "IO1 of FB60"),
            ("STAT0.STAT1.STAT2", "IO3", "IO1 of FB60"),
        ];
        let got: Vec<_> = asks
            .iter()
            .map(|a| (a.var.as_str(), a.name.as_str(), a.formal.as_str()))
            .collect();
        assert_eq!(got, want);
        // the layer gives the names; the DB shows the members by them
        let roots: Vec<RootName> = asks
            .iter()
            .map(|a| RootName {
                positional: a.var.clone(),
                declared: a.var.clone(),
                name: a.name.clone(),
            })
            .collect();
        let mut shown = "STAT0.STAT1.STAT2".to_owned();
        rename_root(&mut shown, &roots, false);
        assert_eq!(shown, "STAT0.IO2.IO3");
        // named alike, nothing is asked
        let again = asked(
            50,
            &variables,
            &roots,
            "STAT0",
            &formals,
            &call("IO1"),
            "FB60",
        );
        assert!(again.is_empty());
    }

    #[test]
    fn members_lying_otherwise_are_not_named() {
        let (block, sub) = global_db();
        let variables = db_variables(&block, &sub, &BTreeMap::new());
        let formals = [formal("IO1.IO2", &[0]), formal("IO1.IO4", &[1])];
        let asks = asked(50, &variables, &[], "STAT0", &formals, &call("IO1"), "FB60");
        assert!(asks.is_empty());
    }

    /// One member for two formals that call it differently: the first
    /// call's names stay and the other is a conflict.
    #[test]
    fn the_first_call_names_a_member_and_the_next_one_conflicts() {
        let ask = |name: &str, formal: &str| DbMemberName {
            db: "DB50".into(),
            var: "STAT0.STAT1".into(),
            name: name.into(),
            formal: formal.into(),
            caller: String::new(),
        };
        let (mut found, mut conflicts) = (Vec::new(), Vec::new());
        for wanted in [
            ask("IO2", "A of FB1"),
            ask("IO2", "B of FB2"),
            ask("IO9", "C of FB3"),
        ] {
            settle(wanted, &mut found, &mut conflicts);
        }
        assert_eq!(found, [ask("IO2", "A of FB1")]);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].kept, ask("IO2", "A of FB1"));
        assert_eq!(conflicts[0].wanted, ask("IO9", "C of FB3"));
    }

    /// Oracle run lfa1206b: DB 60112 `s : STRUCT (a, b INT; r1..r11 REAL);
    /// k REAL`; FB 60110 `VAR_INPUT x : STRUCT` alike, `g REAL`; FB 60111
    /// holds it twice and assigns `inst.x := DB60112.s` before each call,
    /// copied by SFC 20 as 52 bytes. Without declaration texts (an upload)
    /// the DB's members are `STAT0.STAT1...`, the input's `IN0.IN1...`: the
    /// assignment compiles only with the same names (holdout B, FB 57);
    /// both instances ask the same, no conflict.
    #[test]
    fn a_db_struct_assigned_to_an_instance_input_takes_its_member_names() {
        use crate::project::{core::naming::Names, lift::lift_ast};
        let bytes = |hex: &str| -> Vec<u8> {
            hex.split_whitespace()
                .map(|byte| u8::from_str_radix(byte, 16).expect("hex"))
                .collect()
        };
        let block = |kind, number, sub, interface: &str, code: &str| {
            let (interface, code) = (bytes(interface), bytes(code));
            Block {
                problems: Vec::new(),
                id: String::new(),
                kind,
                number,
                language: Language::Scl,
                family: Vec::new(),
                name: Vec::new(),
                author: Vec::new(),
                version: Vec::new(),
                subblocks: vec![Subblock {
                    attributes: 0,

                    password: 0,
                    kind: SubblockKind::from_code(sub),
                    instance_access: None,
                    language: Language::Scl,
                    lengths: [code.len(), interface.len(), 0],
                    local_data_length: 0,
                    code,
                    interface,
                    extra: Vec::new(),
                    timestamp1: Vec::new(),
                    timestamp2: Vec::new(),
                    author: Vec::new(),
                    family: Vec::new(),
                    name: Vec::new(),
                    version: Vec::new(),
                }],
            }
        };
        let blocks = [
            block(
                BlockType::Db,
                60112,
                10,
                "05 d0 ea 22 00 00 00 11 04 02 11 04 0d 05 04 05 04 08 04 08 04 08 04 08 \
                 04 08 04 08 04 08 04 08 04 08 04 08 04 08 04 08 04 00",
                &["00"; 52].join(" "),
            ),
            block(
                BlockType::Fb,
                60110,
                14,
                "01 00 00 21 00 00 00 11 01 0d 05 01 05 01 08 01 08 01 08 01 08 01 08 01 \
                 08 01 08 01 08 01 08 01 08 01 08 01 08 01 08 02",
                "68 1d 68 2c 41 61 00 00 be 5b 00 20 be 5b 01 60 60 0f be 5b 01 80 60 0f \
                 be 5a 00 00 68 1e 68 06 60 0f be 5f 01 a0 68 2c 65 00",
            ),
            block(
                BlockType::Fb,
                60111,
                14,
                "01 00 00 50 00 00 00 08 01 15 ce ea 11 04 03 11 01 0d 05 01 05 01 08 01 \
                 08 01 08 01 08 01 08 01 08 01 08 01 08 01 08 01 08 01 08 01 08 01 08 02 \
                 15 ce ea 11 04 03 11 01 0d 05 01 05 01 08 01 08 01 08 01 08 01 08 01 08 \
                 01 08 01 08 01 08 01 08 01 08 01 08 01 08 02 00",
                "68 1d 68 2c 41 61 00 00 38 07 10 02 00 30 7e 67 00 02 30 07 ea d0 7e 66 \
                 00 06 38 07 84 00 00 00 7e 67 00 08 38 07 10 02 00 30 7e 67 00 0c fb 4d \
                 7e 66 00 10 fe 0d 60 05 00 00 00 20 7e 67 00 12 fe 6f 00 16 fb 74 00 14 \
                 70 0b 00 08 87 00 00 10 87 00 00 d0 87 00 00 60 fe 6b 00 16 be 5b 00 00 \
                 be 5f 01 a0 fe 0a 00 20 fb 72 ea ce fe 0a ff e0 38 07 10 02 00 30 7e 67 \
                 00 02 30 07 ea d0 7e 66 00 06 38 07 84 00 00 00 7e 67 00 08 38 07 10 02 \
                 00 30 7e 67 00 0c fb 4d 7e 66 00 10 fe 0d 60 05 00 00 01 e0 7e 67 00 12 \
                 fe 6f 00 16 fb 74 00 14 70 0b 00 08 87 00 00 10 87 00 00 d0 87 00 00 60 \
                 fe 6b 00 16 be 5b 01 c0 be 5f 03 60 fe 0a 01 e0 fb 72 ea ce fe 0a fe 20 \
                 be 5b 03 80 fb 78 ea d0 7e 47 00 30 00 61 00 00 68 2c 65 00",
            ),
        ];
        let (udts, texts, names) = (BTreeMap::new(), BTreeMap::new(), Names::default());
        let program = super::super::code::program::Program::new(&blocks, &udts, &texts, &names);
        let block = match lift_ast(&blocks[2], &program) {
            Ok(block) => block,
            Err(e) => panic!("FB60111 lifts: {}", e.explain()),
        };
        let lifted = BTreeMap::from([("FB60111".to_owned(), block)]);
        let (found, conflicts) = db_member_names(&lifted, &program);
        let got: Vec<_> = found
            .iter()
            .filter(|f| f.db == "DB60112" && f.caller == "FB60111")
            .map(|f| (f.var.clone(), f.name.clone()))
            .collect();
        let texts: Vec<String> = lifted.values().map(ToString::to_string).collect();
        assert_eq!(
            got,
            (1..=13)
                .map(|n| (format!("STAT0.STAT{n}"), format!("IN{n}")))
                .collect::<Vec<_>>(),
            "{texts:#?}"
        );
        assert!(conflicts.is_empty());
    }
}
