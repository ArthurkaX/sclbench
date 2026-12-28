//! The phases of a build after its inputs are known: the copied blocks the
//! sources need declared (compiled from STEP 7's generated source first,
//! with the declarations as decoded beside them), the system blocks taken
//! from the Standard Library, and the copied DBs that compile from their
//! source after all, their originals put back once the sources compiled.

use super::order::Input;
use super::{Built, CopiedDb, DECLARATIONS, Given, Tables, wrap};
use crate::project::view::ProgramView;
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};

impl Built {
    /// The copied blocks compiled from their generated source and the system
    /// blocks from the library, with the declarations and the return type the
    /// import compiles a regenerated block with.
    pub(super) fn regenerated_blocks(&mut self, given: &Given<'_>, tables: &mut Tables) {
        let program = given.program;
        let facts = given.facts;
        self.regenerated = regenerated_with_facts(
            &tables.inputs,
            program,
            facts,
            &tables.declaration_needs,
            given.keeps,
        );
        self.library = from_library(&tables.inputs, |b| facts.declared.contains(b));
        // A know-how protected block's generated source lacks its code and its
        // static variables (upload gate: an FB's statics missing, its users'
        // instance DBs gave no block): the import puts these declarations in.
        // STEP 7 generates no source at all for an uploaded block without its
        // interface text (testproj/mega: FC64, FB105, E_FAIL): the import then
        // writes one of these declarations and an empty body, with the return
        // type of an FC from NAME.ret (the declarations do not show it).
        for block in &self.regenerated {
            // With the initial values the record holds: STEP 7's generated
            // source has none (megaimp9: FB301's 108 bytes of values, lost in
            // the FB that held it as a multi-instance), so the import compiles
            // such a block from this text.
            if let Ok(declarations) = (facts.declarations)(block) {
                let file = format!("{DECLARATIONS}/{block}.txt");
                self.files.insert(file, wrap::crlf(&declarations.text));
                // the import then compiles the block from these declarations,
                // not from STEP 7's generated source with its positional names
                if declarations.library_names {
                    self.files.insert(
                        format!("{DECLARATIONS}/{block}.lib"),
                        "library names\r\n".to_owned(),
                    );
                }
                if declarations.unread {
                    self.value_notes.push(format!(
                        "{block}: its initial values do not decode, its declarations carry none"
                    ));
                }
            }
            let Some(returns) = program.fc_return(block, &tables.udts) else {
                continue;
            };
            self.udt_notes.extend(returns.note(block));
            if let Some(ty) = returns.header() {
                self.files.insert(format!("{DECLARATIONS}/{block}.ret"), ty);
            }
            // the header names the UDT, which compiles first
            if let (Some(udt), Some(input)) = (
                returns.udt(),
                tables.inputs.iter_mut().find(|i| i.block == *block),
            ) {
                input.needs.insert(format!("UDT{udt}"));
            }
        }
    }

    /// The copied DBs that compile from their source after all, their original
    /// put back once the sources are compiled.
    pub(super) fn put_back_copies(&mut self, given: &Given<'_>, tables: &mut Tables) {
        let program = given.program;
        // The instance DB of an FB compiled from its generated source no longer
        // matches it: the SCL calling through the DB asks in a hidden dialog
        // whether to overwrite it (upload gate upg8; import of a rebuilt upload,
        // an FC calling through such a DB). It compiles from its source after the
        // FB, and its original goes back with the FB's. A DB another package
        // made (an F-DB) that a source names compiles from its source too, as
        // SCL reaches the members only of a DB with its declaration (import of a
        // rebuilt upload: "Invalid structured data" at an F-DB's member), and its
        // original goes back at the end, as the source makes a standard DB. So
        // does a DB copied for a value no literal gives (testproj mega DB230, a
        // denormal REAL): the source leaves that line out, the copy keeps it,
        // and the lifted SCL naming its members compiles (the import with the
        // DB only copied: "Invalid structured data" in 12 FCs and FBs).
        let foreign_named = named_foreign_dbs(&tables.inputs, program);
        let named_copies = named_value_copies(&tables.inputs, &tables.value_copied);
        for input in tables.inputs.iter_mut().filter(|i| i.file.is_none()) {
            let of_regenerated = (input.block.strip_prefix("DB"))
                .and_then(|n| n.parse().ok())
                .and_then(|db| program.instance_fb(db))
                .is_some_and(|fb| self.regenerated.contains(&format!("FB{fb}")));
            let named_copy = named_copies.contains(&input.block);
            if !of_regenerated && !foreign_named.contains(&input.block) && !named_copy {
                continue;
            }
            if let Some(CopiedDb { file, text, left }) = tables.copied_dbs.remove(&input.block) {
                self.left_out(&input.block, given.edits.contains_key(&input.block), &left);
                self.files.insert(file.clone(), wrap::crlf(&text));
                input.file = Some(file);
                self.put_back.insert(input.block.clone());
                self.copied -= 1;
                self.sources += 1;
            }
        }
    }
}

/// The copied FCs and FBs a source names that lack their declaration text, as
/// an upload's do: the SCL compiler calls an FC, or declares an FB as a
/// multi-instance, only with the declaration (upgprobe5; import of a rebuilt
/// upload: the lifted SCL calling such blocks wrote no block). A source naming
/// an instance DB of such an FB needs the FB declared too, and an FB declared
/// needs its own multi-instances declared (import of a rebuilt upload: "Non-
/// existent function block or missing instance declaration" at a member of the
/// DB, and at a multi-instance of an FB whose generated source declares a
/// copied FB). The import compiles each from the source STEP 7 generates for
/// it, which declares it, and puts the original block back once the sources
/// are compiled, as some compile to other code (an upload gate round: 12 of 27).
#[cfg(test)]
pub(super) fn regenerated(inputs: &[Input], program: &ProgramView) -> BTreeSet<String> {
    let facts = program.build_facts();
    let kept = BTreeSet::new();
    regenerated_with_facts(inputs, program, &facts, &BTreeMap::new(), &kept)
}

#[cfg(test)]
pub(super) fn regenerated_with_declaration_needs(
    inputs: &[Input],
    program: &ProgramView,
    declaration_needs: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeSet<String> {
    let facts = program.build_facts();
    let kept = BTreeSet::new();
    regenerated_with_facts(inputs, program, &facts, declaration_needs, &kept)
}

pub(super) fn regenerated_with_facts(
    inputs: &[Input],
    program: &ProgramView,
    facts: &super::BuildFacts<'_>,
    declaration_needs: &BTreeMap<String, BTreeSet<String>>,
    kept: &BTreeSet<String>,
) -> BTreeSet<String> {
    let copied: BTreeMap<&str, &Input> = (inputs.iter())
        .filter(|i| i.file.is_none())
        .map(|i| (i.block.as_str(), i))
        .collect();
    let fb_of = |block: &String| match block.strip_prefix("DB") {
        Some(db) => db
            .parse()
            .ok()
            .and_then(|db| program.instance_fb(db))
            .map(|fb| format!("FB{fb}")),
        None => Some(block.clone()),
    };
    let mut todo: Vec<String> = (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| declaration_needs.get(&i.block).unwrap_or(&i.needs))
        .filter_map(fb_of)
        .collect();
    let mut found = BTreeSet::new();
    while let Some(block) = todo.pop() {
        let Some(input) = copied.get(block.as_str()) else {
            continue;
        };
        let code = block.starts_with("FC") || block.starts_with("FB");
        if !code
            || (!kept.contains(&block) && facts.declared.contains(&block))
            || !found.insert(block.clone())
        {
            continue;
        }
        if block.starts_with("FB") {
            todo.extend(input.needs.iter().filter(|n| n.starts_with("FB")).cloned());
        }
    }
    found
}

/// The SFCs and SFBs a source names that are no block of the program, or
/// one without its declaration: the SCL compiler calls a system block only
/// when the program holds it with its interface ("Function not defined",
/// import of a rebuilt upload). An upload need not hold every one its code
/// calls, and those it holds are one subblock each (testproj/mega uploaded
/// from PLCSIM: 93 of 93, "Function not defined" for SFC58 it holds).
pub(super) fn from_library(inputs: &[Input], declared: impl Fn(&str) -> bool) -> BTreeSet<String> {
    let held: BTreeSet<&String> = inputs.iter().map(|i| &i.block).collect();
    (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| &i.needs)
        .filter(|need| need.starts_with("SFC") || need.starts_with("SFB"))
        .filter(|need| !held.contains(need) || !declared(need))
        .cloned()
        .collect()
}

/// The blocks the sources name.
fn named_by_sources(inputs: &[Input]) -> BTreeSet<String> {
    (inputs.iter())
        .filter(|i| i.file.is_some())
        .flat_map(|i| i.needs.iter().cloned())
        .collect()
}

/// The DBs copied for a value no source gives that a source names.
pub(super) fn named_value_copies(
    inputs: &[Input],
    value_copied: &BTreeSet<String>,
) -> BTreeSet<String> {
    let named = named_by_sources(inputs);
    value_copied.intersection(&named).cloned().collect()
}

/// The global DBs another package made (F-DBs) that a source names: copied,
/// they keep their members from SCL, which reaches only a DB with its
/// declaration. An instance DB has its members from its FB's (import of a
/// rebuilt upload: 35 copied instance F-DBs the SCL names compiled).
pub(super) fn named_foreign_dbs(inputs: &[Input], program: &ProgramView) -> BTreeSet<String> {
    let named = named_by_sources(inputs);
    (program.entries())
        .filter(|e| e.kind == BlockType::Db && !e.db_from_source())
        .filter(|e| {
            (u16::try_from(e.number).ok()).is_some_and(|db| program.instance_fb(db).is_none())
        })
        .filter(|e| named.contains(&e.name))
        .map(|e| e.name.clone())
        .collect()
}
