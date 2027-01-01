//! What the build derives from an FB's declarations, taken from the user's
//! edit when one is in force (docs/DESIGN.md "Edits"): the stub an FB of a
//! cycle compiles first from, and the values its instance DBs are written
//! with. Without this, an edit adding or changing a static compiled the
//! lifted declarations first, and the blocks between saw the old interface
//! (par/maint open point).

pub(super) mod calls;
pub(super) mod tia_access;
pub(super) mod tia_names;
pub(super) mod tia_symbols;
pub(super) mod unchanged_udt;

use super::Edits;
use super::inflow::Reading;
use super::order::{Input, named_blocks};
use crate::project::stl::stl_members::{DbReach, InDb};
use sclbench_awl::{Comments, Decl, Kind, lexemes, parse_declarations, split_source};
use std::collections::{BTreeMap, BTreeSet};

/// The source `text` of an FB with its declarations alone, the body one
/// empty statement (S7-SCL refuses a body with none: "Unknown statement;
/// possibly missing semicolon" at END_FUNCTION_BLOCK, vm import holddmc1
/// 12-07; the lifted stub has the same `;`): up to its `BEGIN`, then its
/// `END_FUNCTION_BLOCK` and what follows, a
/// `LABEL` section left out as the lifted stub leaves its labels out (they
/// mark statements the stub does not have). `None` when the text has no
/// `BEGIN` before an `END_FUNCTION_BLOCK`.
pub(super) fn stub_of(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let words: Vec<(String, usize, usize)> = (lexemes(bytes, Comments::All))
        .filter(|l| l.kind == Kind::Word || (l.kind == Kind::Punct && bytes[l.start] == b';'))
        .map(|l| (text[l.start..l.end].to_ascii_uppercase(), l.start, l.end))
        .collect();
    let at = |word: &str| words.iter().position(|(w, _, _)| w == word);
    let begin = at("BEGIN")?;
    let end = words
        .iter()
        .rposition(|(w, _, _)| w == "END_FUNCTION_BLOCK")?;
    if end < begin {
        return None;
    }
    let (_, _, begin_end) = words[begin];
    let mut head = text[..begin_end].to_owned();
    if let (Some(label), Some(close)) = (at("LABEL"), at("END_LABEL"))
        && label < close
        && close < begin
    {
        // the `;` after END_LABEL is of the section
        let close = match words.get(close + 1) {
            Some((w, _, e)) if w == ";" => *e,
            _ => words[close].2,
        };
        head.replace_range(words[label].1..close, "");
    }
    Some(format!("{head}\n  ;\n{}", &text[words[end].1..]))
}

/// A declared variable as the build compares two declarations of it: its
/// name and type without case or blanks, and its members. Initial values,
/// comments and attributes do not change what an instance DB's line names.
#[derive(Debug, Clone)]
struct Member {
    name: String,
    /// The name as declared, for the report.
    shown: String,
    ty: String,
    /// The type as written: what names the FB of a multi-instance or a UDT.
    raw_ty: String,
    children: Vec<Member>,
}

impl Member {
    fn of(decl: &Decl) -> Self {
        let raw_ty = String::from_utf8_lossy(&decl.ty).trim().to_owned();
        let shown = String::from_utf8_lossy(&decl.name).trim().to_owned();
        Self {
            name: shown.to_ascii_uppercase(),
            shown,
            ty: compact(&raw_ty),
            raw_ty,
            children: Member::all(&decl.children).collect(),
        }
    }

    /// The members `decls` declare: a view (`Data_view AT Data : STRUCT`,
    /// which the parser keeps in the name) holds no bytes of its own and
    /// moves nothing (holdout D: FB203 views each UDT4 static).
    fn all(decls: &[Decl]) -> impl Iterator<Item = Member> + Clone + '_ {
        let view = |d: &&Decl| {
            let mut words = d
                .name
                .split(u8::is_ascii_whitespace)
                .filter(|w| !w.is_empty());
            words.nth(1).is_some_and(|w| w.eq_ignore_ascii_case(b"AT"))
        };
        decls.iter().filter(move |d| !view(d)).map(Member::of)
    }

    fn same(&self, other: &Member) -> bool {
        self.name == other.name && self.ty == other.ty && same_all(&self.children, &other.children)
    }

    /// Its type and its members' types, names left out: what a block
    /// compiled against it addresses (a parameter renamed moves nothing).
    fn layout(&self) -> String {
        let inner: Vec<String> = self.children.iter().map(Member::layout).collect();
        format!("{}({})", self.ty, inner.join(","))
    }
}

/// A type as compared: no blanks, no `;`, upper case.
fn compact(ty: &str) -> String {
    (ty.chars())
        .filter(|c| !c.is_whitespace() && *c != ';')
        .collect::<String>()
        .to_ascii_uppercase()
}

fn same_all(a: &[Member], b: &[Member]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b))
}

/// What the build reads from the declarations of an FB, an FC or a UDT.
#[derive(Debug, Clone)]
struct Shape {
    /// The variables an instance DB holds (not `VAR_TEMP`, not `CONST`),
    /// the members of a UDT, in their order.
    held: Vec<Member>,
    /// The parameters (`VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT`) in their
    /// order, each with its section: what a caller's code addresses.
    formals: Vec<(String, Member)>,
    /// The type an FC returns, compacted; empty for another block.
    returns: String,
}

/// The shape of the one block of `text`; `None` for a text that is not one block.
/// Diagnostics are not shown: `text` is a source the build generated or an
/// edit `sclbench edit` kept, which it refuses with any (`edit::check`).
fn shape(text: &str) -> Option<Shape> {
    let split = split_source(text.as_bytes());
    let [unit] = split.units.as_slice() else {
        return None;
    };
    let tree = parse_declarations(unit, text.as_bytes()).tree;
    let returns = (tree.return_type.as_deref())
        .map(|ty| compact(&String::from_utf8_lossy(ty)))
        .unwrap_or_default();
    let mut shape = Shape {
        held: Vec::new(),
        formals: Vec::new(),
        returns,
    };
    for section in &tree.sections {
        let name = String::from_utf8_lossy(&section.name)
            .trim()
            .to_ascii_uppercase();
        let members = Member::all(&section.declarations);
        match name.as_str() {
            "VAR_TEMP" | "CONST" => {}
            "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" => {
                shape
                    .formals
                    .extend(members.clone().map(|m| (name.clone(), m)));
                shape.held.extend(members);
            }
            _ => shape.held.extend(members),
        }
    }
    Some(shape)
}

/// A block's declarations as the build generates them and as its edit
/// declares them (the same for a block without an edit).
struct Declared {
    generated: Shape,
    edited: Shape,
    /// A copied FB, as decoded: it has no edit, and its code and instance
    /// DBs keep the layout it was compiled with.
    copy: bool,
}

impl Declared {
    /// Whether the edit declares other variables, or another return type.
    fn changed(&self) -> bool {
        !same_all(&self.generated.held, &self.edited.held)
            || self.generated.returns != self.edited.returns
    }
}

/// What a DB's value lines are paths into: the declarations of a block (the
/// FB of an instance DB, the UDT a DB is of) or the DB's own.
enum Root {
    Block(String),
    Own(Vec<Member>),
}

/// The declarations of the program's lifted FBs and FCs, of its UDTs and
/// of its copied FBs, when an edit changes those of one: empty otherwise,
/// and then nothing is derived otherwise than before.
pub(super) struct Interfaces<'a> {
    by_block: BTreeMap<String, Declared>,
    /// The UDTs an edit lays out otherwise: their own members, or those of
    /// a UDT they hold.
    udts: BTreeSet<String>,
    /// The UDTs and FBs whose bytes an edit lays out otherwise: a member's
    /// type or place, one added or removed (an FB's variable appended too:
    /// a multi-instance of it grows), at any depth; a name is no change. A
    /// copied FB holding one is here too, though the copy keeps its layout.
    resized: BTreeSet<String>,
    symbols: &'a BTreeMap<String, String>,
}

/// Where an edit starts to move the variables of a DB: what a copy reads
/// by address from there on is another variable, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Moves {
    /// From the `index`-th of the `count` variables the build generates the
    /// DB with on.
    From { index: usize, count: usize },
    /// The edit declares the DB of another type: all of it.
    Whole,
}

/// Copied blocks left compiled against what an edit changes of `block`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stale {
    pub block: String,
    /// Each copy, with the addresses it reads that move.
    pub copied: Vec<String>,
    /// What of `block` they were compiled against.
    pub against: String,
}

/// A DB whose variables an edit moves, as the copies naming it read it:
/// from bit `from` of the old layout on; `first` names the variable there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MovedDb {
    pub number: u16,
    pub from: usize,
    pub first: String,
}

/// The reaches a report lists of one copy; more are counted.
const HITS_SHOWN: usize = 4;

impl MovedDb {
    /// What of the DB the copies were compiled against.
    fn against(&self) -> String {
        let (byte, bit) = (self.from / 8, self.from % 8);
        format!(
            "its variables, which the edit moves from {} (byte {byte}.{bit}) on",
            self.first
        )
    }

    /// The places of `reaches` that read what moves, as the report says
    /// them: an address at or past the first moved bit, or one the code
    /// does not show in this DB or in a DB it does not show (conservative:
    /// the bytes may be any). Empty when the copy reads only below.
    pub fn hits(&self, reaches: &[DbReach]) -> String {
        let mut hits: Vec<String> = Vec::new();
        for reach in reaches {
            let hit = match (&reach.db, &reach.bits) {
                (InDb::Number(db), _) if *db != self.number => continue,
                (InDb::Number(_), None) => {
                    format!("{}: an address the code computes or passes on", reach.shown)
                }
                (InDb::Number(_), Some(bits)) if bits.end > self.from => reach.shown.clone(),
                (InDb::Number(_), Some(_)) => continue,
                // one the build did not resolve from the callers: any
                (InDb::NotKnown | InDb::AtEntry(_) | InDb::Formal(_), _) => {
                    format!("{}: a DB the code does not show", reach.shown)
                }
            };
            if !hits.contains(&hit) {
                hits.push(hit);
            }
        }
        let more = hits.len().saturating_sub(HITS_SHOWN);
        hits.truncate(HITS_SHOWN);
        if more > 0 {
            hits.push(format!("{more} more"));
        }
        hits.join(", ")
    }
}

impl<'a> Interfaces<'a> {
    /// `sources`: the source the build writes for each lifted FB and FC and
    /// for each UDT, by block; `copies`: the declarations of each copied FB
    /// as decoded, in a source of its own (`FUNCTION_BLOCK` … `END_VAR`).
    pub fn new(
        sources: impl Iterator<Item = (String, String)>,
        copies: impl Iterator<Item = (String, String)>,
        edits: &Edits,
        symbols: &'a BTreeMap<String, String>,
    ) -> Self {
        let mut by_block = BTreeMap::new();
        for (block, generated) in sources {
            let Some(generated) = shape(&generated) else {
                continue;
            };
            let edited = (edits.get(&block))
                .and_then(|e| e.text.as_deref())
                .and_then(shape)
                .unwrap_or_else(|| generated.clone());
            let copy = false;
            by_block.insert(
                block,
                Declared {
                    generated,
                    edited,
                    copy,
                },
            );
        }
        // an edit of a copy is not built: its declarations are as decoded
        for (block, decoded) in copies {
            let Some(generated) = shape(&decoded) else {
                continue;
            };
            let edited = generated.clone();
            let copy = true;
            (by_block.entry(block)).or_insert(Declared {
                generated,
                edited,
                copy,
            });
        }
        let mut interfaces = Self {
            by_block,
            udts: BTreeSet::new(),
            resized: BTreeSet::new(),
            symbols,
        };
        interfaces.udts = interfaces.relaid_udts();
        interfaces.resized = interfaces.resized_blocks();
        let derived =
            |b: &String| interfaces.by_block[b].changed() || interfaces.formals_changed(b);
        if !interfaces.by_block.keys().any(derived) {
            interfaces.by_block.clear();
        }
        interfaces
    }

    /// The UDTs whose edit changes their members, and those holding one of
    /// them at any depth.
    fn relaid_udts(&self) -> BTreeSet<String> {
        let udts = || (self.by_block.iter()).filter(|(b, _)| b.starts_with("UDT"));
        let mut relaid: BTreeSet<String> = udts()
            .filter(|(_, d)| d.changed())
            .map(|(b, _)| b.clone())
            .collect();
        loop {
            let more: Vec<String> = udts()
                .filter(|(b, _)| !relaid.contains(*b))
                .filter(|(_, d)| self.holds_any(&d.generated.held, &relaid))
                .map(|(b, _)| b.clone())
                .collect();
            if more.is_empty() {
                return relaid;
            }
            relaid.extend(more);
        }
    }

    /// The UDTs and FBs whose layout an edit changes, and those holding one
    /// of them at any depth ([`Self::resized`]).
    fn resized_blocks(&self) -> BTreeSet<String> {
        let held =
            || (self.by_block.iter()).filter(|(b, _)| b.starts_with("UDT") || b.starts_with("FB"));
        let laid =
            |members: &[Member]| -> Vec<String> { members.iter().map(Member::layout).collect() };
        let mut resized: BTreeSet<String> = held()
            .filter(|(_, d)| laid(&d.generated.held) != laid(&d.edited.held))
            .map(|(b, _)| b.clone())
            .collect();
        loop {
            let more: Vec<String> = held()
                .filter(|(b, _)| !resized.contains(*b))
                .filter(|(_, d)| self.holds_any(&d.generated.held, &resized))
                .map(|(b, _)| b.clone())
                .collect();
            if more.is_empty() {
                return resized;
            }
            resized.extend(more);
        }
    }

    /// Whether a member of `members`, at any depth, is of a UDT of `udts`.
    fn holds_any<'m>(
        &self,
        members: impl IntoIterator<Item = &'m Member>,
        udts: &BTreeSet<String>,
    ) -> bool {
        members.into_iter().any(|m| {
            (named_blocks(&m.raw_ty, self.symbols).iter()).any(|b| udts.contains(b))
                || self.holds_any(&m.children, udts)
        })
    }

    /// The blocks whose edit declares other variables than the build
    /// generates (an FB's, a UDT's members, an FC's parameters).
    pub fn changed(&self) -> impl Iterator<Item = &String> {
        (self.by_block.iter())
            .filter(|(_, d)| d.changed())
            .map(|(block, _)| block)
    }

    /// Whether the parameters of FB or FC `block` are laid out otherwise
    /// than as generated, which is how a copied caller was compiled: their
    /// sections and types in their order (a parameter renamed or given
    /// another initial value moves nothing), an FC's return type, or a
    /// parameter of a UDT an edit lays out otherwise.
    pub fn formals_changed(&self, block: &str) -> bool {
        // a copy's callers were compiled against what the project holds
        let Some(declared) = self
            .by_block
            .get(block)
            .filter(|d| !block.starts_with("UDT") && !d.copy)
        else {
            return false;
        };
        let layout = |shape: &Shape| -> Vec<String> {
            (shape.formals.iter())
                .map(|(section, m)| format!("{section} {}", m.layout()))
                .collect()
        };
        let (generated, edited) = (&declared.generated, &declared.edited);
        layout(generated) != layout(edited)
            || generated.returns != edited.returns
            || self.holds_any(generated.formals.iter().map(|(_, m)| m), &self.udts)
    }

    /// The first of `generated` (a DB's variables, a UDT's members, at the
    /// top) that `edited` lays out otherwise, or that holds a UDT or a
    /// multi-instance an edit lays out otherwise: the variables before it
    /// keep their bytes. `None` when the edit only appends.
    fn first_moved(&self, generated: &[Member], edited: &[Member]) -> Option<usize> {
        let changed = (generated.iter().zip(edited)).position(|(g, e)| {
            g.layout() != e.layout() || self.holds_any(std::slice::from_ref(g), &self.resized)
        });
        changed.or((edited.len() < generated.len()).then_some(edited.len()))
    }

    /// Where an edit starts to move the variables of DB `text` (`fb`: the
    /// FB of an instance DB; `edited`: the DB's own edit): the edit of its
    /// FB, of the UDT it is of, of a UDT or an FB its variables hold, or of
    /// its own declarations. A block reading the DB by address, as a copied
    /// one was compiled to, then reads another variable from there on.
    pub fn moves_db(&self, text: &str, edited: Option<&str>, fb: Option<&str>) -> Option<Moves> {
        if self.by_block.is_empty() && edited.is_none() {
            return None;
        }
        let generated_root = match fb {
            Some(fb) => Some(Root::Block(fb.to_owned())),
            None => self.root(text),
        };
        let held = |block: &str| {
            let declared = self.by_block.get(block)?;
            Some((
                declared.generated.held.clone(),
                declared.edited.held.clone(),
            ))
        };
        // the DB's own edit is what it declares: of another FB, or with a
        // STRUCT of its own, an instance DB moves whole
        let edited_root = edited.map(|text| self.root(text));
        let (generated, edited) = match (generated_root?, edited_root) {
            (Root::Block(block), None) => held(&block)?,
            (Root::Block(block), Some(Some(Root::Block(other)))) if block == other => held(&block)?,
            (Root::Own(members), None) => (members.clone(), members),
            (Root::Own(members), Some(Some(Root::Own(edited)))) => (members, edited),
            _ => return Some(Moves::Whole),
        };
        let index = self.first_moved(&generated, &edited)?;
        let count = generated.len();
        Some(Moves::From { index, count })
    }

    /// The copied blocks (`copied`) an edit leaves compiled against
    /// declarations it changes, by the block whose declarations they are:
    /// the callers of an FB or FC whose parameters are laid out otherwise
    /// ([`Self::formals_changed`]; a block reading an instance DB of the FB
    /// is one of the DB's below), an instance DB copied of an FB whose
    /// variables changed, a block
    /// naming a UDT laid out otherwise; by DB of `moved_dbs`
    /// ([`Self::moves_db`]), the DB itself when copied and the copied blocks
    /// naming it, or reaching it as their callers leave it open or pass it
    /// (`readings`, [`super::inflow`]), whose code reaches the bytes that
    /// move, or a byte or a DB it does not show ([`MovedDb::hits`]), or
    /// naming it with code the build does not read. A copy reaching no DB
    /// that moves is left: what it reads through a pointer, a caller passes
    /// (a source compiles again, a copy naming the DB is here). A static
    /// added to an FB leaves its callers as they are. A copied FB holding a
    /// multi-instance of an FB an edit lays out otherwise
    /// ([`Self::resized`]) keeps the old offsets of its statics after it
    /// and lays the multi-instance out as it was: by the FB it holds, with
    /// the static ([`Self::held_copies`]); its instance DBs move from there
    /// ([`Self::moves_db`]), and a copy holding it is one too.
    pub fn stale(
        &self,
        inputs: &[Input],
        copied: impl Fn(&Input) -> bool,
        instances: &BTreeMap<String, Vec<String>>,
        moved_dbs: &BTreeMap<String, MovedDb>,
        readings: &BTreeMap<String, Reading>,
    ) -> Vec<Stale> {
        let mut stale = Vec::new();
        for (block, declared) in self.by_block.iter().filter(|(_, d)| !d.copy) {
            let dbs = instances.get(block).map(Vec::as_slice).unwrap_or_default();
            let formals = self.formals_changed(block);
            let held = block.starts_with("FB")
                && (declared.changed() || self.holds_any(&declared.generated.held, &self.udts));
            let udt = self.udts.contains(block);
            let names = |i: &Input, of: &str| i.needs.contains(of);
            let callers: Vec<String> = (inputs.iter())
                .filter(|i| &i.block != block && copied(i))
                .filter(|i| {
                    (formals && names(i, block))
                        || (held && dbs.contains(&i.block))
                        || (udt && names(i, block))
                })
                .map(|i| i.block.clone())
                .collect();
            if !callers.is_empty() {
                let against = match udt {
                    true => "its members",
                    false => "its parameters or the variables of its instance DB",
                };
                stale.push(Stale {
                    block: block.clone(),
                    copied: callers,
                    against: against.to_owned(),
                });
            }
        }
        stale.extend(self.held_copies());
        for (db, moved) in moved_dbs {
            let readers: Vec<String> = (inputs.iter())
                .filter(|i| copied(i))
                .filter_map(|i| {
                    let names = i.needs.contains(db);
                    match readings.get(&i.block) {
                        _ if &i.block == db => Some(i.block.clone()),
                        None if names => {
                            Some(format!("{} (no code to read its addresses from)", i.block))
                        }
                        None => None,
                        Some(r) if names || r.any || r.comes.contains(&moved.number) => {
                            let hits = moved.hits(&r.reaches);
                            (!hits.is_empty()).then(|| format!("{} ({hits})", i.block))
                        }
                        Some(_) => None,
                    }
                })
                .collect();
            if !readers.is_empty() {
                stale.push(Stale {
                    block: db.clone(),
                    copied: readers,
                    against: moved.against(),
                });
            }
        }
        stale
    }

    /// The copied FBs holding a multi-instance of an FB whose layout an
    /// edit changes, by that FB: each copy with the static.
    fn held_copies(&self) -> Vec<Stale> {
        let mut held: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (copy, declared) in self.by_block.iter().filter(|(_, d)| d.copy) {
            // a multi-instance has no members of its own here: a STRUCT does
            let instances = (declared.generated.held.iter()).filter(|m| m.children.is_empty());
            for member in instances {
                let named = named_blocks(&member.raw_ty, self.symbols);
                let resized = |b: &&String| b.starts_with("FB") && self.resized.contains(*b);
                if let Some(fb) = named.iter().find(resized) {
                    (held.entry(fb.clone()).or_default())
                        .push(format!("{copy} ({})", member.shown));
                }
            }
        }
        (held.into_iter())
            .map(|(fb, copied)| Stale {
                block: fb,
                copied,
                against: "the layout of its variables, held there as a multi-instance".to_owned(),
            })
            .collect()
    }

    /// The source of DB `text` without the lines giving a value to a
    /// variable the edits no longer declare as generated: one gone, renamed,
    /// of another type, or inside a STRUCT, an array, a multi-instance or a
    /// UDT whose layout changed. The declaration (of the FB, the UDT)
    /// gives such a variable its initial value; the DB's other values stay
    /// the plant's. `fb`: the FB of an instance DB; else the DB's lines are
    /// paths into the UDT it is of, or into its own declarations. With the
    /// paths of the lines left out, in their order.
    pub fn db_values(&self, text: &str, fb: Option<&str>) -> (String, Vec<String>) {
        if self.by_block.is_empty() {
            return (text.to_owned(), Vec::new());
        }
        let root = match fb {
            Some(fb) => Some(Root::Block(fb.to_owned())),
            None => self.root(text),
        };
        let Some(root) = root else {
            return (text.to_owned(), Vec::new());
        };
        let mut values = false;
        let mut dropped = Vec::new();
        let mut out = Vec::new();
        for line in text.split_inclusive('\n') {
            let code = sclbench_mc7::split_comment(line).0.trim();
            let upper = code.to_ascii_uppercase();
            if upper == "BEGIN" {
                values = true;
            } else if upper.starts_with("END_DATA_BLOCK") {
                values = false;
            } else if values && let Some((path, _)) = code.split_once(":=") {
                let path = path.trim();
                let names: Vec<String> = (path.split('.'))
                    .map(|n| {
                        n.split('[')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_ascii_uppercase()
                    })
                    .collect();
                let kept = match &root {
                    Root::Block(block) => self.kept(block, &names),
                    Root::Own(members) => self.walk(members, members, &names),
                };
                if !kept {
                    dropped.push(path.to_owned());
                    continue;
                }
            }
            out.push(line);
        }
        match dropped.is_empty() {
            true => (text.to_owned(), dropped),
            false => (out.concat(), dropped),
        }
    }

    /// What a global DB's value lines are paths into: the block its
    /// declaration line names (`UDT 5`), else its own `STRUCT`. Diagnostics
    /// are not shown, as in [`shape`]: the build's own text or a kept edit.
    fn root(&self, text: &str) -> Option<Root> {
        let split = split_source(text.as_bytes());
        let [unit] = split.units.as_slice() else {
            return None;
        };
        let tree = parse_declarations(unit, text.as_bytes()).tree;
        if let Some(reference) = &tree.reference {
            let named = named_blocks(&String::from_utf8_lossy(reference), self.symbols);
            return match (named.len(), named.first()) {
                (1, Some(block)) => Some(Root::Block(block.clone())),
                _ => None,
            };
        }
        let own = (tree.sections.iter())
            .flat_map(|s| Member::all(&s.declarations))
            .collect();
        Some(Root::Own(own))
    }

    /// Whether the variable at `path` of block `block` (an FB, a UDT) is
    /// declared by the edits as generated. A path the generated
    /// declarations do not show is kept: only a change seen is a reason to
    /// leave a value out.
    fn kept(&self, block: &str, path: &[String]) -> bool {
        let Some(declared) = self.by_block.get(block) else {
            return true;
        };
        self.walk(&declared.generated.held, &declared.edited.held, path)
    }

    fn walk(&self, generated: &[Member], edited: &[Member], path: &[String]) -> bool {
        let Some((first, rest)) = path.split_first() else {
            return true;
        };
        let Some(g) = generated.iter().find(|m| &m.name == first) else {
            return true;
        };
        let Some(e) = edited.iter().find(|m| &m.name == first) else {
            return false;
        };
        if g.ty != e.ty {
            return false;
        }
        match (rest.is_empty(), g.children.is_empty()) {
            (true, _) => g.same(e),
            (false, false) => self.walk(&g.children, &e.children, rest),
            // a multi-instance, or a UDT (an array of it): the declarations
            // of its FB or UDT, which an edit of that block may have changed
            (false, true) => {
                let named = named_blocks(&g.raw_ty, self.symbols);
                let declared = |b: &&String| b.starts_with("FB") || b.starts_with("UDT");
                match named.iter().find(declared) {
                    Some(inner) if named.len() == 1 => self.kept(inner, rest),
                    _ => true,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FB: &str = "{Scl_OptimizeObjectCode:='y'}\n\
        FUNCTION_BLOCK FB10\n\
        VAR_INPUT\n  Run : BOOL;\nEND_VAR\n\
        VAR\n  Count : INT := 3;\n  Box : STRUCT\n    A : REAL;\n    B : BOOL;\n  END_STRUCT;\n  \
        Timer : SFB4;\n  Inner : FB11;\nEND_VAR\n\
        VAR_TEMP\n  t : INT;\nEND_VAR\n\
        LABEL\n  M1, M2;\nEND_LABEL\n\
        BEGIN\nM1: Count := Count + 1; // BEGIN again\nIF Run THEN GOTO M1; END_IF;\n\
        END_FUNCTION_BLOCK\n";

    const INNER: &str = "FUNCTION_BLOCK FB11\nVAR\n  X : INT;\n  Y : INT;\nEND_VAR\nBEGIN\n\
        X := Y;\nEND_FUNCTION_BLOCK\n";

    #[test]
    fn the_stub_of_a_source_is_its_declarations_alone() {
        let stub = stub_of(FB).expect("a stub");
        assert!(stub.starts_with("{Scl_OptimizeObjectCode:='y'}\nFUNCTION_BLOCK FB10\n"));
        assert!(stub.ends_with("BEGIN\n  ;\nEND_FUNCTION_BLOCK\n"), "{stub}");
        assert!(!stub.contains("LABEL") && !stub.contains("M1"), "{stub}");
        assert!(stub.contains("Timer : SFB4;") && stub.contains("t : INT;"));
        // keywords in comments and strings are no keywords; no BEGIN, no stub
        let commented = "FUNCTION_BLOCK FB1\n// BEGIN\n(* END_FUNCTION_BLOCK *)\nVAR\n x : INT;\n\
                         END_VAR\nBEGIN\nx := 1;\nEND_FUNCTION_BLOCK\n";
        assert_eq!(
            stub_of(commented).as_deref(),
            Some(
                "FUNCTION_BLOCK FB1\n// BEGIN\n(* END_FUNCTION_BLOCK *)\nVAR\n x : INT;\n\
                 END_VAR\nBEGIN\n  ;\nEND_FUNCTION_BLOCK\n"
            )
        );
        assert_eq!(stub_of("FUNCTION_BLOCK FB1\nVAR\nEND_VAR\n"), None);
    }

    fn edit(block: &str, text: &str) -> (String, sclbench_db::Edit) {
        let edit = sclbench_db::Edit {
            id: 1,
            folder: "00000001".into(),
            block: block.into(),
            text: Some(text.into()),
            base: String::new(),
            note: String::new(),
            at: String::new(),
        };
        (block.to_owned(), edit)
    }

    const DB: &str = "DATA_BLOCK DB 15\nTITLE =\n FB 10\nBEGIN\n   Run := TRUE;\n   \
        Count := 7;\n   Box.A := 1.0;\n   Box.B := TRUE;\n   Timer.PT := T#2S;\n   \
        Inner.X := 4;\n   Inner.Y := 5;\nEND_DATA_BLOCK\n";

    /// One row a case: the edit of FB10 and FB11 (a replacement in their
    /// text), the paths of DB15's lines left out.
    #[test]
    fn an_instance_db_keeps_the_values_its_fbs_edits_still_declare() {
        let symbols = BTreeMap::new();
        let cases: [(&str, &str, &str, &str, &[&str]); 8] = [
            // a static added, an initial value, a comment: nothing left out
            (
                "Count : INT := 3;",
                "Count : INT := 4; // more\n  New : REAL;",
                "",
                "",
                &[],
            ),
            ("Count : INT", "Count : DINT", "", "", &["Count"]),
            ("Count : INT := 3;", "", "", "", &["Count"]),
            // a member added to a STRUCT leaves its others; one retyped is left out
            ("    B : BOOL;", "    B : BOOL;\n    C : INT;", "", "", &[]),
            ("    A : REAL;", "    A : INT;", "", "", &["Box.A"]),
            ("Timer : SFB4", "Timer : SFB5", "", "", &["Timer.PT"]),
            // a multi-instance whose FB's edit renames a static
            ("", "", "Y : INT", "Z : INT", &["Inner.Y"]),
            ("", "", "Y : INT;", "Y : INT;\n  Z : INT;", &[]),
        ];
        for (from, to, inner_from, inner_to, dropped) in cases {
            let mut edits = Edits::new();
            if !from.is_empty() {
                edits.extend([edit("FB10", &FB.replacen(from, to, 1))]);
            }
            if !inner_from.is_empty() {
                edits.extend([edit("FB11", &INNER.replacen(inner_from, inner_to, 1))]);
            }
            let fbs = [("FB10", FB), ("FB11", INNER)].map(|(f, t)| (f.to_owned(), t.to_owned()));
            let interfaces = Interfaces::new(fbs.into_iter(), std::iter::empty(), &edits, &symbols);
            let (text, left) = interfaces.db_values(DB, Some("FB10"));
            assert_eq!(left, dropped, "{from} -> {to}, {inner_from} -> {inner_to}");
            for path in dropped {
                assert!(!text.contains(&format!("   {path} :=")), "{text}");
            }
            assert_eq!(text.lines().count(), DB.lines().count() - dropped.len());
        }
    }

    /// Without an edit changing declarations, nothing is parsed further and
    /// every DB is written as before.
    #[test]
    fn edits_not_changing_declarations_change_no_instance_db() {
        let symbols = BTreeMap::new();
        let edits = Edits::from([edit("FB10", &FB.replace("Count + 1", "Count + 2"))]);
        let fbs = [("FB10".to_owned(), FB.to_owned())];
        let interfaces = Interfaces::new(fbs.into_iter(), std::iter::empty(), &edits, &symbols);
        assert!(interfaces.changed().next().is_none());
        assert_eq!(
            interfaces.db_values(DB, Some("FB10")),
            (DB.to_owned(), vec![])
        );
    }

    /// UDT20 held by FB12 (a static, an IN_OUT), by global DB30 (an array
    /// of it in its STRUCT) and by DB31 (of the type itself); UDT21 holds
    /// UDT20 and DB32 is of UDT21; FC13 takes UDT20 as a parameter.
    const UDT20: &str = "TYPE UDT 20\nVERSION : 0.0\n\n  STRUCT \n   A : INT ;\n   \
        B : REAL ;\n   C : ARRAY[1..2] OF WORD ;\n  END_STRUCT ;\nEND_TYPE\n";
    const UDT21: &str = "TYPE UDT 21\n  STRUCT \n   Inner : UDT 20;\n   D : BOOL ;\n  \
        END_STRUCT ;\nEND_TYPE\n";
    const FB12: &str = "FUNCTION_BLOCK FB12\nVAR_IN_OUT\n  Io : UDT20;\nEND_VAR\nVAR\n  \
        Rec : UDT20;\n  N : INT;\nEND_VAR\nBEGIN\n  ;\nEND_FUNCTION_BLOCK\n";
    const FC13: &str = "FUNCTION FC13 : VOID\nVAR_INPUT\n  Rec : UDT20;\n  On : BOOL;\nEND_VAR\n\
        BEGIN\n  ;\nEND_FUNCTION\n";
    const DB17: &str = "DATA_BLOCK DB 17\nTITLE =\n FB 12\nBEGIN\n   Rec.A := 1;\n   \
        Rec.B := 2.000000e+00;\n   Rec.C[1] := W#16#1;\n   N := 3;\nEND_DATA_BLOCK\n";
    const DB30: &str = "DATA_BLOCK DB 30\nTITLE =\nVERSION : 0.0\n\n  STRUCT \n   \
        Recs : ARRAY  [1 .. 2 ] OF UDT 20;\n   Count : INT ;\n  END_STRUCT ;\nBEGIN\n   \
        Recs[1].A := 5;\n   Recs[1].C[2] := W#16#2;\n   Recs[2].B := 1.000000e+00;\n   \
        Count := 2;\nEND_DATA_BLOCK\n";
    const DB31: &str = "DATA_BLOCK DB 31\nTITLE =\n UDT 20\nBEGIN\n   A := 7;\n   \
        B := 0.000000e+00;\nEND_DATA_BLOCK\n";
    const DB32: &str = "DATA_BLOCK DB 32\nTITLE =\n UDT 21\nBEGIN\n   Inner.A := 7;\n   \
        Inner.B := 0.000000e+00;\n   D := TRUE;\nEND_DATA_BLOCK\n";

    fn udt_program(udt20: Option<&str>, fc13: Option<&str>) -> (Edits, Vec<(String, String)>) {
        let mut edits = Edits::new();
        edits.extend(udt20.map(|t| edit("UDT20", t)));
        edits.extend(fc13.map(|t| edit("FC13", t)));
        let sources = [
            ("UDT20", UDT20),
            ("UDT21", UDT21),
            ("FB12", FB12),
            ("FC13", FC13),
        ];
        let sources = sources.map(|(b, t)| (b.to_owned(), t.to_owned())).to_vec();
        (edits, sources)
    }

    /// One row a case: the edit of UDT20 (a replacement in its text), and
    /// for each DB the paths left out; the FB of DB17 is not edited.
    #[test]
    fn a_db_keeps_the_values_the_edit_of_its_udts_still_declares() {
        let symbols = BTreeMap::new();
        type Case<'c> = (&'c str, &'c str, [&'c [&'c str]; 4]);
        let cases: [Case; 4] = [
            // a member added, a comment: every value kept
            (
                "   D : BOOL ;\n",
                "   D : BOOL ; // pump\n   E : INT ;\n",
                [&[], &[], &[], &[]],
            ),
            (
                "   A : INT ;\n",
                "   A : DINT ;\n",
                [&["Rec.A"], &["Recs[1].A"], &["A"], &["Inner.A"]],
            ),
            (
                "   B : REAL ;\n",
                "",
                [&["Rec.B"], &["Recs[2].B"], &["B"], &["Inner.B"]],
            ),
            (
                "ARRAY[1..2] OF WORD",
                "ARRAY[1..3] OF WORD",
                [&["Rec.C[1]"], &["Recs[1].C[2]"], &[], &[]],
            ),
        ];
        for (from, to, dropped) in cases {
            let edited = UDT20.replacen(from, to, 1);
            let (edits, sources) = udt_program(Some(&edited), None);
            let interfaces =
                Interfaces::new(sources.into_iter(), std::iter::empty(), &edits, &symbols);
            let dbs = [
                (DB17, Some("FB12")),
                (DB30, None),
                (DB31, None),
                (DB32, None),
            ];
            for ((db, fb), dropped) in dbs.into_iter().zip(dropped) {
                let (text, left) = interfaces.db_values(db, fb);
                assert_eq!(left, dropped, "{from} -> {to}: {db}");
                assert_eq!(text.lines().count(), db.lines().count() - dropped.len());
            }
        }
    }

    /// The parameters of FB12 and FC13 laid out otherwise: by an edit of
    /// their own (a type, the order, a return type), or by one of UDT20
    /// that a parameter is of; a name, an initial value, a static: not.
    #[test]
    fn parameters_change_by_their_types_and_order_alone() {
        let symbols = BTreeMap::new();
        let cases: [(&str, &str, &str, bool); 7] = [
            ("FC13", "On : BOOL;", "Running : BOOL;", false),
            ("FC13", "On : BOOL;", "On : BOOL := TRUE;", false),
            ("FC13", "On : BOOL;", "On : INT;", true),
            ("FC13", ": VOID", ": INT", true),
            (
                "FC13",
                "  Rec : UDT20;\n  On : BOOL;",
                "  On : BOOL;\n  Rec : UDT20;",
                true,
            ),
            ("FB12", "  N : INT;", "  N : INT;\n  M : REAL;", false),
            ("UDT20", "   A : INT ;", "   A : DINT ;", true),
        ];
        for (block, from, to, changed) in cases {
            let source = if block == "FC13" {
                FC13
            } else if block == "FB12" {
                FB12
            } else {
                UDT20
            };
            let mut edits = Edits::new();
            edits.extend([edit(block, &source.replacen(from, to, 1))]);
            let (_, sources) = udt_program(None, None);
            let interfaces =
                Interfaces::new(sources.into_iter(), std::iter::empty(), &edits, &symbols);
            let at = if block == "FB12" { "FB12" } else { "FC13" };
            assert_eq!(
                interfaces.formals_changed(at),
                changed,
                "{block}: {from} -> {to}"
            );
            // the IN_OUT of FB12 is of UDT20 too
            if block == "UDT20" {
                assert!(interfaces.formals_changed("FB12"));
            }
        }
    }

    /// Where an edit starts to move a DB's variables, one row a case: the
    /// block edited, the replacement in its text, and for DB17 (of FB12),
    /// DB30 (a STRUCT of its own) and DB31 (of UDT20) the index of the
    /// first moved variable; an edit appending moves none (a view `AT`
    /// added neither), one of another type all.
    #[test]
    fn an_edit_moves_a_dbs_variables_from_the_first_it_lays_out_otherwise() {
        let symbols = BTreeMap::new();
        let from = |index| Some(Moves::From { index, count: 0 });
        type Case<'c> = (&'c str, &'c str, &'c str, [Option<Moves>; 3]);
        let cases: [Case; 9] = [
            (
                "UDT20",
                "   A : INT ;",
                "   A : DINT ;",
                [from(0), from(0), from(0)],
            ),
            (
                "UDT20",
                "   C : ARRAY[1..2] OF WORD ;",
                "   C : ARRAY[1..3] OF WORD ;",
                [from(0), from(0), from(2)],
            ),
            ("FB12", "  N : INT;", "  N : DINT;", [from(2), None, None]),
            ("FB12", "  N : INT;", "  M : INT;", [None, None, None]),
            // a view holds no bytes
            (
                "FB12",
                "  N : INT;",
                "  Rec_view AT Rec : ARRAY[1..5] OF WORD;\n  N : INT;",
                [None, None, None],
            ),
            (
                "FB12",
                "  N : INT;",
                "  N : INT;\n  M : REAL;",
                [None, None, None],
            ),
            (
                "DB30",
                "   Count : INT ;",
                "   Count : DINT ;",
                [None, from(1), None],
            ),
            (
                "DB30",
                "   Count : INT ;",
                "   Count : INT ;\n   More : INT ;",
                [None, None, None],
            ),
            (
                "DB30",
                "  STRUCT \n   Recs : ARRAY  [1 .. 2 ] OF UDT 20;\n   Count : INT ;\n  END_STRUCT ;\n",
                " UDT 20\n",
                [None, Some(Moves::Whole), None],
            ),
        ];
        for (block, old, new, want) in cases {
            let source = match block {
                "UDT20" => UDT20,
                "FB12" => FB12,
                _ => DB30,
            };
            let edited = source.replacen(old, new, 1);
            assert_ne!(edited, source, "{block}: {old}");
            let edits = Edits::from([edit(block, &edited)]);
            let (_, sources) = udt_program(None, None);
            let sources = sources.into_iter().filter(|(b, _)| b != "DB30");
            let interfaces = Interfaces::new(sources, std::iter::empty(), &edits, &symbols);
            let own = (block == "DB30").then_some(edited.as_str());
            let got = [
                interfaces.moves_db(DB17, None, Some("FB12")),
                interfaces.moves_db(DB30, own, None),
                interfaces.moves_db(DB31, None, None),
            ]
            .map(|moves| match moves {
                Some(Moves::From { index, .. }) => Some(Moves::From { index, count: 0 }),
                other => other,
            });
            assert_eq!(got, want, "{block}: {old} -> {new}");
        }
    }

    /// An instance DB's own edit is read as the DB it declares, not as the
    /// FB the project has it of: declared of another FB or with a STRUCT of
    /// its own, all of it moves, with or without an edit of a code block
    /// (`moves_db` saw FB12 on both sides and moved nothing). One row a
    /// case: the edited DB17, whether FB12 is edited too (a static
    /// appended), the move.
    #[test]
    fn an_instance_db_declared_of_another_type_moves_whole() {
        let symbols = BTreeMap::new();
        let own = "DATA_BLOCK DB 17\nTITLE =\n  STRUCT \n   N : INT ;\n  END_STRUCT ;\nBEGIN\n   \
            N := 3;\nEND_DATA_BLOCK\n";
        let values = DB17.replace("N := 3;", "N := 4;");
        let cases = [
            (
                DB17.replace(" FB 12\n", " FB 13\n"),
                false,
                Some(Moves::Whole),
            ),
            (
                DB17.replace(" FB 12\n", " FB 13\n"),
                true,
                Some(Moves::Whole),
            ),
            (own.to_owned(), false, Some(Moves::Whole)),
            (own.to_owned(), true, Some(Moves::Whole)),
            (values.clone(), false, None),
            (values, true, None),
        ];
        for (text, fb_edit, want) in cases {
            let mut edits = Edits::from([edit("DB17", &text)]);
            let (_, mut sources) = udt_program(None, None);
            if fb_edit {
                edits.extend([edit(
                    "FB12",
                    &FB12.replace("  N : INT;", "  N : INT;\n  M : INT;"),
                )]);
            } else {
                sources.clear();
            }
            let interfaces =
                Interfaces::new(sources.into_iter(), std::iter::empty(), &edits, &symbols);
            let moves = interfaces.moves_db(DB17, Some(&text), Some("FB12"));
            assert_eq!(moves, want, "{text} (FB12 edited: {fb_edit})");
        }
    }

    /// FB40, copied, as decoded: `Rec : UDT 20` and `Inner : FB 12` among
    /// its statics; FB50, copied, holds it. One row a case: the edit, the
    /// first moved variable of FB40's instance DB and the copies holding a
    /// multi-instance laid out otherwise, by its FB. Without FB40's
    /// declarations the build saw neither.
    #[test]
    fn a_copied_fb_moves_by_the_udts_and_multi_instances_it_holds() {
        const FB40: &str = "FUNCTION_BLOCK FB40\nVAR_INPUT\n   IN0 : INT;\nEND_VAR\nVAR\n   \
            STAT1 : UDT 20;\n   STAT2 : INT;\n   Inner : FB 12;\n   STAT4 : INT;\nEND_VAR\n\
            BEGIN\nEND_FUNCTION_BLOCK\n";
        const FB50: &str = "FUNCTION_BLOCK FB50\nVAR\n   Outer : FB 40;\nEND_VAR\nBEGIN\n\
            END_FUNCTION_BLOCK\n";
        const DB41: &str = "DATA_BLOCK DB 41\nTITLE =\n FB 40\nBEGIN\n   IN0 := 1;\n\
            END_DATA_BLOCK\n";
        let symbols = BTreeMap::new();
        type Case<'c> = (
            &'c str,
            &'c str,
            &'c str,
            Option<usize>,
            &'c [(&'c str, &'c str)],
        );
        let cases: [Case; 4] = [
            (
                "UDT20",
                "   A : INT ;",
                "   A : DINT ;",
                Some(1),
                &[("FB12", "FB40 (Inner)"), ("FB40", "FB50 (Outer)")],
            ),
            (
                "FB12",
                "  N : INT;",
                "  N : INT;\n  M : REAL;",
                Some(3),
                &[("FB12", "FB40 (Inner)"), ("FB40", "FB50 (Outer)")],
            ),
            ("FB12", "  N : INT;", "  Count : INT;", None, &[]),
            ("UDT20", "   A : INT ;", "   Speed : INT ;", None, &[]),
        ];
        for (block, old, new, from, held) in cases {
            let source = if block == "UDT20" { UDT20 } else { FB12 };
            let edits = Edits::from([edit(block, &source.replacen(old, new, 1))]);
            let (_, sources) = udt_program(None, None);
            let copies = [("FB40", FB40), ("FB50", FB50)].map(|(b, t)| (b.into(), t.into()));
            let interfaces =
                Interfaces::new(sources.into_iter(), copies.into_iter(), &edits, &symbols);
            let moves = interfaces.moves_db(DB41, None, Some("FB40"));
            let want = from.map(|index| Moves::From { index, count: 5 });
            assert_eq!(moves, want, "{block}: {old} -> {new}");
            let stale = interfaces.stale(
                &[],
                |_| true,
                &BTreeMap::new(),
                &BTreeMap::new(),
                &BTreeMap::new(),
            );
            let got: Vec<(String, Vec<String>)> =
                (stale.into_iter()).map(|s| (s.block, s.copied)).collect();
            let want: Vec<(String, Vec<String>)> = (held.iter())
                .map(|(b, c)| ((*b).to_owned(), vec![(*c).to_owned()]))
                .collect();
            assert_eq!(got, want, "{block}: {old} -> {new}");
        }
    }

    /// The copied blocks compiled against what an edit changes: the callers
    /// of FC13 whose parameter's UDT changed, the blocks naming UDT20 or
    /// UDT21 holding it, FB12's copied instance DB; a source is rebuilt,
    /// and a static added leaves FB12's callers as they are. A copy naming
    /// a DB whose variables move is stale by the bits its code reaches:
    /// OB1 below them is not, OB2 above them is, OB3 through a pointer is,
    /// OB4 reading a DB it does not show is; OB5 naming none is not.
    #[test]
    fn copied_blocks_against_a_changed_interface_are_stale() {
        let symbols = BTreeMap::new();
        let input = |block: &str, file: Option<&str>, needs: &[&str]| Input {
            block: block.to_owned(),
            file: file.map(str::to_owned),
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        };
        let inputs = [
            input("OB1", None, &["FC13", "DB17"]),
            input("OB2", None, &["DB17"]),
            input("OB3", None, &["DB17"]),
            input("OB4", None, &["DB17"]),
            input("OB5", None, &[]),
            input("FC14", Some("fc14.scl"), &["FC13"]),
            input("DB32", None, &["UDT21"]),
            input("DB17", None, &["FB12"]),
            input("OB35", None, &["FB12"]),
            input("DB30", Some("db30.awl"), &["UDT20"]),
            input("OB30", None, &["DB30"]),
        ];
        let instances = BTreeMap::from([("FB12".to_owned(), vec!["DB17".to_owned()])]);
        let copied = |i: &Input| i.file.is_none();
        let reach = |db: Option<u16>, bits: Option<std::ops::Range<usize>>, shown: &str| DbReach {
            db: db.map_or(InDb::NotKnown, InDb::Number),
            bits,
            shown: shown.to_owned(),
        };
        // DB17: Io a pointer at 0, Rec at 6, N at 18 (UDT20: 2 + 4 + 4 bytes)
        let reaches = BTreeMap::from([
            (
                "OB1".to_owned(),
                vec![reach(Some(17), Some(48..64), "DB17.DBW 6")],
            ),
            (
                "OB2".to_owned(),
                vec![
                    reach(Some(16), Some(144..160), "DB16.DBW 18"),
                    reach(Some(17), Some(144..160), "DB17.DBW 18"),
                ],
            ),
            (
                "OB3".to_owned(),
                vec![reach(Some(17), None, "P#DB17.DBX 6.0")],
            ),
            ("OB4".to_owned(), vec![reach(None, None, "DBW 8")]),
            ("OB5".to_owned(), vec![reach(None, None, "DBW 8")]),
        ]);
        let reaches: BTreeMap<String, Reading> = (reaches.into_iter())
            .map(|(block, reaches)| {
                let reading = Reading {
                    reaches,
                    ..Reading::default()
                };
                (block, reading)
            })
            .collect();
        let stale = |edits: &Edits| {
            let (_, sources) = udt_program(None, None);
            let interfaces =
                Interfaces::new(sources.into_iter(), std::iter::empty(), edits, &symbols);
            let at = |index: usize| [0, 6, 18][index] * 8;
            let moved: BTreeMap<String, MovedDb> = [(DB17, Some("FB12"), 17), (DB30, None, 30)]
                .into_iter()
                .filter_map(
                    |(text, fb, number)| match interfaces.moves_db(text, None, fb)? {
                        Moves::From { index, .. } => Some((number, at(index))),
                        Moves::Whole => Some((number, 0)),
                    },
                )
                .map(|(number, from)| {
                    let first = format!("V{from}");
                    (
                        format!("DB{number}"),
                        MovedDb {
                            number,
                            from,
                            first,
                        },
                    )
                })
                .collect();
            let found = interfaces.stale(&inputs, copied, &instances, &moved, &reaches);
            (found.into_iter())
                .map(|s| (s.block, s.copied))
                .collect::<Vec<_>>()
        };
        let of = |pairs: &[(&str, &[&str])]| -> Vec<(String, Vec<String>)> {
            (pairs.iter())
                .map(|(b, c)| (b.to_string(), c.iter().map(|c| c.to_string()).collect()))
                .collect()
        };
        let pointer = "OB3 (P#DB17.DBX 6.0: an address the code computes or passes on)";
        let unseen = "OB4 (DBW 8: a DB the code does not show)";
        let retyped = UDT20.replacen("   A : INT ;", "   A : DINT ;", 1);
        assert_eq!(
            stale(&Edits::from([edit("UDT20", &retyped)])),
            of(&[
                ("FB12", &["DB17", "OB35"]),
                ("FC13", &["OB1"]),
                ("UDT21", &["DB32"]),
                (
                    "DB17",
                    &[
                        "OB1 (DB17.DBW 6)",
                        "OB2 (DB17.DBW 18)",
                        pointer,
                        unseen,
                        "DB17"
                    ]
                ),
                ("DB30", &["OB30 (no code to read its addresses from)"]),
            ])
        );
        let added = FB12.replacen("  N : INT;", "  N : INT;\n  M : REAL;", 1);
        assert_eq!(
            stale(&Edits::from([edit("FB12", &added)])),
            of(&[("FB12", &["DB17"])])
        );
        // a static retyped moves those after it: OB1 reads below, DB16 is another
        let retyped = FB12.replacen("  N : INT;", "  N : DINT;", 1);
        assert_eq!(
            stale(&Edits::from([edit("FB12", &retyped)])),
            of(&[
                ("FB12", &["DB17"]),
                ("DB17", &["OB2 (DB17.DBW 18)", pointer, unseen, "DB17"]),
            ])
        );
        let renamed = FC13.replacen("On : BOOL", "Running : BOOL", 1);
        assert!(stale(&Edits::from([edit("FC13", &renamed)])).is_empty());
    }

    /// The hits of a copy: the addresses at or past the first bit moved, the
    /// ones the code does not show; four shown, the others counted.
    #[test]
    fn a_copy_hits_what_moves_and_what_it_does_not_show() {
        let moved = MovedDb {
            number: 220,
            from: 6 * 8,
            first: "Stat".into(),
        };
        let at = |byte: usize, bits: usize| DbReach {
            db: InDb::Number(220),
            bits: Some(byte * 8..byte * 8 + bits),
            shown: format!("DB220.DB{byte}"),
        };
        let cases: [(Vec<DbReach>, &str); 5] = [
            (vec![at(2, 1), at(4, 16)], ""),
            (vec![at(4, 32), at(4, 16)], "DB220.DB4"),
            (vec![at(6, 1), at(6, 1)], "DB220.DB6"),
            (
                vec![DbReach {
                    db: InDb::NotKnown,
                    bits: None,
                    shown: "DBW 8".into(),
                }],
                "DBW 8: a DB the code does not show",
            ),
            (
                (6..12).map(|byte| at(byte, 8)).collect(),
                "DB220.DB6, DB220.DB7, DB220.DB8, DB220.DB9, 2 more",
            ),
        ];
        for (reaches, want) in cases {
            assert_eq!(moved.hits(&reaches), want);
        }
        assert_eq!(
            moved.against(),
            "its variables, which the edit moves from Stat (byte 6.0) on"
        );
    }
}
