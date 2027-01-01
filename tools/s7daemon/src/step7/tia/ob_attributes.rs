//! Reads and reports `tia-ob-attributes.txt` for `s7daemon-cli tia create`.
//! Format (UTF-8): one OB per line, `BLOCK_NAME<TAB>CYCLE_US<TAB>PHASE_US<TAB>PRIORITY`
//! (`-` = not given). Blank lines and lines starting with `#` are skipped.

use crate::step7::tia::protocol::{CreateFileInput, ObAttributeInput, ObAttributeOutcome};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub const OB_ATTRIBUTES_FILE: &str = "tia-ob-attributes.txt";

fn parse_opt_i64(s: &str, line_no: usize, label: &str, min: i64) -> Result<Option<i64>, String> {
    if s == "-" {
        return Ok(None);
    }
    let val: i64 = s
        .parse()
        .map_err(|_| format!("{OB_ATTRIBUTES_FILE}:{line_no}: invalid {label} {s:?}"))?;
    if val < min {
        return Err(format!(
            "{OB_ATTRIBUTES_FILE}:{line_no}: {label} must be >= {min}, got {val}"
        ));
    }
    Ok(Some(val))
}

fn parse_opt_i32(s: &str, line_no: usize, label: &str, min: i32) -> Result<Option<i32>, String> {
    if s == "-" {
        return Ok(None);
    }
    let val: i32 = s
        .parse()
        .map_err(|_| format!("{OB_ATTRIBUTES_FILE}:{line_no}: invalid {label} {s:?}"))?;
    if val < min {
        return Err(format!(
            "{OB_ATTRIBUTES_FILE}:{line_no}: {label} must be >= {min}, got {val}"
        ));
    }
    Ok(Some(val))
}

/// Reads and validates `build_dir/tia-ob-attributes.txt` if present.
/// Every block name must appear in `files` (`tia-order.txt`).
pub fn load_ob_attributes(
    build_dir: &Path,
    files: &[CreateFileInput],
) -> Result<Vec<ObAttributeInput>, String> {
    let path = build_dir.join(OB_ATTRIBUTES_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let known: HashSet<String> = files
        .iter()
        .map(|f| f.name.trim().to_ascii_lowercase())
        .collect();
    let mut rows = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (lineno, raw) in content.lines().enumerate() {
        let line_no = lineno + 1;
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 4 {
            return Err(format!(
                "{OB_ATTRIBUTES_FILE}:{line_no}: expected BLOCK_NAME<TAB>CYCLE_US<TAB>PHASE_US<TAB>PRIORITY, got {line:?}"
            ));
        }
        let block = cols[0].trim();
        if block.is_empty() {
            return Err(format!("{OB_ATTRIBUTES_FILE}:{line_no}: empty block name"));
        }
        let key = block.to_ascii_lowercase();
        if !known.contains(&key) {
            return Err(format!(
                "{OB_ATTRIBUTES_FILE}:{line_no}: block {block:?} is not in tia-order.txt"
            ));
        }
        if !seen.insert(key) {
            return Err(format!(
                "{OB_ATTRIBUTES_FILE}:{line_no}: duplicate block name {block:?}"
            ));
        }
        let cycle_us = parse_opt_i64(cols[1].trim(), line_no, "cycle_us", 1)?;
        let phase_us = parse_opt_i64(cols[2].trim(), line_no, "phase_us", 0)?;
        let priority = parse_opt_i32(cols[3].trim(), line_no, "priority", 0)?;
        if cycle_us.is_none() && phase_us.is_none() && priority.is_none() {
            return Err(format!(
                "{OB_ATTRIBUTES_FILE}:{line_no}: at least one attribute must be given for {block:?}"
            ));
        }
        rows.push(ObAttributeInput {
            block: block.to_owned(),
            cycle_us,
            phase_us,
            priority,
        });
    }
    Ok(rows)
}

fn unit_suffix(attribute: &str) -> &'static str {
    match attribute {
        "CyclicTime" | "PhaseOffset" => " us",
        _ => "",
    }
}

/// Writes per-attribute `OB ATTR OK` / `OB ATTR FAILED` lines to `text`.
pub fn write_log_lines(text: &mut String, outcomes: &[ObAttributeOutcome]) {
    for o in outcomes {
        let unit = unit_suffix(&o.attribute);
        if o.ok {
            let note = if o.skipped { " (unchanged)" } else { "" };
            let _ = writeln!(
                text,
                "OB ATTR OK  {} {} {}{unit}{note}",
                o.block, o.attribute, o.value
            );
        } else {
            let _ = writeln!(
                text,
                "OB ATTR FAILED {} {} {}{unit}: {}",
                o.block,
                o.attribute,
                o.value,
                o.error.as_deref().unwrap_or("failed")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-tia-obattr-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_files() -> Vec<CreateFileInput> {
        vec![
            CreateFileInput {
                name: "Cyc".into(),
                path: "Cyc.xml".into(),
                needs: None,
            },
            CreateFileInput {
                name: "Main".into(),
                path: "Main.xml".into(),
                needs: None,
            },
        ]
    }

    #[test]
    fn missing_file_returns_empty() {
        let dir = temp_dir("missing");
        assert!(
            load_ob_attributes(&dir, &sample_files())
                .unwrap()
                .is_empty()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_valid_rows_and_skips_comments() {
        let dir = temp_dir("valid");
        fs::write(
            dir.join(OB_ATTRIBUTES_FILE),
            "# OB timing\n\nCyc\t25000\t0\t15\r\nMain\t-\t-\t1\n",
        )
        .unwrap();
        let list = load_ob_attributes(&dir, &sample_files()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].block, "Cyc");
        assert_eq!(list[0].cycle_us, Some(25000));
        assert_eq!(list[0].phase_us, Some(0));
        assert_eq!(list[0].priority, Some(15));
        assert_eq!(list[1].block, "Main");
        assert_eq!(list[1].cycle_us, None);
        assert_eq!(list[1].phase_us, None);
        assert_eq!(list[1].priority, Some(1));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_rows_and_unknown_blocks_with_line_number() {
        let dir = temp_dir("bad");
        let files = sample_files();
        let cases = [
            ("only\ttwo", "1:"),
            ("Cyc\t1000\t0\t13\textra", "1:"),
            ("\t1000\t0\t13", "1:"),
            ("Missing\t1000\t0\t13", "1:"),
            ("Cyc\t0\t0\t13", "1:"),
            ("Cyc\t1000\t-1\t13", "1:"),
            ("Cyc\t1000\t0\t-1", "1:"),
            ("Cyc\tabc\t0\t13", "1:"),
            ("Cyc\t-\t-\t-", "1:"),
            ("Cyc\t1000\t0\t13\ncyc\t2000\t0\t14", "2:"),
        ];
        for (content, needle) in cases {
            fs::write(dir.join(OB_ATTRIBUTES_FILE), content).unwrap();
            let err = load_ob_attributes(&dir, &files).unwrap_err();
            assert!(
                err.contains(OB_ATTRIBUTES_FILE) && err.contains(needle),
                "case {content:?}: {err}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_lines_format_ok_unchanged_and_failed() {
        let outcomes = vec![
            ObAttributeOutcome {
                block: "Cyc".into(),
                attribute: "CyclicTime".into(),
                value: 25000,
                ok: true,
                skipped: false,
                error: None,
            },
            ObAttributeOutcome {
                block: "Cyc".into(),
                attribute: "PhaseOffset".into(),
                value: 0,
                ok: true,
                skipped: true,
                error: None,
            },
            ObAttributeOutcome {
                block: "Main".into(),
                attribute: "PriorityNumber".into(),
                value: 5,
                ok: false,
                skipped: false,
                error: Some("read-only".into()),
            },
        ];
        let mut log = String::new();
        write_log_lines(&mut log, &outcomes);
        assert!(log.contains("OB ATTR OK  Cyc CyclicTime 25000 us"));
        assert!(log.contains("OB ATTR OK  Cyc PhaseOffset 0 us (unchanged)"));
        assert!(log.contains("OB ATTR FAILED Main PriorityNumber 5: read-only"));
    }

    #[test]
    fn protocol_round_trip_and_older_response_defaults() {
        use crate::step7::tia::protocol::CreateResult;
        let req = ObAttributeInput {
            block: "Cyc".into(),
            cycle_us: Some(25000),
            phase_us: None,
            priority: Some(15),
        };
        let encoded = serde_json::to_value(&req).unwrap();
        assert_eq!(encoded["block"], "Cyc");
        assert_eq!(encoded["cycle_us"], 25000);
        assert!(encoded.get("phase_us").is_none());
        assert_eq!(encoded["priority"], 15);
        let decoded: ObAttributeInput = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded, req);

        // Older s7tia response without ob_attributes or languages deserializes cleanly.
        let old: CreateResult = serde_json::from_str(r#"{"errors":0,"warnings":0}"#).unwrap();
        assert!(old.ob_attributes.is_empty());
        assert!(old.languages.is_empty());

        // New response carries both fields.
        let new: CreateResult = serde_json::from_str(
            r#"{"errors":0,"warnings":0,"languages":["LANGUAGE   it-IT added"],"ob_attributes":[{"block":"Cyc","attribute":"CyclicTime","value":25000,"ok":true,"skipped":false}]}"#,
        )
        .unwrap();
        assert_eq!(new.languages, vec!["LANGUAGE   it-IT added"]);
        assert_eq!(new.ob_attributes.len(), 1);
        assert!(new.ob_attributes[0].ok);
    }
}
