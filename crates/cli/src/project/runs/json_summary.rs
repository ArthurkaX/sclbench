//! JSON summaries written beside the logs by `s7daemon-cli import-build`
//! (`import.json`) and `s7daemon-cli plcsim-smoke` (`OUT.json`); older imports
//! and smokes wrote the same shapes from PowerShell scripts.

use super::Parsed;
use sclbench_db::{RunItem, RunKind, Verdict};
use serde::Deserialize;

#[derive(Deserialize)]
struct KindOnly {
    kind: String,
}

#[derive(Deserialize)]
struct ItemJson {
    item: String,
    outcome: String,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
struct ImportJson {
    #[serde(default)]
    compiled: usize,
    #[serde(default)]
    failed: usize,
    #[serde(default)]
    kept: usize,
    #[serde(default)]
    blocks: Vec<ItemJson>,
    #[serde(default)]
    error: String,
    /// The build folder, `OUT/<plc>`: its last part names the program.
    #[serde(default)]
    build: String,
    /// The project copy the import wrote.
    #[serde(default)]
    project: String,
}

#[derive(Deserialize, Default)]
struct DownloadJson {
    #[serde(default)]
    ok: usize,
    #[serde(default)]
    failed: usize,
    /// Absent in the summaries of an older smoke that did not count retries.
    #[serde(default)]
    retries: usize,
}

#[derive(Deserialize)]
struct SmokeJson {
    #[serde(default)]
    download: DownloadJson,
    #[serde(default)]
    state_end: String,
    #[serde(default)]
    steps: Vec<ItemJson>,
    #[serde(default)]
    diag: Vec<String>,
}

/// Parses an import or smoke JSON summary; `asked` is checked against the
/// file's `kind` when `--kind` was passed too.
pub(super) fn parse(text: &str, asked: Option<RunKind>) -> Result<(RunKind, Parsed), String> {
    let header: KindOnly =
        serde_json::from_str(text).map_err(|e| format!("invalid run JSON: {e}"))?;
    let kind = match header.kind.as_str() {
        "import" => RunKind::Import,
        "smoke" => RunKind::Smoke,
        other => {
            return Err(format!("run JSON kind '{other}': expected import or smoke"));
        }
    };
    if let Some(expected) = asked
        && expected != kind
    {
        return Err(format!(
            "--kind {} does not match the JSON's kind '{}'",
            expected.code(),
            kind.code()
        ));
    }
    let parsed = match kind {
        RunKind::Import => parse_import(text)?,
        RunKind::Smoke => parse_smoke(text)?,
        _ => unreachable!("matched import or smoke above"),
    };
    Ok((kind, parsed))
}

fn parse_import(text: &str) -> Result<Parsed, String> {
    let mut doc: ImportJson =
        serde_json::from_str(text).map_err(|e| format!("invalid import JSON: {e}"))?;
    // an older PowerShell import left a failed copy from the Standard Library and a failed
    // put-back out of its count: the blocks say them
    let listed = doc.blocks.iter().filter(|b| b.outcome == "failed").count();
    doc.failed = doc.failed.max(listed);
    let (verdict, summary) = if !doc.error.trim().is_empty() {
        (Verdict::Failed, doc.error)
    } else if doc.failed == 0 {
        (
            Verdict::Ok,
            format!("compiled {}, failed 0, kept {}", doc.compiled, doc.kept),
        )
    } else {
        (
            Verdict::Differs,
            format!(
                "compiled {}, failed {}, kept {}",
                doc.compiled, doc.failed, doc.kept
            ),
        )
    };
    let plc = (doc.build.rsplit(['\\', '/']).find(|part| !part.is_empty())).map(str::to_owned);
    let copy = (!doc.project.trim().is_empty()).then(|| doc.project.clone());
    let items = doc
        .blocks
        .into_iter()
        .map(|b| RunItem {
            item: b.item,
            outcome: b.outcome,
            note: b.note,
        })
        .collect();
    Ok(Parsed {
        verdict,
        summary,
        items,
        plc,
        copy,
    })
}

fn parse_smoke(text: &str) -> Result<Parsed, String> {
    let doc: SmokeJson =
        serde_json::from_str(text).map_err(|e| format!("invalid smoke JSON: {e}"))?;
    let failed_steps = doc.steps.iter().filter(|s| s.outcome == "fail").count();
    let verdict = match (doc.download.ok, doc.download.failed, failed_steps) {
        (_, _, n) if n > 0 => Verdict::Failed,
        (ok, 0, _) if ok > 0 => Verdict::Ok,
        (ok, _, _) if ok > 0 => Verdict::Differs,
        _ => Verdict::Failed,
    };
    let mut parts = vec![format!(
        "download ok {} failed {}",
        doc.download.ok, doc.download.failed
    )];
    if doc.download.retries > 0 {
        parts[0] += &format!(" retries {}", doc.download.retries);
    }
    if !doc.state_end.trim().is_empty() {
        parts.push(format!("state end {}", doc.state_end));
    }
    if failed_steps > 0 {
        parts.push(format!("{failed_steps} steps failed"));
    }
    let diag_events = doc.diag.iter().filter(|l| l.starts_with("Event ")).count();
    if diag_events > 0 {
        parts.push(format!("diag {diag_events} events"));
    }
    let items = doc
        .steps
        .into_iter()
        .map(|s| RunItem {
            item: s.item,
            outcome: s.outcome,
            note: s.note,
        })
        .collect();
    Ok(Parsed {
        verdict,
        summary: parts.join(", "),
        items,
        plc: None,
        copy: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_names_the_build_folder_it_ran_from() {
        let text = r#"{"kind":"import","build":"C:\\vm\\bld\\plantB","project":"C:\\proj\\Plant_R","blocks":[]}"#;
        let parsed = parse(text, None).unwrap().1;
        assert_eq!(parsed.plc.as_deref(), Some("plantB"));
        assert_eq!(parsed.copy.as_deref(), Some("C:\\proj\\Plant_R"));
        let none = parse(r#"{"kind":"import"}"#, None).unwrap().1;
        assert_eq!(none.plc, None);
        assert_eq!(none.copy, None);
    }

    #[test]
    fn import_json_parses_blocks_and_verdict() {
        let json = r#"{
            "kind": "import",
            "project": "C:\\proj",
            "build": "C:\\bld\\plc",
            "started": "2026-11-30T16:54:00Z",
            "finished": "2026-11-30T16:57:00Z",
            "compiled": 10,
            "failed": 1,
            "kept": 2,
            "blocks": [
                {"item": "FC1", "outcome": "compiled", "note": "fc1.scl"},
                {"item": "FC2", "outcome": "failed", "note": "E: L 5 C 3: Identifier already exists"},
                {"item": "FB3", "outcome": "put-back", "note": "original put back"}
            ]
        }"#;
        let (kind, parsed) = parse(json, None).unwrap();
        assert_eq!(kind, RunKind::Import);
        assert_eq!(parsed.verdict, Verdict::Differs);
        assert_eq!(parsed.summary, "compiled 10, failed 1, kept 2");
        assert_eq!(parsed.items.len(), 3);
        assert_eq!(parsed.items[1].item, "FC2");
        assert_eq!(parsed.items[1].outcome, "failed");
        assert!(parsed.items[1].note.contains("Identifier already exists"));

        let clean = r#"{"kind":"import","compiled":3,"failed":0,"kept":1,"blocks":[]}"#;
        assert_eq!(parse(clean, None).unwrap().1.verdict, Verdict::Ok);

        let aborted =
            r#"{"kind":"import","compiled":0,"failed":0,"kept":0,"error":"no order.txt"}"#;
        assert_eq!(parse(aborted, None).unwrap().1.verdict, Verdict::Failed);

        let stopped = r#"{"kind":"import","finished":"2026-12-07T00:00:00Z","compiled":2,"failed":1,"kept":0,"error":"s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078"}"#;
        let parsed = parse(stopped, None).unwrap().1;
        assert_eq!(parsed.verdict, Verdict::Failed);
        assert!(
            parsed.summary.contains("stopped at DB1078"),
            "{}",
            parsed.summary
        );
    }

    /// Older imports recorded a Standard Library copy or a put-back that failed among the
    /// blocks without counting it in `failed`: such a JSON is read by its blocks too.
    #[test]
    fn a_failed_block_not_counted_still_fails_the_import() {
        let json = r#"{"kind":"import","compiled":3,"failed":0,"kept":1,"blocks":[
            {"item": "FC1", "outcome": "compiled", "note": "fc1.scl"},
            {"item": "FB3", "outcome": "failed", "note": "PUT BACK FAILED x"},
            {"item": "SFC20", "outcome": "failed", "note": "COPY FAILED y"}
        ]}"#;
        let parsed = parse(json, None).unwrap().1;
        assert_eq!(parsed.verdict, Verdict::Differs);
        assert_eq!(parsed.summary, "compiled 3, failed 2, kept 1");
        // a count above the blocks failed (a block failed twice) stays as written
        let counted = r#"{"kind":"import","compiled":3,"failed":4,"kept":1,"blocks":[
            {"item": "FB3", "outcome": "failed", "note": "x"}
        ]}"#;
        assert_eq!(
            parse(counted, None).unwrap().1.summary,
            "compiled 3, failed 4, kept 1"
        );
    }

    #[test]
    fn smoke_json_parses_steps_download_and_diag() {
        let json = r#"{
            "kind": "smoke",
            "project": "C:\\proj",
            "started": "2026-11-30T17:00:00Z",
            "finished": "2026-11-30T17:01:00Z",
            "download": {"ok": 20, "failed": 0},
            "state_end": "RUN_P",
            "module_state": 256,
            "steps": [
                {"item": "connect", "outcome": "ok", "note": "state STOP"},
                {"item": "download blocks", "outcome": "ok", "note": "ok 20 failed 0"}
            ],
            "diag": ["Event 1 of 2 Event ID 16# 530D", "Operating mode: STOP", "Event 2 of 2 Event ID 16# 4302"]
        }"#;
        let (kind, parsed) = parse(json, Some(RunKind::Smoke)).unwrap();
        assert_eq!(kind, RunKind::Smoke);
        assert_eq!(parsed.verdict, Verdict::Ok);
        assert_eq!(
            parsed.summary,
            "download ok 20 failed 0, state end RUN_P, diag 2 events"
        );
        assert_eq!(parsed.items.len(), 2);

        let step_fail = r#"{"kind":"smoke","download":{"ok":20,"failed":0},"steps":[{"item":"run","outcome":"fail","note":"err"}]}"#;
        assert_eq!(parse(step_fail, None).unwrap().1.verdict, Verdict::Failed);

        let zero_dl = r#"{"kind":"smoke","download":{"ok":0,"failed":0},"steps":[]}"#;
        assert_eq!(parse(zero_dl, None).unwrap().1.verdict, Verdict::Failed);

        let partial = r#"{"kind":"smoke","download":{"ok":5,"failed":1},"steps":[]}"#;
        assert_eq!(parse(partial, None).unwrap().1.verdict, Verdict::Differs);

        // a block that came through on a retry is downloaded: ok, and said
        let retried = r#"{"kind":"smoke","download":{"ok":5,"failed":0,"retries":1},"steps":[]}"#;
        let parsed = parse(retried, None).unwrap().1;
        assert_eq!(parsed.verdict, Verdict::Ok);
        assert_eq!(parsed.summary, "download ok 5 failed 0 retries 1");
    }

    #[test]
    fn mismatched_or_unknown_kind_is_refused() {
        let json = r#"{"kind":"import","compiled":1,"failed":0,"kept":0,"blocks":[]}"#;
        assert!(parse(json, Some(RunKind::Smoke)).is_err());
        assert!(parse(r#"{"kind":"build"}"#, None).is_err());
        assert!(parse("not json", None).is_err());
    }
}
