//! After the compiles over their blocks: a data block compiled over itself keeps its interface
//! stamp when its own declaration reads the same, even when the UDT it derives from or the FB
//! it is the instance of got a new interface in this import. STEP 7 then flags the DB against
//! it (mega, 12-11: DB8, DB41, DB63 against UDT111, UDT117). Such a DB is compiled once more
//! into the gap its removal leaves, so its interface stamp is new too.

use super::Import;
use super::order::{How, Order};
use super::order::{block_symbols, references};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The source of a DB compiled again, and its folder in the build.
const SOURCE: &str = "derived";

impl Import<'_> {
    /// The blocks of the order's compiled lines.
    fn compiled_lines(order: &Order) -> Vec<String> {
        (order.lines.iter())
            .filter(|l| matches!(l.how, How::Source { .. }))
            .map(|l| l.block.clone())
            .collect()
    }

    /// The interface stamps of the blocks the order compiles, as they are before the compiles.
    pub(super) fn interface_stamps(&mut self, order: &Order) -> BTreeMap<String, Vec<u8>> {
        let names = Self::compiled_lines(order);
        let facts = self
            .s7
            .code_facts(&self.program, &names)
            .unwrap_or_default();
        if self.session_ended() {
            return BTreeMap::new();
        }
        (facts.into_iter())
            .map(|(b, f)| (b, f.interface_stamp))
            .collect()
    }

    /// The DBs compiled over themselves whose interface stamp stayed while a block their
    /// source names got a new one: removed and compiled again, each from its own source.
    pub(super) fn refresh_derived(&mut self, order: &Order, before: &BTreeMap<String, Vec<u8>>) {
        let names = Self::compiled_lines(order);
        let after: BTreeMap<String, Vec<u8>> = match self.s7.code_facts(&self.program, &names) {
            Ok(f) => (f.into_iter())
                .map(|(b, f)| (b, f.interface_stamp))
                .collect(),
            Err(e) => {
                if !self.session_ended() {
                    self.say(&format!("derived: the blocks not read ({e})"));
                }
                return;
            }
        };
        if self.session_ended() {
            return;
        }
        let moved: BTreeSet<&String> = (after.iter())
            .filter(|(b, stamp)| before.get(*b) != Some(*stamp))
            .map(|(b, _)| b)
            .collect();
        if moved.is_empty() {
            return;
        }
        let sdf = std::fs::read(self.req.build.join(super::SYMBOLS)).unwrap_or_default();
        let symbols = block_symbols(&crate::blocks::decode_cp1252(&sdf));
        let mut stale: Vec<(String, String, PathBuf)> = Vec::new();
        for line in &order.lines {
            let (b, Some(file)) = (&line.block, line.file()) else {
                continue;
            };
            if !b.starts_with("DB") || moved.contains(b) || !before.contains_key(b) {
                continue;
            }
            if self.counts.failed.contains(b) || !self.has(b) {
                continue;
            }
            let path = self.req.path_of(file);
            let text = crate::blocks::decode_cp1252(&std::fs::read(&path).unwrap_or_default());
            let named = references(&text, &symbols);
            if let Some(m) = named.iter().find(|n| moved.contains(n)) {
                stale.push((b.clone(), m.clone(), path));
            }
        }
        if stale.is_empty() {
            return;
        }
        let dir = self.req.build.join(SOURCE);
        let _ = std::fs::create_dir_all(&dir);
        let stale_names: Vec<String> = stale.iter().map(|(b, _, _)| b.clone()).collect();
        let _ = self.remove_blocks(&stale_names);
        if self.session_ended() {
            return;
        }
        let texts: Vec<(String, PathBuf)> = stale
            .iter()
            .map(|(b, _, path)| (b.clone(), path.clone()))
            .collect();
        self.compile_text(SOURCE, &texts, &dir);
        if self.session_ended() {
            return;
        }
        for (b, from, path) in stale {
            if self.has(&b) {
                self.say(&format!(
                    "{b} compiled again into a gap: {from} has a new interface"
                ));
                continue;
            }
            let _ = self.remove_blocks(std::slice::from_ref(&b));
            let source = format!("{SOURCE}_{b}");
            self.compile_text(&source, &[(b.clone(), path)], &dir);
            if self.session_ended() {
                return;
            }
            if self.has(&b) {
                self.say(&format!(
                    "{b} compiled again into a gap: {from} has a new interface"
                ));
                continue;
            }
            if self.session_ended() {
                return;
            }
            self.fail_block(&b, format!("compiled again after {from}: no block written"));
            let back = self.restore(&b, self.other.is_some());
            if self.session_ended() {
                return;
            }
            self.say(&format!(
                "{b} FAILED compiled again after {from}: no block written{back}"
            ));
        }
    }
}
