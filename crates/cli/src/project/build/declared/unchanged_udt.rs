//! Unchanged UDTs stay as copies of the original project instead of being
//! recompiled (recompiling gives them a new interface time stamp and can create
//! stamp conflicts with copied callers).
//!
//! A UDT is left as `copy` only when it is proven unchanged: it is a folder
//! UDT currently planned as a source, has no user edit, its final written text
//! equals the original declaration rendered without the naming layer byte for
//! byte (names, comments, initial values, header attributes), and every nested
//! `UDT` it references is likewise proven unchanged and present.

use super::super::order::Input;
use super::super::{Built, Given, Tables};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const REASON_KEY: &str = "unchanged UDT";
pub(super) const REASON_TEXT: &str = "unchanged UDT: matches the original declaration";

/// Returns the folder UDTs whose final source text equals the original
/// declaration byte for byte, have no user edit, and transitively reference
/// only UDTs in the same set.
pub(super) fn select(
    inputs: &[Input],
    files: &BTreeMap<String, String>,
    originals: &BTreeMap<String, String>,
    edits: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut by_name: BTreeMap<&str, &Input> = BTreeMap::new();
    let mut unchanged: BTreeSet<String> = BTreeSet::new();
    for input in inputs {
        if !input.block.starts_with("UDT") {
            continue;
        }
        by_name.insert(input.block.as_str(), input);
        let Some(file) = input.file.as_deref() else {
            continue;
        };
        if edits.contains(&input.block) {
            continue;
        }
        let Some(current) = files.get(file) else {
            continue;
        };
        let Some(original) = originals.get(&input.block) else {
            continue;
        };
        if current == original {
            unchanged.insert(input.block.clone());
        }
    }
    loop {
        let drop: Vec<String> = unchanged
            .iter()
            .filter(|name| {
                let Some(input) = by_name.get(name.as_str()) else {
                    return true;
                };
                !input
                    .needs
                    .iter()
                    .filter(|dep| dep.starts_with("UDT"))
                    .all(|dep| unchanged.contains(dep))
            })
            .cloned()
            .collect();
        if drop.is_empty() {
            break;
        }
        for name in drop {
            unchanged.remove(&name);
        }
    }
    unchanged
}

impl Built {
    /// Marks every folder UDT proven unchanged as `copy`, drops its generated
    /// `.awl` file, and records `unchanged UDT` in `copy_reasons`.
    pub(in crate::project::build) fn copy_unchanged_udts(
        &mut self,
        given: &Given<'_>,
        tables: &mut Tables,
    ) {
        let originals: BTreeMap<String, String> = given
            .program
            .original_udt_texts()
            .into_iter()
            .map(|(name, text)| (name, super::super::wrap::crlf(&text)))
            .collect();
        let mut edits: BTreeSet<String> = given
            .edits
            .iter()
            .filter(|(name, _)| name.starts_with("UDT"))
            .map(|(name, _)| name.clone())
            .collect();
        for input in &tables.inputs {
            if input.block.starts_with("UDT") && given.selection.block_has_names(&input.block) {
                edits.insert(input.block.clone());
            }
        }
        let keep = select(&tables.inputs, &self.files, &originals, &edits);
        for input in &mut tables.inputs {
            if !keep.contains(&input.block) {
                continue;
            }
            if let Some(file) = input.file.take()
                && let Some(text) = self.files.remove(&file)
            {
                self.unchanged_udt_sources
                    .insert(input.block.clone(), (file, text));
            }
            self.sources = self.sources.saturating_sub(1);
            self.copied += 1;
            self.set_copy_reason(&input.block, REASON_KEY, REASON_TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_UDT: &str = "TYPE UDT 1\r\nVERSION : 0.1\r\nSTRUCT\r\n  Speed : INT := 10; // rpm\r\nEND_STRUCT ;\r\nEND_TYPE\r\n";

    fn udt_input(name: &str, file: Option<&str>, needs: &[&str]) -> Input {
        Input {
            block: name.into(),
            file: file.map(str::to_owned),
            needs: needs.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn select_table() {
        let same = BASE_UDT.to_owned();
        let renamed = BASE_UDT.replace("Speed", "Rate");
        let recommented = BASE_UDT.replace("rpm", "Hz");
        let revalued = BASE_UDT.replace(":= 10", ":= 20");
        let reattributed = BASE_UDT.replace("VERSION : 0.1", "VERSION : 0.2");

        type Case<'a> = (
            &'a str,
            Vec<Input>,
            Vec<(&'a str, &'a str)>,
            Vec<(&'a str, &'a str)>,
            &'a [&'a str],
            &'a [&'a str],
        );
        let table: Vec<Case<'_>> = vec![
            (
                "equal",
                vec![udt_input("UDT1", Some("udt1.awl"), &[])],
                vec![("udt1.awl", &same)],
                vec![("UDT1", &same)],
                &[],
                &["UDT1"],
            ),
            (
                "different member name",
                vec![udt_input("UDT1", Some("udt1.awl"), &[])],
                vec![("udt1.awl", &renamed)],
                vec![("UDT1", &same)],
                &[],
                &[],
            ),
            (
                "different comment",
                vec![udt_input("UDT1", Some("udt1.awl"), &[])],
                vec![("udt1.awl", &recommented)],
                vec![("UDT1", &same)],
                &[],
                &[],
            ),
            (
                "different initial value",
                vec![udt_input("UDT1", Some("udt1.awl"), &[])],
                vec![("udt1.awl", &revalued)],
                vec![("UDT1", &same)],
                &[],
                &[],
            ),
            (
                "different attribute",
                vec![udt_input("UDT1", Some("udt1.awl"), &[])],
                vec![("udt1.awl", &reattributed)],
                vec![("UDT1", &same)],
                &[],
                &[],
            ),
            (
                "nested unchanged",
                vec![
                    udt_input("UDT1", Some("udt1.awl"), &["UDT2"]),
                    udt_input("UDT2", Some("udt2.awl"), &[]),
                ],
                vec![("udt1.awl", &same), ("udt2.awl", &same)],
                vec![("UDT1", &same), ("UDT2", &same)],
                &[],
                &["UDT1", "UDT2"],
            ),
            (
                "nested changed",
                vec![
                    udt_input("UDT1", Some("udt1.awl"), &["UDT2"]),
                    udt_input("UDT2", Some("udt2.awl"), &[]),
                ],
                vec![("udt1.awl", &same), ("udt2.awl", &renamed)],
                vec![("UDT1", &same), ("UDT2", &same)],
                &[],
                &[],
            ),
            (
                "nested missing",
                vec![udt_input("UDT1", Some("udt1.awl"), &["UDT9"])],
                vec![("udt1.awl", &same)],
                vec![("UDT1", &same)],
                &[],
                &[],
            ),
            (
                "user edit",
                vec![udt_input("UDT1", Some("udt1.awl"), &[])],
                vec![("udt1.awl", &same)],
                vec![("UDT1", &same)],
                &["UDT1"],
                &[],
            ),
        ];

        for (label, inputs, files, originals, edits, expected) in table {
            let files: BTreeMap<String, String> = files
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            let originals: BTreeMap<String, String> = originals
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            let edits: BTreeSet<String> = edits.iter().map(|s| (*s).to_owned()).collect();
            let want: BTreeSet<String> = expected.iter().map(|s| (*s).to_owned()).collect();
            assert_eq!(select(&inputs, &files, &originals, &edits), want, "{label}");
        }
    }

    #[test]
    fn patch_restores_when_udt_moves_from_source_to_copy() {
        let base = crate::project::build::patch::BaseProgram::with_compiled(&["UDT1"]);
        let order = [
            udt_input("UDT1", None, &[]),
            udt_input("UDT2", Some("udt2.awl"), &["UDT1"]),
        ];
        let none = BTreeSet::new();
        let patch = crate::project::build::patch::patch(
            &order,
            &none,
            &none,
            &none,
            |file| file == "udt2.awl",
            Some(&base),
        );
        assert_eq!(patch.recopied, ["UDT1"]);
        assert_eq!(
            patch.compiles,
            BTreeSet::from(["UDT2".to_owned()]),
            "a dependent source still compiles after the restored UDT"
        );
        assert_eq!(
            patch.restoring("UDT1\tcopy\r\nUDT2\tudt2.awl\r\n"),
            "UDT1\trestore\r\nUDT2\tudt2.awl\r\n"
        );
    }
}
