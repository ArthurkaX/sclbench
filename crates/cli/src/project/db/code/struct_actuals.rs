//! Member names a block without declaration texts takes from its callees.
//!
//! A STRUCT passed whole to a STRUCT formal compiles only when its members
//! are called as the formal's are: two FBs of a real project lifted
//! `FC1(mask := TEMP3)` with the TEMP's member positional, `TEMP4 :
//! ARRAY[1..32] OF BOOL`, and S7-SCL refused the call (Invalid data
//! type); with the member called as the FC's formal has it, both
//! recompiled equal. The positional names are the only ones such a block
//! has, so the formal's are no guess.

use super::program::Program;
use sclbench_lift::{DeclType, Expr, PaddedView, VarDecl};
use sclbench_mc7::{BlockKind, Interface, StructMember};
use std::collections::BTreeMap;

/// Member `position` below declaration `root` is to be called `name`,
/// as member `formal` of the callee is (`OUT1.OUT4 of FC7`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberName {
    pub root: String,
    pub position: Vec<usize>,
    pub name: String,
    pub formal: String,
}

/// The names the members of the STRUCTs `lifted` passes whole take from
/// the formals they are passed to, where they differ. The block compiled
/// with the call, so its members were called as the formal's are; a
/// STRUCT is renamed only when the formal's members have the same
/// positions.
pub(in crate::project) fn formal_member_names(
    lifted: &sclbench_lift::Block,
    interface: &Interface,
    program: &Program<'_>,
) -> Vec<MemberName> {
    let own = interface.struct_members();
    let mut found: Vec<MemberName> = Vec::new();
    for invoke in lifted.invokes() {
        let Some(callee) = callee_interface(program, lifted, &invoke.block) else {
            continue;
        };
        let formals = callee.struct_members();
        for arg in &invoke.args {
            let Some(actual) = actual_members(&own, &arg.actual) else {
                continue;
            };
            let formal = members_of(&formals, &arg.formal);
            if !actual.renamable(&formal) {
                continue;
            }
            let root = &actual.root;
            for (member, by) in actual.members.iter().zip(&formal) {
                let name = leaf(&by.path);
                if leaf(&member.path) == name {
                    continue;
                }
                let entry = MemberName {
                    root: root.clone(),
                    position: member.position.clone(),
                    name,
                    formal: format!(
                        "{} of {}",
                        super::super::super::core::naming::plain_path(&by.path),
                        invoke.block
                    ),
                };
                if !found
                    .iter()
                    .any(|f| f.root == entry.root && f.position == entry.position)
                {
                    found.push(entry);
                }
            }
        }
    }
    found
}

/// A TEMP STRUCT passed whole to formals whose members lie alike but are
/// called differently: its members take one formal's names
/// ([`formal_member_names`]), and a call to another passes a view of it
/// with that formal's names, `TEMP3_IN1 AT TEMP3 : STRUCT .. END_STRUCT`.
/// S7-SCL takes a STRUCT actual only with the formal's member names, and
/// a view is its variable's address: the code is the same (oracle
/// lift807: FB24703 and FC24708 pass a view, FB24705 and FC24709 the TEMP
/// itself, the same code with Scl_CreateDebugInfo and without).
pub(in crate::project) fn formal_views(
    lifted: &mut sclbench_lift::Block,
    interface: &Interface,
    program: &Program<'_>,
) {
    let own = interface.struct_members();
    let mut views: Vec<View> = Vec::new();
    // (callee, formal, TEMP) -> the view passed there
    let mut passed: BTreeMap<(String, String, String), String> = BTreeMap::new();
    for invoke in lifted.invokes() {
        let Some(callee) = callee_interface(program, lifted, &invoke.block) else {
            continue;
        };
        let formals = callee.struct_members();
        for arg in &invoke.args {
            let Expr::Var(root) = &arg.actual else {
                continue;
            };
            let Some(temp) = lifted.temps.iter().find(|d| &d.name == root) else {
                continue;
            };
            let Some(names) = names_apart(&own, &formals, arg) else {
                continue;
            };
            let found = views
                .iter()
                .find(|v| v.decl.at.as_deref() == Some(root.as_str()) && v.names == names);
            let view = match found {
                Some(view) => view.decl.name.clone(),
                None => {
                    let Some(ty) = renamed(&temp.ty, &names, &mut Vec::new()) else {
                        continue;
                    };
                    let name = unused_name(lifted, &views, &format!("{root}_{}", arg.formal));
                    views.push(View {
                        names,
                        decl: VarDecl {
                            name: name.clone(),
                            ty,
                            init: None,
                            at: Some(root.clone()),
                            comment: None,
                        },
                    });
                    name
                }
            };
            let key = (invoke.block.clone(), arg.formal.clone(), root.clone());
            passed.insert(key, view);
        }
    }
    pass_views(lifted, &passed, views);
}

/// The formal's member names by position when the actual's members lie
/// as the formal's and are called otherwise.
fn names_apart(
    own: &[StructMember],
    formals: &[StructMember],
    arg: &sclbench_lift::Arg,
) -> Option<BTreeMap<Vec<usize>, String>> {
    let actual = actual_members(own, &arg.actual)?;
    let formal = members_of(formals, &arg.formal);
    if !actual.renamable(&formal) || actual.depth != 0 {
        return None;
    }
    let names: BTreeMap<Vec<usize>, String> = formal
        .iter()
        .map(|f| (f.position.clone(), leaf(&f.path)))
        .collect();
    let apart = actual
        .members
        .iter()
        .any(|m| names.get(&m.position) != Some(&leaf(&m.path)));
    apart.then_some(names)
}

/// The calls pass the views `passed` names, declared after their TEMPs.
fn pass_views(
    lifted: &mut sclbench_lift::Block,
    passed: &BTreeMap<(String, String, String), String>,
    views: Vec<View>,
) {
    if views.is_empty() {
        return;
    }
    lifted.each_invoke_mut(&mut |invoke| {
        for arg in &mut invoke.args {
            let Expr::Var(root) = &arg.actual else {
                continue;
            };
            let key = (invoke.block.clone(), arg.formal.clone(), root.clone());
            if let Some(view) = passed.get(&key) {
                arg.actual = Expr::Var(view.clone());
            }
        }
    });
    for view in views {
        let base = view.decl.at.clone();
        // after its TEMP and the views of it before it
        let at = lifted
            .temps
            .iter()
            .rposition(|d| Some(&d.name) == base.as_ref() || d.at == base)
            .map_or(lifted.temps.len(), |at| at + 1);
        lifted.temps.insert(at, view.decl);
    }
}

/// A view of a TEMP for a formal, and the member names it gives by position.
struct View {
    names: BTreeMap<Vec<usize>, String>,
    decl: VarDecl,
}

/// `ty` with every member named as `names` has its position; `None`
/// when a member has no name there.
fn renamed(
    ty: &DeclType,
    names: &BTreeMap<Vec<usize>, String>,
    at: &mut Vec<usize>,
) -> Option<DeclType> {
    let DeclType::Struct { array, members } = ty else {
        return Some(ty.clone());
    };
    let mut out = Vec::with_capacity(members.len());
    for (index, member) in members.iter().enumerate() {
        at.push(index);
        let decl = VarDecl {
            name: names.get(at.as_slice())?.clone(),
            ty: renamed(&member.ty, names, at)?,
            init: None,
            at: None,
            comment: None,
        };
        at.pop();
        out.push(decl);
    }
    Some(DeclType::Struct {
        array: array.clone(),
        members: out,
    })
}

/// `name`, or with a number after it when a declaration or a view has it.
fn unused_name(lifted: &sclbench_lift::Block, views: &[View], name: &str) -> String {
    let taken = |candidate: &str| {
        [
            &lifted.inputs,
            &lifted.outputs,
            &lifted.in_outs,
            &lifted.statics,
            &lifted.temps,
        ]
        .into_iter()
        .flatten()
        .any(|d| d.name.eq_ignore_ascii_case(candidate))
            || views
                .iter()
                .any(|v| v.decl.name.eq_ignore_ascii_case(candidate))
    };
    let mut candidate = name.to_owned();
    let mut number = 1;
    while taken(&candidate) {
        number += 1;
        candidate = format!("{name}_{number}");
    }
    candidate
}

/// What naming the member a lifted actual shows through a padded view
/// needs: the caller's STRUCT members and the callee's.
pub(in crate::project) struct Views {
    own: Vec<StructMember>,
    formals: Vec<StructMember>,
}

impl Views {
    pub fn new(caller: &Interface, callee: Option<&Interface>) -> Self {
        Views {
            own: caller.struct_members(),
            formals: callee.map(Interface::struct_members).unwrap_or_default(),
        }
    }

    /// The caller's member `actual` is when it is a padded view's value
    /// passed to STRUCT formal `formal`: `STAT3_overlay.value`, 40 bytes
    /// into STAT3, is the member there whose members lie as the formal's
    /// (`STAT3.STAT5`). The lifter writes the view where it does not name
    /// the member; the layout does.
    pub fn member(
        &self,
        actual: &Expr,
        formal: &str,
        lifted: &sclbench_lift::Block,
    ) -> Option<String> {
        let Expr::Var(path) = actual else {
            return None;
        };
        let view = path.strip_suffix(".value")?;
        let decls = [
            &lifted.inputs,
            &lifted.outputs,
            &lifted.in_outs,
            &lifted.statics,
            &lifted.temps,
        ];
        let padded =
            sclbench_lift::padded_view(decls.into_iter().flatten().find(|d| d.name == view)?)?;
        self.member_at(padded, formal)
    }

    /// The member of the caller at `padded` that lies as `formal`.
    fn member_at(&self, padded: PaddedView<'_>, formal: &str) -> Option<String> {
        let shape = members_of(&self.formals, formal);
        if shape.is_empty() {
            return None;
        }
        let base = members_of(&self.own, padded.base);
        let start = base.iter().map(|m| m.byte).min()?;
        let byte = start.checked_add(padded.offset)?;
        base.iter()
            .filter(|m| m.byte == byte && m.bit.unwrap_or(0) == 0)
            .find(|m| lies_as(&base, m, &shape))
            .map(|m| m.path.clone())
    }
}

/// Whether the members below `member` have the positions the formal's
/// members have below the formal.
fn lies_as(members: &[&StructMember], member: &StructMember, shape: &[&StructMember]) -> bool {
    let depth = member.position.len();
    let below = members
        .iter()
        .filter(|m| m.position.len() > depth && m.position.starts_with(&member.position))
        .map(|m| &m.position[depth..]);
    below.eq(shape.iter().map(|f| f.position.as_slice()))
}

/// The members below `root`, one per position, ordered by position. An
/// FC's STRUCT formal lists each member twice, as reached through the
/// formal's pointer and as an instance's (a real upload's FC with an
/// `OUT1 : STRUCT` of seven members gave fourteen, and the TEMP passed
/// to it was not renamed): one declared member, one name.
fn members_of<'m>(members: &'m [StructMember], root: &str) -> Vec<&'m StructMember> {
    let mut below: Vec<_> = members.iter().filter(|m| m.root == root).collect();
    below.sort_by(|a, b| a.position.cmp(&b.position));
    below.dedup_by(|a, b| a.position == b.position);
    below
}

/// The members below a STRUCT actual: a declaration, or a member of one
/// down an array element (`s.arr[i].inner`), which a call passes as
/// whole as a declaration (a real upload's FB passed a static's member
/// that way, its members positional, and S7-SCL refused the call).
struct Actual<'m> {
    root: String,
    /// The length of the actual's own position: 0 for a declaration.
    depth: usize,
    members: Vec<&'m StructMember>,
}

impl Actual<'_> {
    fn renamable(&self, formal: &[&StructMember]) -> bool {
        !self.members.is_empty()
            && self.members.len() == formal.len()
            && self
                .members
                .iter()
                .zip(formal)
                .all(|(a, f)| a.position[self.depth..] == f.position[..])
    }
}

/// The path an actual names, array subscripts left out: `s.a[1].b` is
/// `s.a.b`; none for an expression that is not a variable.
pub(in crate::project) fn actual_path(actual: &Expr) -> Option<String> {
    match actual {
        Expr::Var(path) => Some(unindexed(path)),
        Expr::Index { array, groups } => Some(unindexed(
            &groups
                .iter()
                .fold(array.clone(), |path, group| path + &group.member),
        )),
        _ => None,
    }
}

fn actual_members<'m>(own: &'m [StructMember], actual: &Expr) -> Option<Actual<'m>> {
    let path = actual_path(actual)?;
    let root = path.split('.').next()?.to_owned();
    let all = members_of(own, &root);
    if path == root {
        return Some(Actual {
            root,
            depth: 0,
            members: all,
        });
    }
    let at = all
        .iter()
        .find(|m| unindexed(&m.path) == path)?
        .position
        .clone();
    let members = all
        .into_iter()
        .filter(|m| m.position.len() > at.len() && m.position.starts_with(&at))
        .collect();
    Some(Actual {
        root,
        depth: at.len(),
        members,
    })
}

/// A member path without its array subscripts: `s.a[1].b` is `s.a.b`.
fn unindexed(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut depth = 0usize;
    for c in path.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The last segment of a member path, its array index dropped:
/// `mask.device` is `device`, `s.a[1]` is `a`.
fn leaf(path: &str) -> String {
    let last = path.rsplit('.').next().unwrap_or(path);
    last.split('[').next().unwrap_or(last).to_owned()
}

/// The interface of the block an invoke calls: `FC101`, the FB of
/// `FB5.DB6`, a static instance by its declared type, or a block by the
/// name the layer gives it.
pub(in crate::project) fn callee_interface(
    program: &Program<'_>,
    lifted: &sclbench_lift::Block,
    called: &str,
) -> Option<Interface> {
    let (kind, number) = callee_block(program, lifted, called)?;
    sclbench_lift::Program::interface(program, kind, number)
}

/// The kind and number of the block an invoke calls ([`callee_interface`]).
pub(in crate::project) fn callee_block(
    program: &Program<'_>,
    lifted: &sclbench_lift::Block,
    called: &str,
) -> Option<(BlockKind, u16)> {
    let head = called.split('.').next().unwrap_or(called);
    block_named(program, head).or_else(|| {
        let instance = lifted.statics.iter().find(|d| d.name == called)?;
        let DeclType::Named(ty) = &instance.ty else {
            return None;
        };
        block_named(program, ty)
    })
}

/// `FC5`, `SFC6`: a block named by its kind and number.
fn numbered(name: &str) -> Option<(BlockKind, u16)> {
    [
        ("SFC", BlockKind::Sfc),
        ("SFB", BlockKind::Sfb),
        ("FC", BlockKind::Fc),
        ("FB", BlockKind::Fb),
    ]
    .into_iter()
    .find_map(|(prefix, kind)| Some((kind, name.strip_prefix(prefix)?.parse().ok()?)))
}

fn block_named(program: &Program<'_>, name: &str) -> Option<(BlockKind, u16)> {
    let name = name.trim_matches('"');
    numbered(name).or_else(|| program.code_block_named(name))
}

#[cfg(test)]
mod tests {
    use super::{Views, actual_members, leaf, members_of, numbered};
    use sclbench_lift::{Expr, PaddedView, Subscripts};
    use sclbench_mc7::{BlockKind, DataType, MemberSpace, StructMember};

    fn placed(root: &str, path: &str, position: &[usize], byte: u16) -> StructMember {
        StructMember {
            root: root.to_owned(),
            position: position.to_vec(),
            path: path.to_owned(),
            named: true,
            space: MemberSpace::Instance,
            byte,
            bit: None,
            ty: DataType::Int,
        }
    }

    /// Mega upload FC159: `SFC6(TOP_SI := TEMP6, ..)` names a system block by
    /// its number, as `FC5` names an FC; the interface behind it is the
    /// program's stub named from the library text.
    #[test]
    fn a_block_name_gives_its_kind_and_number() {
        let kind = |name: &str| numbered(name);
        assert_eq!(kind("SFC6"), Some((BlockKind::Sfc, 6)));
        assert_eq!(kind("SFB4"), Some((BlockKind::Sfb, 4)));
        assert_eq!(kind("FC6"), Some((BlockKind::Fc, 6)));
        assert_eq!(kind("FB12"), Some((BlockKind::Fb, 12)));
        assert_eq!(kind("SFCX"), None);
        assert_eq!(kind("Motor"), None);
    }

    #[test]
    fn a_padded_view_names_the_member_it_shows() {
        // STAT0 at byte 20: a, then two STRUCTs of two INTs at 22 and 26;
        // the formal IO1 a STRUCT of two INTs
        let own = vec![
            placed("STAT0", "STAT0.a", &[0], 20),
            placed("STAT0", "STAT0.s1", &[1], 22),
            placed("STAT0", "STAT0.s1.x", &[1, 0], 22),
            placed("STAT0", "STAT0.s1.y", &[1, 1], 24),
            placed("STAT0", "STAT0.s2", &[2], 26),
            placed("STAT0", "STAT0.s2.x", &[2, 0], 26),
            placed("STAT0", "STAT0.s2.y", &[2, 1], 28),
        ];
        let formals = vec![
            placed("IO1", "IO1.p", &[0], 0),
            placed("IO1", "IO1.q", &[1], 2),
        ];
        let views = Views { own, formals };
        let view = |offset| PaddedView {
            base: "STAT0",
            offset,
        };
        // (offset, member): a's INT is no STRUCT; 4 is inside s1
        let cases = [
            (2, Some("STAT0.s1")),
            (6, Some("STAT0.s2")),
            (0, None),
            (4, None),
        ];
        for (offset, want) in cases {
            assert_eq!(
                views.member_at(view(offset), "IO1").as_deref(),
                want,
                "{offset}"
            );
        }
        assert_eq!(views.member_at(view(2), "IO2"), None);
    }

    #[test]
    fn a_member_listed_in_two_spaces_is_one() {
        let member = |path: &str, position: usize, space, byte| StructMember {
            root: "OUT1".to_owned(),
            position: vec![position],
            path: path.to_owned(),
            named: true,
            space,
            byte,
            bit: None,
            ty: DataType::Byte,
        };
        let members = [
            member("OUT1.OUT2", 0, MemberSpace::Pointee, 0),
            member("OUT1.OUT2", 0, MemberSpace::Instance, 2),
            member("OUT1.OUT3", 1, MemberSpace::Pointee, 1),
            member("OUT1.OUT3", 1, MemberSpace::Instance, 3),
        ];
        let paths: Vec<_> = members_of(&members, "OUT1")
            .iter()
            .map(|m| m.path.as_str())
            .collect();
        assert_eq!(paths, ["OUT1.OUT2", "OUT1.OUT3"]);
    }

    /// A member of an ARRAY OF STRUCT's element passed whole: its members
    /// are those below it in every element, by their position below it.
    #[test]
    fn an_element_member_is_an_actual_of_its_own() {
        // s : ARRAY[1..2] OF STRUCT a : INT; inner : STRUCT x, y : INT
        let member = |path: &str, position: &[usize]| placed("s", path, position, 0);
        let own = vec![
            member("s[1].a", &[0]),
            member("s[1].inner", &[1]),
            member("s[1].inner.x", &[1, 0]),
            member("s[1].inner.y", &[1, 1]),
            member("s[2].a", &[0]),
            member("s[2].inner", &[1]),
            member("s[2].inner.x", &[1, 0]),
            member("s[2].inner.y", &[1, 1]),
        ];
        let element = Expr::Index {
            array: "s".to_owned(),
            groups: vec![Subscripts {
                subscripts: vec![Expr::Var("i".to_owned())],
                member: ".inner".to_owned(),
            }],
        };
        let actual = actual_members(&own, &element).expect("a member of s");
        let paths: Vec<_> = actual.members.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(
            (actual.root.as_str(), actual.depth, paths),
            ("s", 1, vec!["s[1].inner.x", "s[1].inner.y"])
        );
        let formals = [
            placed("IO1", "IO1.p", &[0], 0),
            placed("IO1", "IO1.q", &[1], 2),
        ];
        assert!(actual.renamable(&members_of(&formals, "IO1")));
        // the whole declaration has the members of both levels
        let whole = actual_members(&own, &Expr::Var("s".to_owned())).expect("s");
        assert_eq!((whole.depth, whole.members.len()), (0, 4));
        assert!(!whole.renamable(&members_of(&formals, "IO1")));
    }

    /// FB24705 of oracle lift807 as an upload keeps it, no declaration
    /// text: `FC24704(x := s > 0, r := t); t.h := t.h + 1; FC24702(q := t,
    /// o := s)`, the TEMP passed to an FC's STRUCT output and to another's
    /// STRUCT input whose members lie alike. Positional, the formals'
    /// members are called `OUT2`.. and `IN1`..: the TEMP takes the first
    /// names, and the second call passes a view with the others.
    #[test]
    fn a_temp_passed_to_formals_named_apart_goes_through_a_view() {
        use crate::project::{core::naming::Names, lift::lift_ast};
        use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
        use std::collections::BTreeMap;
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
                BlockType::Fc,
                24704,
                12,
                "01 00 00 0b 00 00 00 01 01 11 02 03 02 02 02 02 05 02",
                "68 1d 68 2c 41 61 00 00 28 01 fb cb 00 04 fe 04 70 02 fb 02 00 00 7e 66 00 02 \
         70 02 fb 68 00 02 fb 03 00 10 fe 04 70 02 fb 05 00 00 28 02 fb 05 00 08 fb 80 \
         00 02 ff b8 00 08 30 03 00 03 fb 06 00 10 70 0b 00 15 30 03 00 04 fb cb 00 04 \
         fe 04 70 02 fb 02 00 00 7e 66 00 02 70 02 fb 68 00 02 fb 03 00 10 fe 04 70 02 \
         fb 06 00 10 68 1c 00 61 00 00 68 2c 65 00",
            ),
            block(
                BlockType::Fc,
                24702,
                12,
                "01 00 00 0b 00 00 00 11 01 03 02 01 02 01 05 01 05 03",
                "68 1d 68 2c 41 61 00 00 fb cb 00 02 fe 04 fb 02 00 00 7e 66 00 02 fb 68 00 02 \
         fb 03 00 10 fe 04 fb 02 00 10 fb c6 00 04 68 2c 65 00",
            ),
            block(
                BlockType::Fb,
                24705,
                14,
                "01 00 00 0b 00 00 00 05 04 11 05 03 02 05 02 05 05 05",
                "68 1d 68 2c 41 61 00 04 be 5a 00 00 30 03 00 00 21 20 41 62 00 04 30 07 00 00 \
         7e 66 00 06 38 07 87 00 00 00 7e 67 00 08 fe 6f 00 0c fb 70 60 80 70 0b 00 06 \
         87 00 00 22 87 00 00 30 fe 6b 00 0c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 \
         30 07 00 00 7e 66 00 06 38 07 87 00 00 00 7e 67 00 08 be 5a 00 00 7e 66 00 10 \
         fe 6f 00 0c fb 70 60 7e 70 0b 00 06 87 00 00 30 87 00 00 80 fe 6b 00 0c 7e 62 \
         00 10 be 5e 00 00 00 61 00 04 68 2c 65 00",
            ),
        ];
        let (udts, texts, names) = (BTreeMap::new(), BTreeMap::new(), Names::default());
        let program = super::super::program::Program::new(&blocks, &udts, &texts, &names);
        let Ok(lifted) = lift_ast(&blocks[2], &program) else {
            panic!("FB24705 lifts");
        };
        let text = lifted.to_string();
        for line in [
            "  TEMP1 : STRUCT\n    OUT2 : BYTE;",
            "  TEMP1_IN0 AT TEMP1 : STRUCT\n    IN1 : BYTE;\n    IN2 : BYTE;\n    IN3 : INT;\n  END_STRUCT;",
            "FC24704(IN0 := STAT0 > 0, OUT1 := TEMP1);",
            "FC24702(IN0 := TEMP1_IN0, IO4 := STAT0);",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
    }

    #[test]
    fn a_leaf_is_the_last_segment_without_its_index() {
        for (path, name) in [
            ("mask.device", "device"),
            ("s.a[1]", "a"),
            ("s.inner.b[1, 2]", "b"),
        ] {
            assert_eq!(leaf(path), name);
        }
    }
}
