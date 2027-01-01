//! Reads and reports `tia-tech-parameters.txt` for `s7daemon-cli tia create`.
//! Format (UTF-8): one parameter per line,
//! `OBJECT_NAME<TAB>PARAMETER<TAB>TYPE<TAB>VALUE`.
//! Blank lines and lines starting with `#` are skipped.

use crate::step7::tia::protocol::{TechObjectInput, TechParamInput, TechParamOutcome};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub const TECH_PARAMS_FILE: &str = "tia-tech-parameters.txt";

/// Reads and validates `build_dir/tia-tech-parameters.txt` if present.
/// Every object name must appear in `tech_objects` (`tia-tech-objects.txt`).
pub fn load_tech_params(
    build_dir: &Path,
    tech_objects: &[TechObjectInput],
) -> Result<Vec<TechParamInput>, String> {
    let path = build_dir.join(TECH_PARAMS_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let known: HashSet<String> = tech_objects
        .iter()
        .map(|o| o.name.trim().to_ascii_lowercase())
        .collect();
    let mut rows = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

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
                "{TECH_PARAMS_FILE}:{line_no}: expected OBJECT_NAME<TAB>PARAMETER<TAB>TYPE<TAB>VALUE, got {line:?}"
            ));
        }
        let object = cols[0].trim();
        let name = cols[1].trim();
        let param_type = cols[2].trim();
        let value = cols[3].trim();
        if object.is_empty() || name.is_empty() || param_type.is_empty() || value.is_empty() {
            return Err(format!(
                "{TECH_PARAMS_FILE}:{line_no}: empty object, parameter, type, or value"
            ));
        }
        let obj_key = object.to_ascii_lowercase();
        if !known.contains(&obj_key) {
            return Err(format!(
                "{TECH_PARAMS_FILE}:{line_no}: technology object {object:?} is not in tia-tech-objects.txt"
            ));
        }
        let param_key = name.to_ascii_lowercase();
        if !seen.insert((obj_key, param_key)) {
            return Err(format!(
                "{TECH_PARAMS_FILE}:{line_no}: duplicate parameter {name:?} for {object:?}"
            ));
        }
        rows.push(TechParamInput {
            object: object.to_owned(),
            name: name.to_owned(),
            param_type: param_type.to_owned(),
            value: value.to_owned(),
        });
    }
    Ok(rows)
}

/// Writes per-parameter `TECH PARAM OK` / `TECH PARAM FAILED` lines to `text`.
pub fn write_log_lines(text: &mut String, outcomes: &[TechParamOutcome]) {
    for o in outcomes {
        if o.ok {
            let note = if o.skipped { " (unchanged)" } else { "" };
            let _ = writeln!(
                text,
                "TECH PARAM OK  {} {} {}{note}",
                o.object, o.name, o.value
            );
        } else {
            let _ = writeln!(
                text,
                "TECH PARAM FAILED {} {} {}: {}",
                o.object,
                o.name,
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
            std::env::temp_dir().join(format!("s7daemon-tia-toparam-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_objects() -> Vec<TechObjectInput> {
        vec![TechObjectInput {
            name: "AxisA".into(),
            obj_type: "TO_PositioningAxis".into(),
            version: "4.0".into(),
            number: Some(10),
        }]
    }

    #[test]
    fn missing_file_returns_empty() {
        let dir = temp_dir("missing");
        assert!(
            load_tech_params(&dir, &sample_objects())
                .unwrap()
                .is_empty()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_valid_rows_and_skips_comments() {
        let dir = temp_dir("valid");
        fs::write(
            dir.join(TECH_PARAMS_FILE),
            "# axis params\n\nAxisA\tDynamicLimits.MaxVelocity\tLReal\t50.0\r\nAxisA\tModulo.Enable\tBool\ttrue\n",
        )
        .unwrap();
        let list = load_tech_params(&dir, &sample_objects()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].object, "AxisA");
        assert_eq!(list[0].name, "DynamicLimits.MaxVelocity");
        assert_eq!(list[0].param_type, "LReal");
        assert_eq!(list[0].value, "50.0");
        assert_eq!(list[1].param_type, "Bool");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_rows_unknown_object_and_duplicates() {
        let dir = temp_dir("bad");
        let objects = sample_objects();
        let cases = [
            ("only\tthree\tcols", "1:"),
            ("AxisA\tP\tLReal\t1.0\textra", "1:"),
            ("AxisA\t\tLReal\t1.0", "1:"),
            ("Unknown\tP\tLReal\t1.0", "1:"),
            ("AxisA\tP\tLReal\t1.0\naxisa\tp\tLReal\t2.0", "2:"),
        ];
        for (content, needle) in cases {
            fs::write(dir.join(TECH_PARAMS_FILE), content).unwrap();
            let err = load_tech_params(&dir, &objects).unwrap_err();
            assert!(
                err.contains(TECH_PARAMS_FILE) && err.contains(needle),
                "case {content:?}: {err}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_lines_and_protocol_round_trip() {
        use crate::step7::tia::protocol::CreateResult;
        let outcomes = vec![
            TechParamOutcome {
                object: "AxisA".into(),
                name: "DynamicLimits.MaxVelocity".into(),
                value: "50.0".into(),
                ok: true,
                skipped: false,
                error: None,
            },
            TechParamOutcome {
                object: "AxisA".into(),
                name: "Modulo.Enable".into(),
                value: "true".into(),
                ok: true,
                skipped: true,
                error: None,
            },
            TechParamOutcome {
                object: "AxisA".into(),
                name: "Bad.Param".into(),
                value: "1".into(),
                ok: false,
                skipped: false,
                error: Some("not found".into()),
            },
        ];
        let mut log = String::new();
        write_log_lines(&mut log, &outcomes);
        assert!(log.contains("TECH PARAM OK  AxisA DynamicLimits.MaxVelocity 50.0"));
        assert!(log.contains("TECH PARAM OK  AxisA Modulo.Enable true (unchanged)"));
        assert!(log.contains("TECH PARAM FAILED AxisA Bad.Param 1: not found"));

        let old: CreateResult = serde_json::from_str(r#"{"errors":0,"warnings":0}"#).unwrap();
        assert!(old.tech_params.is_empty());
    }
}
