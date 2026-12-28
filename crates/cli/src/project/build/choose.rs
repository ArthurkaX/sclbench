//! The first phases of a build: what each block of the folder enters the
//! import as (its lifted SCL, its DB or UDT source, or a copy), then the
//! UDTs the folder lacks, written from a DB's layout or synthesized from
//! the calls. Each block becomes an [`Input`] naming what compiles before it.

use super::order::{Input, named_blocks};
use super::{Built, CopiedDb, Given, Tables, scl_source, wrap};
use crate::project::{
    db::udt_layout::UdtLayouts,
    rendered::block_stem,
    view::{BlockEntry, Language, ProgramView},
};
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

impl Built {
    /// Each block of the folder with the text the view gives it: lifted when it
    /// lifts, from its source when a DB or UDT compiles from one, else copied.
    pub(super) fn folder_blocks(
        &mut self,
        given: &Given<'_>,
        tables: &mut Tables,
        texts: Vec<(&BlockEntry, Result<String, String>)>,
    ) {
        for (entry, stl) in texts {
            self.folder_block(given, tables, entry, stl);
        }
    }

    /// How one block of the folder enters the import, and what it names.
    fn folder_block(
        &mut self,
        given: &Given<'_>,
        tables: &mut Tables,
        entry: &BlockEntry,
        stl: Result<String, String>,
    ) {
        let program = given.program;
        let fb = (entry.kind == BlockType::Db)
            .then(|| u16::try_from(entry.number).ok())
            .flatten()
            .and_then(|db| program.instance_fb(db))
            .map(|fb| format!("FB{fb}"));
        let (stl, left) = source_text(given, &mut tables.moves, entry, stl, fb.as_deref());
        let has_edit = given
            .edits
            .get(&entry.name)
            .and_then(|e| e.text.as_ref())
            .is_some();
        let stl = match stl {
            Ok(text) if entry.kind == BlockType::Db && !has_edit => {
                match program.db_declaration_error(&entry.name) {
                    Some(why) => Err(format!("source not written ({why})")),
                    None => {
                        let missing =
                            program.db_source_missing_in(given.selection, &entry.name, &text);
                        match missing.is_empty() {
                            true => Ok(text),
                            false => Err(format!(
                                "DB source not written, value paths not in the declaration: {}",
                                missing.join(", ")
                            )),
                        }
                    }
                }
            }
            other => other,
        };
        let stem = block_stem(entry, program.block_symbol(entry).as_deref());
        tables.stems.insert(entry.name.clone(), stem.clone());
        let (mut file, text) = self.chosen(given, tables, entry, &stem, stl, &left);
        if let Some(fb) = &fb {
            (tables.instances.entry(fb.clone()).or_default()).push(entry.name.clone());
        }
        if file.is_some() {
            self.left_out(&entry.name, given.edits.contains_key(&entry.name), &left);
        }
        let mut text = match given.edits.get(&entry.name) {
            Some(edit) => self.take_edit(edit, file.is_some(), text),
            None => text,
        };
        if file.is_some()
            && entry.kind == BlockType::Db
            && has_edit
            && let Some(source) = &text
        {
            let missing = program.db_source_missing_in(given.selection, &entry.name, source);
            if !missing.is_empty() {
                file = None;
                self.sources = self.sources.saturating_sub(1);
                self.copied += 1;
                let why = format!(
                    "DB source not written, value paths not in the declaration: {}",
                    missing.join(", ")
                );
                self.set_copy_reason(
                    &entry.name,
                    "DB source not written (value paths not in declaration)",
                    format!("source not written ({why})"),
                );
                self.value_notes.push(format!(
                    "{} is copied: source not written ({why})",
                    entry.name
                ));
                text = None;
            }
        }
        let mut needs = text
            .as_deref()
            .map(|t| named_blocks(t, given.symbols))
            .unwrap_or_default();
        if matches!(entry.kind, BlockType::Fc | BlockType::Fb | BlockType::Ob)
            && file.as_deref().is_some_and(|f| f.ends_with(".awl"))
            && let Some(text) = text.as_deref()
        {
            tables.declaration_needs.insert(
                entry.name.clone(),
                super::order::stl_declaration_needs(text, given.symbols),
            );
        }
        // an FB reading its own instance DB by address does not need it first
        if entry.kind == BlockType::Fb {
            needs.retain(|need| !program.instance_of(need, entry.number));
        }
        if let (Some(file), Some(text)) = (&file, &text) {
            self.files.insert(file.clone(), wrap::crlf(text));
        }
        if let (BlockType::Udt, Some(text), Ok(udt)) =
            (entry.kind, &text, u16::try_from(entry.number))
        {
            tables.udts.insert(udt, text.clone());
        }
        tables.inputs.push(Input {
            block: entry.name.clone(),
            file,
            needs,
        });
    }

    /// The file a block compiles from and its text: its lifted SCL, its DB or
    /// UDT source, or none for a copy (whose text still says what it names).
    fn chosen(
        &mut self,
        given: &Given<'_>,
        tables: &mut Tables,
        entry: &BlockEntry,
        stem: &str,
        stl: Result<String, String>,
        left: &[String],
    ) -> (Option<String>, Option<String>) {
        let program = given.program;
        if given.keeps.contains(&entry.name) {
            self.copied += 1;
            self.set_copy_reason(&entry.name, "original kept by you", "original kept by you");
            let text = stl.ok().or_else(|| {
                given
                    .lifted
                    .get(&entry.name)
                    .map(|block| scl_source(block, program.header(&entry.name)))
            });
            return (None, text);
        }
        let has_edit = given.edits.contains_key(&entry.name);
        let protected = program.protected_siemens_author(&entry.name);
        if let Some(author) = protected.as_deref().filter(|_| !has_edit) {
            self.copied += 1;
            self.set_copy_reason(
                &entry.name,
                "know-how protected (Siemens author)",
                format!("know-how protected (KNOW_HOW_PROTECT, PASSWORD 3), author {author}"),
            );
            let text = stl.ok().or_else(|| {
                given
                    .lifted
                    .get(&entry.name)
                    .map(|block| scl_source(block, program.header(&entry.name)))
            });
            return (None, text);
        }
        if has_edit
            && protected.is_some()
            && given.lifted.get(&entry.name).is_none()
            && entry.liftable()
            && entry.language == Language::Stl
        {
            self.stl += 1;
            self.stl_blocks.insert(entry.name.clone());
            let base = match stl_source(given, &entry.name).as_ref() {
                Ok(text) => Some(text.clone()),
                Err(_) => None,
            };
            let own = given
                .edits
                .get(&entry.name)
                .and_then(|edit| edit.text.clone());
            return (Some(format!("{stem}.awl")), base.or(own));
        }
        match (given.lifted.get(&entry.name), stl) {
            (Some(block), _) => {
                if !has_edit
                    && let Some(stale) = super::stale::stale_udt(program, given.symbols, entry)
                {
                    self.copied += 1;
                    self.stale_copies.insert(entry.name.clone());
                    self.set_copy_reason(
                        &entry.name,
                        "compiled before UDT changed",
                        stale.reason(),
                    );
                    let text = scl_source(block, program.header(&entry.name));
                    return (None, Some(text));
                }
                self.lifted += 1;
                (
                    Some(format!("{stem}.scl")),
                    Some(scl_source(block, program.header(&entry.name))),
                )
            }
            (None, stl)
                if given.stl_sources
                    && (entry.liftable() || entry.kind == BlockType::Ob)
                    && entry.language == Language::Stl
                    && !given.edits.contains_key(&entry.name) =>
            {
                match stl_source(given, &entry.name).as_ref() {
                    Ok(text) => {
                        if let Some(stale) = super::stale::stale_udt(program, given.symbols, entry)
                        {
                            self.copied += 1;
                            self.stale_copies.insert(entry.name.clone());
                            self.set_copy_reason(
                                &entry.name,
                                "compiled before UDT changed",
                                stale.reason(),
                            );
                            return (None, Some(text.clone()));
                        }
                        let hash = crate::project::rendered::hash_of(wrap::crlf(text).as_bytes());
                        match given.feedback.sent_back(&entry.name, &hash) {
                            Some(sent) => {
                                self.copied += 1;
                                let reason = sent.reason.clone();
                                self.ledger_copies.push(sent.clone());
                                self.set_copy_reason(&entry.name, reason.key, reason.text);
                                (None, stl.ok())
                            }
                            None => {
                                self.stl += 1;
                                self.stl_blocks.insert(entry.name.clone());
                                (Some(format!("{stem}.awl")), Some(text.clone()))
                            }
                        }
                    }
                    Err(why) => {
                        self.copied += 1;
                        let reason = stl_copy_reason(why);
                        self.set_copy_reason(&entry.name, reason.key, reason.text);
                        (None, stl.ok())
                    }
                }
            }
            (None, Ok(text))
                if (entry.kind == BlockType::Udt || entry.db_from_source())
                    && !of_copied_fb(given, entry)
                    && !uncompilable(given, entry) =>
            {
                self.sources += 1;
                (Some(format!("{stem}.awl")), Some(text))
            }
            (None, stl) => {
                self.copied += 1;
                let values = (given.facts.uncompilable)(&entry.name);
                if entry.kind == BlockType::Db && !values.is_empty() {
                    tables.value_copied.insert(entry.name.clone());
                    self.value_notes.push(format!(
                        "{} is copied: no source compiles to {}",
                        entry.name,
                        values.join(", ")
                    ));
                }
                if entry.kind == BlockType::Db
                    && let Err(why) = &stl
                {
                    self.value_notes.push(format!(
                        "{} is copied: source not written ({why})",
                        entry.name
                    ));
                }
                if let (BlockType::Db, Ok(text)) = (entry.kind, &stl) {
                    let copied = CopiedDb {
                        file: format!("{stem}.awl"),
                        text: text.clone(),
                        left: left.to_vec(),
                    };
                    tables.copied_dbs.insert(entry.name.clone(), copied);
                }
                if entry.liftable() && entry.language == Language::Scl {
                    self.refused.push(entry.name.clone());
                }
                let reason = copied_reason(given, entry, &stl, &values);
                self.set_copy_reason(&entry.name, reason.key, reason.text);
                // a copy still comes after what it names
                (None, stl.ok())
            }
        }
    }

    /// The UDTs the folder lacks: written from the layout of a DB naming one,
    /// and synthesized from the calls; then the DBs that could not share the
    /// layout of their UDT.
    pub(super) fn written_udts(
        &mut self,
        given: &Given<'_>,
        tables: &mut Tables,
        synthesized: BTreeMap<u16, String>,
    ) {
        let (program, edits, symbols) = (given.program, given.edits, given.symbols);
        for (udt, text) in &given.layouts.sources {
            let (block, file) = (format!("UDT{udt}"), format!("udt{udt}.awl"));
            let text = &self.written_udt(edits, &block, program.retype_udt(*udt, text));
            self.files.insert(file.clone(), wrap::crlf(text));
            tables.udts.insert(*udt, text.clone());
            self.sources += 1;
            self.udt_notes.push(format!(
                "{block} is not in the folder: written from the layout of the DB that names it"
            ));
            self.drops.insert(block.clone());
            tables.inputs.push(Input {
                block,
                file: Some(file),
                needs: named_blocks(text, symbols),
            });
        }
        for (udt, text) in synthesized {
            let (block, file) = (format!("UDT{udt}"), format!("udt{udt}.awl"));
            let text = self.written_udt(edits, &block, text);
            self.files.insert(file.clone(), wrap::crlf(&text));
            tables.udts.insert(udt, text.clone());
            self.sources += 1;
            // an edit may make it hold another UDT
            let needs = match edits.contains_key(&block) {
                true => named_blocks(&text, symbols),
                false => BTreeSet::new(),
            };
            self.drops.insert(block.clone());
            tables.inputs.push(Input {
                block,
                file: Some(file),
                needs,
            });
        }
        for (db, (udt, _)) in &given.layouts.fallback {
            self.udt_notes.push(format!(
                "{db} names UDT{udt} with another layout than the first DB of it: \
                 declared as a STRUCT of its own"
            ));
        }
    }
}

impl Built {
    /// For every copied FB the import leaves as it is that a compiled block
    /// embeds, directly or through other FBs, or whose instance DB is written
    /// from source: the UDTs and multi-instance FBs its declarations use,
    /// transitively. A part the build would not change (no edit, no layer
    /// names in it) is copied too so it keeps its old time stamp; one it would
    /// change stays a source and the report names both blocks. A copied FB
    /// that goes through `generate` is compiled anew after its parts, so its
    /// parts stay sources, and a copied FC embeds nothing for its caller.
    pub(super) fn copied_declaration_parts(&mut self, given: &Given<'_>, tables: &mut Tables) {
        // A stale FB's instance DB was still a source when the folder was
        // chosen. Copy it first so neither the FB nor its declarations look
        // embedded by a compiled block unless one really names them later.
        for block in std::mem::take(&mut self.stale_copies) {
            self.copy_instance_dbs_of(given, tables, &block);
        }
        let generated = super::regenerate::regenerated_with_facts(
            &tables.inputs,
            given.program,
            given.facts,
            &tables.declaration_needs,
            given.keeps,
        );
        let mut todo = embedded_copied_fbs(given, tables, &generated);
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut users: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut noted: BTreeSet<(String, String)> = BTreeSet::new();
        while let Some(block) = todo.pop_first() {
            if !seen.insert(block.clone()) {
                continue;
            }
            for dep in declaration_parts(given, tables, &block) {
                if dep == block {
                    continue;
                }
                let Some(index) = tables.inputs.iter().position(|i| i.block == dep) else {
                    continue;
                };
                let copied = tables.inputs[index].file.is_none();
                if copied {
                    add_need(tables, &block, &dep);
                    if !(is_kind(&dep, "FB") && generated.contains(&dep)) {
                        todo.insert(dep);
                    }
                    continue;
                }
                let why = if self.drops.contains(&dep) || given.program.entry(&dep).is_none() {
                    Some("it is written by the build and not in the folder")
                } else if given.edits.contains_key(&dep) {
                    Some("it has an edit")
                } else if given.selection.block_has_names(&dep) {
                    Some("the layer names it")
                } else {
                    None
                };
                if let Some(why) = why {
                    if noted.insert((block.clone(), dep.clone())) {
                        self.stamp_notes.push(format!(
                            "{block} declares {dep}, which the build does not copy ({why}): \
                             {dep} keeps a newer time stamp than the copied block"
                        ));
                    }
                    continue;
                }
                let file = tables.inputs[index]
                    .file
                    .take()
                    .expect("a source input has its file");
                self.files.remove(&file);
                if self.stl_blocks.remove(&dep) {
                    self.stl -= 1;
                } else if file.ends_with(".scl") && given.lifted.contains_key(&dep) {
                    self.lifted -= 1;
                } else {
                    self.sources -= 1;
                }
                self.copied += 1;
                tables.declaration_needs.remove(&dep);
                users.entry(dep.clone()).or_default().insert(block.clone());
                add_need(tables, &block, &dep);
                if is_kind(&dep, "FB") {
                    self.copy_instance_dbs_of(given, tables, &dep);
                }
                let generated = if is_kind(&dep, "FB") {
                    super::regenerate::regenerated_with_facts(
                        &tables.inputs,
                        given.program,
                        given.facts,
                        &tables.declaration_needs,
                        given.keeps,
                    )
                    .contains(&dep)
                } else {
                    false
                };
                if !generated {
                    todo.insert(dep.clone());
                }
            }
        }
        for (dep, parents) in users {
            let (key, text) = match parents.len() {
                1 => (
                    "used by a copied block",
                    format!(
                        "copied with {}: its declarations use it",
                        parents.iter().next().expect("one parent")
                    ),
                ),
                _ => (
                    "used by copied blocks",
                    format!(
                        "copied with {}: their declarations use it",
                        parents
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ),
            };
            self.set_copy_reason(&dep, key, text);
        }
    }

    /// Instance DBs of a copied FB that the earlier selection took as sources,
    /// because the FB was still a source then: copy them too in this pass so
    /// their time stamp is not newer than their FB's.
    fn copy_instance_dbs_of(&mut self, given: &Given<'_>, tables: &mut Tables, fb: &str) {
        let Some(fb_number) = fb.strip_prefix("FB").and_then(|n| n.parse::<u16>().ok()) else {
            return;
        };
        let dbs: Vec<String> = (tables.inputs.iter())
            .filter(|i| i.file.is_some() && is_kind(&i.block, "DB"))
            .filter(|i| {
                i.block
                    .strip_prefix("DB")
                    .and_then(|n| n.parse::<u16>().ok())
                    .and_then(|db| given.program.instance_fb(db))
                    == Some(fb_number)
            })
            .map(|i| i.block.clone())
            .collect();
        for db in dbs {
            let why = if given.edits.contains_key(&db) {
                Some("it has an edit")
            } else if given.selection.block_has_names(&db) {
                Some("the layer names it")
            } else {
                None
            };
            if let Some(why) = why {
                self.stamp_notes.push(format!(
                    "{db} is the instance DB of copied {fb}, but the build does not copy it \
                     ({why}): {db} keeps a newer time stamp than {fb}"
                ));
                continue;
            }
            let Some(index) = tables.inputs.iter().position(|i| i.block == db) else {
                continue;
            };
            let Some(file) = tables.inputs[index].file.take() else {
                continue;
            };
            self.files.remove(&file);
            if self.stl_blocks.remove(&db) {
                self.stl -= 1;
            } else if file.ends_with(".scl") && given.lifted.contains_key(&db) {
                self.lifted -= 1;
            } else {
                self.sources -= 1;
            }
            self.copied += 1;
            tables.declaration_needs.remove(&db);
            add_need(tables, &db, fb);
            self.set_copy_reason(
                &db,
                "instance DB of copied FB",
                format!("instance DB of copied FB {fb} (the FB is copied as it is)"),
            );
        }
    }
}

/// The copied FBs that are imported as they are (not regenerated) and that a
/// block being compiled embeds: as its instance DB's FB, or through the
/// declaration of a compiled block and then other FBs.
fn embedded_copied_fbs(
    given: &Given<'_>,
    tables: &Tables,
    generated: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut todo: Vec<String> = Vec::new();
    for input in tables.inputs.iter().filter(|i| i.file.is_some()) {
        if let Some(db) = input.block.strip_prefix("DB")
            && let Ok(db) = db.parse::<u16>()
            && let Some(fb) = given.program.instance_fb(db)
        {
            todo.push(format!("FB{fb}"));
        }
        todo.extend(
            declaration_parts(given, tables, &input.block)
                .into_iter()
                .filter(|dep| is_kind(dep, "FB")),
        );
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out: BTreeSet<String> = BTreeSet::new();
    while let Some(fb) = todo.pop() {
        if !seen.insert(fb.clone()) {
            continue;
        }
        let Some(input) = tables.inputs.iter().find(|i| i.block == fb) else {
            continue;
        };
        if input.file.is_some() || generated.contains(&fb) {
            continue;
        }
        out.insert(fb.clone());
        todo.extend(
            declaration_parts(given, tables, &fb)
                .into_iter()
                .filter(|dep| is_kind(dep, "FB")),
        );
    }
    out
}

fn is_kind(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The UDTs and multi-instance FBs a block's declarations name.
fn declaration_parts(given: &Given<'_>, tables: &Tables, block: &str) -> BTreeSet<String> {
    let mut texts = Vec::new();
    if let Some(b) = given.program.block(block)
        && let Some(text) = crate::project::core::subblocks::declaration_text(b)
    {
        texts.push(text);
    }
    if is_kind(block, "FB") || is_kind(block, "FC") {
        if let Ok(decl) = (given.facts.declarations)(block) {
            texts.push(decl.text);
        }
    } else if is_kind(block, "UDT")
        && let Ok(number) = block[3..].parse::<u16>()
    {
        if let Some(text) = tables.udts.get(&number) {
            texts.push(text.clone());
        } else if let Some(text) = given.program.all_udts().get(&number) {
            texts.push(text.clone());
        }
    }
    let mut out = BTreeSet::new();
    for text in texts {
        out.extend(super::order::named_blocks(&text, given.symbols));
    }
    out.retain(|dep| dep != block && (is_kind(dep, "FB") || is_kind(dep, "UDT")));
    out
}

fn add_need(tables: &mut Tables, block: &str, dep: &str) {
    if let Some(input) = tables.inputs.iter_mut().find(|i| i.block == block) {
        input.needs.insert(dep.to_owned());
    }
}

/// An editor name a report says: STL, LAD, FBD, SCL, DB or `language N`
/// for a code the S7 records use without a name here.
fn language_name(language: Language) -> String {
    match language {
        Language::Other(n) => format!("language {n}"),
        other => crate::project::verify::equivalence::language(other),
    }
}

/// The one reason that decided a copied block: its language or package,
/// its copied FB, values no source gives, the source text, or the lifter's
/// own refusal. The first cause in the build's own order of decisions wins.
fn copied_reason(
    given: &Given<'_>,
    entry: &BlockEntry,
    stl: &Result<String, String>,
    values: &[String],
) -> super::CopyReason {
    let language = language_name(entry.language);
    match entry.kind {
        BlockType::Db => {
            if !entry.db_from_source() {
                super::CopyReason::new(
                    format!("DB not written from source ({language})"),
                    format!("DB not written from source ({language})"),
                )
            } else if of_copied_fb(given, entry) {
                let fb = (u16::try_from(entry.number).ok())
                    .and_then(|db| given.program.instance_fb(db))
                    .map_or_else(|| "its FB".to_owned(), |n| format!("FB{n}"));
                super::CopyReason::new(
                    "instance DB of copied FB",
                    format!("instance DB of copied FB {fb} (the FB is copied as it is)"),
                )
            } else if !values.is_empty() {
                super::CopyReason::new(
                    "DB values not reproducible",
                    format!("DB values not reproducible: {}", values.join(", ")),
                )
            } else if let Err(why) = stl {
                let key = match why.contains("value paths not in the declaration") {
                    true => "DB source not written (value paths not in declaration)",
                    false => "DB source not written",
                };
                super::CopyReason::new(key, format!("source not written ({why})"))
            } else {
                super::CopyReason::new(
                    "copied as the project holds it",
                    "copied as the project holds it",
                )
            }
        }
        BlockType::Udt => match stl {
            Err(why) => super::CopyReason::new(
                "UDT source not written",
                format!("UDT source not written ({why})"),
            ),
            Ok(_) => super::CopyReason::new(
                "copied as the project holds it",
                "copied as the project holds it",
            ),
        },
        BlockType::Fc | BlockType::Fb => match entry.language {
            Language::Scl => match given.facts.refusals.get(&entry.name) {
                Some(refusal) => super::CopyReason::new(
                    refusal.key.clone(),
                    format!("{}: {}", refusal.key, refusal.detail),
                ),
                None => super::CopyReason::new(
                    "SCL the lifter does not lift",
                    "SCL the lifter does not lift",
                ),
            },
            _ => super::CopyReason::new(
                format!("not SCL ({language})"),
                format!("not SCL ({language}), copied as it is"),
            ),
        },
        BlockType::Ob if given.stl_sources && entry.language != Language::Stl => {
            super::CopyReason::new(
                format!("not STL ({language})"),
                format!("not STL ({language}), copied as it is"),
            )
        }
        kind => {
            let kind = kind.as_str();
            super::CopyReason::new(
                format!("not a source block ({kind})"),
                format!("{kind} is not a block the build writes from a source"),
            )
        }
    }
}

/// The source text of a block from its STL text, and for a DB the values
/// its source leaves out (`left`); a DB whose variables an edit moves goes
/// into `moves`.
fn source_text(
    given: &Given<'_>,
    moves: &mut BTreeMap<String, super::declared::Moves>,
    entry: &BlockEntry,
    stl: Result<String, String>,
    fb: Option<&str>,
) -> (Result<String, String>, Vec<String>) {
    let program = given.program;
    // the values a DB's source gives follow the edited declarations of
    // its FB, or of the UDTs it holds
    let mut left = Vec::new();
    let stl = stl
        .map(|text| with_own_struct(text, &entry.name, given.layouts))
        .map(|text| match entry.kind {
            BlockType::Udt => udt_text(program, entry, text),
            _ => program.retype_db(&entry.name, &text),
        })
        .map(|text| match entry.kind {
            BlockType::Db => {
                let (text, dropped) = given.interfaces.db_values(&text, fb);
                let edited = given.edits.get(&entry.name).and_then(|e| e.text.as_deref());
                if let Some(from) = given.interfaces.moves_db(&text, edited, fb) {
                    moves.insert(entry.name.clone(), from);
                }
                left = dropped;
                text
            }
            _ => text,
        });
    (stl, left)
}

/// Why an STL block was left to copy instead of written as a source.
fn stl_copy_reason(why: &str) -> super::CopyReason {
    let key = match why {
        _ if why.contains("KNOW_HOW_PROTECT") => "KNOW_HOW_PROTECT",
        _ if why.contains("STANDARD") => "STANDARD",
        _ if why.contains("unknown instruction") => "unknown instruction",
        _ if why.contains("parameter list") => "call parameters not resolved",
        _ if why.contains("CALL frame at ") => "CALL frame not folded",
        _ if why.contains("AR2 address") => "CALL actual is an AR2 address",
        _ if why.contains("REAL constant") => "REAL constant has no source literal",
        _ if why.contains("declaration") || why.contains("initial values") => {
            "declarations missing or not decoded"
        }
        _ => "STL source not written",
    };
    super::CopyReason::new(key, format!("{key}: {why}"))
}

/// Whether a rendered STL text still carries a raw `{ ... }` parameter list
/// of a call the decoder could not fold (its callee interface is unknown, or
/// does not line up with the descriptors). Only statements after `BEGIN` are
/// looked at: declaration attributes are before it, `TITLE` lines and quoted
/// strings or names are skipped, as are comments. Such a text is never
/// written as an STL source: STEP 7 rejects it, so the block is copied like
/// any other unwritable source.
pub(super) fn has_raw_parameter_list(text: &str) -> bool {
    let first_word_is = |line: &str, word: &str| {
        let line = line.trim_start();
        let end = line
            .find(|c: char| c.is_ascii_whitespace() || c == ';')
            .unwrap_or(line.len());
        line[..end].eq_ignore_ascii_case(word)
    };
    let mut body = false;
    for line in text.lines() {
        if !body {
            if first_word_is(line, "BEGIN") {
                body = true;
            }
            continue;
        }
        if first_word_is(line, "TITLE") {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut quote: Option<u8> = None;
        while i < bytes.len() {
            let b = bytes[i];
            match quote {
                Some(_) if b == b'$' => {
                    i += 2;
                    continue;
                }
                Some(q) if b == q => {
                    if bytes.get(i + 1) == Some(&q) {
                        i += 2;
                        continue;
                    }
                    quote = None;
                }
                Some(_) => {}
                None if b == b'\'' || b == b'"' => quote = Some(b),
                None if b == b'/' && bytes.get(i + 1) == Some(&b'/') => break,
                None if b == b'{' => return true,
                None => {}
            }
            i += 1;
        }
    }
    false
}

/// The STL source of `name` for this build, rendered once and kept for
/// every later ask (the block's own source, `of_copied_fb`, `copied_reason`).
fn stl_source(given: &Given<'_>, name: &str) -> Rc<Result<String, String>> {
    if let Some(source) = given.stl_cache.borrow().get(name).cloned() {
        return source;
    }
    let source = Rc::new(
        given
            .program
            .stl_source_in(given.selection, name)
            .and_then(|text| match has_raw_parameter_list(&text) {
                true => Err(
                    "the text still holds a `{` call parameter list: the callee interface is not known"
                        .into(),
                ),
                false => Ok(text),
            }),
    );
    given
        .stl_cache
        .borrow_mut()
        .insert(name.to_owned(), Rc::clone(&source));
    source
}

/// An instance DB's source compiles against its FB's declaration, which an
/// FB copied from an upload lacks: the source wrote no block (upload gate
/// upg7, import of a rebuilt upload). Its members are the copied FB's own,
/// so the DB is copied too.
fn of_copied_fb(given: &Given<'_>, entry: &BlockEntry) -> bool {
    entry.kind == BlockType::Db
        && (u16::try_from(entry.number).ok())
            .and_then(|db| given.program.instance_fb(db))
            .is_some_and(|fb| {
                let fb = format!("FB{fb}");
                if given.program.protected_siemens_author(&fb).is_some() {
                    return !given.edits.contains_key(&fb);
                }
                !given.lifted.contains_key(&fb)
                    && !(given.stl_sources && stl_source(given, &fb).as_ref().is_ok())
            })
}

/// A DB holding a value no source compiles to is copied (an import's
/// source wrote no block), with a note naming the values.
fn uncompilable(given: &Given<'_>, entry: &BlockEntry) -> bool {
    entry.kind == BlockType::Db && !(given.facts.uncompilable)(&entry.name).is_empty()
}

/// The source of UDT `entry` as the build writes it, from its STL text.
pub(super) fn udt_text(program: &ProgramView, entry: &BlockEntry, text: String) -> String {
    u16::try_from(entry.number).map_or(text.clone(), |n| program.retype_udt(n, &text))
}

/// The text of DB `name` with a STRUCT of its own in place of the `UDT n`
/// line when its layout is not the one the UDT of that number is written with.
pub(super) fn with_own_struct(text: String, name: &str, layouts: &UdtLayouts) -> String {
    let Some((udt, lines)) = layouts.fallback.get(name) else {
        return text;
    };
    let line = format!(" UDT {udt}");
    let own = lines.join("\n");
    let mut out = Vec::new();
    for l in text.lines() {
        match l == line {
            true => out.push(own.as_str()),
            false => out.push(l),
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::stl_copy_reason;

    #[test]
    fn call_frame_refusals_map_to_their_copy_reasons() {
        let frame = stl_copy_reason("CALL frame at 0x0000 is not folded");
        assert_eq!(frame.key, "CALL frame not folded");
        assert_eq!(
            frame.text,
            "CALL frame not folded: CALL frame at 0x0000 is not folded"
        );
        let ar2 =
            stl_copy_reason("CALL at 0x0000 prints an AR2 address as an actual: DIW [AR2,P#0.0]");
        assert_eq!(ar2.key, "CALL actual is an AR2 address");
        assert_eq!(
            ar2.text,
            "CALL actual is an AR2 address: CALL at 0x0000 prints an AR2 address as an actual: DIW [AR2,P#0.0]"
        );
        let real = stl_copy_reason(
            "REAL constant 7FC00000 at offset 0x0000 has no source literal that gives its bits",
        );
        assert_eq!(real.key, "REAL constant has no source literal");
        assert_eq!(
            real.text,
            "REAL constant has no source literal: REAL constant 7FC00000 at offset 0x0000 has no source literal that gives its bits"
        );
    }
}
