//! The project tree on the left, as SIMATIC Manager draws it: the project,
//! its stations and CPUs, each S7 program with its Sources, Blocks (folded
//! by type) and Symbols. This module is the tree as data: built from what
//! the project holds ([`read`]), the rows shown under the fold state and the
//! filter, the keyboard's steps ([`nav`]); [`panel`] draws it.

pub mod highlight;
pub mod icons;
pub mod nav;
pub mod panel;
pub mod read;
pub mod source;
pub mod symbols;

use sclbench_cli::project::view::{Language, NameRow, ProjectView, Status};
use sclbench_cli::report::pipeline::Badge;
use sclbench_s7p::BlockType;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// A block of the project: its program and its place among the program's
/// entries, which do not change while the window is open.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockKey {
    pub program: usize,
    pub entry: usize,
}

/// A source: its program among [`ProjectInfo::programs`] and its place in
/// that program's list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SourceKey {
    pub program: usize,
    pub source: usize,
}

/// What the tree shows of a project.
#[derive(Clone, Debug, Default)]
pub struct ProjectInfo {
    pub name: String,
    pub programs: Vec<ProgramInfo>,
}

/// One S7 program, or a block folder no program claims.
#[derive(Clone, Debug)]
pub struct ProgramInfo {
    /// Stable over sessions, for the fold state: `s7-7`, `bf-0000000e`.
    pub id: String,
    pub name: String,
    pub placement: Option<(String, String)>,
    /// The program's block folder among the project view's programs.
    pub view: Option<usize>,
    /// The block folder's own name (`Blocks`).
    pub blocks_name: String,
    pub blocks: Vec<BlockInfo>,
    pub sources: SourceList,
}

#[derive(Clone, Debug)]
pub struct BlockInfo {
    pub key: BlockKey,
    pub kind: BlockType,
    /// `FB10`.
    pub name: String,
    pub symbol: Option<String>,
    pub language: Language,
}

#[derive(Clone, Debug)]
pub enum SourceList {
    Listed(Vec<SourceInfo>),
    /// Why there is no list: the folder greys with this as its tooltip.
    Missing(String),
}

#[derive(Clone, Debug)]
pub struct SourceInfo {
    pub name: String,
    /// The file, relative to the project folder.
    pub path: PathBuf,
    /// `SCL`, `AWL`, ...
    pub extension: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Project,
    Station,
    Cpu,
    Program,
    Sources,
    Blocks,
    Group(BlockType),
    Block(BlockKey),
    Source(SourceKey),
    /// The symbol table of the project view's program.
    Symbols(Option<usize>),
}

impl NodeKind {
    fn folder(self) -> bool {
        !matches!(
            self,
            NodeKind::Block(_) | NodeKind::Source(_) | NodeKind::Symbols(_)
        )
    }

    /// Open the first time a project is shown.
    fn open_at_first(self) -> bool {
        matches!(
            self,
            NodeKind::Project
                | NodeKind::Station
                | NodeKind::Cpu
                | NodeKind::Program
                | NodeKind::Blocks
        )
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub label: String,
    /// A block's symbol.
    pub detail: Option<String>,
    /// A block's or source's language.
    pub tag: Option<String>,
    /// Why a folder is greyed.
    pub greyed: Option<String>,
    pub children: Vec<Node>,
}

impl Node {
    fn new(id: String, kind: NodeKind, label: impl Into<String>) -> Self {
        Node {
            id,
            kind,
            label: label.into(),
            detail: None,
            tag: None,
            greyed: None,
            children: Vec::new(),
        }
    }
}

/// The order of the block folders: as SIMATIC Manager sorts its Blocks.
const GROUPS: [BlockType; 8] = [
    BlockType::Ob,
    BlockType::Fb,
    BlockType::Fc,
    BlockType::Db,
    BlockType::Udt,
    BlockType::Vat,
    BlockType::Sfb,
    BlockType::Sfc,
];

/// The tree of `info`: the project, under it the stations with their CPUs
/// and programs, then the programs placed nowhere.
pub fn build(info: &ProjectInfo) -> Node {
    let mut root = Node::new("project".into(), NodeKind::Project, &info.name);
    let mut stations: Vec<Node> = Vec::new();
    let mut loose = Vec::new();
    for (ix, program) in info.programs.iter().enumerate() {
        let node = program_node(ix, program);
        let Some((station, cpu)) = &program.placement else {
            loose.push(node);
            continue;
        };
        let s = match stations.iter().position(|n| &n.label == station) {
            Some(s) => s,
            None => {
                let id = format!("st-{}", stations.len());
                stations.push(Node::new(id, NodeKind::Station, station));
                stations.len() - 1
            }
        };
        let cpus = &mut stations[s].children;
        let c = match cpus.iter().position(|n| &n.label == cpu) {
            Some(c) => c,
            None => {
                let id = format!("cpu-{s}-{}", cpus.len());
                cpus.push(Node::new(id, NodeKind::Cpu, cpu));
                cpus.len() - 1
            }
        };
        cpus[c].children.push(node);
    }
    root.children.extend(stations);
    root.children.extend(loose);
    root
}

fn program_node(ix: usize, program: &ProgramInfo) -> Node {
    let id = &program.id;
    let mut node = Node::new(format!("pg-{id}"), NodeKind::Program, &program.name);
    node.children.push(sources_node(ix, program));
    let mut blocks = Node::new(format!("bl-{id}"), NodeKind::Blocks, &program.blocks_name);
    if program.view.is_none() {
        blocks.greyed = Some("this program has no block folder in the project".into());
    }
    blocks.children = block_groups(id, &program.blocks);
    node.children.push(blocks);
    let mut symbols = Node::new(
        format!("sy-{id}"),
        NodeKind::Symbols(program.view),
        "Symbols",
    );
    if program.view.is_none() {
        symbols.greyed = Some("the symbols are read with the program's blocks".into());
    }
    node.children.push(symbols);
    node
}

fn sources_node(ix: usize, program: &ProgramInfo) -> Node {
    let mut node = Node::new(format!("src-{}", program.id), NodeKind::Sources, "Sources");
    match &program.sources {
        SourceList::Missing(why) => node.greyed = Some(why.clone()),
        SourceList::Listed(sources) if sources.is_empty() => {
            node.greyed = Some("the program's source folder is empty".into());
        }
        SourceList::Listed(sources) => {
            node.children = sources
                .iter()
                .enumerate()
                .map(|(source, s)| {
                    let key = SourceKey {
                        program: ix,
                        source,
                    };
                    let id = format!("s-{}-{source}", program.id);
                    let mut leaf = Node::new(id, NodeKind::Source(key), &s.name);
                    leaf.tag = Some(source_language(&s.extension).to_owned());
                    leaf
                })
                .collect();
        }
    }
    node
}

/// The blocks folded by type, in [`GROUPS`] order and any other type after.
fn block_groups(program: &str, blocks: &[BlockInfo]) -> Vec<Node> {
    let mut kinds: Vec<BlockType> = Vec::new();
    for block in blocks {
        if !kinds.contains(&block.kind) {
            kinds.push(block.kind);
        }
    }
    let rank = |kind: &BlockType| {
        GROUPS
            .iter()
            .position(|k| k == kind)
            .unwrap_or(GROUPS.len())
    };
    kinds.sort_by_key(rank);
    kinds
        .into_iter()
        .map(|kind| {
            let label = group_label(kind);
            let mut group = Node::new(format!("gr-{program}-{kind}"), NodeKind::Group(kind), label);
            group.children = (blocks.iter().filter(|b| b.kind == kind))
                .map(|b| {
                    let id = format!("b-{}-{}", b.key.program, b.key.entry);
                    let mut leaf = Node::new(id, NodeKind::Block(b.key), &b.name);
                    leaf.detail = b.symbol.clone();
                    leaf.tag = Some(language_label(b.language));
                    leaf
                })
                .collect();
            group
        })
        .collect()
}

fn group_label(kind: BlockType) -> String {
    match kind {
        BlockType::Sfb | BlockType::Sfc => format!("{kind} stubs"),
        kind => kind.to_string(),
    }
}

/// What a source is written in, by its file's extension.
pub fn source_language(extension: &str) -> &'static str {
    match extension {
        "SCL" => "SCL",
        "AWL" => "STL",
        "GR7" => "GRAPH",
        "INP" => "SCL",
        _ => "other",
    }
}

pub fn language_label(language: Language) -> String {
    match language {
        Language::Scl => "SCL".to_owned(),
        Language::Stl => "STL".to_owned(),
        Language::Db => "DB".to_owned(),
        // LAD and FBD are shown by their code, as before they had a name.
        Language::Lad | Language::Fbd | Language::Other(_) => {
            format!("language {}", language.code())
        }
    }
}

/// The filter text over the tree: block names as written without spaces
/// (`fb 10` finds `FB10`), symbols and source names by any part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    text: String,
    compact: String,
}

impl Query {
    pub fn new(text: &str) -> Self {
        let text = text.trim().to_lowercase();
        let compact = text.split_whitespace().collect();
        Query { text, compact }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Whether `text` (a symbol, a comment, a type) holds the query.
    pub fn finds(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.text)
    }

    /// Whether `text` holds the query with the spaces of both left out:
    /// a block name, an address (`m10` finds `M 10.3`).
    pub fn finds_compact(&self, text: &str) -> bool {
        let text: String = text.split_whitespace().collect();
        text.to_lowercase().contains(&self.compact)
    }

    fn matches(&self, node: &Node) -> bool {
        match node.kind {
            NodeKind::Block(_) => {
                self.finds_compact(&node.label)
                    || node.detail.as_deref().is_some_and(|s| self.finds(s))
            }
            NodeKind::Source(_) => self.finds(&node.label),
            _ => false,
        }
    }
}

/// One line of the tree as shown.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub kind: NodeKind,
    pub depth: usize,
    pub label: String,
    pub detail: Option<String>,
    pub tag: Option<String>,
    pub greyed: Option<String>,
    /// How many blocks or sources a folder shows.
    pub count: Option<usize>,
    pub folder: bool,
    pub open: bool,
    /// The row of the folder it is in.
    pub parent: Option<usize>,
}

/// The rows of `root` under the fold state `open` and the filter `query`.
/// A filter shows the blocks and sources it finds with every folder on the
/// way to them open, and the Symbols of each program, which it filters too.
pub fn rows(root: &Node, open: &BTreeSet<String>, query: &Query) -> Vec<Row> {
    let mut out = Vec::new();
    push_rows(root, 0, None, open, query, &mut out);
    out
}

fn push_rows(
    node: &Node,
    depth: usize,
    parent: Option<usize>,
    open: &BTreeSet<String>,
    query: &Query,
    out: &mut Vec<Row>,
) -> bool {
    let folder = node.kind.folder();
    let shown_alone = !folder && (query.is_empty() || query.matches(node));
    let shown_alone = shown_alone || matches!(node.kind, NodeKind::Symbols(_) | NodeKind::Project);
    let is_open = folder && (!query.is_empty() || open.contains(&node.id));
    let at = out.len();
    out.push(Row {
        id: node.id.clone(),
        kind: node.kind,
        depth,
        label: node.label.clone(),
        detail: node.detail.clone(),
        tag: node.tag.clone(),
        greyed: node.greyed.clone(),
        count: count(node, query),
        // an empty folder (no sources) has nothing to unfold
        folder: folder && !node.children.is_empty(),
        open: is_open,
        parent,
    });
    let mut any = false;
    for child in &node.children {
        let before = out.len();
        let shown = push_rows(child, depth + 1, Some(at), open, query, out);
        any |= shown;
        if !is_open {
            out.truncate(before);
        }
    }
    let shown = shown_alone || any || (folder && query.is_empty());
    if !shown {
        out.truncate(at);
    }
    shown
}

/// The blocks or sources a folder holds (under the filter); none for the
/// folders above a program.
fn count(node: &Node, query: &Query) -> Option<usize> {
    let leaves = |node: &Node| {
        node.children
            .iter()
            .filter(|c| query.is_empty() || query.matches(c))
            .count()
    };
    match node.kind {
        NodeKind::Group(_) | NodeKind::Sources => Some(leaves(node)),
        NodeKind::Blocks => Some(node.children.iter().map(leaves).sum()),
        _ => None,
    }
}

/// The folders open the first time a project is shown.
pub fn first_open(root: &Node) -> BTreeSet<String> {
    let mut open = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind.open_at_first() {
            open.insert(node.id.clone());
        }
        stack.extend(&node.children);
    }
    open
}

/// The ids of the folders on the way to node `id`, outermost first.
pub fn path_to(root: &Node, id: &str) -> Option<Vec<String>> {
    if root.id == id {
        return Some(Vec::new());
    }
    root.children.iter().find_map(|child| {
        let mut path = path_to(child, id)?;
        path.insert(0, root.id.clone());
        Some(path)
    })
}

/// Block `name` (`FB10`, any case) of the program with id `program`.
pub fn locate(project: &ProjectView, program: &str, name: &str) -> Option<BlockKey> {
    let (ix, view) = project
        .programs
        .iter()
        .enumerate()
        .find(|(_, p)| p.id() == program)?;
    let entry = view.entry_index(name)?;
    Some(BlockKey { program: ix, entry })
}

pub fn block_id(key: BlockKey) -> String {
    format!("b-{}-{}", key.program, key.entry)
}

/// The fold state as remembered per store: a version word, then the open
/// folders' ids (no id holds a space).
pub fn encode_open(open: &BTreeSet<String>) -> String {
    let mut text = String::from("v1");
    for id in open {
        text.push(' ');
        text.push_str(id);
    }
    text
}

pub fn decode_open(text: &str) -> Option<BTreeSet<String>> {
    let mut words = text.split_whitespace();
    (words.next()? == "v1").then(|| words.map(str::to_owned).collect())
}

/// The block "jump to block" opens for `text`: one named so (`fb10`,
/// `FB 10`), else one whose symbol is so, else the first whose name or
/// symbol holds it.
pub fn jump_target(info: &ProjectInfo, text: &str) -> Option<BlockKey> {
    let query = Query::new(text);
    if query.is_empty() {
        return None;
    }
    let blocks = || info.programs.iter().flat_map(|p| &p.blocks);
    let symbol_is = |b: &BlockInfo| {
        b.symbol
            .as_ref()
            .is_some_and(|s| s.to_lowercase() == query.text)
    };
    blocks()
        .find(|b| b.name.to_lowercase() == query.compact)
        .or_else(|| blocks().find(|b| symbol_is(b)))
        .or_else(|| {
            blocks().find(|b| {
                query.finds_compact(&b.name) || b.symbol.as_deref().is_some_and(|s| query.finds(s))
            })
        })
        .map(|b| b.key)
}

/// The proposals waiting, by block folder and block (`SYMBOLS` for the
/// symbol table).
pub fn proposal_counts(rows: &[NameRow]) -> HashMap<(String, String), usize> {
    let mut counts = HashMap::new();
    for row in rows {
        *counts
            .entry((row.var.program.clone(), row.var.block.clone()))
            .or_default() += 1;
    }
    counts
}

/// What the lifter made of a block, as its dot shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiftMark {
    Waiting,
    Lifted,
    Unsupported,
    Native,
}

impl LiftMark {
    /// None for a block that is not for the lifter.
    pub fn of(status: Option<&Status>) -> Option<Self> {
        match status {
            None => Some(LiftMark::Waiting),
            Some(Status::Lifted(_)) => Some(LiftMark::Lifted),
            Some(Status::Unsupported(_)) => Some(LiftMark::Unsupported),
            Some(Status::Native) => Some(LiftMark::Native),
            Some(Status::Other) => None,
        }
    }
}

/// What a block row shows beside its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockMarks {
    pub lift: Option<LiftMark>,
    /// The worst of the block's build, import and verify.
    pub badge: Badge,
    /// The name proposals waiting for its variables.
    pub proposals: usize,
}

impl Default for BlockMarks {
    fn default() -> Self {
        BlockMarks {
            lift: None,
            badge: Badge::None,
            proposals: 0,
        }
    }
}

/// The marks of every block, by the project view's program and entry, and
/// the proposals waiting for each program's symbol table.
#[derive(Clone, Debug, Default)]
pub struct Marks {
    pub blocks: Vec<Vec<BlockMarks>>,
    pub symbols: Vec<usize>,
}

impl Marks {
    pub fn block(&self, key: BlockKey) -> BlockMarks {
        (self.blocks.get(key.program))
            .and_then(|p| p.get(key.entry))
            .copied()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
