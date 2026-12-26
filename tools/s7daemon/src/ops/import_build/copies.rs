//! The blocks an import copies rather than compiles: a merged build's from the other project
//! before any compile, system blocks from the Standard Library, `restore` lines, a failed
//! source's block back, the originals of the generated blocks at the end (one call for each
//! project they come from), a merged build's `drop` blocks after every compile.

use super::{Import, order::How, order::Order};
use crate::progress::{self, Phase};
use crate::step7::BlockFrom;
use std::collections::BTreeMap;

/// A helper's answer for a block the project copied from lacks: `FC3 is not in plant`.
fn not_in(answer: &str, block: &str) -> bool {
    answer.starts_with(&format!("{block} is not in "))
}

/// UDTs and code blocks before DBs, so an instance DB comes after the FB it is of.
fn other_rank(name: &str) -> u8 {
    match name {
        _ if name.starts_with("UDT") => 0,
        _ if name.starts_with("DB") => 2,
        _ => 1,
    }
}

impl Import<'_> {
    /// `blocks` copied from `from` in one call: each block's answer in their order.
    pub(super) fn copy(
        &mut self,
        from: BlockFrom,
        blocks: &[String],
    ) -> Vec<Result<String, String>> {
        if blocks.is_empty() {
            return Vec::new();
        }
        if self.session_ended() {
            let why = self.fatal();
            return blocks.iter().map(|_| Err(why.clone())).collect();
        }
        if let Some(last) = blocks.last() {
            self.set_block(last);
        }
        self.pending_absent(blocks);
        let replies = self.s7.copy_blocks(&self.program, from, blocks, &self.out);
        if self.session_ended() {
            let why = self.fatal();
            return blocks.iter().map(|_| Err(why.clone())).collect();
        }
        let answers = match replies {
            Ok(answers) if answers.len() == blocks.len() => answers,
            Ok(answers) => {
                let why = format!("{} answers for {} blocks", answers.len(), blocks.len());
                blocks.iter().map(|_| Err(why.clone())).collect()
            }
            Err(why) => blocks.iter().map(|_| Err(why.clone())).collect(),
        };
        self.reread();
        answers
    }

    /// A merged build's blocks taken from the other project, before anything compiles, as the
    /// sources may name them; each removed first by the copy. A generate-other block compiles
    /// from its generated source further on and goes back from the other project at the end.
    pub(super) fn copy_other(&mut self) {
        if self.session_ended() {
            return;
        }
        let Some(other) = self.other.clone() else {
            return;
        };
        let mut names: Vec<String> = self.other_set.keys().cloned().collect();
        names.sort_by_key(|n| (other_rank(n), n.clone()));
        if names.is_empty() {
            return;
        }
        progress::step(Phase::Named("prepare"), None, names.len());
        let present: Vec<String> = (names.iter())
            .filter(|n| other.blocks.contains(*n))
            .cloned()
            .collect();
        let answers: Vec<(String, Result<String, String>)> = (present.iter().cloned())
            .zip(self.copy(other.from(), &present))
            .collect();
        if self.session_ended() {
            return;
        }
        for name in &names {
            if self.session_ended() {
                return;
            }
            match answers.iter().find(|(n, _)| n == name).map(|(_, a)| a) {
                None => {
                    self.say(&format!("{name} COPY FAILED: not in the other project"));
                    self.fail_block(name, "COPY FAILED: not in the other project");
                }
                Some(Ok(_)) => {
                    self.say(&format!("{name} copied from the other project"));
                    self.rec
                        .record(name, "kept", "copied from the other project");
                }
                Some(Err(why)) => {
                    self.say(&format!("{name} COPY FAILED {why}"));
                    self.fail_block(name, format!("COPY FAILED {why}"));
                }
            }
        }
    }

    /// System blocks the sources call that the program lacks, copied from STEP 7's Standard
    /// Library (SCL calls only a block the program holds). One the program holds is an
    /// upload's, without its declaration (testproj/mega: SFC58 held, "Function not defined"):
    /// replaced, and put back at the end.
    pub(super) fn library(&mut self, order: &Order) {
        if self.session_ended() {
            return;
        }
        let names: Vec<String> = (order.lines.iter())
            .filter(|l| l.how == How::Library)
            .map(|l| l.block.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        progress::step(Phase::Named("prepare"), None, names.len());
        let held: Vec<bool> = names.iter().map(|n| self.has(n)).collect();
        let answers = self.copy(BlockFrom::Library, &names);
        if self.session_ended() {
            return;
        }
        if answers.len() != names.len() {
            self.say(&format!(
                "copy_blocks returned {} answers for {} blocks: {}",
                answers.len(),
                names.len(),
                names.join(", ")
            ));
        }
        let mut answers = answers.into_iter();
        for (name, held) in names.iter().zip(held) {
            if self.session_ended() {
                return;
            }
            let answer = answers
                .next()
                .unwrap_or_else(|| Err(format!("missing copy_blocks answer for {name}")));
            match answer {
                Err(why) if not_in(&why, name) => {
                    self.say(&format!("{name} not in the Standard Library"));
                }
                Err(why) => {
                    self.say(&format!("{name} COPY FAILED {why}"));
                    self.fail_block(name, format!("COPY FAILED {why}"));
                }
                Ok(from) => {
                    if held {
                        self.lib_replaced.push(name.clone());
                    }
                    let note = match from.trim() {
                        "" => "copied from the Standard Library".to_string(),
                        from => format!("copied from the Standard Library ({from})"),
                    };
                    self.say(&format!("{name} {note}"));
                    self.rec.record(name, "kept", note);
                }
            }
        }
        self.generated = self.lib_replaced.clone();
    }

    /// A `restore` line (`patch.txt`: compiled by the import it patches, a copy now): the
    /// original's block over the project's. Without an original the block stays as it is.
    pub(super) fn restore_line(&mut self, name: &str) {
        if self.session_ended() {
            return;
        }
        let Some(original) = self.original.clone() else {
            self.say(&format!(
                "{name} not restored: no --original to restore it from"
            ));
            self.fail_block(name, "no original project here to restore it from");
            return;
        };
        if !original.blocks.contains(name) {
            self.say(&format!("{name} not restored: not in the original"));
            self.fail_block(name, "not in the original");
            return;
        }
        let answer = self.copy(original.from(), &[name.to_string()]).remove(0);
        if self.session_ended() {
            return;
        }
        match answer {
            Ok(_) => {
                self.counts.kept += 1;
                self.say(&format!("{name} restored; the original block copied back"));
                self.rec.record(name, "put-back", "restored");
            }
            Err(why) => {
                self.say(&format!("{name} not restored: copying it failed: {why}"));
                self.fail_block(name, format!("COPY FAILED {why}"));
            }
        }
    }

    /// A block whose source wrote none goes back as it was: from the other project when the
    /// merged build takes it from there (`from_other`), else from the original. What to add to
    /// the line about it.
    pub(super) fn restore(&mut self, name: &str, from_other: bool) -> String {
        if self.session_ended() {
            return String::new();
        }
        if self.has(name) {
            return String::new();
        }
        let other = self.other.clone().filter(|o| o.blocks.contains(name));
        let (side, done) = match (other, self.original.clone()) {
            (Some(o), _) if from_other => (o, "; the other project's block copied back"),
            (_, None) => return String::new(),
            (_, Some(o)) if !o.blocks.contains(name) => {
                return "; not in the original either".into();
            }
            (_, Some(o)) => (o, "; the original block copied back"),
        };
        let answer = self.copy(side.from(), &[name.to_string()]).remove(0);
        if self.session_ended() {
            return String::new();
        }
        match answer {
            Ok(_) => done.into(),
            Err(why) => format!("; copying it back failed: {why}"),
        }
    }

    /// Whether `restore` has a side to put `name` back from (the other project when the
    /// merged build takes it from there and holds it, else the original).
    pub(super) fn can_restore(&self, name: &str, from_other: bool) -> bool {
        let other = self.other.clone().filter(|o| o.blocks.contains(name));
        match (other, self.original.clone()) {
            (Some(_), _) if from_other => true,
            (_, None) => false,
            (_, Some(o)) => o.blocks.contains(name),
        }
    }

    /// Like `restore`, but a checked result: `Ok` (with what to add to the line) only when the
    /// copy answered ok and a fresh block listing holds the block.
    pub(super) fn restore_checked(
        &mut self,
        name: &str,
        from_other: bool,
    ) -> Result<String, String> {
        if self.session_ended() {
            return Err(self.fatal());
        }
        let other = self.other.clone().filter(|o| o.blocks.contains(name));
        let (side, done) = match (other, self.original.clone()) {
            (Some(o), _) if from_other => (o, "; the other project's block copied back"),
            (_, None) => return Err("no original project to put it back from".into()),
            (_, Some(o)) if !o.blocks.contains(name) => {
                return Err("its original is not in the original project".into());
            }
            (_, Some(o)) => (o, "; the original block copied back"),
        };
        let copied = self.copy(side.from(), &[name.to_string()]).remove(0);
        if self.session_ended() {
            return Err(self.fatal());
        }
        copied.map_err(|why| format!("copying it back failed: {why}"))?;
        self.relist()
            .map_err(|e| format!("the blocks not read after copying it back: {e}"))?;
        if !self.has(name) {
            return Err("its original was copied back but it is not listed".into());
        }
        Ok(done.into())
    }

    /// The originals of the blocks compiled from their generated sources (and the library
    /// blocks replaced, the instance DBs marked `original`) back, after every source naming
    /// them compiled: a generate-other block's from the other project, the rest from the
    /// original, one copy call for each.
    pub(super) fn put_back(&mut self) {
        if self.session_ended() {
            return;
        }
        let names = self.generated.clone();
        if names.is_empty() {
            return;
        }
        progress::step(Phase::Named("put-back"), Some(0), names.len());
        let from_other = |imp: &Self, n: &String| imp.other_set.contains_key(n);
        let source = |imp: &Self, n: &String| match from_other(imp, n) {
            true => imp.other.clone(),
            false => imp.original.clone(),
        };
        let wanted = |imp: &Self, other: bool| -> Vec<String> {
            (names.iter())
                .filter(|n| from_other(imp, n) == other)
                .filter(|n| source(imp, n).is_some_and(|s| s.blocks.contains(*n)))
                .cloned()
                .collect()
        };
        let mut differs: BTreeMap<String, bool> = BTreeMap::new();
        for name in &names {
            if self.session_ended() {
                return;
            }
            if !self.original_lines.contains(name) {
                continue;
            }
            let side = match from_other(self, name) {
                true => self.other.clone(),
                false => self.original.clone(),
            };
            let Some(side) = side else {
                continue;
            };
            let differed =
                self.s7
                    .block_differs_from(&self.program, name, &side.project, &side.program);
            if self.session_ended() {
                return;
            }
            if let Some(diff) = differed {
                differs.insert(name.clone(), diff);
            }
        }
        let mut answers: Vec<(String, Result<String, String>)> = Vec::new();
        for other in [false, true] {
            let list = wanted(self, other);
            let side = match other {
                true => self.other.clone(),
                false => self.original.clone(),
            };
            if let Some(side) = side {
                let got = self.copy(side.from(), &list);
                if self.session_ended() {
                    return;
                }
                answers.extend(list.into_iter().zip(got));
            }
        }
        for (i, name) in names.iter().enumerate() {
            if self.session_ended() {
                return;
            }
            progress::step(Phase::Named("put-back"), Some(i + 1), names.len());
            let failed = self.counts.failed.contains(name);
            progress::item(name);
            let other = from_other(self, name);
            if !other && self.original.is_none() {
                self.say(&format!(
                    "{name} stays as compiled from its generated source (no --original to put back)"
                ));
                self.rec
                    .record(name, "kept", "stays as compiled from generated source");
                continue;
            }
            let Some((_, answer)) = answers.iter().find(|(n, _)| n == name) else {
                let made = match self.lib_replaced.contains(name) {
                    true => "copied from the Standard Library",
                    false => "generated",
                };
                self.say(&format!("{name} not in the original: stays as {made}"));
                self.rec.record(name, "kept", format!("stays as {made}"));
                continue;
            };
            let whence = if other {
                " (from the other project)"
            } else {
                ""
            };
            match answer.clone() {
                Ok(_) => {
                    let diff =
                        if self.original_lines.contains(name) && differs.get(name) == Some(&true) {
                            "; differs from what the source gave"
                        } else {
                            ""
                        };
                    self.say(&format!("{name} original put back{whence}{diff}"));
                    if !failed {
                        self.rec.record(
                            name,
                            "put-back",
                            format!("original put back{whence}{diff}"),
                        );
                    }
                }
                Err(why) => {
                    self.say(&format!("{name} PUT BACK FAILED {why}"));
                    self.fail_block(name, format!("PUT BACK FAILED {why}"));
                }
            }
        }
    }

    /// A merged build's dropped blocks, after every compile and put-back: no source compiled
    /// names them (merge build's dependency audit refuses a kept block naming a dropped one).
    pub(super) fn drop_blocks(&mut self, drops: &[String]) {
        if self.session_ended() {
            return;
        }
        if drops.is_empty() {
            return;
        }
        progress::step(Phase::Named("drop"), None, drops.len());
        self.reread();
        if self.session_ended() {
            return;
        }
        let held: Vec<String> = (drops.iter()).filter(|n| self.has(n)).cloned().collect();
        let removed = self.remove_blocks(&held);
        if self.session_ended() {
            return;
        }
        if removed.is_ok() {
            self.present(&held);
        }
        for name in drops {
            if !held.contains(name) {
                if self.counts.failed.contains(name) {
                    self.say(&format!("{name} not dropped: not in the project"));
                } else {
                    self.say(&format!("{name} dropped: not in the project"));
                    self.rec.record(name, "dropped", "not in the project");
                }
            } else if self.has(name) {
                let why = (removed.clone().err()).unwrap_or_else(|| "still in the project".into());
                self.say(&format!("{name} DROP FAILED {why}"));
                self.fail_block(name, format!("DROP FAILED {why}"));
            } else {
                self.counts.dropped += 1;
                self.say(&format!("{name} dropped"));
                self.rec.record(name, "dropped", "removed from the project");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_projects_blocks_by_rank() {
        let mut names = ["DB3", "FC9", "UDT2", "FB1", "DB1"];
        names.sort_by_key(|n| (other_rank(n), n.to_string()));
        assert_eq!(names, ["UDT2", "FB1", "FC9", "DB1", "DB3"]);
        assert!(not_in("FC3 is not in plant", "FC3"));
        assert!(!not_in("FC3 copy failed", "FC3"));
    }

    #[test]
    fn short_copy_answers_reports_missing_block() {
        let names = ["FB1".to_string(), "FC2".to_string()];
        let got: Vec<Result<String, String>> = vec![Ok(String::new())];
        assert_ne!(got.len(), names.len());
        let mut iter = got.into_iter();
        let mapped: Vec<_> = names
            .iter()
            .map(|name| {
                iter.next()
                    .unwrap_or_else(|| Err(format!("missing copy_blocks answer for {name}")))
            })
            .collect();
        assert_eq!(
            mapped[1].as_ref().unwrap_err(),
            "missing copy_blocks answer for FC2"
        );
    }
}
