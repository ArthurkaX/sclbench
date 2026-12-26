//! What the run ledger says of an STL source block's last result.
//!
//! `build --stl-sources` writes a plain STL FC or FB as an AWL source and
//! records the source text's hash with the block's build item. A later
//! import or verify result for that block belongs to the source text of the
//! last build before it; when that text is the one built now and its last
//! result was a failed compile or a difference from the original, the block
//! goes back to a copy with the reason. A changed name or a different source
//! text has another hash and is tried again; an accepted equal (including an
//! unreachable trailing BE) does not send the block back. An import failure
//! and a verify difference are kept apart: `compiled` clears only the
//! failure, and a later failure does not hide the difference. `kept`,
//! `missing` and `extra` change nothing.

use super::CopyReason;
use crate::exit::Failure;
use sclbench_db::{Run, RunItem, RunKind, Store};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// The latest ledger outcomes for each block and source text hash.
#[derive(Default, Debug)]
pub(super) struct Feedback {
    past: BTreeMap<(String, String), Past>,
}

/// What stands against one source text. An import failure and a verify
/// difference are separate evidence: neither replaces the other.
#[derive(Clone, Default, Debug)]
struct Past {
    /// A failed compile or a put-back: a later import that compiled clears it.
    import: Option<SentBack>,
    /// A difference from the original: only an accepted verify clears it.
    verify: Option<SentBack>,
}

/// A block the ledger sends back to a copy, and the run that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SentBack {
    pub cause: Cause,
    /// The ID of the run in the ledger.
    pub run: i64,
    pub reason: CopyReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Cause {
    Import,
    Verify,
}

/// What one ledger item does to the stored result.
enum Change {
    None,
    Accepted,
    ImportFailure(SentBack),
    /// The verify after an import that failed: the import's own item, when
    /// recorded, says more and stays.
    Restored(SentBack),
    VerifyDiffers(SentBack),
    ImportCompiled,
}

impl Past {
    fn apply(&mut self, change: Change) {
        match change {
            Change::None => {}
            Change::Accepted => *self = Past::default(),
            Change::ImportFailure(sent) => self.import = Some(sent),
            Change::Restored(sent) => {
                self.import.get_or_insert(sent);
            }
            Change::VerifyDiffers(sent) => self.verify = Some(sent),
            Change::ImportCompiled => self.import = None,
        }
    }

    /// The difference first: compiling again does not remove it.
    fn sent_back(&self) -> Option<&SentBack> {
        self.verify.as_ref().or(self.import.as_ref())
    }
}

impl Feedback {
    /// Reads the ledger of the `.sclb` at `path`.
    pub(super) fn read(path: &Path) -> Result<Self, Failure> {
        let store =
            Store::open(path).map_err(|e| Failure::input(format!("{}: {e}", path.display())))?;
        let mut runs = store
            .runs()
            .map_err(|e| Failure::input(format!("{}: {e}", path.display())))?;
        runs.reverse();
        let mut sources: BTreeMap<String, String> = BTreeMap::new();
        let mut past: BTreeMap<(String, String), Past> = BTreeMap::new();
        for run in runs {
            let items = store
                .run_items(run.id)
                .map_err(|e| Failure::input(format!("{} run {}: {e}", path.display(), run.id)))?;
            match run.kind {
                RunKind::Build => {
                    for item in items {
                        match source_hash(&item.note) {
                            Some(hash) => {
                                sources.insert(item.item, hash);
                            }
                            None => {
                                sources.remove(&item.item);
                            }
                        }
                    }
                }
                RunKind::Import | RunKind::Verify => {
                    for item in items {
                        let Some(hash) = sources.get(&item.item).cloned() else {
                            continue;
                        };
                        let key = (item.item.clone(), hash);
                        past.entry(key).or_default().apply(past_result(&run, &item));
                    }
                }
                _ => {}
            }
        }
        Ok(Self { past })
    }

    /// Why an STL source block with text hash `hash` goes back to a copy:
    /// what the ledger still holds against this exact source text.
    pub(super) fn sent_back(&self, block: &str, hash: &str) -> Option<&SentBack> {
        self.past
            .get(&(block.to_owned(), hash.to_owned()))?
            .sent_back()
    }

    #[cfg(test)]
    pub(super) fn copy_reason(&self, block: &str, hash: &str) -> Option<CopyReason> {
        self.sent_back(block, hash).map(|sent| sent.reason.clone())
    }

    #[cfg(test)]
    pub(super) fn with(block: &str, hash: &str, sent: SentBack) -> Self {
        let mut past = Past::default();
        match sent.cause {
            Cause::Import => past.import = Some(sent),
            Cause::Verify => past.verify = Some(sent),
        }
        Self {
            past: BTreeMap::from([((block.to_owned(), hash.to_owned()), past)]),
        }
    }
}

/// What the ledger's copies need from the user, for the end of the report:
/// one line for the import failures, one for the verify differences.
pub(super) fn retry_lines(sent: &[SentBack]) -> Vec<String> {
    [Cause::Import, Cause::Verify]
        .into_iter()
        .filter_map(|cause| {
            let runs: Vec<i64> = (sent.iter())
                .filter(|s| s.cause == cause)
                .map(|s| s.run)
                .collect();
            let blocks = match runs.len() {
                0 => return None,
                1 => "1 block stays a copy".to_owned(),
                n => format!("{n} blocks stay copies"),
            };
            let distinct: BTreeSet<i64> = runs.into_iter().collect();
            let word = if distinct.len() == 1 { "run" } else { "runs" };
            let ids: Vec<String> = distinct.iter().map(i64::to_string).collect();
            let ids = ids.join(", ");
            Some(match cause {
                Cause::Import => format!(
                    "{blocks} after an earlier import failure ({word} {ids}): \
                     --retry-stl-sources tries again"
                ),
                Cause::Verify => format!(
                    "{blocks} after an earlier verify difference ({word} {ids}): the same source \
                     differs again unless its cause is gone; --retry-stl-sources writes it anyway"
                ),
            })
        })
        .collect()
}

/// The `source=HASH` word of a build item's note.
fn source_hash(note: &str) -> Option<String> {
    note.split_whitespace()
        .find_map(|word| word.strip_prefix("source="))
        .map(str::to_owned)
}

/// The result of one import or verify item for the source text it belongs to.
/// Outcomes are matched by name; an unknown one changes nothing.
fn past_result(run: &Run, item: &RunItem) -> Change {
    let detail = match item.note.trim() {
        "" => String::new(),
        note => format!(": {note}"),
    };
    // the date of an RFC 3339 time
    let date = run.at.get(..10).unwrap_or(&run.at);
    let sent = |cause, key: &str, what: &str| SentBack {
        cause,
        run: run.id,
        reason: CopyReason::new(key, format!("{what} (run {}, {date}){detail}", run.id)),
    };
    match (run.kind, item.outcome.as_str()) {
        (RunKind::Import, "failed") => Change::ImportFailure(sent(
            Cause::Import,
            "last import failed",
            "STL source failed in the last import",
        )),
        (RunKind::Import, "put-back") => Change::ImportFailure(sent(
            Cause::Import,
            "last import differs",
            "STL source differs from the original in the last import",
        )),
        (RunKind::Import, "compiled") => Change::ImportCompiled,
        (RunKind::Verify, "equal" | "unreachable BE") => Change::Accepted,
        (RunKind::Verify, "differs") => Change::VerifyDiffers(sent(
            Cause::Verify,
            "last verify differs",
            "STL source differs from the original in the last verify",
        )),
        (RunKind::Verify, "restored after a failed compile") => Change::Restored(sent(
            Cause::Import,
            "last import failed",
            "STL source failed in the last import, restored after a failed compile",
        )),
        // kept and missing did not reach the source; extra cannot be one.
        _ => Change::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_db::{NewRun, RunItem, RunKind, Verdict};

    fn put(store: &mut Store, id: i64, kind: RunKind, items: &[(&str, &str, &str)]) {
        let items: Vec<RunItem> = items
            .iter()
            .map(|(item, outcome, note)| RunItem {
                item: (*item).to_owned(),
                outcome: (*outcome).to_owned(),
                note: (*note).to_owned(),
            })
            .collect();
        store
            .record_run(&NewRun {
                kind,
                tool: "test",
                args: &format!("test {id}"),
                verdict: Verdict::Ok,
                summary: "test",
                note: "",
                items: &items,
            })
            .map_err(|e| e.to_string())
            .unwrap();
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "sclbench-feedback-{name}-{}-{:?}.sclb",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    const H1: &str = "fnv1a64:1111111111111111";
    const H2: &str = "fnv1a64:2222222222222222";

    fn read(_store: &mut Store, path: &std::path::Path) -> Feedback {
        Feedback::read(path).map_err(|f| f.message()).unwrap()
    }

    #[test]
    fn stl_sources_follow_the_last_result_of_the_same_source_text() {
        let path = temp("last");
        let mut store = Store::create(&path).map_err(|e| e.to_string()).unwrap();
        put(
            &mut store,
            1,
            RunKind::Build,
            &[("FC1", "awl", &format!("PLC fc1.awl source={H1}"))],
        );
        put(
            &mut store,
            2,
            RunKind::Import,
            &[("FC1", "failed", "E: L 4 C 2: Identifier already exists")],
        );
        let ledger = read(&mut store, &path);
        let reason = ledger.copy_reason("FC1", H1).expect("copy reason");
        assert!(
            reason.text.contains("failed in the last import"),
            "{reason:?}"
        );
        assert!(
            reason.text.contains("Identifier already exists"),
            "{reason:?}"
        );
        // another source text has no result yet: it tries again
        assert_eq!(ledger.copy_reason("FC1", H2), None);

        // a verify difference for the same text replaces the import failure
        put(
            &mut store,
            3,
            RunKind::Verify,
            &[("FC1", "differs", "MC5CODE")],
        );
        let ledger = read(&mut store, &path);
        let reason = ledger.copy_reason("FC1", H1).expect("copy reason");
        assert!(
            reason
                .text
                .contains("differs from the original in the last verify")
        );
        assert!(reason.text.contains("MC5CODE"), "{reason:?}");

        // an accepted unreachable BE does not go back to copy
        put(
            &mut store,
            4,
            RunKind::Verify,
            &[("FC1", "unreachable BE", "1 extra 65 00 in the original")],
        );
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H1), None);

        // a different source text gets its own result
        put(
            &mut store,
            5,
            RunKind::Build,
            &[("FC1", "awl", &format!("PLC fc1.awl source={H2}"))],
        );
        put(
            &mut store,
            6,
            RunKind::Import,
            &[("FC1", "compiled", "fc1.awl")],
        );
        put(&mut store, 7, RunKind::Verify, &[("FC1", "equal", "")]);
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H2), None);
        assert_eq!(ledger.copy_reason("FC1", H1), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn compiled_clears_only_an_import_failure() {
        let path = temp("compiled");
        let mut store = Store::create(&path).map_err(|e| e.to_string()).unwrap();
        put(
            &mut store,
            1,
            RunKind::Build,
            &[("FC1", "awl", &format!("PLC fc1.awl source={H1}"))],
        );
        // failed compile, then a later import compiled: try again
        put(
            &mut store,
            2,
            RunKind::Import,
            &[("FC1", "failed", "syntax")],
        );
        let ledger = read(&mut store, &path);
        assert!(ledger.copy_reason("FC1", H1).is_some());
        put(&mut store, 3, RunKind::Import, &[("FC1", "compiled", "")]);
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H1), None);

        // put-back is an import failure too
        put(&mut store, 4, RunKind::Import, &[("FC1", "put-back", "")]);
        let ledger = read(&mut store, &path);
        assert!(ledger.copy_reason("FC1", H1).is_some());
        put(&mut store, 5, RunKind::Import, &[("FC1", "compiled", "")]);
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H1), None);

        // verify restored after a failed compile, then a later import compiled
        put(
            &mut store,
            6,
            RunKind::Verify,
            &[("FC1", "restored after a failed compile", "")],
        );
        let ledger = read(&mut store, &path);
        assert!(ledger.copy_reason("FC1", H1).is_some());
        put(&mut store, 7, RunKind::Import, &[("FC1", "compiled", "")]);
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H1), None);

        // a verify difference is not cleared by compiled
        put(
            &mut store,
            8,
            RunKind::Verify,
            &[("FC1", "differs", "MC5CODE")],
        );
        put(&mut store, 9, RunKind::Import, &[("FC1", "compiled", "")]);
        let ledger = read(&mut store, &path);
        let reason = ledger.copy_reason("FC1", H1).expect("differs stays");
        assert!(reason.text.contains("last verify"), "{reason:?}");
        // equal and unreachable BE clear it
        put(&mut store, 10, RunKind::Verify, &[("FC1", "equal", "")]);
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H1), None);
        put(
            &mut store,
            11,
            RunKind::Verify,
            &[("FC1", "differs", "MC5CODE")],
        );
        put(
            &mut store,
            12,
            RunKind::Verify,
            &[("FC1", "unreachable BE", "")],
        );
        let ledger = read(&mut store, &path);
        assert_eq!(ledger.copy_reason("FC1", H1), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn kept_missing_extra_and_unknown_change_nothing() {
        let path = temp("unchanged");
        let mut store = Store::create(&path).map_err(|e| e.to_string()).unwrap();
        put(
            &mut store,
            1,
            RunKind::Build,
            &[("FC1", "awl", &format!("PLC fc1.awl source={H1}"))],
        );
        put(
            &mut store,
            2,
            RunKind::Verify,
            &[("FC1", "differs", "MC5CODE")],
        );
        for (id, kind, outcome) in [
            (3, RunKind::Import, "kept"),
            (4, RunKind::Verify, "missing"),
            (5, RunKind::Verify, "extra"),
            (6, RunKind::Import, "something new"),
            (7, RunKind::Verify, "something new"),
        ] {
            put(&mut store, id, kind, &[("FC1", outcome, "")]);
            let ledger = read(&mut store, &path);
            let reason = ledger.copy_reason("FC1", H1).expect("result stays");
            assert!(reason.text.contains("last verify"), "{outcome}: {reason:?}");
        }
        let _ = std::fs::remove_file(&path);

        // kept, missing, extra and unknown neither add nor clear anything by themselves
        let clear = temp("unchanged-clear");
        let mut store = Store::create(&clear).map_err(|e| e.to_string()).unwrap();
        put(
            &mut store,
            1,
            RunKind::Build,
            &[("FC1", "awl", &format!("PLC fc1.awl source={H1}"))],
        );
        for (id, kind, outcome) in [
            (2, RunKind::Import, "kept"),
            (3, RunKind::Verify, "missing"),
            (4, RunKind::Verify, "extra"),
            (5, RunKind::Import, "compiled"),
        ] {
            put(&mut store, id, kind, &[("FC1", outcome, "")]);
            let ledger = read(&mut store, &clear);
            assert_eq!(
                ledger.copy_reason("FC1", H1),
                None,
                "{outcome} added a result"
            );
        }
        let _ = std::fs::remove_file(&clear);
    }
    #[test]
    fn a_difference_outlives_a_later_failure_that_a_compile_clears() {
        let path = temp("apart");
        let mut store = Store::create(&path).map_err(|e| e.to_string()).unwrap();
        let build = format!("PLC fc1.awl source={H1}");
        put(&mut store, 1, RunKind::Build, &[("FC1", "awl", &build)]);
        for (kind, outcome) in [
            (RunKind::Verify, "differs"),
            (RunKind::Import, "failed"),
            (RunKind::Import, "compiled"),
        ] {
            put(&mut store, 2, kind, &[("FC1", outcome, "")]);
            let ledger = read(&mut store, &path);
            let sent = ledger.sent_back("FC1", H1).expect(outcome);
            assert_eq!((sent.cause, sent.run), (Cause::Verify, 2), "{outcome}");
        }
        put(&mut store, 5, RunKind::Verify, &[("FC1", "equal", "")]);
        assert_eq!(read(&mut store, &path).sent_back("FC1", H1), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_restored_verify_keeps_the_imports_own_reason() {
        let path = temp("restored");
        let mut store = Store::create(&path).map_err(|e| e.to_string()).unwrap();
        let build = format!("PLC fc1.awl source={H1}");
        put(&mut store, 1, RunKind::Build, &[("FC1", "awl", &build)]);
        let put_back = [("FC1", "put-back", "MC5CODE")];
        put(&mut store, 2, RunKind::Import, &put_back);
        let restored = [("FC1", "restored after a failed compile", "")];
        put(&mut store, 3, RunKind::Verify, &restored);
        let date = store.runs().unwrap()[1].at[..10].to_owned();
        let ledger = read(&mut store, &path);
        let sent = ledger.sent_back("FC1", H1).unwrap();
        assert_eq!((sent.cause, sent.run), (Cause::Import, 2));
        assert_eq!(sent.reason.key, "last import differs");
        assert_eq!(
            sent.reason.text,
            format!(
                "STL source differs from the original in the last import (run 2, {date}): MC5CODE"
            )
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_retry_lines_count_failures_and_differences_apart() {
        let sent = |cause, run| SentBack {
            cause,
            run,
            reason: CopyReason::new("k", "t"),
        };
        assert!(retry_lines(&[]).is_empty());
        let lines = retry_lines(&[
            sent(Cause::Import, 14),
            sent(Cause::Verify, 13),
            sent(Cause::Import, 12),
            sent(Cause::Import, 12),
        ]);
        assert_eq!(
            lines,
            [
                "3 blocks stay copies after an earlier import failure (runs 12, 14): \
                 --retry-stl-sources tries again",
                "1 block stays a copy after an earlier verify difference (run 13): the same \
                 source differs again unless its cause is gone; --retry-stl-sources writes it anyway",
            ]
        );
    }
}
