//! Reads and reports `tia-tech-objects.txt` for `s7daemon-cli tia create`.
//! Format (UTF-8): one object per line, `NAME<TAB>TYPE<TAB>VERSION<TAB>NUMBER`
//! (`NUMBER` may be empty).

use crate::step7::tia::protocol::{TechObjectInput, TechObjectOutcome};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub const TECH_OBJECTS_FILE: &str = "tia-tech-objects.txt";

pub const DEFAULT_NOTE: &str = "technology object parameters without a TECH PARAM OK line and all hardware links are TIA's defaults and must be set by the user; compile errors about drive or encoder telegram addresses are expected";

fn is_valid_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Reads and validates `build_dir/tia-tech-objects.txt` if present.
/// A missing file returns an empty list so builds without it are unchanged.
pub fn load_tech_objects(build_dir: &Path) -> Result<Vec<TechObjectInput>, String> {
    let path = build_dir.join(TECH_OBJECTS_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let mut objects = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut seen_numbers: HashSet<i32> = HashSet::new();

    for (lineno, raw) in content.lines().enumerate() {
        let line_no = lineno + 1;
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 3 && cols.len() != 4 {
            return Err(format!(
                "{TECH_OBJECTS_FILE}:{line_no}: expected NAME<TAB>TYPE<TAB>VERSION<TAB>NUMBER, got {line:?}"
            ));
        }
        let name = cols[0].trim();
        let obj_type = cols[1].trim();
        let version = cols[2].trim();
        let num_str = cols.get(3).map(|s| s.trim()).unwrap_or("");
        if name.is_empty() || obj_type.is_empty() || version.is_empty() {
            return Err(format!(
                "{TECH_OBJECTS_FILE}:{line_no}: empty name, type, or version"
            ));
        }
        if !is_valid_version(version) {
            return Err(format!(
                "{TECH_OBJECTS_FILE}:{line_no}: invalid version {version:?}"
            ));
        }
        let number = if num_str.is_empty() {
            None
        } else {
            let n: i32 = num_str.parse().map_err(|_| {
                format!("{TECH_OBJECTS_FILE}:{line_no}: invalid DB number {num_str:?}")
            })?;
            if n < 1 {
                return Err(format!(
                    "{TECH_OBJECTS_FILE}:{line_no}: DB number must be >= 1, got {n}"
                ));
            }
            if !seen_numbers.insert(n) {
                return Err(format!(
                    "{TECH_OBJECTS_FILE}:{line_no}: duplicate DB number {n}"
                ));
            }
            Some(n)
        };
        if !seen_names.insert(name.to_ascii_lowercase()) {
            return Err(format!(
                "{TECH_OBJECTS_FILE}:{line_no}: duplicate technology object name {name:?}"
            ));
        }
        objects.push(TechObjectInput {
            name: name.to_owned(),
            obj_type: obj_type.to_owned(),
            version: version.to_owned(),
            number,
        });
    }
    Ok(objects)
}

/// Summary fragment appended to `summary_line` when technology objects were requested.
pub fn summary_part(outcomes: &[TechObjectOutcome]) -> String {
    if outcomes.is_empty() {
        return String::new();
    }
    let failed = outcomes.iter().filter(|o| !o.ok).count();
    format!(", {} technology objects, {failed} failed", outcomes.len())
}

/// Writes per-object status lines and the once-only default-parameters note to `text`.
pub fn write_log_lines(text: &mut String, outcomes: &[TechObjectOutcome]) {
    if outcomes.is_empty() {
        return;
    }
    for o in outcomes {
        let num = o.number.map(|n| format!(", DB{n}")).unwrap_or_default();
        if o.ok {
            let _ = writeln!(
                text,
                "TECH OBJECT OK {} ({} {}{num})",
                o.name, o.obj_type, o.version
            );
            if let Some(err) = &o.number_error {
                let _ = writeln!(text, "TECH OBJECT NUMBER FAILED {}{num}: {err}", o.name);
            }
        } else {
            let _ = writeln!(
                text,
                "TECH OBJECT FAILED {} ({} {}): {}",
                o.name,
                o.obj_type,
                o.version,
                o.error.as_deref().unwrap_or("create failed")
            );
        }
    }
    let _ = writeln!(text, "note: {DEFAULT_NOTE}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-tia-to-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_returns_empty() {
        let dir = temp_dir("missing");
        assert!(load_tech_objects(&dir).unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_valid_rows_with_and_without_number() {
        let dir = temp_dir("valid");
        fs::write(
            dir.join(TECH_OBJECTS_FILE),
            "Axis_1\tTO_PositioningAxis\t4.0\t24\r\nAxis_2\tTO_SynchronousAxis\t4.0\t\n\nAxis_3\tTO_SpeedAxis\t5.0.0\n",
        )
        .unwrap();
        let list = load_tech_objects(&dir).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].name, "Axis_1");
        assert_eq!(list[0].obj_type, "TO_PositioningAxis");
        assert_eq!(list[0].version, "4.0");
        assert_eq!(list[0].number, Some(24));
        assert_eq!(list[1].number, None);
        assert_eq!(list[2].version, "5.0.0");
        assert_eq!(list[2].number, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_malformed_duplicate_and_bad_version_with_line_number() {
        let dir = temp_dir("bad");
        let cases = [
            ("only\ttwo", "1:"),
            ("a\tb\t4.0\t1\textra", "1:"),
            ("a\t\t4.0\t1", "1:"),
            ("a\tTO_SpeedAxis\tbadver\t1", "1:"),
            ("a\tTO_SpeedAxis\t4\t1", "1:"),
            ("a\tTO_SpeedAxis\t4.0\t0", "1:"),
            ("a\tTO_SpeedAxis\t4.0\tabc", "1:"),
            ("a\tTO_SpeedAxis\t4.0\t5\nA\tTO_SpeedAxis\t4.0\t6", "2:"),
            ("a\tTO_SpeedAxis\t4.0\t5\nb\tTO_SpeedAxis\t4.0\t5", "2:"),
        ];
        for (content, needle) in cases {
            fs::write(dir.join(TECH_OBJECTS_FILE), content).unwrap();
            let err = load_tech_objects(&dir).unwrap_err();
            assert!(
                err.contains(TECH_OBJECTS_FILE) && err.contains(needle),
                "case {content:?}: {err}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_lines_report_ok_number_failure_create_failure_and_single_note() {
        let outcomes = vec![
            TechObjectOutcome {
                name: "Axis_1".into(),
                obj_type: "TO_PositioningAxis".into(),
                version: "4.0".into(),
                number: Some(24),
                ok: true,
                error: None,
                number_error: None,
            },
            TechObjectOutcome {
                name: "Axis_2".into(),
                obj_type: "TO_SynchronousAxis".into(),
                version: "4.0".into(),
                number: Some(25),
                ok: true,
                error: None,
                number_error: Some("number already in use".into()),
            },
            TechObjectOutcome {
                name: "Axis_3".into(),
                obj_type: "TO_SpeedAxis".into(),
                version: "6.0".into(),
                number: None,
                ok: false,
                error: Some("version does not exist".into()),
                number_error: None,
            },
        ];
        let mut log = String::new();
        write_log_lines(&mut log, &outcomes);
        assert!(log.contains("TECH OBJECT OK Axis_1 (TO_PositioningAxis 4.0, DB24)"));
        assert!(log.contains("TECH OBJECT NUMBER FAILED Axis_2, DB25: number already in use"));
        assert!(
            log.contains("TECH OBJECT FAILED Axis_3 (TO_SpeedAxis 6.0): version does not exist")
        );
        assert_eq!(log.matches(DEFAULT_NOTE).count(), 1);
        assert_eq!(summary_part(&outcomes), ", 3 technology objects, 1 failed");
    }
}
