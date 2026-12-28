//! `sclbench runs`: the run ledger of a `.sclb` (docs/DESIGN.md, Run
//! ledger). Build and verify record their runs themselves; an import or a
//! smoke test happens in the VM, and `runs STORE add` reads what its
//! script wrote.

mod import_log;
mod json_summary;
mod smoke_log;
pub(crate) use smoke_log::DONE as SMOKE_DONE;

use crate::exit::Failure;
use sclbench_db::{NewRun, Run, RunItem, RunKind, Store, Verdict};
use std::path::Path;

// a copy of the parent's, for the module cycle
fn display_failure(error: impl std::fmt::Display) -> Failure {
    Failure::input(error.to_string())
}

/// What a log parser found.
pub(crate) struct Parsed {
    pub verdict: Verdict,
    pub summary: String,
    pub items: Vec<RunItem>,
    /// The build folder an import ran from (`plc=` in the run's args).
    pub plc: Option<String>,
    /// The project copy an import wrote (`copy=` in the run's args).
    pub copy: Option<String>,
}

/// The sclbench version and the commit it was built from, when known.
pub fn tool() -> String {
    let git = env!("SCLBENCH_GIT");
    match git.is_empty() {
        true => format!("sclbench {}", env!("CARGO_PKG_VERSION")),
        false => format!("sclbench {} {git}", env!("CARGO_PKG_VERSION")),
    }
}

/// Records one run in the store at `path`.
pub fn record(
    path: &Path,
    kind: RunKind,
    args: &str,
    verdict: Verdict,
    summary: &str,
    items: Vec<RunItem>,
) -> Result<(), Failure> {
    record_noted(path, kind, args, verdict, summary, "", items).map(|_| ())
}

/// Records one run in the store at `path` with the user's `note`; its id.
pub(crate) fn record_noted(
    path: &Path,
    kind: RunKind,
    args: &str,
    verdict: Verdict,
    summary: &str,
    note: &str,
    items: Vec<RunItem>,
) -> Result<i64, Failure> {
    let mut store = Store::open(path).map_err(display_failure)?;
    store
        .record_run(&NewRun {
            kind,
            tool: &tool(),
            args,
            verdict,
            summary,
            note,
            items: &items,
        })
        .map_err(display_failure)
}

/// `runs STORE [--json] [--items ID]`.
pub fn list(path: &Path, json: bool, items: Option<i64>) -> Result<(), Failure> {
    let store = Store::open(path).map_err(display_failure)?;
    let runs = store.runs().map_err(display_failure)?;
    match items {
        Some(id) => show_items(&store, &runs, id, json),
        None => show_runs(&runs, json),
    }
}

fn run_json(run: &Run) -> serde_json::Value {
    serde_json::json!({
        "id": run.id, "at": run.at, "kind": run.kind.code(), "tool": run.tool, "args": run.args,
        "verdict": run.verdict.code(), "summary": run.summary, "note": run.note,
    })
}

fn show_runs(runs: &[Run], json: bool) -> Result<(), Failure> {
    if json {
        return print_json(runs);
    }
    for run in runs {
        outln!(
            "{}\t{}\t{}\t{}\t{}",
            run.id,
            run.at,
            run.kind.code(),
            run.verdict.code(),
            run.summary
        )?;
    }
    Ok(())
}

fn print_json(runs: &[Run]) -> Result<(), Failure> {
    outln!(
        "{}",
        serde_json::Value::Array(runs.iter().map(run_json).collect())
    )
}

fn show_items(store: &Store, runs: &[Run], id: i64, json: bool) -> Result<(), Failure> {
    let run = runs
        .iter()
        .find(|run| run.id == id)
        .ok_or_else(|| Failure::input(format!("no run {id}")))?;
    let items = store.run_items(id).map_err(display_failure)?;
    if json {
        let items: Vec<_> = items
            .iter()
            .map(|i| serde_json::json!({"item": i.item, "outcome": i.outcome, "note": i.note}))
            .collect();
        let mut value = run_json(run);
        value["items"] = items.into();
        return outln!("{value}");
    }
    outln!(
        "{}\t{}\t{}\t{}",
        run.id,
        run.kind.code(),
        run.verdict.code(),
        run.summary
    )?;
    for i in &items {
        outln!("{}\t{}\t{}", i.item, i.outcome, i.note)?;
    }
    Ok(())
}

/// `runs STORE add [--kind import|smoke] --from FILE [--note TEXT]`.
/// A JSON summary from `s7daemon-cli import-build` or `s7daemon-cli plcsim-smoke` carries its
/// own `kind`, so `--kind` is optional for JSON and required for a text log.
pub fn add(path: &Path, kind: Option<RunKind>, from: &Path, note: &str) -> Result<(), Failure> {
    let bytes =
        std::fs::read(from).map_err(|e| Failure::input(format!("{}: {e}", from.display())))?;
    let text = decode(&bytes);
    let is_json = from
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || text.trim_start().starts_with('{');
    let (kind, parsed) = if is_json {
        json_summary::parse(&text, kind).map_err(Failure::input)?
    } else {
        let kind = kind.ok_or_else(|| {
            Failure::input("--kind import or smoke is required for a text log (optional for JSON)")
        })?;
        let parsed = match kind {
            RunKind::Import => import_log::parse(&text),
            RunKind::Smoke => smoke_log::parse(&text, smoke_log::diag_beside(from).as_deref()),
            _ => {
                return Err(Failure::input(
                    "add reads an import transcript or a smoke log: --kind import or smoke",
                ));
            }
        };
        (kind, parsed)
    };
    let mut args = format!("from={}", from.display());
    if let Some(plc) = &parsed.plc {
        args.push_str(&format!(" plc={plc}"));
    }
    if let Some(copy) = &parsed.copy {
        args.push_str(&format!(" copy={copy}"));
    }
    let id = record_noted(
        path,
        kind,
        &args,
        parsed.verdict,
        &parsed.summary,
        note,
        parsed.items,
    )?;
    outln!("run\t{id}\t{}\t{}", parsed.verdict.code(), parsed.summary)
}

/// The JSON summary at `path` of an import or a smoke test, read as `add`
/// reads it; `kind` must be the file's.
pub(crate) fn read_summary(path: &Path, kind: RunKind) -> Result<Parsed, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    json_summary::parse(&decode(&bytes), Some(kind)).map(|(_, parsed)| parsed)
}

/// A log as text: UTF-16 with a mark (PowerShell's `Out-File`), else UTF-8
/// with a bad byte (a Windows console's) replaced.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes)
            .trim_start_matches('\u{feff}')
            .to_owned(),
    }
}

/// The last run of each kind, for `status`.
pub fn last_of_each(store: &Store) -> Result<Vec<Run>, Failure> {
    let runs = store.runs().map_err(display_failure)?;
    let mut last: Vec<Run> = Vec::new();
    for run in runs {
        if !last.iter().any(|l| l.kind == run.kind) {
            last.push(run);
        }
    }
    Ok(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_read_as_utf8_or_utf16() {
        assert_eq!(decode("\u{feff}ab".as_bytes()), "ab");
        assert_eq!(decode(&[0xFF, 0xFE, b'a', 0, b'b', 0]), "ab");
        assert_eq!(decode(&[b'a', 0xFF]), "a\u{fffd}");
    }
}
