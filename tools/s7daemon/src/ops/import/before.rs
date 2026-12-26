use super::*;

/// The scratch folder of STEP 7's sources read before a write: not `before`, which holds the
/// copies of the project a write of a build makes (`write_build::before`).
const BEFORE_GENERATED: &str = "generated-before";

/// STEP 7 before the import's writes: the wanted items' texts, the blocks' compile signatures,
/// which sources define which blocks, the change times.
pub(super) struct Before {
    pub(super) snap: Option<ProjectSnap>,
    pub(super) plcs: Vec<String>,
    pub(super) files: BTreeMap<Key, File>,
    pub(super) failed: BTreeMap<Key, String>,
    pub(super) symbols_by_plc: BTreeMap<String, BTreeMap<String, String>>,
    pub(super) sigs: BTreeMap<Key, String>,
    pub(super) owners: BTreeMap<Key, Vec<String>>,
    pub(super) times: conflict::Times,
}

impl Before {
    pub(super) fn syms(&self, k: &str) -> BTreeMap<String, String> {
        self.symbols_by_plc
            .get(split_key(k).0)
            .cloned()
            .unwrap_or_default()
    }
}

pub(super) fn read_before(
    sync: &SyncDir,
    s7: &mut dyn Step7,
    guard: &dyn Guard,
    r: &mut Report,
    wanted: &[(Key, Wanted)],
    base_state: &BaseState,
    d_files: &BTreeMap<Key, File>,
) -> Result<Before, String> {
    progress::phase(Phase::Snapshot);
    let mut bf = Before {
        snap: s7.snapshot(&sync.scratch("meta"))?,
        plcs: Vec::new(),
        files: BTreeMap::new(),
        failed: BTreeMap::new(),
        symbols_by_plc: BTreeMap::new(),
        sigs: BTreeMap::new(),
        owners: BTreeMap::new(),
        times: conflict::Times::default(),
    };
    let mut snap_owners: BTreeMap<Key, Vec<String>> = BTreeMap::new();
    let need_gen = match bf.snap.take() {
        Some(snap) => {
            let need = from_snapshot(sync, &snap, wanted, base_state, &mut bf, &mut snap_owners);
            bf.snap = Some(snap);
            need
        }
        None => wanted.iter().map(|(_, w)| w.clone()).collect(),
    };
    if !need_gen.is_empty() {
        progress::step(Phase::Generate, Some(0), need_gen.len());
        let generated = match s7.generate(Some(&need_gen), &sync.scratch(BEFORE_GENERATED)) {
            Err(e) if e.contains(crate::step7::NOT_LISTED) => {
                guard
                    .check("")
                    .map_err(|why| format!("{e}; not added to the list now: {why}"))?;
                let added = s7
                    .list_project(&sync.scratch("list"))
                    .map_err(|a| format!("{e}; {a}"))?;
                r.problems
                    .push(format!("added to STEP 7's project list: {added}"));
                s7.generate(Some(&need_gen), &sync.scratch(BEFORE_GENERATED))?
            }
            other => other?,
        };
        let plcs = save_program_plcs(sync, &generated.programs)?;
        merge_generated(
            &generated,
            &plcs,
            &mut bf.files,
            &mut bf.failed,
            &mut bf.symbols_by_plc,
        )?;
    }
    // Include base sources for non-snapshot tests when a source wasn't on disk
    for (bk, f) in &base_state.files {
        if let Some(sname) = source_name_of_key(bk) {
            let (plc, _) = split_key(bk);
            let empty = BTreeMap::new();
            let syms = bf.symbols_by_plc.get(plc).unwrap_or(&empty);
            for target in resolve_decl_targets(&f.text, syms) {
                push_unique(
                    snap_owners.entry(key(plc, &target)).or_default(),
                    sname.to_string(),
                );
            }
        }
    }
    bf.owners = collect_source_owners(d_files, Some(&snap_owners), Some(&bf.symbols_by_plc));
    Ok(bf)
}

/// What the project's tables give without COM: the texts STEP 7 still holds as the base, the
/// sources' texts, the owners and signatures; the items they cannot give are returned.
fn from_snapshot(
    sync: &SyncDir,
    snap: &ProjectSnap,
    wanted: &[(Key, Wanted)],
    base_state: &BaseState,
    bf: &mut Before,
    snap_owners: &mut BTreeMap<Key, Vec<String>>,
) -> Vec<Wanted> {
    let programs: Vec<ProgramRef> = snap.programs.iter().map(|p| p.program.clone()).collect();
    bf.plcs = assign_plcs(&mut sync.settings(), &programs);
    bf.times.add_snapshot(snap, &bf.plcs);
    for (ps, plc) in snap.programs.iter().zip(&bf.plcs) {
        bf.symbols_by_plc
            .insert(plc.clone(), ps.symbol_to_block.clone());
        for blk in ps.blocks.values() {
            bf.sigs.insert(key(plc, &blk.name), blk.compile_sig.clone());
        }
        for src in ps.sources.values() {
            let sk = source_key(plc, &src.name);
            let defs = if !src.defined_blocks.is_empty() {
                src.defined_blocks.clone()
            } else if let Some(f) = base_state.files.get(&sk) {
                resolve_defined_blocks(&f.text, &ps.symbol_to_block)
            } else {
                Vec::new()
            };
            for b in defs {
                push_unique(
                    snap_owners.entry(key(plc, &b)).or_default(),
                    src.name.clone(),
                );
            }
        }
    }
    let mut need_gen = Vec::new();
    for (k, w) in wanted {
        let (plc, _) = split_key(k);
        let Some(idx) = bf.plcs.iter().position(|p| p == plc) else {
            need_gen.push(w.clone());
            continue;
        };
        let ps = &snap.programs[idx];
        match w.kind {
            WantedKind::Block => match (
                ps.blocks.get(&w.name).map(|b| &b.stamp),
                base_state.stamps.get(k),
                base_state.files.get(k),
            ) {
                (Some(cur), Some(saved), Some(f)) if cur == saved => {
                    bf.files.insert(k.clone(), f.clone());
                }
                (None, _, _) => {}
                _ => need_gen.push(w.clone()),
            },
            WantedKind::Source => match ps.sources.get(&w.name) {
                Some(src) if base_state.stamps.get(k) == Some(&src.stamp) => {
                    let Some(f) = base_state.files.get(k) else {
                        need_gen.push(w.clone());
                        continue;
                    };
                    bf.files.insert(k.clone(), f.clone());
                }
                Some(src) if src.text.is_some() => {
                    let path = source_view_path(plc, &src.name, src.kind);
                    let text = src.text.clone().unwrap_or_default();
                    bf.files.insert(k.clone(), File { path, text });
                }
                None => {}
                _ => need_gen.push(w.clone()),
            },
            WantedKind::Symbols => need_gen.push(w.clone()),
        }
    }
    need_gen
}

pub(super) struct OwnershipCtx<'a> {
    pub(super) sync: &'a SyncDir,
    pub(super) all_owners: &'a BTreeMap<Key, Vec<String>>,
    pub(super) symbols_by_plc: &'a BTreeMap<String, BTreeMap<String, String>>,
}

pub(super) fn resolve_ownership(
    cx: &OwnershipCtx<'_>,
    settings: &mut crate::sync::Settings,
    resolver: &mut dyn Resolver,
    k: &str,
    w: &Wanted,
    disk: &File,
) -> Result<Option<String>, String> {
    let sync = cx.sync;
    let all_owners = cx.all_owners;
    let symbols_by_plc = cx.symbols_by_plc;
    let plc = split_key(k).0;
    match w.kind {
        WantedKind::Source => {
            let empty = BTreeMap::new();
            let syms = symbols_by_plc.get(plc).unwrap_or(&empty);
            let mut collisions = Vec::new();
            for target in resolve_decl_targets(&disk.text, syms) {
                if let Some(owners) = all_owners.get(&key(plc, &target)) {
                    let others: Vec<String> = owners
                        .iter()
                        .filter(|o| o.as_str() != w.name)
                        .cloned()
                        .collect();
                    if others.is_empty() {
                        continue;
                    }
                    if let Some(chosen) = settings.owner_of(plc, &target)
                        && owners.iter().any(|o| o == chosen)
                    {
                        if chosen != w.name {
                            collisions.push(format!("{target} (owned by {chosen} in s7sync.ini)"));
                        }
                        continue;
                    }
                    match resolver.choose_owner(plc, &target, &w.name, &others) {
                        OwnerDecision::Use(chosen) => {
                            settings.set_owner(plc, &target, &chosen);
                            sync.save_settings(settings)?;
                            if chosen != w.name {
                                return Ok(Some(format!(
                                    "{target} is owned by {chosen} (saved in s7sync.ini)"
                                )));
                            }
                        }
                        OwnerDecision::Skip => {
                            collisions.push(format!(
                                "{target} (also defined by {})",
                                format_owners(&others)
                            ));
                        }
                    }
                }
            }
            if collisions.is_empty() {
                Ok(None)
            } else {
                Ok(Some(format!(
                    "would overwrite block(s) owned by another source: {}; use --force to overwrite",
                    collisions.join("; ")
                )))
            }
        }
        WantedKind::Symbols => Ok(None),
        WantedKind::Block => Ok(resolve_block_ownership(
            all_owners, settings, plc, k, &w.name,
        )),
    }
}

fn resolve_block_ownership(
    all_owners: &BTreeMap<Key, Vec<String>>,
    settings: &crate::sync::Settings,
    plc: &str,
    k: &str,
    name: &str,
) -> Option<String> {
    let owners = all_owners.get(k)?;
    if owners.is_empty() {
        None
    } else if let Some(chosen) = settings.owner_of(plc, name) {
        Some(format!(
            "{name} is owned by source {chosen}; edit the source or use --force"
        ))
    } else {
        Some(format!(
            "{name} is defined by source {}; edit the source or use --force",
            format_owners(owners)
        ))
    }
}
