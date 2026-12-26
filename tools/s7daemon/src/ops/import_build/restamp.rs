//! After the import: the blocks without a source that `sclbench project stamps` still finds
//! in a time stamp conflict are compiled again from the source STEP 7 generates for them
//! (`GenerateSource`). A code block compiles over itself, gets a new code stamp and keeps its
//! interface stamp, so its callers stay as they were. An instance or global DB's generated
//! source (holding its values) is read first, then the old DB is removed and the source
//! compiled into its gap: the DB gets the new interface stamp of its FB or UDT while its
//! values and layout stay. A block whose MC7, local data or interface (or a DB's
//! values/layout) come out other than before goes back from the original.
//!
//! Only conflicted blocks are asked for a source: a block compiled from SCL (`BLKLANG = 4`) is
//! marked by its language before any `GenerateSource`, and one STEP 7 answers `E_FAIL` for is
//! no error: both stay in conflict and are listed in `import.json` (`in_conflict`, with why in
//! `conflict_reasons`).

use super::Import;
use super::order::{How, Order};
use super::stamps::{ConflictKey, MAX_ROUNDS, conflict_keys};
use crate::progress::{self, Phase};
use crate::s7p_read::CodeFacts;
use crate::step7::Wanted;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The import's sources of the blocks compiled again: one, and one a block when it fails.
const SOURCE: &str = "restamp";

/// The kinds of block STEP 7 can generate a source for here: OB, FC, FB, DB and UDT.
fn restampable(name: &str) -> bool {
    let head: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    matches!(
        head.to_ascii_uppercase().as_str(),
        "OB" | "FC" | "FB" | "DB" | "UDT"
    )
}

/// A DB block: its generated source is compiled into its gap after the old block is removed,
/// so STEP 7 gives it the interface stamp of its FB or UDT (compiling over keeps the old one).
fn is_db(name: &str) -> bool {
    name.get(..2).is_some_and(|k| k.eq_ignore_ascii_case("DB"))
}

/// Whether a block's recompile may change its interface stamp: a DB or UDT's stamp is what
/// its conflict is checked on; a code block keeps its interface stamp for its callers.
fn data_block(name: &str) -> bool {
    let two = name.get(..2).unwrap_or_default();
    two.eq_ignore_ascii_case("DB") || name.get(..3).is_some_and(|k| k.eq_ignore_ascii_case("UDT"))
}

/// Whether a block compiled again is still the same block for `sclbench verify`: MC7, local
/// data and interface as before; for a DB or UDT its interface stamp may move.
fn same_block(name: &str, now: &CodeFacts, was: &CodeFacts) -> bool {
    match data_block(name) {
        true => {
            now.code == was.code
                && now.local_data == was.local_data
                && now.interface == was.interface
        }
        false => now.same_block(was),
    }
}

/// Which fields of `now` differ from `was`, for the log and `import.json`.
fn block_diff(name: &str, now: &CodeFacts, was: &CodeFacts) -> String {
    let mut parts = Vec::new();
    if now.code != was.code {
        let at = now
            .code
            .iter()
            .zip(&was.code)
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| now.code.len().min(was.code.len()));
        parts.push(format!(
            "code {}->{} at {at}",
            was.code.len(),
            now.code.len()
        ));
    }
    if now.local_data != was.local_data {
        parts.push(format!("local_data {}->{}", was.local_data, now.local_data));
    }
    if now.interface != was.interface {
        parts.push("interface".to_owned());
    }
    if !data_block(name) && now.interface_stamp != was.interface_stamp {
        parts.push("interface_stamp".to_owned());
    }
    if parts.is_empty() {
        "compiled to another block".to_owned()
    } else {
        format!("compiled to another block ({})", parts.join(", "))
    }
}

/// Whether compiling the generated source moved the block's own stamp: its code stamp, or
/// either stamp of a DB or UDT (its interface stamp is what its conflict is checked on).
fn stamp_moved(name: &str, now: &CodeFacts, was: &CodeFacts) -> bool {
    now.code_stamp != was.code_stamp
        || (data_block(name) && now.interface_stamp != was.interface_stamp)
}

impl Import<'_> {
    fn has_fallback(&self, block: &str) -> bool {
        let side = match self.other_set.contains_key(block) {
            true => self.other.as_ref(),
            false => self.original.as_ref(),
        };
        side.is_some_and(|s| s.blocks.contains(block))
    }

    /// The blocks to compile again now: the ones `stamp_conflicts` names that the project
    /// holds, the order keeps without a source, not compiled from SCL (STEP 7 generates no
    /// source for them) and not a replaced library block. Returns whether any conflict was
    /// seen.
    pub(super) fn restamp(&mut self, order: &Order) -> bool {
        let mut failed: BTreeMap<String, String> = BTreeMap::new();
        let saw = self.restamp_pass(order, &mut failed);
        for (block, why) in failed {
            self.counts.conflict_reasons.entry(block).or_insert(why);
        }
        saw
    }

    fn restamp_pass(&mut self, order: &Order, failed: &mut BTreeMap<String, String>) -> bool {
        let sources: BTreeSet<String> = (order.lines.iter())
            .filter(|l| matches!(l.how, How::Source { .. }))
            .map(|l| l.block.clone())
            .collect();
        let kept: BTreeSet<String> = (order.lines.iter())
            .filter(|l| !matches!(l.how, How::Source { .. }) && l.how != How::Drop)
            .map(|l| l.block.clone())
            .collect();
        let dir = self.req.build.join(SOURCE);
        let mut saw = false;
        let mut prev: Option<BTreeSet<ConflictKey>> = None;
        let mut said_scl = false;
        for _round in 1..=MAX_ROUNDS {
            if self.session_ended() {
                return saw;
            }
            let (stamps, _) = match self.s7.stamp_conflicts(&self.program) {
                Ok(res) => res,
                Err(e) => {
                    if !self.session_ended() {
                        self.say(&format!("restamp: conflicts not read ({e})"));
                    }
                    return saw;
                }
            };
            if self.session_ended() {
                return saw;
            }
            if stamps.conflicts.is_empty() {
                return saw;
            }
            saw = true;
            let keys = conflict_keys(&stamps);
            if prev.as_ref() == Some(&keys) {
                return saw;
            }
            prev = Some(keys);
            let open = stamps.to_open();
            let scl: Vec<&String> = (open.iter())
                .filter(|b| {
                    self.has(b) && !sources.contains(*b) && self.have.get(*b) == Some(&true)
                })
                .collect();
            for name in &scl {
                self.counts
                    .conflict_reasons
                    .entry((*name).clone())
                    .or_insert_with(|| {
                        "compiled from SCL (BLKLANG=4): STEP 7 generates no source for it".into()
                    });
            }
            if !said_scl && !scl.is_empty() {
                let names: Vec<&str> = scl.iter().map(|s| s.as_str()).collect();
                self.say(&format!(
                    "restamp: {} conflicted blocks compiled from SCL stay in conflict: {}",
                    names.len(),
                    names.join(" ")
                ));
                said_scl = true;
            }
            let mut wanted: Vec<String> = Vec::new();
            for b in &open {
                let eligible = self.has(b)
                    && kept.contains(b)
                    && !sources.contains(b)
                    && !self.lib_replaced.iter().any(|l| l == b)
                    && self.have.get(b) != Some(&true)
                    && !self.stamp_held.contains(b)
                    && restampable(b)
                    && !failed.contains_key(b);
                if !eligible {
                    continue;
                }
                if is_db(b) && !self.has_fallback(b) {
                    failed
                        .entry(b.clone())
                        .or_insert_with(|| "no original to fall back on: left in conflict".into());
                    continue;
                }
                wanted.push(b.clone());
            }
            if wanted.is_empty() {
                return saw;
            }
            if !self.restamp_round(&wanted, &dir, failed) {
                return saw;
            }
            if self.session_ended() {
                return saw;
            }
        }
        saw
    }

    /// Asks STEP 7 for the generated sources of `known`; `None` when none was written (with
    /// why recorded for each failed block).
    fn generated_texts(
        &mut self,
        known: &[String],
        dir: &Path,
        failed_so_far: &mut BTreeMap<String, String>,
    ) -> Option<Vec<(String, PathBuf)>> {
        if self.session_ended() {
            return None;
        }
        progress::step(Phase::Named("restamp"), Some(0), known.len());
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::create_dir_all(dir);
        let asked: Vec<Wanted> = (known.iter())
            .map(|b| Wanted::block(self.program.clone(), b))
            .collect();
        let generated = match self.s7.generate(Some(&asked), dir) {
            Ok(g) => g,
            Err(e) => {
                if self.session_ended() {
                    return None;
                }
                for b in known {
                    failed_so_far
                        .entry(b.clone())
                        .or_insert_with(|| format!("GenerateSource failed ({e})"));
                }
                self.say(&format!(
                    "restamp: no source generated ({e}): conflicted blocks stay as they are"
                ));
                return None;
            }
        };
        if self.session_ended() {
            return None;
        }
        let mut texts: Vec<(String, PathBuf)> = Vec::new();
        let mut failed: Vec<(String, String)> = Vec::new();
        for b in known {
            match generated
                .blocks
                .iter()
                .find(|g| g.block.eq_ignore_ascii_case(b))
            {
                Some(g) => match &g.result {
                    Ok(path) => match std::fs::read(path) {
                        Ok(bytes) => {
                            let text = crate::blocks::decode(&bytes);
                            if let Some(word) = super::generated::compiles_no_block(&text) {
                                let why = format!(
                                    "its generated source has {word}: STEP 7 compiles no block"
                                );
                                self.say(&format!("restamp: {b}: {why}; not compiled"));
                                failed_so_far.entry(b.clone()).or_insert(why);
                            } else {
                                texts.push((b.clone(), path.clone()));
                            }
                        }
                        Err(e) => {
                            let why = format!("{}: {e}", path.display());
                            self.say(&format!("restamp: {b}: its generated source: {why}"));
                            failed_so_far.entry(b.clone()).or_insert(why);
                        }
                    },
                    Err(e) => failed.push((
                        b.clone(),
                        format!("GenerateSource failed ({e}): STEP 7 generates no source for it"),
                    )),
                },
                None => failed.push((b.clone(), "GenerateSource returned no source for it".into())),
            }
        }
        if !failed.is_empty() {
            let names: Vec<&str> = failed.iter().map(|(b, _)| b.as_str()).collect();
            self.say(&format!(
                "restamp: no source generated for {} conflicted blocks (E_FAIL): {}",
                failed.len(),
                names.join(" ")
            ));
            for (b, why) in failed {
                failed_so_far.insert(b, why);
            }
        }
        if texts.is_empty() {
            return None;
        }
        (!texts.is_empty()).then_some(texts)
    }

    /// One round over `wanted`: read their facts, ask `GenerateSource` for them, compile the
    /// generated sources over their blocks, put back one whose block changed.
    fn restamp_round(
        &mut self,
        wanted: &[String],
        dir: &Path,
        failed_so_far: &mut BTreeMap<String, String>,
    ) -> bool {
        if self.session_ended() {
            return false;
        }
        let before = match self.s7.code_facts(&self.program, wanted) {
            Ok(f) => f,
            Err(e) => {
                if !self.session_ended() {
                    self.say(&format!(
                        "restamp: the blocks not read ({e}): conflicted blocks stay as they are"
                    ));
                }
                return false;
            }
        };
        if self.session_ended() {
            return false;
        }
        let known: Vec<String> = (wanted.iter())
            .filter(|b| before.contains_key(*b))
            .cloned()
            .collect();
        if known.len() < wanted.len() {
            let missing: Vec<&str> = (wanted.iter())
                .filter(|b| !before.contains_key(*b))
                .map(String::as_str)
                .collect();
            for b in &missing {
                failed_so_far
                    .entry((*b).to_string())
                    .or_insert_with(|| "no block facts read for it".into());
            }
            self.say(&format!(
                "restamp: no block facts for {} conflicted blocks: {} stay as they are",
                missing.len(),
                missing.join(" ")
            ));
        }
        if known.is_empty() {
            return false;
        }
        let Some(texts) = self.generated_texts(&known, dir, failed_so_far) else {
            return false;
        };
        if self.session_ended() {
            return false;
        }
        let removed_dbs = self.compile_again(&texts, dir, &before);
        if self.session_ended() {
            return false;
        }
        let names: Vec<String> = texts.iter().map(|(b, _)| b.clone()).collect();
        let after = match self.s7.code_facts(&self.program, &names) {
            Ok(f) => f,
            Err(e) => {
                if self.session_ended() {
                    return false;
                }
                if !removed_dbs.is_empty() {
                    self.say(&format!(
                        "restamp: the blocks not read again ({e}): restoring removed DBs from the original"
                    ));
                    let base_reasons: BTreeMap<String, String> = removed_dbs
                        .iter()
                        .map(|b| (b.clone(), format!("code_facts failed after compile ({e})")))
                        .collect();
                    self.restore_back(&removed_dbs, &base_reasons, failed_so_far);
                } else {
                    self.say(&format!(
                        "restamp: the blocks not read again ({e}): kept as they are"
                    ));
                }
                return true;
            }
        };
        self.judge(&names, &before, &after, failed_so_far);
        true
    }

    /// The generated sources as one source compiled over their blocks (a DB after removing
    /// its old block); each block it left as it was (an STL source with one error writes none)
    /// alone after. Returns the DBs removed before compiling.
    fn compile_again(
        &mut self,
        texts: &[(String, PathBuf)],
        dir: &Path,
        before: &BTreeMap<String, CodeFacts>,
    ) -> Vec<String> {
        let dbs: Vec<String> = (texts.iter())
            .filter(|(b, _)| is_db(b))
            .map(|(b, _)| b.clone())
            .collect();
        if !dbs.is_empty() {
            self.say(&format!(
                "restamp: old DBs removed before their generated sources compile (their values are in the generated text): {}",
                dbs.join(" ")
            ));
            let _ = self.remove_blocks(&dbs);
            if self.session_ended() {
                return dbs;
            }
        }
        if !self.compile_text(SOURCE, texts, dir) || texts.len() == 1 {
            return dbs;
        }
        if self.session_ended() {
            return dbs;
        }
        let names: Vec<String> = texts.iter().map(|(b, _)| b.clone()).collect();
        let now = (self.s7.code_facts(&self.program, &names)).unwrap_or_default();
        let left: Vec<(String, PathBuf)> = (texts.iter())
            .filter(|(b, _)| match (now.get(b), before.get(b)) {
                (Some(n), Some(w)) => !stamp_moved(b, n, w),
                _ => true,
            })
            .cloned()
            .collect();
        for (b, file) in left {
            if self.session_ended() {
                return dbs;
            }
            let name = format!("{SOURCE}_{b}");
            self.compile_text(&name, &[(b, file)], dir);
            if self.session_ended() {
                return dbs;
            }
        }
        dbs
    }

    /// `texts` in one source `name`, compiled and removed again; whether it was added.
    pub(super) fn compile_text(
        &mut self,
        name: &str,
        texts: &[(String, PathBuf)],
        dir: &Path,
    ) -> bool {
        if self.session_ended() {
            return false;
        }
        if let Some((last, _)) = texts.last() {
            self.set_block(last);
        }
        let names: Vec<String> = texts.iter().map(|(b, _)| b.clone()).collect();
        self.pending_absent(&names);
        let mut bytes = Vec::new();
        for (_, f) in texts {
            match std::fs::read(f) {
                Ok(b) => bytes.extend(b),
                Err(e) => {
                    self.say(&format!("restamp: {}: {e}", f.display()));
                    return false;
                }
            }
            bytes.extend(b"\r\n");
        }
        let file = dir.join(format!("{name}.awl"));
        if let Err(e) = std::fs::write(&file, bytes) {
            self.say(&format!("restamp: {}: {e}", file.display()));
            return false;
        }
        let added = self.s7.add_source(&self.program, name, &file, &self.out);
        if self.session_ended() {
            return false;
        }
        if let Err(why) = added {
            self.say(&format!("restamp: source {name} not added: {why}"));
            return false;
        }
        self.count_compile();
        let st = self.compile_source(name);
        if self.session_ended() {
            return false;
        }
        if st != "ok" {
            self.say(&format!("restamp: {name}: {st}"));
        }
        let _ = self.s7.remove_source(&self.program, name, &self.out);
        true
    }

    /// Puts the blocks whose compile changed them back from their original side, records why
    /// each stays in conflict, and fails one whose original cannot be copied back.
    fn restore_back(
        &mut self,
        back: &[String],
        base_reasons: &BTreeMap<String, String>,
        failed_so_far: &mut BTreeMap<String, String>,
    ) {
        if self.session_ended() {
            return;
        }
        let mut answers: Vec<(String, Result<String, String>, bool)> = Vec::new();
        for other in [false, true] {
            if self.session_ended() {
                return;
            }
            let list: Vec<String> = (back.iter())
                .filter(|b| self.other_set.contains_key(*b) == other)
                .cloned()
                .collect();
            if list.is_empty() {
                continue;
            }
            let side = match other {
                true => self.other.clone(),
                false => self.original.clone(),
            };
            let got: Vec<Result<String, String>> = match side {
                Some(side) => self.copy(side.from(), &list),
                None => {
                    let why = format!("no {}", if other { "--other" } else { "--original" });
                    list.iter().map(|_| Err(why.clone())).collect()
                }
            };
            if self.session_ended() {
                return;
            }
            if got.len() != list.len() {
                self.say(&format!(
                    "copy_blocks returned {} answers for {} blocks: {}",
                    got.len(),
                    list.len(),
                    list.join(", ")
                ));
            }
            let mut got = got.into_iter();
            answers.extend(list.into_iter().map(|b| {
                let a = got
                    .next()
                    .unwrap_or_else(|| Err(format!("missing copy_blocks answer for {b}")));
                (b, a, other)
            }));
        }
        for b in back {
            if self.session_ended() {
                return;
            }
            let Some((_, answer, other)) = answers.iter().find(|(n, _, _)| n == b) else {
                continue;
            };
            let base = base_reasons
                .get(b)
                .cloned()
                .unwrap_or_else(|| "compiled to another block".into());
            match answer {
                Ok(_) => {
                    let whence = match other {
                        true => "its original from the other project back",
                        false => "its original back",
                    };
                    let why = format!("{base}, {whence}");
                    self.say(&format!("{b} restamp: {why}"));
                    failed_so_far.insert(b.clone(), why);
                }
                Err(why) => {
                    let line = format!("{b} restamp: {base}, its original NOT back: {why}");
                    self.say(&line);
                    self.fail_block(b, format!("restamp: {base}: its original not back: {why}"));
                    if is_db(b) {
                        self.say(&format!("restamp: {b} LOST"));
                        self.lost_error
                            .get_or_insert_with(|| format!("restamp: {b} LOST: {why}"));
                    }
                    failed_so_far
                        .insert(b.clone(), format!("{base}; its original not back: {why}"));
                }
            }
        }
    }

    /// Each block compiled again: kept when it is the same block, else its original back.
    fn judge(
        &mut self,
        names: &[String],
        before: &BTreeMap<String, CodeFacts>,
        after: &BTreeMap<String, CodeFacts>,
        failed_so_far: &mut BTreeMap<String, String>,
    ) {
        if self.session_ended() {
            return;
        }
        let mut fresh = 0;
        let mut back: Vec<String> = Vec::new();
        let mut back_why: BTreeMap<String, String> = BTreeMap::new();
        for b in names {
            let Some(was) = before.get(b) else {
                back.push(b.clone());
                back_why.insert(b.clone(), "no block facts before its compile".into());
                continue;
            };
            let Some(now) = after.get(b) else {
                let why = match is_db(b) {
                    true => "its generated source wrote no block after its old block was removed"
                        .to_string(),
                    false => "its generated source wrote no block".to_string(),
                };
                back_why.insert(b.clone(), why);
                back.push(b.clone());
                continue;
            };
            if !stamp_moved(b, now, was) {
                let why = "its generated source wrote no block".to_string();
                self.say(&format!("{b} restamp: {why}"));
                failed_so_far.insert(b.clone(), why);
            } else if same_block(b, now, was) {
                fresh += 1;
                self.counts.recompiled += 1;
            } else {
                back_why.insert(b.clone(), block_diff(b, now, was));
                back.push(b.clone());
            }
        }
        if !back.is_empty() {
            if self.session_ended() {
                return;
            }
            self.restore_back(&back, &back_why, failed_so_far);
        }
        self.say(&format!(
            "restamp: {fresh} of {} conflicted blocks compiled again, {} back from the original",
            names.len(),
            back.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::super::order::{block_symbols, references};

    #[test]
    fn short_copy_answers_reports_missing_block() {
        let list = vec!["FB1".to_string(), "DB2".to_string()];
        let got: Vec<Result<String, String>> = vec![Ok(String::new())];
        assert_ne!(got.len(), list.len());
        let mut iter = got.into_iter();
        let answers: Vec<_> = list
            .into_iter()
            .map(|b| {
                let a = iter
                    .next()
                    .unwrap_or_else(|| Err(format!("missing copy_blocks answer for {b}")));
                (b, a, false)
            })
            .collect();
        assert_eq!(
            answers[1].1.as_ref().unwrap_err(),
            "missing copy_blocks answer for DB2"
        );
    }
    #[test]
    fn the_blocks_a_text_names() {
        let sdf = "\"Motor               \",\"FB      5   \",\"FB      5   \",\"\"\r\n\
                   \"Tank                \",\"DB     12   \",\"DB     12   \",\"\"\r\n\
                   \"Start               \",\"I      0.0  \",\"BOOL      \",\"\"\r\n";
        let symbols = block_symbols(sdf);
        assert_eq!(symbols.len(), 1);
        let text = "VAR\r\n  m : \"Motor\";\r\n  t : UDT 3;\r\nEND_VAR\r\n      CALL FC   251 ;\r\n      \
                    UC FC7\r\n      A \"Start\"\r\n      L \"Tank\".Level\r\n      L DB12.DBW 2\r\n";
        let got: Vec<String> = references(text, &symbols).into_iter().collect();
        assert_eq!(got, ["FB5", "FC251", "FC7", "UDT3"]);
    }

    #[test]
    fn block_diff_names_differing_fields() {
        use super::{block_diff, same_block};
        use crate::s7p_read::CodeFacts;
        let base = CodeFacts {
            code: vec![1, 2, 3, 4],
            local_data: 10,
            interface: vec![9, 9],
            code_stamp: vec![1],
            interface_stamp: vec![2],
        };
        assert!(same_block("FC1", &base, &base));
        let mut code_diff = base.clone();
        code_diff.code = vec![1, 2, 9, 4, 5];
        assert_eq!(
            block_diff("FC1", &code_diff, &base),
            "compiled to another block (code 4->5 at 2)"
        );
        let mut local_diff = base.clone();
        local_diff.local_data = 12;
        assert_eq!(
            block_diff("FC1", &local_diff, &base),
            "compiled to another block (local_data 10->12)"
        );
        let mut iface_diff = base.clone();
        iface_diff.interface = vec![8];
        assert_eq!(
            block_diff("FC1", &iface_diff, &base),
            "compiled to another block (interface)"
        );
        let mut stamp_diff = base.clone();
        stamp_diff.interface_stamp = vec![3];
        assert_eq!(
            block_diff("FC1", &stamp_diff, &base),
            "compiled to another block (interface_stamp)"
        );
        // DB interface_stamp move is allowed by same_block.
        assert!(same_block("DB1", &stamp_diff, &base));
        let mut multi = base.clone();
        multi.code = vec![1, 0, 3, 4];
        multi.local_data = 14;
        assert_eq!(
            block_diff("FC1", &multi, &base),
            "compiled to another block (code 4->4 at 1, local_data 10->14)"
        );
    }
}
