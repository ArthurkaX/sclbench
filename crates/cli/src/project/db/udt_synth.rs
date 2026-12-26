//! UDTs restored from an upload for `sclbench build`. An upload holds no
//! UDTs: the compiler expanded each into a STRUCT, so one UDT shows as the
//! same layout in a DB member and in the formals the member is passed to.
//! S7-SCL compiles a STRUCT actual to a STRUCT formal only when the member
//! names agree, and an inline STRUCT formal of an FC loses the length of
//! its STRINGs (the mega upload: `STRING[12]` came back `STRING[254]`, the
//! member offsets after it shifted), while a UDT keeps both.
//!
//! Evidence, a hypothesis (docs/DESIGN.md, Inputs): the STRUCTs a call passes
//! whole (a DB member, a TEMP, STAT or formal of a lifted block, to a
//! STRUCT formal of a lifted callee) and that lie alike are one UDT,
//! transitively; unconnected equal layouts are not joined (nothing says they
//! were one type), except an FC's STRUCT formal holding a `STRING [n]` of
//! n < 254, which needs a UDT alone. A group with a formal of a block that
//! does not lift (a copy) keeps its inline STRUCT and its member names, so
//! the UDT takes the copy's names (mega upload: DB230.STAT0 passed to the
//! copied FB301 and the lifted FB300 and FB312, which failed with "Invalid
//! data type" while the names differed); copies that disagree on names, or
//! a layout that does not fit, leave the group as it is. Otherwise the UDT's
//! member names are those of the first callee formal; every other member of
//! the group takes them through the name layer.

use super::super::core::{naming::plain_path, subblocks::code_subblock};
use super::code::{
    program::Program,
    struct_actuals::{actual_path, callee_block, callee_interface},
};
use super::{
    db_actuals::db_member,
    db_source::stored_lines,
    udt_shape::{Node, parse_lines, udt_lines},
};
use sclbench_lift::{Block, DeclType, Expr, VarDecl};
use sclbench_mc7::{BlockKind, InitialValue, Interface, Section};
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};

/// A STRUCT that becomes a UDT: a block's declaration (`root`, then the
/// member `at` by positions below it) or a member of a global DB (`root`
/// empty, `at` from the DB's own STRUCT).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::project) struct Place {
    pub block: String,
    pub root: String,
    pub at: Vec<usize>,
    /// A DB declared as a UDT: the member lies in that UDT's own STRUCT, so
    /// it is the UDT's declaration that takes the synthesized type.
    pub udt: Option<u16>,
}

/// One synthesized UDT.
#[derive(Debug, Clone)]
pub(in crate::project) struct SynthUdt {
    pub number: u16,
    body: Node,
    /// The UDT's member names by position.
    names: BTreeMap<Vec<usize>, String>,
    /// The members' initial values as AWL text, by position.
    init: BTreeMap<Vec<usize>, String>,
    sites: Vec<(Place, String)>,
    evidence: String,
}

/// A name the layer is to give: `var` of `block` is called `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::project) struct Derive {
    pub block: String,
    pub var: String,
    pub name: String,
}

/// What a build restores.
#[derive(Debug, Clone, Default)]
pub struct Synthesis {
    pub(in crate::project) udts: Vec<SynthUdt>,
}

/// A STRUCT some call passes or receives, as the analysis knows it.
struct Site {
    place: Place,
    label: String,
    node: Node,
    /// The layer's keys of the members below, by position.
    keys: BTreeMap<Vec<usize>, String>,
    /// A formal of a lifted callee: the UDT's names are its own.
    formal: bool,
    /// An FC's formal holding a short STRING.
    short_string: bool,
    /// The members' initial values as the record keeps them, by position;
    /// `None` when the record's values are unread or the site is a DB's
    /// member (its values are the DB's own, not the type's).
    init: Option<BTreeMap<Vec<usize>, String>>,
}

struct Analysis<'a> {
    program: &'a Program<'a>,
    lifted: &'a BTreeMap<String, Block>,
    sites: Vec<Site>,
    index: BTreeMap<Place, usize>,
    parent: Vec<usize>,
    /// By set: a formal of a block that does not lift is in it, and the
    /// layout or names of that formal do not fit the set.
    blocked: Vec<bool>,
    /// By set: the member names of a copied callee's formal, by position.
    /// A copied block keeps its declaration, so the UDT takes these names
    /// and every lifted formal and DB member of the set follows.
    fixed: Vec<Option<BTreeMap<Vec<usize>, String>>>,
    evidence: Vec<Vec<String>>,
}

pub(in crate::project) struct SynthResult {
    pub(in crate::project) synthesis: Synthesis,
    pub(in crate::project) derive: Vec<Derive>,
    pub(in crate::project) report: Vec<String>,
}

/// The UDTs of `lifted`'s calls, the names the layer is to derive for
/// them, and the report; `reserved` are the numbers no UDT may take.
pub(in crate::project) fn synthesize(
    lifted: &BTreeMap<String, Block>,
    program: &Program<'_>,
    reserved: &BTreeSet<u32>,
) -> SynthResult {
    let mut analysis = Analysis {
        program,
        lifted,
        sites: Vec::new(),
        index: BTreeMap::new(),
        parent: Vec::new(),
        blocked: Vec::new(),
        fixed: Vec::new(),
        evidence: Vec::new(),
    };
    for (caller, block) in lifted {
        analysis.calls_of(caller, block);
        analysis.assignments_of(caller, block);
    }
    analysis.short_strings();
    analysis.merge_lone_short_strings();
    analysis.groups(reserved)
}

impl Analysis<'_> {
    fn find(&mut self, mut site: usize) -> usize {
        while self.parent[site] != site {
            self.parent[site] = self.parent[self.parent[site]];
            site = self.parent[site];
        }
        site
    }

    fn add(&mut self, site: Site) -> usize {
        if let Some(&known) = self.index.get(&site.place) {
            return known;
        }
        let id = self.sites.len();
        self.index.insert(site.place.clone(), id);
        self.sites.push(site);
        self.parent.push(id);
        self.blocked.push(false);
        self.fixed.push(None);
        self.evidence.push(Vec::new());
        id
    }

    fn join(&mut self, a: usize, b: usize, call: &str) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[b] = a;
            self.blocked[a] |= self.blocked[b];
            let other = self.fixed[b].take();
            self.fix(a, other);
            let moved = std::mem::take(&mut self.evidence[b]);
            self.evidence[a].extend(moved);
        }
        if !self.evidence[a].iter().any(|e| e == call) {
            self.evidence[a].push(call.to_owned());
        }
    }

    /// A copied formal's names for the set of `site`: two that disagree
    /// block the set, as no UDT has both.
    fn fix(&mut self, site: usize, names: Option<BTreeMap<Vec<usize>, String>>) {
        let Some(names) = names else { return };
        match &self.fixed[site] {
            Some(known) if *known != names => self.blocked[site] = true,
            Some(_) => {}
            None => self.fixed[site] = Some(names),
        }
    }

    fn calls_of(&mut self, caller: &str, block: &Block) {
        for invoke in block.invokes() {
            let Some((kind, number)) = callee_block(self.program, block, &invoke.block) else {
                continue;
            };
            let callee = format!("{}{number}", kind_prefix(kind));
            for arg in &invoke.args {
                let Some((actual, indexed)) = self.actual(caller, block, &arg.actual) else {
                    continue;
                };
                let call = format!("{caller} calls {} with {}", invoke.block, arg.formal);
                self.pass(
                    (actual, indexed),
                    &callee,
                    &invoke.block,
                    &arg.formal,
                    &call,
                    block,
                );
            }
        }
    }

    /// `A := B` with a STRUCT place on both sides: S7-SCL takes it only for
    /// one type with the same member names (mega upload FB105
    /// `DB63.mirror := DB8.stats[idx]`: "Invalid data type" while the two
    /// were inline STRUCTs), so the places are one UDT like a call's actual
    /// and formal.
    fn assignments_of(&mut self, caller: &str, block: &Block) {
        for (target, value) in block.assignments() {
            let Some((to, to_indexed)) = self.actual(caller, block, target) else {
                continue;
            };
            let Some((from, from_indexed)) = self.actual(caller, block, value) else {
                continue;
            };
            let (a, b) = (&self.sites[to].node, &self.sites[from].node);
            let lie = match (to_indexed, from_indexed) {
                (false, false) => a.shape() == b.shape(),
                (true, false) => b.array.is_none() && a.body_shape() == b.body_shape(),
                (false, true) => a.array.is_none() && a.body_shape() == b.body_shape(),
                (true, true) => a.body_shape() == b.body_shape(),
            };
            if lie {
                let elem = |indexed: bool| if indexed { "[]" } else { "" };
                let note = format!(
                    "{caller} assigns {}{} to {}{}",
                    self.sites[from].label,
                    elem(from_indexed),
                    self.sites[to].label,
                    elem(to_indexed)
                );
                self.join(to, from, &note);
            }
        }
    }

    fn pass(
        &mut self,
        (actual, indexed): (usize, bool),
        callee: &str,
        called: &str,
        formal: &str,
        call: &str,
        caller: &Block,
    ) {
        match self.lifted.get(callee) {
            Some(block) => {
                let label = format!("{formal} of {callee}");
                let Some(site) = self.local(callee, block, formal, &label, true) else {
                    return;
                };
                if alike(&self.sites[actual].node, indexed, &self.sites[site].node) {
                    self.join(actual, site, call);
                }
            }
            None => {
                // a copied callee keeps its inline STRUCT: what is passed
                // to it stays one
                let Some(interface) = callee_interface(self.program, caller, called) else {
                    return;
                };
                let names = copied_names(&interface, formal);
                if names.is_empty() {
                    return;
                }
                // the actual must be the formal's layout position for
                // position, else the set stays inline
                let fits = {
                    let node = &self.sites[actual].node;
                    let positions: Vec<Vec<usize>> =
                        node.below().into_iter().map(|(at, _)| at).collect();
                    positions.iter().eq(names.keys())
                };
                let root = self.find(actual);
                match fits {
                    true => self.fix(root, Some(names)),
                    false => self.blocked[root] = true,
                }
            }
        }
    }

    /// The STRUCT an actual names, and whether it is one element of an
    /// ARRAY OF STRUCT.
    fn actual(&mut self, caller: &str, block: &Block, actual: &Expr) -> Option<(usize, bool)> {
        let path = actual_path(actual)?;
        let indexed = match actual {
            Expr::Index { groups, .. } => groups.last().is_some_and(|g| g.member.is_empty()),
            Expr::Var(path) => path.ends_with(']'),
            _ => false,
        };
        let root = path.split('.').next().unwrap_or(&path);
        let site = match declared(block, root) {
            Some(_) => self.local(caller, block, &path, &path, false)?,
            None => self.db_site(&path)?,
        };
        Some((site, indexed))
    }

    /// A STRUCT declared in `block` (`path` from its root declaration).
    fn local(
        &mut self,
        key: &str,
        block: &Block,
        path: &str,
        label: &str,
        formal: bool,
    ) -> Option<usize> {
        let mut segments = path.split('.');
        let root = segments.next()?;
        let decl = declared(block, root)?;
        let mut node = Node::of_decl(decl);
        let mut at = Vec::new();
        for name in segments {
            let index = node.members().iter().position(|m| m.name == name)?;
            node = node.members()[index].clone();
            at.push(index);
        }
        if !node.is_struct() {
            return None;
        }
        let place = Place {
            block: key.to_owned(),
            root: root.to_owned(),
            at,
            udt: None,
        };
        if let Some(&known) = self.index.get(&place) {
            return Some(known);
        }
        let keys = self.block_keys(key, &place, &node)?;
        let short_string = formal && key.starts_with("FC") && node.holds_short_string();
        // A static keeps the UDT's own values in its record as a formal
        // does (mega upload FB301 `STAT239`: T#2S, 100.0, 0.5, TRUE under
        // the UDT's members; the rebuilt FB301 without them was 32 bytes
        // short in its SSBPART, and FB320 holding it too).
        let init = self.initials(key, &place);
        Some(self.add(Site {
            place,
            label: label.to_owned(),
            node,
            keys,
            formal,
            short_string,
            init,
        }))
    }

    /// The layer's keys of the members below a block's STRUCT: the
    /// positional paths of the record, by the position of each below the
    /// STRUCT; `None` unless one key stands for every member the
    /// declaration holds.
    fn block_keys(
        &self,
        key: &str,
        place: &Place,
        node: &Node,
    ) -> Option<BTreeMap<Vec<usize>, String>> {
        use sclbench_lift::Program as _;
        let (kind, number) = block_of_key(key)?;
        let shown = self.program.interface(kind, number)?;
        let index = shown
            .declarations()
            .iter()
            .position(|d| d.name == place.root)?;
        let code = code_subblock(self.program.find(block_type(kind)?, number)?)?;
        let positional = Interface::from_ssbpart(&code.interface);
        let root = positional.declarations().get(index)?.name.clone();
        let depth = place.at.len();
        let mut keys = BTreeMap::new();
        for member in positional.struct_members() {
            if member.root != root || !member.position.starts_with(&place.at) {
                continue;
            }
            let plain = plain_path(&member.path);
            let segments: Vec<&str> = plain.split('.').collect();
            if segments.len() != member.position.len() + 1 {
                continue;
            }
            for level in depth + 1..=member.position.len() {
                keys.entry(member.position[depth..level].to_vec())
                    .or_insert_with(|| segments[..=level].join("."));
            }
        }
        (keys.len() == node.below().len()).then_some(keys)
    }

    /// The initial values the record of `key` keeps under the STRUCT of
    /// `place`, as AWL text by position below it. The record keeps a UDT's
    /// own values in the formal (mega upload FC216 `inU : UDT60`: header
    /// bytes 4-5 `00 14`, the members' section `09` for `val : REAL :=
    /// 1.5`); a STRUCT of an ARRAY OF STRUCT holds the element's once.
    fn initials(&self, key: &str, place: &Place) -> Option<BTreeMap<Vec<usize>, String>> {
        use sclbench_lift::Program as _;
        let (kind, number) = block_of_key(key)?;
        let shown = self.program.interface(kind, number)?;
        let index = shown
            .declarations()
            .iter()
            .position(|d| d.name == place.root)?;
        // An IN_OUT is passed by a pointer and keeps no values (mega upload
        // FC216 `ioU : UDT60` has none where `inU : UDT60` has five); a
        // TEMP has none either.
        if matches!(
            shown.declarations()[index].section,
            Section::InOut | Section::Temp
        ) {
            return None;
        }
        let code = code_subblock(self.program.find(block_type(kind)?, number)?)?;
        let record = Interface::from_ssbpart(&code.interface);
        let mut value = record.initial_values()?.get(&index);
        let mut out = BTreeMap::new();
        let mut path = place.at.iter();
        loop {
            match value {
                None => return Some(out),
                Some(InitialValue::Element(element)) => value = Some(element),
                Some(InitialValue::Struct(members)) => match path.next() {
                    Some(step) => value = members.get(step),
                    None => {
                        collect_initials(members, &mut Vec::new(), &mut out)?;
                        return Some(out);
                    }
                },
                Some(_) => return None,
            }
        }
    }

    /// A member of a global DB of an upload, by its positional names in
    /// the DB's own STRUCT.
    fn db_site(&mut self, path: &str) -> Option<usize> {
        let member = db_member(self.program, path)?;
        let block = self.program.find(BlockType::Db, member.db)?;
        let code = code_subblock(block)?;
        let text = sclbench_mc7::db_struct_declaration(&code.interface)?;
        let (root, _) = parse_lines(&stored_lines(&text))?;
        let mut node = &root;
        let mut at = Vec::new();
        for name in member.positional.split('.') {
            let index = node.members().iter().position(|m| m.name == name)?;
            node = &node.members()[index];
            at.push(index);
        }
        if !node.is_struct() {
            return None;
        }
        let place = Place {
            block: format!("DB{}", member.db),
            root: String::new(),
            at,
            udt: match sclbench_mc7::db_origin(&code.interface) {
                Some(sclbench_mc7::DbOrigin::Udt(udt)) => Some(udt),
                _ => None,
            },
        };
        if let Some(&known) = self.index.get(&place) {
            return Some(known);
        }
        let keys = node.keys(&member.positional);
        let label = format!("DB{}.{}", member.db, member.positional);
        Some(self.add(Site {
            place,
            label,
            node: node.clone(),
            keys,
            formal: false,
            short_string: false,
            init: None,
        }))
    }

    /// An FC's STRUCT formal holding a short STRING is a UDT of its own
    /// when no call joined it to others.
    fn short_strings(&mut self) {
        for (key, block) in self.lifted {
            if !key.starts_with("FC") {
                continue;
            }
            let formals = [&block.inputs, &block.outputs, &block.in_outs];
            for decl in formals.into_iter().flatten() {
                let label = format!("{} of {key}", decl.name);
                if decl.at.is_none() && Node::of_decl(decl).is_struct() {
                    self.local(key, block, &decl.name, &label, true);
                }
            }
        }
    }
}

impl Analysis<'_> {
    /// The short-STRING formals no call joined to anything and that lie
    /// alike are one UDT: each needs one, and a project that held it once
    /// declared every formal with it (the mega upload: seven FC formals of
    /// one 48-member layout).
    fn merge_lone_short_strings(&mut self) {
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for id in 0..self.sites.len() {
            *count.entry(self.find(id)).or_default() += 1;
        }
        let mut first: BTreeMap<String, usize> = BTreeMap::new();
        for id in 0..self.sites.len() {
            let root = self.find(id);
            if !self.sites[id].short_string || count[&root] != 1 {
                continue;
            }
            let shape = self.sites[id].node.shape();
            match first.get(&shape) {
                Some(&other) => {
                    let call = format!(
                        "{} lies as {}",
                        self.sites[id].label, self.sites[other].label
                    );
                    self.join(other, id, &call);
                }
                None => {
                    first.insert(shape, id);
                }
            }
        }
    }
}

/// The caller's declaration called `name`, not a view of another.
fn declared<'b>(block: &'b Block, name: &str) -> Option<&'b VarDecl> {
    [
        &block.inputs,
        &block.outputs,
        &block.in_outs,
        &block.statics,
        &block.temps,
    ]
    .into_iter()
    .flatten()
    .find(|d| d.name == name && d.at.is_none())
}

/// Whether what is passed lies as the formal: an element of an ARRAY OF
/// STRUCT as the formal's STRUCT, otherwise the whole of both.
fn alike(actual: &Node, indexed: bool, formal: &Node) -> bool {
    match indexed {
        true => formal.array.is_none() && actual.body_shape() == formal.body_shape(),
        false => actual.shape() == formal.shape(),
    }
}

fn kind_prefix(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Fb => "FB",
        BlockKind::Sfc => "SFC",
        BlockKind::Sfb => "SFB",
        _ => "FC",
    }
}

fn block_of_key(key: &str) -> Option<(BlockKind, u16)> {
    let number = key.get(2..)?.parse().ok()?;
    match key.get(..2)? {
        "FC" => Some((BlockKind::Fc, number)),
        "FB" => Some((BlockKind::Fb, number)),
        _ => None,
    }
}

fn block_type(kind: BlockKind) -> Option<BlockType> {
    match kind {
        BlockKind::Fc => Some(BlockType::Fc),
        BlockKind::Fb => Some(BlockType::Fb),
        _ => None,
    }
}

impl Analysis<'_> {
    /// The groups worth a UDT, numbered, with the names to derive.
    fn groups(mut self, reserved: &BTreeSet<u32>) -> SynthResult {
        let mut sets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for site in 0..self.sites.len() {
            let root = self.find(site);
            sets.entry(root).or_default().push(site);
        }
        let mut report = Vec::new();
        let mut chosen: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut sets: Vec<(usize, Vec<usize>)> = sets.into_iter().collect();
        // the largest layouts first: a STRUCT inside one that took a UDT
        // stays expanded in it
        sets.sort_by_key(|(_, sites)| std::cmp::Reverse(self.sites[sites[0]].node.shape().len()));
        for (root, sites) in sets {
            match self.verdict(root, &sites, &chosen) {
                Ok(()) => chosen.push((root, sites)),
                Err(why) if !why.is_empty() => report.push(why),
                Err(_) => {}
            }
        }
        let mut numbers = reserved.clone();
        let mut synthesis = Synthesis::default();
        let mut derive = Vec::new();
        for (root, sites) in chosen {
            let number = (1..=u16::MAX).find(|n| !numbers.contains(&u32::from(*n)));
            let Some(number) = number else { break };
            numbers.insert(u32::from(number));
            let udt = self.udt(root, &sites, number);
            derive.extend(self.derivations(&sites, &udt));
            report.push(udt.report());
            synthesis.udts.push(udt);
        }
        SynthResult {
            synthesis,
            derive,
            report,
        }
    }

    /// Whether a set of sites becomes a UDT, or the line that tells why not.
    fn verdict(
        &self,
        root: usize,
        sites: &[usize],
        chosen: &[(usize, Vec<usize>)],
    ) -> Result<(), String> {
        let first = &self.sites[sites[0]];
        let alone = sites.len() == 1;
        let wanted = !alone || first.short_string;
        if !wanted {
            return Err(String::new());
        }
        let list = || {
            let labels: Vec<&str> = sites
                .iter()
                .map(|s| self.sites[*s].label.as_str())
                .collect();
            labels.join(", ")
        };
        if self.blocked[root] {
            return Err(format!(
                "udt-kept\t{} (layout of {}) is passed to a block that does not lift, \
                 whose STRUCT formal stays inline",
                list(),
                first.label
            ));
        }
        // the names come from a formal, else a DB's member, else the first
        let source = sites
            .iter()
            .find(|s| self.sites[**s].formal)
            .or_else(|| sites.iter().find(|s| self.sites[**s].place.root.is_empty()))
            .unwrap_or(&sites[0]);
        if let Some(clash) = self.clash(root, sites, &self.sites[*source]) {
            return Err(format!("udt-kept\t{} {clash}", list()));
        }
        let inside = chosen.iter().flat_map(|(_, s)| s).any(|taken| {
            sites
                .iter()
                .any(|s| overlap(&self.sites[*s].place, &self.sites[*taken].place))
        });
        match inside {
            true => Err(format!(
                "udt-kept\t{} lies in or around the STRUCT of another UDT: stays expanded",
                list()
            )),
            false => Ok(()),
        }
    }

    /// A name the layer gives some member that is not the one the UDT has.
    fn clash(&self, root: usize, sites: &[usize], source: &Site) -> Option<String> {
        let names = self.fixed[root]
            .clone()
            .unwrap_or_else(|| site_names(source));
        for site in sites.iter().map(|s| &self.sites[*s]) {
            for (rel, key) in &site.keys {
                let given = self.program.layer_name(&site.place.block, key);
                if given.is_some_and(|g| names.get(rel).is_some_and(|n| n != g)) {
                    return Some(format!(
                        "is kept: {} has the name {} for {key}, the UDT's {}",
                        site.label,
                        given.unwrap_or_default(),
                        names.get(rel).map_or("", String::as_str)
                    ));
                }
            }
        }
        None
    }

    fn udt(&mut self, root: usize, sites: &[usize], number: u16) -> SynthUdt {
        let source = sites
            .iter()
            .map(|s| &self.sites[*s])
            .find(|s| s.formal)
            .or_else(|| {
                let db = sites.iter().find(|s| self.sites[**s].place.root.is_empty());
                db.map(|s| &self.sites[*s])
            })
            .unwrap_or(&self.sites[sites[0]]);
        let names = self.fixed[root]
            .clone()
            .unwrap_or_else(|| site_names(source));
        let mut body = source.node.clone();
        body.array = None;
        let (init, split) = self.common_init(sites);
        let mut evidence = match self.evidence[root].is_empty() {
            true => "an FC formal with a STRING shorter than 254".to_owned(),
            false => self.evidence[root].join("; "),
        };
        if split {
            evidence.push_str(
                "; the formals disagree on the initial values, so the UDT has none \
                 (a split would give each formal its own UDT, which no call shows)",
            );
        }
        SynthUdt {
            number,
            body,
            names,
            init,
            sites: sites
                .iter()
                .map(|s| (self.sites[*s].place.clone(), self.sites[*s].label.clone()))
                .collect(),
            evidence,
        }
    }

    /// The initial values the formals and statics of the group agree on, and whether
    /// they disagree (then none are given). A site without a record of
    /// values does not vote.
    fn common_init(&self, sites: &[usize]) -> (BTreeMap<Vec<usize>, String>, bool) {
        let mut votes = sites.iter().filter_map(|s| self.sites[*s].init.as_ref());
        let Some(first) = votes.next() else {
            return (BTreeMap::new(), false);
        };
        match votes.all(|v| v == first) {
            true => (first.clone(), false),
            false => (BTreeMap::new(), true),
        }
    }

    /// The names every site's members take from the UDT.
    fn derivations(&self, sites: &[usize], udt: &SynthUdt) -> Vec<Derive> {
        let mut out = Vec::new();
        for site in sites.iter().map(|s| &self.sites[*s]) {
            for (rel, key) in &site.keys {
                let Some(name) = udt.names.get(rel) else {
                    continue;
                };
                if key.rsplit('.').next() != Some(name.as_str()) {
                    out.push(Derive {
                        block: site.place.block.clone(),
                        var: key.clone(),
                        name: name.clone(),
                    });
                }
            }
        }
        out
    }
}

/// The scalar and ARRAY values below `members`, by position; `None` for a
/// value that has no AWL text.
fn collect_initials(
    members: &BTreeMap<usize, InitialValue>,
    at: &mut Vec<usize>,
    out: &mut BTreeMap<Vec<usize>, String>,
) -> Option<()> {
    for (index, value) in members {
        at.push(*index);
        match value {
            InitialValue::Struct(inner) => collect_initials(inner, at, out)?,
            InitialValue::Element(element) => {
                let InitialValue::Struct(inner) = element.as_ref() else {
                    return None;
                };
                collect_initials(inner, at, out)?;
            }
            leaf => {
                out.insert(at.clone(), leaf.awl_text()?);
            }
        }
        at.pop();
    }
    Some(())
}

/// The member names of a copied block's STRUCT formal, by position below
/// it (the record's positional paths, as `block_keys` reads them).
fn copied_names(interface: &Interface, formal: &str) -> BTreeMap<Vec<usize>, String> {
    let mut names = BTreeMap::new();
    for member in interface.struct_members() {
        if member.root != formal {
            continue;
        }
        let plain = plain_path(&member.path);
        let segments: Vec<&str> = plain.split('.').collect();
        if segments.len() != member.position.len() + 1 {
            continue;
        }
        for level in 1..=member.position.len() {
            names
                .entry(member.position[..level].to_vec())
                .or_insert_with(|| segments[level].to_owned());
        }
    }
    names
}

/// The names of the STRUCT a site holds, by position.
fn site_names(site: &Site) -> BTreeMap<Vec<usize>, String> {
    site.node
        .below()
        .into_iter()
        .map(|(at, node)| (at, node.name.clone()))
        .collect()
}

/// One STRUCT lies in the other.
fn overlap(a: &Place, b: &Place) -> bool {
    a.block == b.block && a.root == b.root && (a.at.starts_with(&b.at) || b.at.starts_with(&a.at))
}

impl SynthUdt {
    fn report(&self) -> String {
        let members = self.body.below().len();
        let sites: Vec<&str> = self.sites.iter().map(|(_, l)| l.as_str()).collect();
        format!(
            "udt\tUDT{} is restored: a STRUCT of {members} members, held by \
             {}; hypothesis, the evidence is {}",
            self.number,
            sites.join(", "),
            self.evidence
        )
    }

    /// The source `TYPE UDT n`.
    pub fn source(&self) -> String {
        let mut all = vec![
            format!("TYPE UDT {}", self.number),
            "VERSION : 0.0".to_owned(),
        ];
        all.push(String::new());
        all.extend(udt_lines(&self.body, &self.names, &self.init));
        all.push("END_TYPE".to_owned());
        all.join("\n")
    }

    /// The type a DB member is declared with, `UDT 5` as STEP 7 writes it.
    fn type_text(&self, array: Option<&str>) -> String {
        let udt = format!("UDT {}", self.number);
        match array {
            Some(array) => format!("{array} {udt}"),
            None => udt,
        }
    }
}

impl Synthesis {
    /// The source of each UDT by number.
    pub fn sources(&self) -> BTreeMap<u16, String> {
        self.udts.iter().map(|u| (u.number, u.source())).collect()
    }

    /// `block`'s declarations holding a restored STRUCT take its UDT.
    pub fn retype_block(&self, key: &str, block: &mut Block) {
        for udt in &self.udts {
            for (place, _) in udt.sites.iter().filter(|(p, _)| p.block == key) {
                if let Some(decl) = declared_mut(block, &place.root) {
                    retype_decl(decl, &place.at, udt);
                }
            }
        }
    }

    /// The text of DB `key` with its restored STRUCT members declared as the
    /// UDT.
    pub fn retype_db(&self, key: &str, text: &str) -> String {
        self.retype_text(text, |p| p.block == key)
    }

    /// The text of UDT `number` with the members of its own STRUCT that
    /// DBs declared as it hold, restored, declared as the new UDT (mega
    /// upload: `DB1.STAT1[i]` assigned to a STRUCT static of FB301, DB1 is
    /// `UDT 17`, so UDT 17's member is the one to retype).
    pub fn retype_udt(&self, number: u16, text: &str) -> String {
        self.retype_text(text, |p| p.udt == Some(number))
    }

    fn retype_text(&self, text: &str, pick: impl Fn(&Place) -> bool) -> String {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let Some((root, spans)) = parse_lines(&lines) else {
            return text.to_owned();
        };
        let mut replaced: BTreeMap<usize, (usize, String)> = BTreeMap::new();
        for udt in &self.udts {
            for (place, _) in udt.sites.iter().filter(|(p, _)| pick(p)) {
                let (Some((first, last)), Some(node)) = (spans.get(&place.at), root.at(&place.at))
                else {
                    continue;
                };
                let indent = lines[*first].len() - lines[*first].trim_start().len();
                let ty = udt.type_text(node.array.as_deref());
                let line = format!("{}{} : {ty};\t", " ".repeat(indent), node.name);
                replaced.insert(*first, (*last, line));
            }
        }
        let mut out = Vec::with_capacity(lines.len());
        let mut at = 0;
        while at < lines.len() {
            match replaced.get(&at) {
                Some((last, line)) => {
                    out.push(line.clone());
                    at = last + 1;
                }
                None => {
                    out.push(lines[at].clone());
                    at += 1;
                }
            }
        }
        out.join("\n")
    }
}

fn declared_mut<'b>(block: &'b mut Block, name: &str) -> Option<&'b mut VarDecl> {
    let lists = [
        &mut block.inputs,
        &mut block.outputs,
        &mut block.in_outs,
        &mut block.statics,
        &mut block.temps,
    ];
    lists
        .into_iter()
        .flatten()
        .find(|d| d.name == name && d.at.is_none())
}

fn retype_decl(decl: &mut VarDecl, at: &[usize], udt: &SynthUdt) {
    match at.split_first() {
        None => {
            let DeclType::Struct { array, .. } = &decl.ty else {
                return;
            };
            let ty = match array {
                Some(array) => format!("{array} OF UDT{}", udt.number),
                None => format!("UDT{}", udt.number),
            };
            decl.ty = DeclType::Named(ty);
            decl.init = None;
        }
        Some((first, rest)) => {
            if let DeclType::Struct { members, .. } = &mut decl.ty
                && let Some(member) = members.get_mut(*first)
            {
                retype_decl(member, rest, udt);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_lift::{Head, Options};

    fn leaf(name: &str, ty: &str) -> VarDecl {
        VarDecl {
            name: name.to_owned(),
            ty: DeclType::Named(ty.to_owned()),
            init: None,
            at: None,
            comment: None,
        }
    }

    fn strukt(name: &str, array: Option<&str>, members: Vec<VarDecl>) -> VarDecl {
        VarDecl {
            ty: DeclType::Struct {
                array: array.map(str::to_owned),
                members,
            },
            ..leaf(name, "")
        }
    }

    fn block(in_outs: Vec<VarDecl>) -> Block {
        Block {
            name: "FC1".to_owned(),
            head: Head::Function { result: None },
            inputs: Vec::new(),
            outputs: Vec::new(),
            in_outs,
            statics: Vec::new(),
            temps: Vec::new(),
            labels: Vec::new(),
            body: Vec::new(),
            options: Options::default(),
            debug_signs: Vec::new(),
        }
    }

    fn one_udt(place: Place) -> Synthesis {
        let body = Node::of_decl(&strukt(
            "",
            None,
            vec![leaf("a", "INT"), leaf("s", "STRING[12]")],
        ));
        Synthesis {
            udts: vec![SynthUdt {
                number: 71,
                body,
                names: BTreeMap::new(),
                init: BTreeMap::new(),
                sites: vec![(place, "site".to_owned())],
                evidence: String::new(),
            }],
        }
    }

    fn place(block: &str, root: &str, at: &[usize]) -> Place {
        Place {
            block: block.to_owned(),
            root: root.to_owned(),
            at: at.to_vec(),
            udt: None,
        }
    }

    #[test]
    fn a_formal_struct_and_its_array_take_the_udt_type() {
        let inner = vec![leaf("a", "INT"), leaf("s", "STRING[12]")];
        let mut fc = block(vec![
            strukt("IO0", None, inner.clone()),
            strukt("IO1", None, vec![strukt("m", Some("ARRAY[1..3]"), inner)]),
        ]);
        one_udt(place("FC1", "IO0", &[])).retype_block("FC1", &mut fc);
        one_udt(place("FC1", "IO1", &[0])).retype_block("FC1", &mut fc);
        assert_eq!(fc.in_outs[0].ty, DeclType::Named("UDT71".to_owned()));
        let DeclType::Struct { members, .. } = &fc.in_outs[1].ty else {
            panic!("the outer STRUCT stays");
        };
        assert_eq!(
            members[0].ty,
            DeclType::Named("ARRAY[1..3] OF UDT71".to_owned())
        );
        // another block's sites are not this block's
        let mut other = block(vec![strukt("IO0", None, vec![leaf("a", "INT")])]);
        one_udt(place("FC1", "IO0", &[])).retype_block("FC2", &mut other);
        assert!(matches!(other.in_outs[0].ty, DeclType::Struct { .. }));
    }

    #[test]
    fn a_db_member_and_an_array_of_them_are_declared_as_the_udt() {
        let text = "DATA_BLOCK DB 5\n  STRUCT \t\n   X : INT ;\t\n   A : STRUCT \t\n    P : INT ;\t\n    S : STRING  [12 ];\t\n   END_STRUCT ;\t\n   B : ARRAY  [1 .. 2 ] OF STRUCT \t\n    P : INT ;\t\n    S : STRING  [12 ];\t\n   END_STRUCT ;\t\n  END_STRUCT ;\t\nBEGIN\n   A.P := 1;";
        let mut synth = one_udt(place("DB5", "", &[1]));
        let (second, _) = (one_udt(place("DB5", "", &[2])), ());
        synth.udts.extend(second.udts);
        let out = synth.retype_db("DB5", text);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[3], "   A : UDT 71;\t");
        assert_eq!(lines[4], "   B : ARRAY  [1 .. 2 ] OF UDT 71;\t");
        assert_eq!(lines[5], "  END_STRUCT ;\t");
        assert_eq!(lines.last(), Some(&"   A.P := 1;"));
        assert_eq!(synth.retype_db("DB6", text), text);
    }

    #[test]
    fn an_element_passed_to_a_struct_lies_as_its_body() {
        let body = vec![leaf("a", "INT")];
        let array = Node::of_decl(&strukt("s", Some("ARRAY[1..3]"), body.clone()));
        let formal = Node::of_decl(&strukt("f", None, body.clone()));
        assert!(alike(&array, true, &formal));
        assert!(!alike(&array, false, &formal));
        let longer = Node::of_decl(&strukt("f", None, vec![leaf("a", "DINT")]));
        assert!(!alike(&array, true, &longer));
    }

    /// The record of mega-style `s : STRUCT x; inner : STRUCT y; z END_STRUCT`
    /// (mc7's struct_members test row): a copied formal's names by position.
    #[test]
    fn a_copied_formal_gives_its_member_names_by_position() {
        let record = "01 00 00 10 00 08 00 05 01 05 02 11 04 02 05 0c 11 04 02 05 0c 07 0c \
                      01 00 02 00 03 00 00 00 00";
        let bytes: Vec<u8> = record
            .split_whitespace()
            .filter_map(|b| u8::from_str_radix(b, 16).ok())
            .collect();
        let mut iface = Interface::from_ssbpart(&bytes);
        let text = "VAR_INPUT\r\n i : INT;\r\nEND_VAR\r\nVAR_OUTPUT\r\n q : INT;\r\nEND_VAR\r\n\
                    VAR\r\n s : STRUCT\r\n  x : INT := 1;\r\n  inner : STRUCT\r\n   y : INT := 2;\r\n   \
                    z : DINT := 3;\r\n  END_STRUCT;\r\n END_STRUCT;\r\nEND_VAR";
        iface.apply_declaration_text(text);
        let names: Vec<(Vec<usize>, String)> = copied_names(&iface, "s").into_iter().collect();
        let expected = [
            (vec![0], "x"),
            (vec![1], "inner"),
            (vec![1, 0], "y"),
            (vec![1, 1], "z"),
        ];
        let expected: Vec<(Vec<usize>, String)> = expected
            .into_iter()
            .map(|(at, n)| (at, n.to_owned()))
            .collect();
        assert_eq!(names, expected);
        assert!(copied_names(&iface, "other").is_empty());
    }

    #[test]
    fn structs_inside_one_another_overlap() {
        assert!(overlap(&place("DB1", "", &[1]), &place("DB1", "", &[1, 2])));
        assert!(!overlap(
            &place("DB1", "", &[1]),
            &place("DB1", "", &[2, 2])
        ));
        assert!(!overlap(&place("FC1", "A", &[]), &place("FC1", "B", &[])));
    }

    #[test]
    fn a_udt_source_names_its_members_as_the_udt_does() {
        let mut synth = one_udt(place("FC1", "IO0", &[]));
        synth.udts[0].names.insert(vec![1], "text".to_owned());
        let source = synth.udts[0].source();
        assert!(source.starts_with("TYPE UDT 71\nVERSION : 0.0\n"));
        assert!(source.contains("   text : STRING[12] ;\t"));
        assert!(source.ends_with("END_TYPE"));
    }

    #[test]
    fn a_member_of_a_udt_typed_dbs_struct_retypes_in_the_udt_text() {
        let text = "TYPE UDT 17\nVERSION : 0.0\n\n  STRUCT \t\n   X : INT ;\t\n   A : ARRAY  [1 .. 3 ] OF STRUCT \t\n    P : INT ;\t\n    S : STRING  [12 ];\t\n   END_STRUCT ;\t\n  END_STRUCT ;\nEND_TYPE";
        let mut at_udt = place("DB1", "", &[1]);
        at_udt.udt = Some(17);
        let synth = one_udt(at_udt);
        let out = synth.retype_udt(17, text);
        assert!(out.contains("   A : ARRAY  [1 .. 3 ] OF UDT 71;\t\n  END_STRUCT"));
        assert_eq!(synth.retype_udt(18, text), text);
    }
}
