//! Empty instance DBs for the generated sources. An instance DB a generated source calls through
//! that the program lacks (an upload holds only what was downloaded: a real upload's FC calls
//! SFB 12 with 20 such DBs) makes its CALL fail and the source compile to no block: an empty
//! instance of that FB or SFB is compiled first, all in one source (each compile starts the STL
//! editor again), then each one that source did not write alone (one error writes no block of a
//! source). The upload holds none of them: they go at the end with their sources. With the
//! build's symbols imported the generated source names such a DB by its symbol (`CALL "BSEND" ,
//! "BSEND_DB"`): `Symbols.sdf` gives its number.

use super::order::Order;
use super::{Import, SYMBOLS};
use crate::progress::{self, Phase};
use std::collections::BTreeMap;
use std::path::Path;

/// The empty instance DBs compiled, and the sources they were compiled from.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::ops) struct Instances {
    /// `DB12`, in the order the generated sources name them.
    pub dbs: Vec<String>,
    /// Each one's text: `DATA_BLOCK DB 12` of its FB.
    text: BTreeMap<String, String>,
    pub sources: Vec<String>,
}

/// The DB of each symbol the build's table gives one: `"DB_INST","DB   12  ",…`.
fn db_symbols(sdf: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in sdf.lines() {
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some((name, rest)) = rest.split_once("\",\"") else {
            continue;
        };
        let Some(address) = rest.split('"').next() else {
            continue;
        };
        let Some(n) = address.trim().strip_prefix("DB") else {
            continue;
        };
        let n = n.trim();
        if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && address.starts_with("DB") {
            out.insert(name.trim().to_string(), n.to_string());
        }
    }
    out
}

/// A quoted name at the start of `s`: `"BSEND" …` → (`"BSEND"`, the rest).
fn quoted(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix('"')?;
    let end = rest.find(['"', '\r', '\n'])?;
    (rest[end..].starts_with('"') && end > 0).then(|| (&s[..end + 2], &rest[end + 1..]))
}

/// `KIND n` at the start of `s` (spaces between allowed): the number and the rest.
fn numbered<'a>(s: &'a str, kind: &str) -> Option<(&'a str, &'a str)> {
    let rest = s.strip_prefix(kind)?.trim_start_matches([' ', '\t']);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    (digits > 0).then(|| (&rest[..digits], &rest[digits..]))
}

/// The calls of a generated text through an instance DB: (the FB as written, `"BSEND"` or `SFB
/// 12`; the DB's number or its symbol), as `CALL x , DB n` / `CALL x , "sym"`.
fn calls(text: &str) -> Vec<(String, Result<String, String>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = text[at..].find("CALL") {
        let start = at + i;
        at = start + 4;
        let word_before = text[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if word_before {
            continue;
        }
        let rest = &text[at..];
        if !rest.starts_with([' ', '\t']) {
            continue;
        }
        let rest = rest.trim_start_matches([' ', '\t']);
        let fb = match quoted(rest) {
            Some((q, r)) => Some((q.to_string(), r)),
            None => ["SFB", "FB"].iter().find_map(|k| {
                let (_, r) = numbered(rest, k)?;
                Some((rest[..rest.len() - r.len()].to_string(), r))
            }),
        };
        let Some((fb, r)) = fb else { continue };
        let Some(r) = r.trim_start_matches([' ', '\t']).strip_prefix(',') else {
            continue;
        };
        let r = r.trim_start_matches([' ', '\t']);
        let db = match (numbered(r, "DB"), quoted(r)) {
            (Some((n, _)), _) => Ok(n.to_string()),
            (_, Some((q, _))) => Err(q.trim_matches('"').to_string()),
            _ => continue,
        };
        out.push((fb, db));
    }
    out
}

/// An empty instance of `fb` as DB `n`.
fn stub_text(n: &str, fb: &str) -> String {
    let lines = [
        format!("DATA_BLOCK DB {n}"),
        "VERSION : 0.1".into(),
        String::new(),
        format!(" {fb}"),
        "BEGIN".into(),
        "END_DATA_BLOCK".into(),
        String::new(),
    ];
    lines.join("\r\n")
}

impl Instances {
    /// The DBs the generated sources call through that neither the program nor the build has.
    /// `has`: the program holds the block; `unwritten`: the generated lines whose source was not
    /// written.
    pub(super) fn find(
        build: &Path,
        order: &Order,
        unwritten: &BTreeMap<String, String>,
        has: impl Fn(&str) -> bool,
    ) -> Instances {
        let blocks: Vec<&str> = order.lines.iter().map(|l| l.block.as_str()).collect();
        let generated: Vec<&str> = order
            .lines
            .iter()
            .filter(|l| l.how.generates() && !unwritten.contains_key(&l.block))
            .map(|l| l.block.as_str())
            .collect();
        Self::find_in_generated(
            Some(&build.join(SYMBOLS)),
            &build.join("generated"),
            &generated,
            &blocks,
            has,
        )
    }

    /// The DBs the generated `.awl` files in `generated_dir` call through that neither the
    /// program (`has`) nor `skip` holds.
    pub(in crate::ops) fn find_in_generated(
        sdf_path: Option<&Path>,
        generated_dir: &Path,
        generated_blocks: &[&str],
        skip: &[&str],
        has: impl Fn(&str) -> bool,
    ) -> Instances {
        let sdf = sdf_path.and_then(|p| std::fs::read(p).ok());
        let symbols = db_symbols(
            &sdf.map(|b| crate::blocks::decode_cp1252(&b))
                .unwrap_or_default(),
        );
        let mut found = Instances::default();
        for block in generated_blocks {
            let path = generated_dir.join(format!("{block}.awl"));
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            for (fb, db) in calls(&crate::blocks::decode_cp1252(&bytes)) {
                let Some(n) = db.map_or_else(|sym| symbols.get(&sym).cloned(), Some) else {
                    continue;
                };
                let name = format!("DB{n}");
                if has(&name) || skip.contains(&name.as_str()) || found.dbs.contains(&name) {
                    continue;
                }
                found.text.insert(name.clone(), stub_text(&n, &fb));
                found.dbs.push(name);
            }
        }
        found
    }

    /// Remove the temporary empty instance DBs and their sources from `program`.
    /// Returns `(removed_dbs, notes)` where `notes` lists any errors.
    pub(in crate::ops) fn remove(
        &self,
        s7: &mut dyn crate::step7::Step7,
        program: &crate::desktop::selection::ProgramRef,
        out: &Path,
        has: impl Fn(&str) -> bool,
    ) -> (Vec<String>, Vec<String>) {
        let mut notes = Vec::new();
        let held: Vec<String> = (self.dbs.iter()).filter(|db| has(db)).cloned().collect();
        let mut removed = Vec::new();
        if !held.is_empty() {
            match s7.remove_blocks(program, &held, out) {
                Ok(_) => removed = held,
                Err(why) => notes.push(format!("removing {} failed: {why}", held.join(", "))),
            }
        }
        for base in &self.sources {
            if let Err(why) = s7.remove_source(program, base, out) {
                notes.push(format!("removing {base} failed: {why}"));
            }
        }
        (removed, notes)
    }

    /// Compile each empty instance DB into `program` from `dir`.
    /// Returns `(summary_line, notes)` where `notes` lists any `write_source` errors.
    pub(in crate::ops) fn compile(
        &mut self,
        s7: &mut dyn crate::step7::Step7,
        program: &crate::desktop::selection::ProgramRef,
        dir: &Path,
        out: &Path,
        mut has: impl FnMut(&mut dyn crate::step7::Step7, &str) -> bool,
    ) -> (Option<String>, Vec<String>) {
        let mut notes = Vec::new();
        if self.dbs.is_empty() {
            return (None, notes);
        }
        if s7.session_error().is_some() {
            return (None, notes);
        }
        progress::phase(Phase::Compile);
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::create_dir_all(out);
        let all = self.dbs.clone();
        let st = self.compile_one(s7, program, (dir, out), "gen_instances", &all, &mut notes);
        if s7.session_error().is_some() {
            return (None, notes);
        }
        let missing: Vec<String> = if notes.is_empty() {
            Vec::new()
        } else {
            all.iter().filter(|db| !has(s7, db)).cloned().collect()
        };
        for db in missing {
            if s7.session_error().is_some() {
                return (None, notes);
            }
            let base = format!("gen_inst_{db}");
            self.compile_one(
                s7,
                program,
                (dir, out),
                &base,
                std::slice::from_ref(&db),
                &mut notes,
            );
            if s7.session_error().is_some() {
                return (None, notes);
            }
        }
        let lack: Vec<&str> = if notes.is_empty() {
            Vec::new()
        } else {
            (all.iter())
                .filter(|db| !has(s7, db))
                .map(String::as_str)
                .collect()
        };
        let lack = match lack.is_empty() {
            true => String::new(),
            false => format!("; not written: {}", lack.join(" ")),
        };
        let summary = format!(
            "empty instances for the generated sources ({st}): {}{lack}",
            all.join(" ")
        );
        (Some(summary), notes)
    }

    fn compile_one(
        &mut self,
        s7: &mut dyn crate::step7::Step7,
        program: &crate::desktop::selection::ProgramRef,
        (dir, out): (&Path, &Path),
        base: &str,
        dbs: &[String],
        notes: &mut Vec<String>,
    ) -> String {
        let body = (dbs.iter())
            .filter_map(|db| self.text.get(db))
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\r\n")
            + "\r\n";
        let path = dir.join(format!("{base}.awl"));
        if let Err(e) = std::fs::write(&path, body.as_bytes()) {
            return format!("{e}");
        }
        if s7.session_error().is_some() {
            return "the helper session ended".to_string();
        }
        self.sources.push(base.to_string());
        if let Err(e) = s7.add_source(program, base, &path, out) {
            if s7.session_error().is_some() {
                return e;
            }
            for db in dbs {
                notes.push(format!("instance {db} not compiled: {e}"));
            }
            return e;
        }
        if s7.session_error().is_some() {
            return "the helper session ended".to_string();
        }
        match s7.compile_source(program, base, false, out) {
            Ok(()) => "ok".to_string(),
            Err(e) => {
                if s7.session_error().is_some() {
                    return e;
                }
                for db in dbs {
                    notes.push(format!("instance {db} not compiled: {e}"));
                }
                e
            }
        }
    }
}

impl Import<'_> {
    /// The empty instance DBs the generated sources needed, and their sources, gone again.
    pub(super) fn clean_up(&mut self, instances: &Instances) {
        if self.session_ended() {
            return;
        }
        let program = self.program.clone();
        let out = self.out.clone();
        let (removed, _) = instances.remove(self.s7, &program, &out, |_| true);
        for db in removed {
            self.say(&format!("{db} (an empty instance) removed"));
        }
    }
    /// The empty instances compiled, all in one source, then each one it did not write alone.
    pub(super) fn compile_instances(&mut self, mut found: Instances) -> Instances {
        let dir = self.req.build.join("generated");
        let program = self.program.clone();
        let out = self.out.clone();
        let (summary, _) = found.compile(self.s7, &program, &dir, &out, |s7, db| {
            s7.snapshot(&out)
                .ok()
                .flatten()
                .and_then(|snap| snap.programs.into_iter().find(|p| p.program == program))
                .is_some_and(|p| p.blocks.contains_key(db))
        });
        if let Some(line) = summary {
            self.say(&line);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_instance_dbs_a_generated_source_calls_through() {
        let text = "NETWORK\r\n      CALL \"BSEND\" , \"BSEND_DB\" (\r\n      CALL SFB 13 , DB 40 (\r\n      CALL FB5,DB7\r\n      UC FC 3\r\n      CALL FC 9\r\n      XCALL SFB 1 , DB 2\r\n";
        let got = calls(text);
        assert_eq!(
            got,
            [
                ("\"BSEND\"".to_string(), Err("BSEND_DB".to_string())),
                ("SFB 13".to_string(), Ok("40".to_string())),
                ("FB5".to_string(), Ok("7".to_string())),
            ]
        );
        let sdf = "\"BSEND_DB            \",\"DB    112 \",\"SFB    12 \",\"\"\r\n\"Motor\",\"FB    5   \",\"FB    5\",\"\"\r\n";
        let symbols = db_symbols(sdf);
        assert_eq!(symbols.get("BSEND_DB").map(String::as_str), Some("112"));
        assert_eq!(symbols.len(), 1);
        assert_eq!(
            stub_text("40", "SFB 13"),
            "DATA_BLOCK DB 40\r\nVERSION : 0.1\r\n\r\n SFB 13\r\nBEGIN\r\nEND_DATA_BLOCK\r\n"
        );
    }
}
