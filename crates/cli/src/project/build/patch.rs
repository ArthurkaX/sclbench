//! `sclbench build --patch BASE`: the part of a build that compiles again
//! over a project that already holds BASE's import. A full import of a real
//! upload compiles some 770 sources (25 min and more in STEP 7); a change of
//! names touches a few blocks and the blocks naming them. A source BASE's
//! import refused compiles again too, as the project holds the original there.

use super::order::Input;
use super::{COPY, DROP, LIBRARY, ORDER, PUT_BACK, RECORD, REGENERATE};
use crate::exit::Failure;
use crate::project::rendered::{io, read_record};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// The patch's order in each program's folder: `order.txt`'s lines, a
/// block that need not compile again as `BLOCK<TAB>copy`.
pub(super) const PATCH: &str = "patch.txt";
/// A patch line `BLOCK<TAB>restore`: a block BASE compiled from its source
/// that this build copies (the lifter refuses it now), which the import
/// takes from the original again over BASE's compile.
const RESTORE: &str = "restore";
/// The import's summary in a program's folder of a build: `ops::import_build`
/// writes it there when it imports that folder, `vm import` copies it back.
pub(crate) const IMPORT_RESULT: &str = "import.json";

/// A build imported before.
pub(super) struct Base {
    /// The hash of each file it wrote, by path in the build.
    hashes: BTreeMap<String, String>,
    /// By program folder.
    programs: BTreeMap<String, BaseProgram>,
}

/// A program of BASE.
#[derive(Debug, Default)]
pub(super) struct BaseProgram {
    /// The blocks its order leaves compiled from its sources (not those
    /// copied, nor those whose original goes back).
    compiled: BTreeSet<String>,
    /// The blocks the base build kept as originals.
    kept: BTreeSet<String>,
    import: Import,
}

#[cfg(test)]
impl BaseProgram {
    pub(super) fn with_compiled(blocks: &[&str]) -> Self {
        Self {
            compiled: blocks.iter().map(|b| (*b).to_owned()).collect(),
            kept: BTreeSet::new(),
            import: Import::None,
        }
    }
}

/// What is known of BASE's import.
#[derive(Debug, Default)]
enum Import {
    /// No summary, or one that does not read: said in the report.
    Unknown(String),
    /// The summary: the blocks that failed, each with its note, and the
    /// error that stopped the script, empty when it ran to its end.
    Ran {
        failed: BTreeMap<String, String>,
        error: String,
    },
    /// No BASE at all (the patch's own tests).
    #[default]
    None,
}

impl Import {
    fn read(path: &Path) -> Self {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Self::Unknown(format!("no import result in {}", path.display()));
            }
            Err(e) => return Self::Unknown(format!("{}: {e}", path.display())),
        };
        Self::parse(&text).unwrap_or_else(|why| Self::Unknown(format!("{}: {why}", path.display())))
    }

    fn parse(text: &str) -> Result<Self, String> {
        let v: Value =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let blocks = (v["kind"] == "import")
            .then(|| v["blocks"].as_array())
            .flatten()
            .ok_or("not an import's summary")?;
        // a `put-back` outcome is no failure: a generated block and the
        // instance DB with it go back by design
        let failed = (blocks.iter())
            .filter(|b| b["outcome"] == "failed")
            .filter_map(|b| {
                let note = b["note"].as_str().unwrap_or_default();
                let note = note.split_whitespace().collect::<Vec<_>>().join(" ");
                Some((b["item"].as_str()?.to_owned(), note))
            })
            .collect();
        Ok(Self::Ran {
            failed,
            error: v["error"].as_str().unwrap_or_default().to_owned(),
        })
    }

    fn failed(&self) -> impl Iterator<Item = (&String, &String)> {
        match self {
            Self::Ran { failed, .. } => Some(failed),
            _ => None,
        }
        .into_iter()
        .flatten()
    }
}

impl Base {
    /// Read before the new build writes: BASE may be its own folder.
    pub fn read(dir: &Path) -> Result<Self, Failure> {
        let record = dir.join(RECORD);
        if !record.exists() {
            return Err(Failure::input(format!(
                "{}: no {RECORD}: not a build to patch",
                dir.display()
            )));
        }
        let text = fs::read_to_string(&record).map_err(|e| io(&record, e))?;
        let hashes = read_record(&text);
        let kept = kept_by_program(&text);
        let mut programs = BTreeMap::new();
        for plc in hashes
            .keys()
            .filter_map(|f| f.strip_suffix(&format!("/{ORDER}")))
        {
            let path = dir.join(plc).join(ORDER);
            let bytes = fs::read(&path).map_err(|e| io(&path, e))?;
            let program = BaseProgram {
                compiled: compiled_blocks(&String::from_utf8_lossy(&bytes)),
                kept: kept.get(plc).cloned().unwrap_or_default(),
                import: Import::read(&dir.join(plc).join(IMPORT_RESULT)),
            };
            programs.insert(plc.to_owned(), program);
        }
        Ok(Self { hashes, programs })
    }

    /// Whether `file` (a path in the build) is not the file BASE wrote.
    pub fn changed(&self, file: &str, hash: &str) -> bool {
        self.hashes.get(file).is_none_or(|h| h != hash)
    }

    pub fn program(&self, plc: &str) -> Option<&BaseProgram> {
        self.programs.get(plc)
    }
}

/// The blocks an order leaves compiled from its sources.
fn compiled_blocks(order: &str) -> BTreeSet<String> {
    let mut compiled = BTreeSet::new();
    let mut dropped = BTreeSet::new();
    for line in order.lines() {
        let mut words = line.split('\t').map(str::trim);
        let (Some(block), Some(how)) = (words.next(), words.next()) else {
            continue;
        };
        if how == DROP {
            dropped.insert(block.to_owned());
            continue;
        }
        let back = words.next() == Some(PUT_BACK);
        let source = ![COPY, LIBRARY, REGENERATE, RESTORE].contains(&how) && block != "names";
        if source && !back {
            compiled.insert(block.to_owned());
        }
    }
    compiled.retain(|b| !dropped.contains(b));
    compiled
}

/// The blocks each program kept in the base build, from the record's
/// `kept = ["plc/BLOCK", ...]` line.
fn kept_by_program(record: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in record.lines().take_while(|line| line.trim() != "[files]") {
        let Some(list) = line
            .trim()
            .strip_prefix("kept = [")
            .and_then(|rest| rest.strip_suffix(']'))
        else {
            continue;
        };
        for item in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let item = item.trim_matches('"');
            if let Some((plc, block)) = item.split_once('/') {
                out.entry(plc.to_owned())
                    .or_default()
                    .insert(block.to_owned());
            }
        }
    }
    out
}

/// What compiles again, and why.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Patch {
    /// Every block of the order that compiles: from its source, or from
    /// STEP 7's generated source (a `generate` line kept).
    pub compiles: BTreeSet<String>,
    /// The blocks whose source is not BASE's.
    pub changed: BTreeSet<String>,
    /// The blocks whose source BASE's import refused, with the note it left:
    /// they compile again, changed or not.
    pub failed: BTreeMap<String, String>,
    /// What the report says of BASE's import besides: no result, an import
    /// that stopped, a failed block this build has no source of.
    pub notes: Vec<String>,
    /// The copied blocks without declaration a kept source needs, compiled
    /// again from STEP 7's generated source first.
    pub generated: BTreeSet<String>,
    /// The blocks BASE compiled from source that this build copies: the
    /// project holds BASE's compile of them, the import restores them.
    pub recopied: Vec<String>,
    /// Blocks kept in BASE whose keep was withdrawn: compiled again even
    /// when their source text is the same as in BASE.
    pub withdrawn: BTreeSet<String>,
    /// The source inputs of the build the patch was cut from: what
    /// `compiles` is compared with.
    pub sources: usize,
}

/// The copied blocks without declaration that sources compiling now need
/// declared, and the instance DBs that go back with them.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct GenerateFirst {
    /// Compiled from STEP 7's generated source first.
    pub generated: BTreeSet<String>,
    /// The put-back instance DBs naming a generated block: compiled with it.
    pub back: Vec<String>,
}

/// Blocks named by `compiles`, traversing DBs (to their FB/UDTs), FBs
/// (to nested FBs/UDTs), FCs (to UDTs in their interface), and UDTs (to
/// nested UDTs): what STEP 7 needs declared or present when `compiles`
/// compiles.
fn named_through<'a>(order: &'a [Input], compiles: &BTreeSet<String>) -> BTreeSet<&'a String> {
    let needs: BTreeMap<&str, &BTreeSet<String>> =
        order.iter().map(|i| (i.block.as_str(), &i.needs)).collect();
    let mut named: BTreeSet<&String> = BTreeSet::new();
    let mut todo: Vec<&String> = (order.iter())
        .filter(|i| compiles.contains(&i.block))
        .flat_map(|i| &i.needs)
        .collect();
    while let Some(n) = todo.pop() {
        if !named.insert(n) {
            continue;
        }
        let inner = needs.get(n.as_str()).into_iter().copied().flatten();
        match (
            n.starts_with("DB"),
            n.starts_with("FB"),
            n.starts_with("FC"),
            n.starts_with("UDT"),
        ) {
            (true, _, _, _) | (_, _, _, true) => todo.extend(inner),
            (_, true, _, _) => {
                todo.extend(inner.filter(|m| m.starts_with("FB") || m.starts_with("UDT")))
            }
            (_, _, true, _) => todo.extend(inner.filter(|m| m.starts_with("UDT"))),
            _ => {}
        }
    }
    named
}

/// What `compiles` (the blocks that compile from their source) need
/// generated first: the one rule of a patch and of `edit --check`.
pub(super) fn generate_first(
    order: &[Input],
    regenerated: &BTreeSet<String>,
    put_back: &BTreeSet<String>,
    compiles: &BTreeSet<String>,
) -> GenerateFirst {
    // what the kept sources name; through a DB what it names (an instance
    // DB its FB), through an FB the FBs it holds, as far as they go: SCL
    // reading a member through an instance DB needs every FB of that
    // instance declared (holdout D: FB113 reads DB121, an instance of
    // FB120, which holds FB111, an upload's FB without declaration: "Non-
    // existent function block or missing instance declaration" unless FB111
    // is generated first, as in the full import)
    let needs: BTreeMap<&str, &BTreeSet<String>> =
        order.iter().map(|i| (i.block.as_str(), &i.needs)).collect();
    let named = named_through(order, compiles);
    // a generated FB's source declares its multi-instances: a copied one
    // without declaration is generated with it, as regenerated() found it
    let mut generated = BTreeSet::new();
    let mut todo: Vec<&String> = regenerated.iter().filter(|b| named.contains(b)).collect();
    while let Some(block) = todo.pop() {
        if generated.insert(block.clone()) {
            let inner = needs.get(block.as_str()).into_iter().copied().flatten();
            todo.extend(inner.filter(|n| regenerated.contains(*n)));
        }
    }
    let back: Vec<String> = (order.iter())
        .filter(|i| put_back.contains(&i.block) && i.needs.iter().any(|n| generated.contains(n)))
        .map(|i| i.block.clone())
        .collect();
    GenerateFirst { generated, back }
}

/// The patch of `order` against BASE: the sources `changed` says differ
/// (by file name), those BASE's import refused, and every source naming a
/// block that compiles again,
/// as STEP 7 checks a caller, an instance DB, a user of a UDT against the
/// time stamp of what it names. A copied block a kept source needs
/// declared compiles first from its generated source again, with the
/// instance DBs that go back with it; a copy naming a block that compiles
/// again stays a copy, as in a full import.
fn propagate_needs(
    order: &[Input],
    source: impl Fn(&&Input) -> bool,
    compiles: &mut BTreeSet<String>,
) {
    loop {
        let more: Vec<String> = (order.iter().filter(&source))
            .filter(|i| {
                !compiles.contains(&i.block) && i.needs.iter().any(|n| compiles.contains(n))
            })
            .map(|i| i.block.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        compiles.extend(more);
    }
}

pub(super) fn patch(
    order: &[Input],
    regenerated: &BTreeSet<String>,
    put_back: &BTreeSet<String>,
    drops: &BTreeSet<String>,
    changed: impl Fn(&str) -> bool,
    base: Option<&BaseProgram>,
) -> Patch {
    let source = |i: &&Input| i.file.is_some() && !regenerated.contains(&i.block);
    let changed: BTreeSet<String> = (order.iter().filter(source))
        .filter(|i| i.file.as_deref().is_some_and(&changed))
        .map(|i| i.block.clone())
        .collect();
    // an instance DB that goes back by design compiles only with its FB,
    // and ends as the original whether it failed or not
    let sources: BTreeSet<&str> = (order.iter().filter(source))
        .map(|i| i.block.as_str())
        .collect();
    let failed: BTreeMap<String, String> = (base.into_iter())
        .flat_map(|b| b.import.failed())
        .filter(|(b, _)| sources.contains(b.as_str()) && !put_back.contains(*b))
        .map(|(b, note)| (b.clone(), note.clone()))
        .collect();
    let withdrawn: BTreeSet<String> = (order.iter().filter(source))
        .filter(|i| base.is_some_and(|b| b.kept.contains(&i.block)))
        .map(|i| i.block.clone())
        .collect();
    let mut compiles = changed.clone();
    compiles.extend(withdrawn.iter().cloned());
    compiles.extend(failed.keys().cloned());
    propagate_needs(order, source, &mut compiles);
    let needs_map: BTreeMap<&str, &BTreeSet<String>> =
        order.iter().map(|i| (i.block.as_str(), &i.needs)).collect();
    let needed_drops = loop {
        let named = named_through(order, &compiles);
        let needed_drops: BTreeSet<String> = named
            .iter()
            .filter(|n| drops.contains(**n) && sources.contains(n.as_str()))
            .map(|n| (*n).clone())
            .collect();
        let stale_holders: Vec<String> = named
            .into_iter()
            .filter(|n| {
                !drops.contains(*n)
                    && sources.contains(n.as_str())
                    && !compiles.contains(*n)
                    && needs_map
                        .get(n.as_str())
                        .is_some_and(|ns| ns.iter().any(|d| needed_drops.contains(d)))
            })
            .cloned()
            .collect();
        if stale_holders.is_empty() {
            break needed_drops;
        }
        compiles.extend(stale_holders);
        propagate_needs(order, source, &mut compiles);
    };
    compiles.extend(needed_drops);
    let first = generate_first(order, regenerated, put_back, &compiles);
    let generated = first.generated;
    compiles.extend(first.back);
    compiles.extend(generated.iter().cloned());
    let now: BTreeSet<&str> = (order.iter().filter(source))
        .filter(|i| !put_back.contains(&i.block))
        .map(|i| i.block.as_str())
        .collect();
    let recopied: Vec<String> = (base.into_iter())
        .flat_map(|b| &b.compiled)
        .filter(|b| !now.contains(b.as_str()))
        .cloned()
        .collect();
    let notes = base.map_or_else(Vec::new, |b| notes(&b.import, &sources, &recopied));
    Patch {
        compiles,
        changed,
        failed,
        notes,
        generated,
        recopied,
        withdrawn,
        sources: order.iter().filter(source).count(),
    }
}

fn notes(import: &Import, sources: &BTreeSet<&str>, recopied: &[String]) -> Vec<String> {
    match import {
        Import::Unknown(why) => vec![format!(
            "{why}: a source that failed in the base build's import is not known"
        )],
        Import::Ran { failed, error } => {
            let stopped =
                (!error.is_empty()).then(|| format!("the base build's import stopped: {error}"));
            let gone = (failed.keys())
                .filter(|b| !sources.contains(b.as_str()) && !recopied.contains(b))
                .map(|b| {
                    format!(
                        "{b} failed in the base build's import and has no source here: \
                         the project holds what that import left"
                    )
                });
            stopped.into_iter().chain(gone).collect()
        }
        Import::None => Vec::new(),
    }
}

impl Patch {
    /// The patch's order from the build's order text with every block that
    /// does not compile again as a copy: a recopied block's line restores it.
    pub fn restoring(&self, text: &str) -> String {
        let copy = format!("\t{COPY}");
        (text.split_inclusive('\n'))
            .map(|line| match line.split_once(copy.as_str()) {
                Some((block, end)) if self.recopied.iter().any(|b| b == block) => {
                    format!("{block}\t{RESTORE}{end}")
                }
                _ => line.to_owned(),
            })
            .collect()
    }

    /// What the patch made, one line per program folder and one per block it
    /// takes from the original again. The first line says how many sources
    /// compile, of the build's, so a patch is told from a full build at a
    /// glance.
    pub fn report(&self, plc: &str) -> Vec<String> {
        let failed = (self.failed.keys())
            .filter(|b| !self.changed.contains(*b))
            .count();
        let again = self.compiles.len() - self.changed.len() - failed - self.generated.len();
        let mut lines = vec![format!(
            "{plc}/{PATCH}: {} sources to compile (of {}): {} changed since the base build, \
             {}{again} more compile again as they name one{}",
            self.compiles.len(),
            self.sources,
            self.changed.len(),
            match failed {
                0 => String::new(),
                n => format!("{n} more failed in its import, "),
            },
            match self.generated.len() {
                0 => String::new(),
                n => format!(", {n} generated first"),
            }
        )];
        lines.extend(self.failed.iter().map(|(block, note)| {
            format!(
                "patch\t{plc}\t{block} failed in the base build's import ({note}): \
                 compiles again"
            )
        }));
        lines.extend(self.notes.iter().map(|n| format!("patch\t{plc}\t{n}")));
        lines.extend(self.recopied.iter().map(|block| {
            format!(
                "patch\t{plc}\t{block} compiled from source in the base build is copied now: \
                 restored from the original"
            )
        }));
        lines.extend(self.withdrawn.iter().map(|block| {
            format!("patch\t{plc}\t{block} was kept in the base build and is compiled again")
        }));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(block: &str, file: Option<&str>, needs: &[&str]) -> Input {
        Input {
            block: block.to_owned(),
            file: file.map(str::to_owned),
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    /// UDT5 ← FB10 ← DB15 (its instance) ← FC7, OB1 copied naming FC7;
    /// FC20 alone. The changed file and what compiles with it, one row a
    /// case: (changed files, compiles).
    #[test]
    fn what_names_a_changed_block_compiles_again() {
        let order = [
            input("UDT5", Some("udt5.awl"), &[]),
            input("FB10", Some("fb10.scl"), &["UDT5"]),
            input("DB15", Some("db15.awl"), &["FB10"]),
            input("FC7", Some("fc7.scl"), &["DB15"]),
            input("OB1", None, &["FC7"]),
            input("FC20", Some("fc20.scl"), &[]),
        ];
        let cases: [(&[&str], &[&str]); 5] = [
            (&[], &[]),
            (&["fc20.scl"], &["FC20"]),
            (&["fc7.scl"], &["FC7"]),
            (&["db15.awl"], &["DB15", "FC7"]),
            (&["udt5.awl"], &["DB15", "FB10", "FC7", "UDT5"]),
        ];
        let none = BTreeSet::new();
        for (files, expected) in cases {
            let patch = patch(&order, &none, &none, &none, |f| files.contains(&f), None);
            assert_eq!(
                patch.compiles.iter().collect::<Vec<_>>(),
                expected.iter().collect::<Vec<_>>(),
                "{files:?}"
            );
        }
    }

    /// FC30 copied without its declaration (an upload's) and generated for
    /// the SCL naming it; FB40 likewise, with its instance DB41 put back.
    /// Only a kept source brings them to compile again.
    #[test]
    fn a_generated_block_compiles_again_only_for_a_kept_source() {
        let order = [
            input("FC30", None, &[]),
            input("FB40", None, &[]),
            input("DB41", Some("db41.awl"), &["FB40"]),
            input("FC7", Some("fc7.scl"), &["FC30", "DB41"]),
            input("FC8", Some("fc8.scl"), &["FB40"]),
        ];
        let regenerated = BTreeSet::from(["FC30".to_owned(), "FB40".to_owned()]);
        let put_back = BTreeSet::from(["DB41".to_owned()]);
        let none = BTreeSet::new();
        let quiet = patch(&order, &regenerated, &put_back, &none, |_| false, None);
        assert_eq!(
            quiet,
            Patch {
                sources: 3,
                ..Patch::default()
            }
        );
        let fc8 = patch(
            &order,
            &regenerated,
            &put_back,
            &none,
            |f| f == "fc8.scl",
            None,
        );
        let fc8_compiles = fc8.compiles.iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(fc8_compiles, ["DB41", "FB40", "FC8"]);
        assert_eq!(fc8.generated.len(), 1);
        let fc7 = patch(
            &order,
            &regenerated,
            &put_back,
            &none,
            |f| f == "fc7.scl",
            None,
        );
        let fc7_compiles = fc7.compiles.iter().map(String::as_str).collect::<Vec<_>>();
        // FC7 calls through DB41: FB40 declared again, DB41 with it
        assert_eq!(fc7_compiles, ["DB41", "FB40", "FC30", "FC7"]);
    }

    /// FB40 generated again holds FB41, copied without its declaration too,
    /// as a multi-instance: its generated source declares FB41, which is
    /// generated first with it, as in a full import.
    #[test]
    fn a_generated_fb_brings_its_multi_instances() {
        let order = [
            input("FB41", None, &[]),
            input("FB40", None, &["FB41"]),
            input("FC8", Some("fc8.scl"), &["FB40"]),
        ];
        let regenerated = BTreeSet::from(["FB40".to_owned(), "FB41".to_owned()]);
        let none = BTreeSet::new();
        let fc8 = patch(&order, &regenerated, &none, &none, |f| f == "fc8.scl", None);
        let generated = fc8.generated.iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(generated, ["FB40", "FB41"]);
    }

    /// FB113 reads a member of DB121, the instance of FB120 (a kept source),
    /// which holds FB111, an upload's FB without declaration, as a
    /// multi-instance: FB111 is generated first for FB113, as in the full
    /// import (holdout D, a VM write of a patch: STEP 7's "Non-existent function
    /// block or missing instance declaration" at the member otherwise). An FC
    /// FB120 calls is not.
    #[test]
    fn an_instance_db_brings_the_fbs_its_fb_holds() {
        let order = [
            input("FB111", None, &[]),
            input("FC5", None, &[]),
            input("FB120", Some("fb120.scl"), &["FB111", "FC5"]),
            input("DB121", Some("db121.awl"), &["FB120"]),
            input("FB113", Some("fb113.scl"), &["DB121"]),
        ];
        let regenerated = BTreeSet::from(["FB111".to_owned(), "FC5".to_owned()]);
        let none = BTreeSet::new();
        let fb113 = patch(
            &order,
            &regenerated,
            &none,
            &none,
            |f| f == "fb113.scl",
            None,
        );
        let generated = fb113
            .generated
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(generated, ["FB111"]);
        let compiles = fb113
            .compiles
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(compiles, ["FB111", "FB113"]);
    }

    /// The first line of a patch's report says what compiles, of the build's
    /// sources: a patch of few is told from a full build at once.
    #[test]
    fn the_report_says_how_many_sources_compile_of_the_builds() {
        let order = [
            input("FC7", Some("fc7.scl"), &[]),
            input("FC8", Some("fc8.scl"), &["FC7"]),
            input("FC9", Some("fc9.scl"), &[]),
            input("OB1", None, &["FC7"]),
        ];
        let none = BTreeSet::new();
        // FC8 names FC7: a change of FC7 compiles both, of 3 sources
        let patch = patch(&order, &none, &none, &none, |f| f == "fc7.scl", None);
        let lines = patch.report("00000001");
        assert_eq!(
            lines[0],
            "00000001/patch.txt: 2 sources to compile (of 3): 1 changed since the base build, \
             1 more compile again as they name one"
        );
        // FC9 alone: one of the three
        let one = super::patch(&order, &none, &none, &none, |f| f == "fc9.scl", None);
        assert_eq!(
            one.report("00000001")[0],
            "00000001/patch.txt: 1 sources to compile (of 3): 1 changed since the base build, \
             0 more compile again as they name one"
        );
    }

    /// A block BASE compiled from source and this build copies is told; one
    /// whose original went back in BASE is not.
    #[test]
    fn a_block_compiled_in_the_base_and_copied_now_is_told() {
        let base = compiled_blocks(
            "SFC20\tlibrary\r\nFC7\tfc7.scl\r\nFC9\tfc9.scl\r\nFB40\tgenerate\r\n\
             DB41\tdb41.awl\toriginal\r\nOB1\tcopy\r\n",
        );
        let base_blocks = base.iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(base_blocks, ["FC7", "FC9"]);
        let order = [
            input("FC7", Some("fc7.scl"), &[]),
            input("FC9", None, &[]),
            input("OB1", None, &["FC7"]),
        ];
        let none = BTreeSet::new();
        let base = BaseProgram {
            compiled: base,
            kept: BTreeSet::new(),
            import: Import::None,
        };
        let patch = patch(&order, &none, &none, &none, |_| false, Some(&base));
        assert_eq!(patch.recopied, ["FC9"]);
        let text = "FC7\tcopy\r\nFC9\tcopy\r\nOB1\tcopy\r\n";
        assert_eq!(
            patch.restoring(text),
            "FC7\tcopy\r\nFC9\trestore\r\nOB1\tcopy\r\n"
        );
    }

    /// FC7's source and DB41's (an instance that goes back by design) the
    /// same as BASE's, FC7 and OB9 failed in its import, FC30 put back by
    /// design: FC7 compiles with FC8 naming it; OB9 has no source to give.
    #[test]
    fn a_failed_source_compiles_again_with_what_names_it() {
        let order = [
            input("FC30", None, &[]),
            input("DB41", Some("db41.awl"), &["FC30"]),
            input("FC7", Some("fc7.scl"), &[]),
            input("FC8", Some("fc8.scl"), &["FC7"]),
            input("FC9", Some("fc9.scl"), &[]),
        ];
        let regenerated = BTreeSet::from(["FC30".to_owned()]);
        let put_back = BTreeSet::from(["DB41".to_owned()]);
        let json = "\u{feff}{\"kind\":\"import\",\"blocks\":[\
            {\"item\":\"FC7\",\"outcome\":\"failed\",\"note\":\"E: L 3\\r\\nC 1\"},\
            {\"item\":\"DB41\",\"outcome\":\"failed\"},\
            {\"item\":\"OB9\",\"outcome\":\"failed\"},\
            {\"item\":\"FC30\",\"outcome\":\"put-back\"}]}";
        let base = BaseProgram {
            compiled: BTreeSet::new(),
            kept: BTreeSet::new(),
            import: Import::parse(json).unwrap(),
        };
        let none = BTreeSet::new();
        let patch = patch(
            &order,
            &regenerated,
            &put_back,
            &none,
            |_| false,
            Some(&base),
        );
        let compiles = patch
            .compiles
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(compiles, ["FC7", "FC8"]);
        assert_eq!(
            patch.report("1"),
            [
                "1/patch.txt: 2 sources to compile (of 4): 0 changed since the base build, \
                 1 more failed in its import, 1 more compile again as they name one",
                "patch\t1\tFC7 failed in the base build's import (E: L 3 C 1): compiles again",
                "patch\t1\tOB9 failed in the base build's import and has no source here: \
                 the project holds what that import left",
            ]
        );
    }

    /// A summary of another kind, or cut short, is no result.
    #[test]
    fn only_an_imports_summary_is_read() {
        for text in [
            "{\"kind\":\"smoke\",\"blocks\":[]}",
            "{\"kind\":\"import\"",
            "{}",
        ] {
            assert!(Import::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn dropped_udt_compiles_when_its_user_changes_without_pulling_other_users() {
        let order = [
            input("UDT2", Some("udt2.awl"), &[]),
            input("UDT3", Some("udt3.awl"), &["UDT2"]),
            input("FC211", Some("fc211.scl"), &["UDT3"]),
            input("FC213", Some("fc213.scl"), &["UDT3"]),
            input("DB201", Some("db201.awl"), &["UDT3"]),
        ];
        let none = BTreeSet::new();
        let drops = BTreeSet::from(["UDT2".to_owned(), "UDT3".to_owned()]);
        let patch = patch(&order, &none, &none, &drops, |f| f == "fc211.scl", None);
        let compiles: Vec<&str> = patch.compiles.iter().map(String::as_str).collect();
        // FC211 needs UDT3 (which needs UDT2), while unchanged FC213 and DB201 stay copied.
        assert_eq!(compiles, ["FC211", "UDT2", "UDT3"]);

        let base_order =
            "UDT2\tudt2.awl\r\nUDT3\tudt3.awl\r\nFC211\tfc211.scl\r\nUDT2\tdrop\r\nUDT3\tdrop\r\n";
        let compiled: Vec<String> = compiled_blocks(base_order).into_iter().collect();
        assert_eq!(compiled, ["FC211"]);
    }

    #[test]
    fn dropped_udt_named_through_unchanged_db_compiles_and_drops_in_patch() {
        let order = [
            input("UDT1", Some("udt1.awl"), &[]),
            input("UDT5", Some("udt5.awl"), &[]),
            input("DB110", Some("db110.awl"), &["UDT1"]),
            input("DB111", Some("db111.awl"), &["UDT5"]),
            input("FC100", Some("fc100.scl"), &["DB110", "DB111"]),
        ];
        let none = BTreeSet::new();
        let drops = BTreeSet::from(["UDT5".to_owned()]);
        let patch = patch(&order, &none, &none, &drops, |f| f == "fc100.scl", None);
        let compiles: Vec<&str> = patch.compiles.iter().map(String::as_str).collect();
        // FC100 reads DB111 (unchanged) which holds dropped UDT5 -> UDT5 and DB111 compile,
        // UDT5 drops; ordinary UDT1 (not in drops) and DB110 stay copied.
        assert_eq!(compiles, ["DB111", "FC100", "UDT5"]);
        let text = super::super::order_text(&order, &none, &none, &none, &drops, |i| {
            patch.compiles.contains(&i.block)
        });
        assert_eq!(
            text,
            "UDT1\tcopy\r\nUDT5\tudt5.awl\r\nDB110\tcopy\r\nDB111\tdb111.awl\r\nFC100\tfc100.scl\r\nUDT5\tdrop\r\n"
        );
    }
    /// A newly kept block BASE compiled from source is copied now: the
    /// patch restores it, and its callers do not compile again.
    #[test]
    fn a_newly_kept_block_is_restored_without_recompiling_callers() {
        let order = [
            input("FC7", None, &[]),
            input("FB10", Some("fb10.scl"), &["FC7"]),
        ];
        let none = BTreeSet::new();
        let base = BaseProgram {
            compiled: BTreeSet::from(["FC7".to_owned(), "FB10".to_owned()]),
            kept: BTreeSet::new(),
            import: Import::None,
        };
        let patch = patch(&order, &none, &none, &none, |_| false, Some(&base));
        assert!(patch.compiles.is_empty(), "{:?}", patch.compiles);
        assert_eq!(patch.recopied, ["FC7"]);
        assert_eq!(
            patch.restoring("FC7\tcopy\r\nFB10\tcopy\r\n"),
            "FC7\trestore\r\nFB10\tcopy\r\n"
        );
    }

    /// A kept block BASE also kept is unchanged: no restore, no compile, no line.
    #[test]
    fn a_kept_block_unchanged_leaves_no_patch_line() {
        let order = [input("FC7", None, &[])];
        let none = BTreeSet::new();
        let base = BaseProgram {
            compiled: BTreeSet::new(),
            kept: BTreeSet::from(["FC7".to_owned()]),
            import: Import::None,
        };
        let patch = patch(&order, &none, &none, &none, |_| false, Some(&base));
        assert!(patch.compiles.is_empty());
        assert!(patch.recopied.is_empty());
        assert!(patch.withdrawn.is_empty());
        assert_eq!(patch.report("PLC").len(), 1, "{:?}", patch.report("PLC"));
        assert_eq!(patch.restoring("FC7\tcopy\r\n"), "FC7\tcopy\r\n");
    }

    /// A withdrawn keep compiles again even when its source text matches BASE.
    #[test]
    fn a_withdrawn_keep_compiles_even_when_the_text_matches_base() {
        let order = [input("FC7", Some("fc7.scl"), &[])];
        let none = BTreeSet::new();
        let base = BaseProgram {
            compiled: BTreeSet::new(),
            kept: BTreeSet::from(["FC7".to_owned()]),
            import: Import::None,
        };
        let patch = patch(&order, &none, &none, &none, |_| false, Some(&base));
        let compiles: Vec<&str> = patch.compiles.iter().map(String::as_str).collect();
        assert_eq!(compiles, ["FC7"]);
        assert_eq!(
            patch
                .withdrawn
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["FC7"]
        );
        assert_eq!(
            patch.report("PLC").join("\n"),
            "PLC/patch.txt: 1 sources to compile (of 1): 0 changed since the base build, \
1 more compile again as they name one\npatch\tPLC\tFC7 was kept in the base build and is compiled again"
        );
    }

    /// A later patch compiling a caller of a kept block generates the kept
    /// block first from its declarations and puts the original back.
    #[test]
    fn a_later_patch_compiles_a_caller_with_the_kept_block_generated_first() {
        let order = [
            input("FC30", None, &[]),
            input("FB40", Some("fb40.scl"), &["FC30"]),
        ];
        let regenerated = BTreeSet::from(["FC30".to_owned()]);
        let none = BTreeSet::new();
        let base = BaseProgram {
            compiled: BTreeSet::from(["FB40".to_owned()]),
            kept: BTreeSet::from(["FC30".to_owned()]),
            import: Import::None,
        };
        let patch = patch(
            &order,
            &regenerated,
            &none,
            &none,
            |f| f == "fb40.scl",
            Some(&base),
        );
        let generated: Vec<&str> = patch.generated.iter().map(String::as_str).collect();
        assert_eq!(generated, ["FC30"]);
        let compiles: Vec<&str> = patch.compiles.iter().map(String::as_str).collect();
        assert_eq!(compiles, ["FB40", "FC30"]);
        let text = super::super::order_text(&order, &regenerated, &none, &none, &none, |i| {
            patch.compiles.contains(&i.block)
        });
        assert!(
            text.contains("FC30\tgenerate\r\n") && text.contains("FB40\tfb40.scl\r\n"),
            "{text}"
        );
        assert!(
            patch.report("PLC")[0].contains("1 generated first"),
            "{:?}",
            patch.report("PLC")
        );
    }
}
