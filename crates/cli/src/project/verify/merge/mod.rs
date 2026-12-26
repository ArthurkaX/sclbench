//! `sclbench merge`: inspect and record per-block merge decisions between
//! the stored upload and offline STEP 7 projects in a `.sclb`.

pub mod verify;

use super::super::{
    core::naming::Names,
    core::subblocks::code_subblock,
    db::known_blocks::known_blocks,
    interfaces::{block_interface, declaration_texts, udt_texts_for_project},
    reconcile::{Entry, Kind, Reconciled, compute_projects},
};
use crate::exit::Failure;
use sclbench_db::{MergeChoice, MergeDecision, NewMergeDecision, OriginalKind, Store};
use sclbench_mc7::{BlockKind, CallTarget, DbOrigin, InstrKind, Operand};
use sclbench_s7p::{Block, BlockType, Files, Project};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

pub mod view;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Offline,
    Upload,
}

impl Side {
    fn label(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Upload => "upload",
        }
    }
}

/// Resolved merge state for a single block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Decided { choice: MergeChoice, reason: String },
    Stale { choice: MergeChoice, reason: String },
    Default(MergeChoice),
    Undecided,
}

impl Resolved {
    fn effective_side(&self) -> Option<Side> {
        let choice = match self {
            Self::Decided { choice, .. } | Self::Default(choice) => *choice,
            Self::Stale { .. } | Self::Undecided => return None,
        };
        choice_side(choice)
    }

    fn status_label(&self) -> String {
        match self {
            Self::Decided { choice, .. } => format!("decided: {choice}"),
            Self::Stale { choice, .. } => format!("stale: {choice}"),
            Self::Default(choice) => format!("default: {choice}"),
            Self::Undecided => "undecided".to_owned(),
        }
    }

    /// Whether this state keeps `merge build` from running.
    pub fn is_blocking(&self, kind: Kind) -> bool {
        matches!(self, Self::Stale { .. })
            || (matches!(self, Self::Undecided)
                && matches!(
                    kind,
                    Kind::CodeDiffers | Kind::InterfaceEqual | Kind::DbLayout
                ))
    }
}

fn choice_side(choice: MergeChoice) -> Option<Side> {
    match choice {
        MergeChoice::Offline => Some(Side::Offline),
        MergeChoice::Upload => Some(Side::Upload),
        MergeChoice::MergedDb | MergeChoice::Drop => None,
    }
}

fn default_choice(kind: Kind) -> Option<MergeChoice> {
    match kind {
        Kind::CodeEqual | Kind::DbEqual | Kind::UdtOffline => Some(MergeChoice::Offline),
        Kind::DbValues => Some(MergeChoice::MergedDb),
        Kind::OnlyUpload => Some(MergeChoice::Upload),
        Kind::OnlyOffline => Some(MergeChoice::Drop),
        Kind::CodeDiffers | Kind::InterfaceEqual | Kind::DbLayout => None,
    }
}

/// The choices `merge set` takes for a block of class `kind`.
pub fn allowed_choices(kind: Kind) -> Vec<MergeChoice> {
    [
        MergeChoice::Offline,
        MergeChoice::Upload,
        MergeChoice::MergedDb,
        MergeChoice::Drop,
    ]
    .into_iter()
    .filter(|c| choice_allowed(kind, *c))
    .collect()
}

fn choice_allowed(kind: Kind, choice: MergeChoice) -> bool {
    match kind {
        Kind::CodeEqual
        | Kind::DbEqual
        | Kind::CodeDiffers
        | Kind::InterfaceEqual
        | Kind::DbLayout => {
            matches!(choice, MergeChoice::Offline | MergeChoice::Upload)
        }
        Kind::DbValues => matches!(
            choice,
            MergeChoice::MergedDb | MergeChoice::Offline | MergeChoice::Upload
        ),
        Kind::OnlyUpload => matches!(choice, MergeChoice::Upload | MergeChoice::Drop),
        Kind::OnlyOffline | Kind::UdtOffline => {
            matches!(choice, MergeChoice::Offline | MergeChoice::Drop)
        }
    }
}

fn resolve_entry(entry: &Entry, stored: Option<&MergeDecision>) -> Resolved {
    resolve(
        entry.kind(),
        [entry.offline_hash(), entry.upload_hash()],
        stored,
    )
}

/// A block's state from its class, the hashes of its two sides and its stored decision.
fn resolve(kind: Kind, hashes: [&str; 2], stored: Option<&MergeDecision>) -> Resolved {
    if let Some(d) = stored {
        // a class can change while both blocks stay (the comparer's rules), and `merge set`
        // checked the choice against the class of its day
        let stale = d.offline_hash != hashes[0]
            || d.upload_hash != hashes[1]
            || !choice_allowed(kind, d.choice);
        return if stale {
            Resolved::Stale {
                choice: d.choice,
                reason: d.reason.clone(),
            }
        } else {
            Resolved::Decided {
                choice: d.choice,
                reason: d.reason.clone(),
            }
        };
    }
    match default_choice(kind) {
        Some(c) => Resolved::Default(c),
        None => Resolved::Undecided,
    }
}

struct LoadedMerge {
    store: Store,
    reconciled: Reconciled,
    offline: Project,
    upload: Project,
    offline_label: String,
    upload_label: String,
}

fn open_reconciled(
    store_path: &Path,
    folder: Option<&str>,
    offline_folder: Option<&str>,
    with_details: bool,
) -> Result<LoadedMerge, Failure> {
    let store = Store::open(store_path).map_err(|e| Failure::input(e.to_string()))?;
    let upl_files = store
        .step7_files()
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| {
            Failure::input(format!(
                "{}: holds no upload STEP 7 project (import --step7 DIR)",
                store_path.display()
            ))
        })?;
    let off_files = store
        .step7_offline_files()
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| {
            Failure::input(format!(
                "{}: holds no offline STEP 7 project (import --step7 DIR --role offline)",
                store_path.display()
            ))
        })?;
    let origs = store
        .originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    let label_of = |kind: OriginalKind, fallback: &str| -> String {
        origs
            .iter()
            .find(|o| o.kind == kind)
            .and_then(|o| Path::new(&o.imported_from).file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| fallback.to_owned())
    };
    let offline_label = label_of(OriginalKind::Step7Offline, "offline");
    let upload_label = label_of(OriginalKind::Step7Project, "upload");

    let off_proj = Project::from_files(Files::Stored {
        label: store_path.to_owned(),
        files: Arc::new(off_files),
    })
    .map_err(|e| Failure::diagnostics(e.to_string()))?;
    let upl_proj = Project::from_files(Files::Stored {
        label: store_path.to_owned(),
        files: Arc::new(upl_files),
    })
    .map_err(|e| Failure::diagnostics(e.to_string()))?;

    let reconciled = compute_projects(&off_proj, &upl_proj, offline_folder, folder, with_details)?;
    Ok(LoadedMerge {
        store,
        reconciled,
        offline: off_proj,
        upload: upl_proj,
        offline_label,
        upload_label,
    })
}

pub(crate) struct ReadyMerge {
    reconciled: Reconciled,
    offline: Project,
    upload: Project,
    choices: BTreeMap<String, MergeChoice>,
    info: Vec<String>,
}

impl ReadyMerge {
    pub(crate) fn reconciled(&self) -> &Reconciled {
        &self.reconciled
    }

    pub(crate) fn offline(&self) -> &Project {
        &self.offline
    }

    pub(crate) fn upload(&self) -> &Project {
        &self.upload
    }

    pub(crate) fn choice(&self, block: &str) -> Result<MergeChoice, Failure> {
        self.choices.get(block).copied().ok_or_else(|| {
            Failure::diagnostics(format!("internal error: missing choice for {block}"))
        })
    }

    pub(crate) fn info(&self) -> &[String] {
        &self.info
    }
}

pub(crate) fn load_ready(
    store_path: &Path,
    folder: Option<&str>,
    offline_folder: Option<&str>,
) -> Result<ReadyMerge, Failure> {
    let loaded = open_reconciled(store_path, folder, offline_folder, false)?;
    let stored = stored_map(&loaded.store, loaded.reconciled.new_folder())?;
    let mut problems = Vec::new();
    let mut effective = BTreeMap::new();
    let mut choices = BTreeMap::new();
    for entry in loaded.reconciled.entries() {
        let res = resolve_entry(entry, stored.get(entry.name()));
        effective.insert(entry.name().to_owned(), res.effective_side());
        match &res {
            Resolved::Decided { choice, .. } | Resolved::Default(choice) => {
                choices.insert(entry.name().to_owned(), *choice);
            }
            Resolved::Stale { choice, .. } => {
                problems.push(format!("{}: stale decision ({choice})", entry.name()));
            }
            Resolved::Undecided if res.is_blocking(entry.kind()) => {
                problems.push(format!(
                    "{}: undecided ({})",
                    entry.name(),
                    entry.kind().label()
                ));
            }
            Resolved::Undecided => {}
        }
    }
    problems.extend(coupling_conflicts(&loaded.reconciled, &effective));
    let audit = audit_loaded(&loaded, &stored)?;
    problems.extend(audit.conflicts);
    if !problems.is_empty() {
        let preview: Vec<_> = problems.iter().take(10).cloned().collect();
        let more = problems.len().saturating_sub(preview.len());
        let suffix = if more > 0 {
            format!(" (+{more} more)")
        } else {
            String::new()
        };
        return Err(Failure::input(format!(
            "merge is not ready ({} issues{}): {}",
            problems.len(),
            suffix,
            preview.join("; ")
        )));
    }
    let info = if audit.unreferenced_upload.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "info\tadded from upload, unreferenced in merged project: {}",
            audit.unreferenced_upload.join(", ")
        )]
    };
    Ok(ReadyMerge {
        reconciled: loaded.reconciled,
        offline: loaded.offline,
        upload: loaded.upload,
        choices,
        info,
    })
}

struct DepAudit {
    conflicts: Vec<String>,
    unreferenced_upload: Vec<String>,
}

fn audit_loaded(
    loaded: &LoadedMerge,
    stored: &BTreeMap<String, MergeDecision>,
) -> Result<DepAudit, Failure> {
    let off_folder = loaded.reconciled.orig_folder();
    let upl_folder = loaded.reconciled.new_folder();
    let off_blocks = loaded
        .offline
        .blocks(Some(off_folder))
        .map_err(|e| Failure::diagnostics(e.to_string()))?;
    let upl_blocks = loaded
        .upload
        .blocks(Some(upl_folder))
        .map_err(|e| Failure::diagnostics(e.to_string()))?;
    let off_udts = udt_texts_for_project(&loaded.offline, Some(off_folder), None)?;
    let upl_udts = udt_texts_for_project(&loaded.upload, Some(upl_folder), None)?;
    let off_deps = block_dependencies(&off_blocks, &off_udts);
    let upl_deps = block_dependencies(&upl_blocks, &upl_udts);
    let mut audit = audit_dependencies(&loaded.reconciled, stored, &off_deps, &upl_deps);
    audit.conflicts.extend(udt_db_conflicts(
        &loaded.reconciled,
        stored,
        &off_blocks,
        &upl_blocks,
        &off_udts,
        &upl_udts,
    ));
    audit.conflicts.extend(db_kind_conflicts(
        &loaded.reconciled,
        stored,
        &off_blocks,
        &upl_blocks,
    ));
    Ok(audit)
}

/// A DB of another kind or origin cannot replace the offline DB under the
/// same number: an uploaded global DB does not replace an offline instance
/// DB (and a DB of a UDT does not replace a STRUCT, or an instance DB of
/// another FB or SFB). The import compiles before it drops, so the removal
/// cannot be ordered first and status/build report the change as a conflict.
fn db_kind_conflicts(
    reconciled: &Reconciled,
    stored: &BTreeMap<String, MergeDecision>,
    off_blocks: &[Block],
    upl_blocks: &[Block],
) -> Vec<String> {
    fn block<'a>(blocks: &'a [Block], name: &str) -> Option<&'a Block> {
        blocks
            .iter()
            .find(|b| format!("{}{}", b.kind, b.number) == name)
    }
    let origin = |blocks: &[Block], name: &str| {
        block(blocks, name)
            .and_then(code_subblock)
            .and_then(|s| sclbench_mc7::db_origin(&s.interface))
            .unwrap_or(DbOrigin::Global)
    };
    let kind = |o: DbOrigin| match o {
        DbOrigin::Global => "global",
        DbOrigin::Fb(_) | DbOrigin::Sfb(_) => "instance",
        DbOrigin::Udt(_) => "UDT-typed",
    };
    let describe = |o: DbOrigin| match o {
        DbOrigin::Global => "global".to_owned(),
        DbOrigin::Fb(n) => format!("instance of FB{n}"),
        DbOrigin::Sfb(n) => format!("instance of SFB{n}"),
        DbOrigin::Udt(n) => format!("UDT-typed (UDT{n})"),
    };
    let mut out = Vec::new();
    for entry in reconciled.entries() {
        let name = entry.name();
        if !name.starts_with("DB") || entry.offline().is_none() || entry.upload().is_none() {
            continue;
        }
        let res = resolve_entry(entry, stored.get(name));
        let upload_replaces = match &res {
            Resolved::Decided { choice, .. }
            | Resolved::Stale { choice, .. }
            | Resolved::Default(choice) => *choice == MergeChoice::Upload,
            // an undecided DB layout is reported with its cause as well
            Resolved::Undecided => entry.kind() == Kind::DbLayout,
        };
        if !upload_replaces {
            continue;
        }
        let (off, upl) = (origin(off_blocks, name), origin(upl_blocks, name));
        if off == upl {
            continue;
        }
        let (left, right) = match kind(off) != kind(upl) {
            true => (kind(off).to_owned(), kind(upl).to_owned()),
            false => (describe(off), describe(upl)),
        };
        out.push(format!(
            "database: {name}: DB kind differs: {left} vs {right} (offline vs upload cannot replace it under the same number; keep the offline block with `merge set ... --take offline {name}`)"
        ));
    }
    out
}

/// A DB typed by a UDT, taken from one side while the UDT is taken from the
/// other and the DB's layout differs from that UDT's: STEP 7 rejects the
/// source, so status and build name the pair as a conflict.
fn udt_db_conflicts(
    reconciled: &Reconciled,
    stored: &BTreeMap<String, MergeDecision>,
    off_blocks: &[Block],
    upl_blocks: &[Block],
    off_udts: &BTreeMap<u16, String>,
    upl_udts: &BTreeMap<u16, String>,
) -> Vec<String> {
    let mut by_name = BTreeMap::new();
    let mut side = BTreeMap::new();
    for entry in reconciled.entries() {
        let res = resolve_entry(entry, stored.get(entry.name()));
        let effective = res.effective_side().or_else(|| {
            matches!(res, Resolved::Default(MergeChoice::MergedDb)).then_some(Side::Offline)
        });
        by_name.insert(entry.name(), entry);
        side.insert(entry.name(), effective);
    }
    fn block<'a>(blocks: &'a [Block], name: &str) -> Option<&'a Block> {
        blocks
            .iter()
            .find(|b| format!("{}{}", b.kind, b.number) == name)
    }
    let mut out = Vec::new();
    for (name, entry) in &by_name {
        if entry.kind() == Kind::OnlyOffline || !name.starts_with("DB") {
            continue;
        }
        let Some(db_side) = side.get(name).copied().flatten() else {
            continue;
        };
        let db_blocks = match db_side {
            Side::Offline => off_blocks,
            Side::Upload => upl_blocks,
        };
        let Some(db_block) = block(db_blocks, name) else {
            continue;
        };
        let Some(code) = code_subblock(db_block) else {
            continue;
        };
        let Some(DbOrigin::Udt(udt)) = sclbench_mc7::db_origin(&code.interface) else {
            continue;
        };
        let udt_name = format!("UDT{udt}");
        let Some(udt_side) = side.get(udt_name.as_str()).copied().flatten() else {
            continue;
        };
        if udt_side == db_side {
            continue;
        }
        let (udt_texts, udt_blocks) = match udt_side {
            Side::Offline => (off_udts, off_blocks),
            Side::Upload => (upl_udts, upl_blocks),
        };
        let udt_text = udt_texts.get(&udt).cloned().or_else(|| {
            block(udt_blocks, &udt_name).and_then(crate::project::core::subblocks::declaration_text)
        });
        let differs = match udt_text {
            Some(text) => db_layout_differs(&code.interface, &text),
            None => true,
        };
        if differs {
            out.push(format!(
                "coupling: {name} ({}) is a DB of {udt_name} whose layout differs from the {udt_name} ({}) taken; take both from the same side (e.g. `merge set ... --take {} {udt_name} {name}`)",
                db_side.label(),
                udt_side.label(),
                db_side.label(),
            ));
        }
    }
    out
}

/// Whether a DB's declaration list differs from a UDT's declaration text
/// (names ignored).
fn db_layout_differs(ssbpart: &[u8], udt_text: &str) -> bool {
    let Some(db_decl) = sclbench_mc7::db_struct_declaration(ssbpart) else {
        return true;
    };
    !super::equivalence::db_udt_layouts_equal(&db_decl, udt_text)
}

fn audit_dependencies(
    reconciled: &Reconciled,
    stored: &BTreeMap<String, MergeDecision>,
    off_deps: &BTreeMap<String, BTreeSet<String>>,
    upl_deps: &BTreeMap<String, BTreeSet<String>>,
) -> DepAudit {
    let mut by_name: BTreeMap<&str, (&Entry, Option<MergeChoice>)> = BTreeMap::new();
    for entry in reconciled.entries() {
        let choice = match resolve_entry(entry, stored.get(entry.name())) {
            Resolved::Decided { choice, .. } | Resolved::Default(choice) => Some(choice),
            Resolved::Stale { .. } | Resolved::Undecided => None,
        };
        by_name.insert(entry.name(), (entry, choice));
    }

    let mut conflicts = Vec::new();
    let mut referenced = BTreeSet::new();
    for entry in reconciled.entries() {
        let Some(choice) = by_name.get(entry.name()).and_then(|(_, c)| *c) else {
            continue;
        };
        let Some(caller_side) = choice_side(choice)
            .or_else(|| matches!(choice, MergeChoice::MergedDb).then_some(Side::Offline))
        else {
            continue;
        };
        let deps = match caller_side {
            Side::Offline => off_deps.get(entry.name()),
            Side::Upload => upl_deps.get(entry.name()),
        };
        for dep in deps.into_iter().flatten() {
            referenced.insert(dep.clone());
            let Some((dep_entry, dep_choice)) = by_name.get(dep.as_str()).copied() else {
                continue;
            };
            let iface_differs = dep_entry.kind() == Kind::DbLayout
                || (dep_entry.kind() == Kind::CodeDiffers
                    && dep_entry.fields().contains(&"SSBPART"));
            if let Some(msg) = dependency_check(
                entry.name(),
                caller_side,
                dep,
                dep_entry.kind(),
                iface_differs,
                dep_choice,
            ) {
                conflicts.push(msg);
            }
        }
    }

    let unreferenced_upload = reconciled
        .entries()
        .iter()
        .filter(|e| e.kind() == Kind::OnlyUpload && !e.name().starts_with("OB"))
        .filter(|e| {
            by_name.get(e.name()).and_then(|(_, c)| *c) == Some(MergeChoice::Upload)
                && !referenced.contains(e.name())
        })
        .map(|e| e.name().to_owned())
        .collect();

    DepAudit {
        conflicts,
        unreferenced_upload,
    }
}

fn dependency_check(
    caller: &str,
    caller_side: Side,
    dep: &str,
    dep_kind: Kind,
    dep_interface_differs: bool,
    dep_choice: Option<MergeChoice>,
) -> Option<String> {
    if dep_choice == Some(MergeChoice::Drop) {
        let fix_side = if dep_kind == Kind::OnlyUpload {
            "upload"
        } else {
            "offline"
        };
        return Some(format!(
            "dependency: {caller} ({}) uses {dep}, which is dropped; keep it (`merge set ... --take {fix_side} {dep}`)",
            caller_side.label()
        ));
    }
    let dep_side = dep_choice.and_then(|c| match c {
        MergeChoice::Offline | MergeChoice::MergedDb => Some(Side::Offline),
        MergeChoice::Upload => Some(Side::Upload),
        MergeChoice::Drop => None,
    })?;
    if dep_side != caller_side && dep_interface_differs {
        return Some(format!(
            "dependency: {caller} ({}) uses {dep} ({}), whose interface differs; take both from the same side",
            caller_side.label(),
            dep_side.label()
        ));
    }
    None
}

fn block_dependencies(
    blocks: &[Block],
    udts: &BTreeMap<u16, String>,
) -> BTreeMap<String, BTreeSet<String>> {
    let empty_names = Names::default();
    let texts = declaration_texts(blocks, udts);
    let known = known_blocks(blocks, udts, &texts, &empty_names);
    let mut out = BTreeMap::new();
    for b in blocks {
        let name = format!("{}{}", b.kind, b.number);
        let mut deps = BTreeSet::new();
        if matches!(b.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb)
            && let Some(sub) = code_subblock(b)
        {
            let interface = block_interface(b, sub, udts, &empty_names);
            for (idx, _decl) in interface.declarations().iter().enumerate() {
                if let Some(mi) = interface.multi_instance_of(idx)
                    && mi.block.kind == BlockKind::Fb
                {
                    deps.insert(format!("FB{}", mi.block.number));
                }
            }
            let decoded = sclbench_mc7::decode_code(&sub.code, &interface, &known, None);
            for instr in &decoded.instructions {
                match &instr.kind {
                    InstrKind::Call(call) => {
                        match call.target {
                            CallTarget::Block { kind, number } => {
                                add_block_kind(kind, number, &mut deps);
                            }
                            CallTarget::Instance { kind, number, db } => {
                                add_block_kind(kind, number, &mut deps);
                                deps.insert(format!("DB{db}"));
                            }
                            CallTarget::Formal { kind, number, .. } => {
                                add_block_kind(kind, number, &mut deps);
                            }
                            CallTarget::Local(_) => {}
                        }
                        for arg in &call.args {
                            collect_operand_blocks(&arg.actual, &mut deps);
                        }
                    }
                    InstrKind::Op {
                        operand: Some(op), ..
                    }
                    | InstrKind::BlockCall { block: op, .. } => {
                        collect_operand_blocks(op, &mut deps);
                    }
                    _ => {}
                }
            }
        } else if b.kind == BlockType::Db
            && let Some(sub) = code_subblock(b)
        {
            match sclbench_mc7::db_origin(&sub.interface) {
                Some(DbOrigin::Fb(fb)) => {
                    deps.insert(format!("FB{fb}"));
                }
                Some(DbOrigin::Udt(u)) => {
                    deps.insert(format!("UDT{u}"));
                }
                _ => {}
            }
        }
        deps.remove(&name);
        out.insert(name, deps);
    }
    out
}

fn add_block_kind(kind: BlockKind, number: u16, out: &mut BTreeSet<String>) {
    match kind {
        BlockKind::Fc => {
            out.insert(format!("FC{number}"));
        }
        BlockKind::Fb => {
            out.insert(format!("FB{number}"));
        }
        BlockKind::Db | BlockKind::Di => {
            out.insert(format!("DB{number}"));
        }
        _ => {}
    }
}

fn collect_operand_blocks(op: &Operand, out: &mut BTreeSet<String>) {
    match op {
        Operand::Block { kind, number } => add_block_kind(*kind, *number, out),
        Operand::Qualified { db, .. } => {
            out.insert(format!("DB{db}"));
        }
        Operand::PointerTo(inner) => collect_operand_blocks(inner, out),
        _ => {}
    }
}

fn stored_map(store: &Store, folder: &str) -> Result<BTreeMap<String, MergeDecision>, Failure> {
    let list = store
        .merge_decisions(Some(folder))
        .map_err(|e| Failure::input(e.to_string()))?;
    Ok(list.into_iter().map(|d| (d.block.clone(), d)).collect())
}

struct StatusEntries {
    undecided: usize,
    stale: usize,
    decided: usize,
    blocking: bool,
    rows_json: Vec<serde_json::Value>,
    text: String,
    effective: BTreeMap<String, Option<Side>>,
}

fn collect_status_entries(
    reconciled: &Reconciled,
    stored: &BTreeMap<String, MergeDecision>,
    json: bool,
) -> StatusEntries {
    let mut out = StatusEntries {
        undecided: 0,
        stale: 0,
        decided: 0,
        blocking: false,
        rows_json: Vec::new(),
        text: String::new(),
        effective: BTreeMap::new(),
    };
    for entry in reconciled.entries() {
        let res = resolve_entry(entry, stored.get(entry.name()));
        out.effective
            .insert(entry.name().to_owned(), res.effective_side());
        match &res {
            Resolved::Decided { .. } => out.decided += 1,
            Resolved::Stale { .. } => out.stale += 1,
            Resolved::Undecided => out.undecided += 1,
            Resolved::Default(_) => {}
        }
        if res.is_blocking(entry.kind()) {
            out.blocking = true;
        }
        let show_in_text = !matches!(entry.kind(), Kind::CodeEqual | Kind::DbEqual)
            || matches!(res, Resolved::Decided { .. } | Resolved::Stale { .. });
        if show_in_text {
            out.text += &format!(
                "{}\t{}\t{}\n",
                entry.name(),
                entry.kind().label(),
                res.status_label()
            );
        }
        if json {
            let reason = match &res {
                Resolved::Decided { reason, .. } | Resolved::Stale { reason, .. } => {
                    Some(reason.as_str())
                }
                _ => None,
            };
            out.rows_json.push(json!({
                "block": entry.name(),
                "class": entry.kind().key(),
                "status": res.status_label(),
                "stale": matches!(res, Resolved::Stale { .. }),
                "reason": reason,
            }));
        }
    }
    out
}

pub fn status(
    store_path: &Path,
    folder: Option<&str>,
    offline_folder: Option<&str>,
    json: bool,
) -> Result<(), Failure> {
    let loaded = open_reconciled(store_path, folder, offline_folder, false)?;
    let stored = stored_map(&loaded.store, loaded.reconciled.new_folder())?;

    let StatusEntries {
        undecided,
        stale,
        decided,
        mut blocking,
        rows_json,
        text,
        effective,
    } = collect_status_entries(&loaded.reconciled, &stored, json);

    let conflicts = coupling_conflicts(&loaded.reconciled, &effective);
    let audit = audit_loaded(&loaded, &stored)?;
    let mut all_conflicts = conflicts;
    all_conflicts.extend(audit.conflicts);
    if !all_conflicts.is_empty() {
        blocking = true;
    }

    if json {
        outln!(
            "{}",
            json!({
                "folder": loaded.reconciled.new_folder(),
                "offline_folder": loaded.reconciled.orig_folder(),
                "blocks": rows_json,
                "conflicts": all_conflicts,
                "info": audit.unreferenced_upload,
                "summary": {
                    "decided": decided,
                    "undecided": undecided,
                    "stale": stale,
                    "conflicts": all_conflicts.len(),
                },
                "ready": !blocking,
            })
        )?;
    } else {
        out!("{text}")?;
        for c in &all_conflicts {
            outln!("{c}")?;
        }
        if !audit.unreferenced_upload.is_empty() {
            outln!(
                "info\tadded from upload, unreferenced in merged project: {}",
                audit.unreferenced_upload.join(", ")
            )?;
        }
        outln!(
            "decided {decided}, undecided {undecided}, stale {stale}, conflicts {}, ready {}",
            all_conflicts.len(),
            !blocking
        )?;
    }

    if blocking {
        Err(Failure::input_reported())
    } else {
        Ok(())
    }
}

fn parse_block_list(raw: &[String]) -> Result<Vec<String>, Failure> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for item in raw {
        for part in item.split(',') {
            let name = part.trim().to_ascii_uppercase();
            if !name.is_empty() && seen.insert(name.clone()) {
                out.push(name);
            }
        }
    }
    if out.is_empty() {
        return Err(Failure::input("give at least one block name"));
    }
    Ok(out)
}

pub fn set(
    store_path: &Path,
    choice: MergeChoice,
    blocks: &[String],
    reason: &str,
    folder: Option<&str>,
    offline_folder: Option<&str>,
) -> Result<(), Failure> {
    let ask = Decide {
        choice,
        blocks,
        reason,
        folder,
        offline_folder,
    };
    set_decisions(store_path, &ask, |name| outln!("{name}\t{choice}"))
}

/// What `merge set` is given.
pub struct Decide<'a> {
    pub choice: MergeChoice,
    pub blocks: &'a [String],
    pub reason: &'a str,
    pub folder: Option<&'a str>,
    pub offline_folder: Option<&'a str>,
}

/// `merge set` without its output: each block stored is handed to `written`
/// right after it is written (the window reads the table again instead).
pub fn set_decisions(
    store_path: &Path,
    ask: &Decide<'_>,
    mut written: impl FnMut(&str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let Decide {
        choice,
        blocks,
        reason,
        folder,
        offline_folder,
    } = *ask;
    let names = parse_block_list(blocks)?;
    let mut loaded = open_reconciled(store_path, folder, offline_folder, false)?;
    let folder_id = loaded.reconciled.new_folder().to_owned();
    let stored = stored_map(&loaded.store, &folder_id)?;

    let by_name: BTreeMap<&str, &Entry> = loaded
        .reconciled
        .entries()
        .iter()
        .map(|e| (e.name(), e))
        .collect();

    for name in &names {
        let entry = by_name
            .get(name.as_str())
            .ok_or_else(|| Failure::input(format!("{name}: block not found in reconcile")))?;
        if !choice_allowed(entry.kind(), choice) {
            return Err(Failure::input(format!(
                "{name} ({}): choice `{choice}` is not allowed for this class",
                entry.kind().label()
            )));
        }
    }

    let mut effective: BTreeMap<String, Option<Side>> = loaded
        .reconciled
        .entries()
        .iter()
        .map(|e| {
            let res = resolve_entry(e, stored.get(e.name()));
            (e.name().to_owned(), res.effective_side())
        })
        .collect();
    for name in &names {
        effective.insert(name.clone(), choice_side(choice));
    }

    check_coupling_for_names(&names, &by_name, &effective)?;

    for name in &names {
        let entry = by_name[name.as_str()];
        loaded
            .store
            .set_merge_decision(&NewMergeDecision {
                folder: &folder_id,
                block: name,
                choice,
                reason,
                offline_hash: entry.offline_hash(),
                upload_hash: entry.upload_hash(),
            })
            .map_err(|e| Failure::input(e.to_string()))?;
        written(name)?;
    }
    Ok(())
}

/// Coupling matters only when the instance DB's layout differs between
/// offline and upload (`Kind::DbLayout`) and both sides are known and differ.
fn coupling_conflict(
    db_name: &str,
    db_kind: Kind,
    db_side: Option<Side>,
    fb_name: &str,
    fb_side: Option<Side>,
) -> Option<String> {
    if db_kind != Kind::DbLayout {
        return None;
    }
    let (Some(d), Some(f)) = (db_side, fb_side) else {
        return None;
    };
    if d == f {
        return None;
    }
    Some(format!(
        "coupling: {db_name} is an instance DB of {fb_name} with differing layout, \
         but {db_name} is `{}` and {fb_name} is `{}`; take both from the same side \
         (e.g. `merge set ... --take {} {fb_name} {db_name}`)",
        d.label(),
        f.label(),
        f.label(),
    ))
}

fn coupling_conflicts(
    reconciled: &Reconciled,
    effective: &BTreeMap<String, Option<Side>>,
) -> Vec<String> {
    let mut out = Vec::new();
    for entry in reconciled.entries() {
        let Some(fb_num) = entry.instance_fb() else {
            continue;
        };
        let fb_name = format!("FB{fb_num}");
        let db_side = effective.get(entry.name()).copied().flatten();
        let fb_side = effective.get(&fb_name).copied().flatten();
        if let Some(msg) = coupling_conflict(entry.name(), entry.kind(), db_side, &fb_name, fb_side)
        {
            out.push(msg);
        }
    }
    out
}

fn check_coupling_for_names(
    names: &[String],
    by_name: &BTreeMap<&str, &Entry>,
    effective: &BTreeMap<String, Option<Side>>,
) -> Result<(), Failure> {
    for name in names {
        let entry = by_name[name.as_str()];
        if let Some(fb_num) = entry.instance_fb() {
            let fb_name = format!("FB{fb_num}");
            let db_side = effective.get(name).copied().flatten();
            let fb_side = effective.get(&fb_name).copied().flatten();
            if let Some(msg) = coupling_conflict(name, entry.kind(), db_side, &fb_name, fb_side) {
                return Err(Failure::input(msg));
            }
        }
        if let Some(fb_num) = name.strip_prefix("FB").and_then(|s| s.parse::<u16>().ok()) {
            for (db_name, db_entry) in by_name {
                if db_entry.instance_fb() == Some(fb_num) {
                    let db_side = effective.get(*db_name).copied().flatten();
                    let fb_side = effective.get(name).copied().flatten();
                    if let Some(msg) =
                        coupling_conflict(db_name, db_entry.kind(), db_side, name, fb_side)
                    {
                        return Err(Failure::input(msg));
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn unset(
    store_path: &Path,
    blocks: &[String],
    folder: Option<&str>,
    offline_folder: Option<&str>,
) -> Result<(), Failure> {
    unset_decisions(
        store_path,
        blocks,
        folder,
        offline_folder,
        |name, removed| match removed {
            true => outln!("{name}\tunset"),
            false => outln!("{name}\tnot set"),
        },
    )
}

/// `merge unset` without its output: each block is handed to `done` with
/// whether a decision was removed.
pub fn unset_decisions(
    store_path: &Path,
    blocks: &[String],
    folder: Option<&str>,
    offline_folder: Option<&str>,
    mut done: impl FnMut(&str, bool) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let names = parse_block_list(blocks)?;
    let mut loaded = open_reconciled(store_path, folder, offline_folder, false)?;
    let folder_id = loaded.reconciled.new_folder().to_owned();
    for name in &names {
        let removed = loaded
            .store
            .unset_merge_decision(&folder_id, name)
            .map_err(|e| Failure::input(e.to_string()))?;
        done(name, removed)?;
    }
    Ok(())
}

pub struct ReportInputs {
    reconciled: Reconciled,
    offline_label: String,
    upload_label: String,
    decisions: BTreeMap<String, Resolved>,
}

impl ReportInputs {
    pub fn reconciled(&self) -> &Reconciled {
        &self.reconciled
    }

    pub fn offline_label(&self) -> &str {
        &self.offline_label
    }

    pub fn upload_label(&self) -> &str {
        &self.upload_label
    }

    pub fn decisions(&self) -> &BTreeMap<String, Resolved> {
        &self.decisions
    }
}

pub fn report_inputs(
    store_path: &Path,
    folder: Option<&str>,
    offline_folder: Option<&str>,
) -> Result<ReportInputs, Failure> {
    let loaded = open_reconciled(store_path, folder, offline_folder, true)?;
    let stored = stored_map(&loaded.store, loaded.reconciled.new_folder())?;
    let mut decisions = BTreeMap::new();
    for entry in loaded.reconciled.entries() {
        let res = resolve_entry(entry, stored.get(entry.name()));
        decisions.insert(entry.name().to_owned(), res);
    }
    Ok(ReportInputs {
        reconciled: loaded.reconciled,
        offline_label: loaded.offline_label,
        upload_label: loaded.upload_label,
        decisions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_udt_db_layout_is_compared_with_the_udt_declaration() {
        let ssb = [
            0x0c, 41, 0, 13, 0, 0, 0, 0x11, 4, 5, 7, 4, 8, 4, 8, 4, 8, 4, 8, 4,
        ];
        let same = "TYPE UDT 41\nVERSION : 0.0\n\n  STRUCT \t\n   a : DINT ;\t\n   b : REAL ;\t\n   c : REAL ;\t\n   d : REAL ;\t\n   e : REAL ;\t\n  END_STRUCT ;\nEND_TYPE\n";
        let other = "TYPE UDT 41\nVERSION : 0.0\n\n  STRUCT \t\n   a : INT ;\t\n   b : REAL ;\t\n   c : REAL ;\t\n   d : REAL ;\t\n   e : REAL ;\t\n  END_STRUCT ;\nEND_TYPE\n";
        assert!(!db_layout_differs(&ssb, same));
        assert!(db_layout_differs(&ssb, other));
    }

    #[test]
    fn coupling_rule_table() {
        let cases: &[(Kind, Option<Side>, Option<Side>, bool)] = &[
            (
                Kind::DbLayout,
                Some(Side::Offline),
                Some(Side::Offline),
                false,
            ),
            (
                Kind::DbLayout,
                Some(Side::Offline),
                Some(Side::Upload),
                true,
            ),
            (
                Kind::DbLayout,
                Some(Side::Upload),
                Some(Side::Offline),
                true,
            ),
            (
                Kind::DbValues,
                Some(Side::Offline),
                Some(Side::Upload),
                false,
            ),
            (
                Kind::DbEqual,
                Some(Side::Offline),
                Some(Side::Upload),
                false,
            ),
            (Kind::DbLayout, Some(Side::Offline), None, false),
            (Kind::DbLayout, None, Some(Side::Upload), false),
        ];
        for &(kind, db_side, fb_side, want_refused) in cases {
            let got = coupling_conflict("DB1", kind, db_side, "FB1", fb_side).is_some();
            assert_eq!(
                got, want_refused,
                "kind={kind:?} db={db_side:?} fb={fb_side:?}"
            );
        }
    }

    /// A stored decision holds only while the class still allows it: the hashes of both sides
    /// can stay while the class changes (a comparer that now tells an instance DB of another FB
    /// from one of its own), and a `merged-db` over a DB whose layout differs is the offline
    /// layout read with the upload's values.
    #[test]
    fn a_decision_its_class_no_longer_allows_is_stale() {
        let stored = |choice| MergeDecision {
            folder: "1".into(),
            block: "DB3".into(),
            choice,
            reason: String::new(),
            decided_at: String::new(),
            offline_hash: "a".into(),
            upload_hash: "b".into(),
        };
        // (class now, stored choice, stale)
        let cases = [
            (Kind::DbValues, MergeChoice::MergedDb, false),
            (Kind::DbLayout, MergeChoice::MergedDb, true),
            (Kind::DbLayout, MergeChoice::Upload, false),
            (Kind::CodeDiffers, MergeChoice::Drop, true),
            (Kind::OnlyOffline, MergeChoice::Upload, true),
        ];
        for (kind, choice, stale) in cases {
            let got = resolve(kind, ["a", "b"], Some(&stored(choice)));
            assert_eq!(
                matches!(got, Resolved::Stale { .. }),
                stale,
                "{kind:?} {choice}: {got:?}"
            );
        }
    }

    #[test]
    fn dependency_rule_table() {
        let cases: &[(Side, Kind, bool, Option<MergeChoice>, bool)] = &[
            (
                Side::Offline,
                Kind::OnlyOffline,
                false,
                Some(MergeChoice::Drop),
                true,
            ),
            (
                Side::Offline,
                Kind::CodeDiffers,
                false,
                Some(MergeChoice::Upload),
                false,
            ),
            (
                Side::Offline,
                Kind::CodeDiffers,
                true,
                Some(MergeChoice::Upload),
                true,
            ),
            (
                Side::Offline,
                Kind::DbLayout,
                true,
                Some(MergeChoice::Upload),
                true,
            ),
            (
                Side::Offline,
                Kind::DbValues,
                false,
                Some(MergeChoice::MergedDb),
                false,
            ),
            (
                Side::Offline,
                Kind::OnlyUpload,
                false,
                Some(MergeChoice::Upload),
                false,
            ),
        ];
        for &(caller_side, dep_kind, iface_diff, dep_choice, want_conflict) in cases {
            let got = dependency_check("FB1", caller_side, "FC5", dep_kind, iface_diff, dep_choice)
                .is_some();
            assert_eq!(
                got, want_conflict,
                "caller={caller_side:?} dep_kind={dep_kind:?} iface={iface_diff} dep_choice={dep_choice:?}"
            );
        }
    }
}
