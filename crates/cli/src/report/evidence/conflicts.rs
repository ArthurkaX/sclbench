//! Where two sources name one address differently: both are quoted, none
//! is picked.

use std::collections::{BTreeMap, BTreeSet};

/// The name one source gives an address of a program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(super) struct Claim {
    /// `io-list`, `symbol-table`, `panel` or `project` (the name in force).
    pub source: &'static str,
    /// The file, with the row of a list; for the name in force where it
    /// comes from.
    pub from: String,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct Conflict {
    pub program: String,
    pub address: String,
    pub claims: Vec<Claim>,
}

impl Conflict {
    /// `I 0.0<TAB>"Start" (io-list io.csv:2) | "Stop" (panel p.fwx)`.
    pub fn line(&self) -> String {
        let claims = self
            .claims
            .iter()
            .map(|c| format!("{:?} ({} {})", c.name, c.source, c.from))
            .collect::<Vec<_>>();
        format!("{}\t{}", self.address, claims.join(" | "))
    }
}

/// The claims by program and address, each with the file it came from.
#[derive(Default)]
pub(super) struct Claims {
    by_address: BTreeMap<(String, String), Vec<(String, Claim)>>,
}

impl Claims {
    /// `file` tells the sources apart: two rows or tags of one file are one
    /// source, whatever names they give.
    pub fn add(&mut self, program: &str, address: &str, file: &str, claim: Claim) {
        self.by_address
            .entry((program.to_owned(), address.to_owned()))
            .or_default()
            .push((file.to_owned(), claim));
    }

    /// The addresses two files name with no name in common, and how many
    /// of them each file takes part in.
    pub fn conflicts(self) -> (Vec<Conflict>, BTreeMap<String, usize>) {
        let mut found = Vec::new();
        let mut by_file: BTreeMap<String, usize> = BTreeMap::new();
        for ((program, address), claims) in self.by_address {
            let mut names: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
            for (file, claim) in &claims {
                names.entry(file).or_default().insert(plain(&claim.name));
            }
            let apart: BTreeSet<&str> = names
                .iter()
                .filter(|(file, own)| {
                    names
                        .iter()
                        .any(|(other, theirs)| other != *file && own.is_disjoint(theirs))
                })
                .map(|(file, _)| *file)
                .collect();
            if apart.is_empty() {
                continue;
            }
            for file in &apart {
                *by_file.entry((*file).to_owned()).or_default() += 1;
            }
            let mut quoted: Vec<Claim> = claims
                .iter()
                .filter(|(file, _)| apart.contains(file.as_str()))
                .map(|(_, claim)| claim.clone())
                .collect();
            quoted.sort();
            quoted.dedup();
            found.push(Conflict {
                program,
                address,
                claims: quoted,
            });
        }
        (found, by_file)
    }
}

/// Whether a panel's tag gives a DB member the name it has: a tag carries
/// the member's structure too (`Pump1_Speed` for `Speed` of `Pump1`).
pub(super) fn same_member(tag: &str, member: &str) -> bool {
    let (tag, member) = (plain(tag), plain(member));
    tag.ends_with(&member) || member.ends_with(&tag)
}

/// A name without case and signs: `Pump_On` and `pump on` are one name.
/// A name of signs only stays as it is.
fn plain(name: &str) -> String {
    let letters: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    match letters.is_empty() {
        true => name.to_owned(),
        false => letters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(claims: &[(&str, &str)]) -> (Vec<Conflict>, BTreeMap<String, usize>) {
        let mut all = Claims::default();
        for (file, name) in claims {
            let claim = Claim {
                source: "panel",
                from: (*file).to_owned(),
                name: (*name).to_owned(),
            };
            all.add("1", "I 0.0", file, claim);
        }
        all.conflicts()
    }

    #[test]
    fn two_files_with_no_name_in_common_conflict_and_both_are_quoted() {
        let (conflicts, by_file) = found(&[("a", "Start"), ("b", "Stop"), ("b", "Halt")]);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(
            conflicts[0].line(),
            "I 0.0\t\"Start\" (panel a) | \"Halt\" (panel b) | \"Stop\" (panel b)"
        );
        assert_eq!(by_file["a"], 1);
        assert_eq!(by_file["b"], 1);
    }

    #[test]
    fn one_file_or_the_same_name_is_no_conflict() {
        for claims in [
            [("a", "Start"), ("a", "Stop")],
            [("a", "Pump_On"), ("b", "pump on")],
        ] {
            assert_eq!(found(&claims).0, [], "{claims:?}");
        }
        assert_eq!(found(&[("a", "X"), ("a", "Start"), ("b", "Start")]).0, []);
        assert_eq!(found(&[("a", "+"), ("b", "-")]).0.len(), 1);
    }
}
