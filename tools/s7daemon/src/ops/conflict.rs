//! A conflict: an item disk and STEP 7 both changed since the last sync. A run classifies every
//! item first, collects the conflicts and asks the [`Resolver`] once for all of them; only then
//! does it write, so the person sees the whole run's conflicts in one window and nothing is
//! written before the answer.

use super::{Resolution, Resolver};
use crate::s7p_read::ProjectSnap;
use crate::sync::{
    File, Key, SyncDir, is_source_key, is_symbols_key, key, source_key, source_name_of_key,
    split_key,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictKind {
    /// A source of the program's Sources folder.
    Source,
    /// A block no source defines.
    Block,
    /// The program's symbol table.
    Symbols,
}

impl ConflictKind {
    pub fn of(key: &str) -> ConflictKind {
        if is_source_key(key) {
            ConflictKind::Source
        } else if is_symbols_key(key) {
            ConflictKind::Symbols
        } else {
            ConflictKind::Block
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ConflictKind::Source => "source",
            ConflictKind::Block => "block",
            ConflictKind::Symbols => "symbols",
        }
    }
}

/// An item both sides changed since the base; a side that lacks it is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub key: Key,
    pub disk: Option<File>,
    pub step7: Option<File>,
    pub base: Option<File>,
    /// When the disk file was last written, local `YYYY-MM-DD HH:MM`.
    pub disk_time: Option<String>,
    /// When STEP 7 last changed it (the block's code or interface time, the source's save time),
    /// from the project's tables; `None` where they do not tell (a symbol table, a read by COM).
    pub step7_time: Option<String>,
    /// When the last sync was made (the base commit).
    pub base_time: Option<String>,
}

impl Conflict {
    pub fn kind(&self) -> ConflictKind {
        ConflictKind::of(&self.key)
    }

    /// The program's folder in the sync folder (`S7_Program`).
    pub fn plc(&self) -> &str {
        split_key(&self.key).0
    }

    /// The object as the Manager names it: `FC12`, the source's name, `Symbols`.
    pub fn name(&self) -> &str {
        source_name_of_key(&self.key).unwrap_or_else(|| split_key(&self.key).1)
    }

    /// The file's path in the sync folder.
    pub fn path(&self) -> &str {
        self.disk
            .as_ref()
            .or(self.step7.as_ref())
            .map_or("", |f| f.path.as_str())
    }
}

/// STEP 7's change time per key, ms since 1984-01-01 local time (the project tables' unit).
#[derive(Debug, Default)]
pub(super) struct Times {
    pub step7: BTreeMap<Key, i64>,
}

impl Times {
    /// The blocks' and sources' times of a snapshot, its programs in the order of `plcs`.
    pub fn add_snapshot(&mut self, snap: &ProjectSnap, plcs: &[String]) {
        for (ps, plc) in snap.programs.iter().zip(plcs) {
            for b in ps.blocks.values() {
                if let Some(t) = b.timestamp_ms {
                    self.step7.insert(key(plc, &b.name), t);
                }
            }
            for s in ps.sources.values() {
                if let Some(t) = s.timestamp_ms {
                    self.step7.insert(source_key(plc, &s.name), t);
                }
            }
        }
    }

    pub fn conflict(
        &self,
        sync: &SyncDir,
        k: &str,
        disk: Option<&File>,
        step7: Option<&File>,
        base: Option<&File>,
    ) -> Conflict {
        Conflict {
            key: k.to_string(),
            disk: disk.cloned(),
            step7: step7.cloned(),
            base: base.cloned(),
            disk_time: disk.and_then(|d| file_time(sync, &d.path)),
            step7_time: self.step7.get(k).map(|&ms| step7_time(ms)),
            base_time: None,
        }
    }
}

/// The conflicts' answers by key: the resolver asked once (not at all without conflicts), with
/// the last sync's time; an answer it did not give is a skip.
pub(super) fn ask(
    resolver: &mut dyn Resolver,
    sync: &SyncDir,
    action: &str,
    mut conflicts: Vec<Conflict>,
) -> BTreeMap<Key, Resolution> {
    if conflicts.is_empty() {
        return BTreeMap::new();
    }
    let base = base_time(sync);
    for c in &mut conflicts {
        c.base_time.clone_from(&base);
    }
    crate::progress::step(crate::progress::Phase::Ask, None, conflicts.len());
    let answers = resolver.resolve(action, &conflicts);
    conflicts
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                c.key.clone(),
                answers.get(i).copied().unwrap_or(Resolution::Skip),
            )
        })
        .collect()
}

/// A STEP 7 time (ms since 1984-01-01, local time, as the project's tables hold it).
pub fn step7_time(ms: i64) -> String {
    let epoch = chrono::NaiveDate::from_ymd_opt(1984, 1, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("a valid date");
    (epoch + chrono::Duration::milliseconds(ms))
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

/// The disk file's last write, local time.
fn file_time(sync: &SyncDir, path: &str) -> Option<String> {
    let modified = std::fs::metadata(sync.root.join(path))
        .ok()?
        .modified()
        .ok()?;
    Some(
        chrono::DateTime::<chrono::Local>::from(modified)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
    )
}

/// The base commit's time (`2026-12-10 14:02`).
fn base_time(sync: &SyncDir) -> Option<String> {
    let out = sync
        .git
        .run(&["log", "-1", "--format=%ci", crate::sync::BASE_REF])
        .ok()?;
    let t = out.trim();
    t.get(..16).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_names() {
        let table = [
            ("S7_Program/FC12", ConflictKind::Block, "FC12"),
            ("S7_Program/Sources/main", ConflictKind::Source, "main"),
            ("S7_Program/Symbols", ConflictKind::Symbols, "Symbols"),
        ];
        for (k, kind, name) in table {
            let c = Conflict {
                key: k.into(),
                disk: None,
                step7: None,
                base: None,
                disk_time: None,
                step7_time: None,
                base_time: None,
            };
            assert_eq!((c.kind(), c.name(), c.plc()), (kind, name, "S7_Program"));
        }
    }

    #[test]
    fn times_of_step7() {
        assert_eq!(step7_time(0), "1984-01-01 00:00");
        // 2026-12-10 14:02 local: 15684 days and 14 h 2 min after 1984-01-01
        assert_eq!(
            step7_time(15684 * 86_400_000 + (14 * 60 + 2) * 60_000),
            "2026-12-10 14:02"
        );
    }

    struct Short;
    impl Resolver for Short {
        fn resolve(&mut self, action: &str, conflicts: &[Conflict]) -> Vec<Resolution> {
            assert_eq!((action, conflicts.len()), ("import", 2));
            vec![Resolution::Disk]
        }
    }

    #[test]
    fn a_missing_answer_is_a_skip() {
        let c = |k: &str| Conflict {
            key: k.into(),
            disk: None,
            step7: None,
            base: None,
            disk_time: None,
            step7_time: None,
            base_time: None,
        };
        // no repository there: the base's time is unknown, the question asked all the same
        let sync = SyncDir::new(std::path::Path::new("/nowhere/plant-s7sync"), "git");
        let got = ask(&mut Short, &sync, "import", vec![c("P/FC1"), c("P/FC2")]);
        assert_eq!(got["P/FC1"], Resolution::Disk);
        assert_eq!(got["P/FC2"], Resolution::Skip);
        assert!(ask(&mut Short, &sync, "import", Vec::new()).is_empty());
    }
}
