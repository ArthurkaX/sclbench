//! A project whose `Global\Language` starts with a language STEP 7 has not installed is
//! refused by STEP 7 (`Projects.Add` reports an invalid project name, or the Manager waits
//! on a dialog nobody sees), even when a later record names an installed language. Its copy
//! is given an installed language first; the original is never touched. The file is a
//! sequence of six-line records: slot 0, language id, variant, ANSI and OEM code pages, and
//! the display name in the ANSI code page.

use std::path::Path;

struct Language {
    name: &'static str,
    id: u32,
    record: &'static [u8],
}

const ENGLISH: Language = Language {
    name: "English",
    id: 1033,
    record: b"0\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish (United States)\r\n",
};
const GERMAN: Language = Language {
    name: "German",
    id: 1031,
    record: b"0\r\n1031\r\n0\r\n1252\r\n850\r\nDeutsch (Germany)\r\n",
};
const FRENCH: Language = Language {
    name: "French",
    id: 1036,
    record: b"0\r\n1036\r\n0\r\n1252\r\n850\r\nFran\xe7ais (France)\r\n",
};
const SPANISH: Language = Language {
    name: "Spanish",
    id: 1034,
    record: b"0\r\n1034\r\n0\r\n1252\r\n850\r\nEspa\xf1ol (Espa\xf1a)\r\n",
};
const ITALIAN: Language = Language {
    name: "Italian",
    id: 1040,
    record: b"0\r\n1040\r\n0\r\n1252\r\n850\r\nItaliano (Italia)\r\n",
};
const RUSSIAN: Language = Language {
    name: "Russian",
    id: 1049,
    record: b"0\r\n1049\r\n204\r\n1251\r\n866\r\n\xd0\xf3\xf1\xf1\xea\xe8\xe9 (\xd0\xee\xf1\xf1\xe8\xff)\r\n",
};

const COMMON: [Language; 6] = [
    Language {
        name: ENGLISH.name,
        id: ENGLISH.id,
        record: ENGLISH.record,
    },
    Language {
        name: GERMAN.name,
        id: GERMAN.id,
        record: GERMAN.record,
    },
    Language {
        name: FRENCH.name,
        id: FRENCH.id,
        record: FRENCH.record,
    },
    Language {
        name: SPANISH.name,
        id: SPANISH.id,
        record: SPANISH.record,
    },
    Language {
        name: ITALIAN.name,
        id: ITALIAN.id,
        record: ITALIAN.record,
    },
    Language {
        name: RUSSIAN.name,
        id: RUSSIAN.id,
        record: RUSSIAN.record,
    },
];

#[cfg(windows)]
const INSTALLLANGUAGES_KEY: &str = r"SOFTWARE\WOW6432Node\Siemens\Step7\2.0\General\InstLanguages";
#[cfg(windows)]
const INSTALLLANGUAGES_VALUE: &str = "Applications";

#[cfg(windows)]
fn installed_applications() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key: Vec<u16> = INSTALLLANGUAGES_KEY
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = INSTALLLANGUAGES_VALUE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut buf = vec![0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: both strings are NUL-terminated, the buffer size in bytes, REG_SZ out.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if r != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

#[cfg(not(windows))]
fn installed_applications() -> Option<String> {
    Some("GERMAN,ENGLISH,FRENCH,SPANISH,ITALIAN".into())
}

/// The languages STEP 7 has installed, in the order of `COMMON` (English first). When the
/// registry cannot be read, all common ones are taken, so a project is changed only when it
/// lists none of them.
fn installed() -> Vec<&'static Language> {
    let Some(text) = installed_applications() else {
        return COMMON.iter().collect();
    };
    let names: Vec<&str> = text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let found: Vec<&'static Language> = COMMON
        .iter()
        .filter(|l| names.iter().any(|n| l.name.eq_ignore_ascii_case(n)))
        .collect();
    if found.is_empty() {
        COMMON.iter().collect()
    } else {
        found
    }
}

/// The byte spans of the six-line records in `bytes`: each from the start of its first line
/// to just past its sixth line's newline. `parse_language` has already accepted the file, so
/// the count and the six-line shape are known.
fn record_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut newlines = 0;
    for (at, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            newlines += 1;
            if newlines == 6 {
                spans.push((start, at + 1));
                start = at + 1;
                newlines = 0;
            }
        }
    }
    if start < bytes.len() {
        spans.push((start, bytes.len()));
    }
    spans
}

/// Whether [`fix_copy`] would change `folder`'s `Global\Language`: the file exists, parses,
/// and starts with a language STEP 7 has not installed. The folder is only read.
pub(super) fn needs_fix(folder: &Path) -> Result<bool, String> {
    let path = folder.join("Global").join("Language");
    if !path.is_file() {
        return Ok(false);
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let records =
        s7com::rules::parse_language(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let Some(first) = records.first() else {
        return Ok(false);
    };
    Ok(!installed().iter().any(|l| l.id == first.id))
}

/// Gives a project copy an installed language first when its `Global\Language` exists,
/// parses, and starts with one STEP 7 has not installed: a later installed record is moved
/// first, or an installed record is put before the existing ones. Returns the line to log,
/// if changed.
pub(super) fn fix_copy(folder: &Path) -> Result<Option<String>, String> {
    fix_copy_with(folder, &installed())
}

fn fix_copy_with(folder: &Path, installed: &[&Language]) -> Result<Option<String>, String> {
    let path = folder.join("Global").join("Language");
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let records =
        s7com::rules::parse_language(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let Some(first) = records.first() else {
        return Ok(None);
    };
    if installed.iter().any(|l| l.id == first.id) {
        return Ok(None);
    }
    let record_installed =
        |r: &s7com::rules::ProjectLanguage| installed.iter().any(|l| l.id == r.id);
    let (out, line) = match records.iter().position(record_installed) {
        Some(i) => {
            let spans = record_spans(&bytes);
            let (start, end) = spans[i];
            let mut out = Vec::with_capacity(bytes.len());
            out.extend_from_slice(&bytes[start..end]);
            out.extend_from_slice(&bytes[..start]);
            out.extend_from_slice(&bytes[end..]);
            let lang = installed
                .iter()
                .find(|l| l.id == records[i].id)
                .expect("installed record");
            (
                out,
                format!(
                    "Global\\Language in the copy starts with {} ({}), which STEP 7 has not installed: moved {} ({}) first",
                    first.id, first.name, lang.name, lang.id
                ),
            )
        }
        None => {
            let Some(lang) = installed.first() else {
                return Ok(None);
            };
            let mut out = Vec::with_capacity(bytes.len() + lang.record.len());
            out.extend_from_slice(lang.record);
            out.extend_from_slice(&bytes);
            (
                out,
                format!(
                    "Global\\Language in the copy starts with {} ({}), which STEP 7 has not installed: put {} ({}) first",
                    first.id, first.name, lang.name, lang.id
                ),
            )
        }
    };
    std::fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "s7daemon-import-language-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Global")).unwrap();
        dir
    }

    #[test]
    fn a_project_with_only_an_uninstalled_language_gets_an_installed_one() {
        let dir = scratch("1049");
        let original = RUSSIAN.record;
        std::fs::write(dir.join("Global/Language"), original).unwrap();
        let installed_list: Vec<&Language> = vec![&ENGLISH, &GERMAN];
        let line = fix_copy_with(&dir, &installed_list).unwrap().unwrap();
        assert!(
            line.contains("starts with 1049") && line.contains("put English (1033) first"),
            "{line}"
        );
        let bytes = std::fs::read(dir.join("Global/Language")).unwrap();
        assert!(bytes.starts_with(ENGLISH.record));
        assert!(bytes.ends_with(original));
        let parsed = s7com::rules::parse_language(&bytes).unwrap();
        assert_eq!(
            parsed.iter().map(|l| l.id).collect::<Vec<_>>(),
            [1033, 1049]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn needs_fix_reads_without_changing() {
        let dir = scratch("needs");
        let original = RUSSIAN.record;
        std::fs::write(dir.join("Global/Language"), original).unwrap();
        assert!(needs_fix(&dir).unwrap());
        assert_eq!(
            std::fs::read(dir.join("Global/Language")).unwrap(),
            original
        );
        std::fs::write(dir.join("Global/Language"), ENGLISH.record).unwrap();
        assert!(!needs_fix(&dir).unwrap());
        std::fs::remove_file(dir.join("Global/Language")).unwrap();
        assert!(!needs_fix(&dir).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_project_with_an_installed_language_or_no_file_is_left_alone() {
        let dir = scratch("valid");
        std::fs::write(dir.join("Global/Language"), FRENCH.record).unwrap();
        let before = std::fs::read(dir.join("Global/Language")).unwrap();
        assert_eq!(fix_copy_with(&dir, &[&ENGLISH, &FRENCH]).unwrap(), None);
        assert_eq!(std::fs::read(dir.join("Global/Language")).unwrap(), before);
        let missing = scratch("missing");
        std::fs::remove_dir_all(missing.join("Global")).unwrap();
        assert_eq!(fix_copy_with(&missing, &[&ENGLISH]).unwrap(), None);
        assert!(!missing.join("Global/Language").exists());
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(missing);
    }

    #[test]
    fn the_added_language_follows_the_installed_list() {
        let dir = scratch("german");
        std::fs::write(dir.join("Global/Language"), RUSSIAN.record).unwrap();
        let line = fix_copy_with(&dir, &[&GERMAN]).unwrap().unwrap();
        assert!(
            line.contains("starts with 1049") && line.contains("put German (1031) first"),
            "{line}"
        );
        let parsed =
            s7com::rules::parse_language(&std::fs::read(dir.join("Global/Language")).unwrap())
                .unwrap();
        assert_eq!(
            parsed.iter().map(|l| l.id).collect::<Vec<_>>(),
            [1031, 1049]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_later_installed_language_is_moved_first() {
        let dir = scratch("reorder");
        let mut original = RUSSIAN.record.to_vec();
        original.extend_from_slice(GERMAN.record);
        std::fs::write(dir.join("Global/Language"), &original).unwrap();
        let line = fix_copy_with(&dir, &[&GERMAN]).unwrap().unwrap();
        assert!(line.contains("moved German (1031) first"), "{line}");
        let bytes = std::fs::read(dir.join("Global/Language")).unwrap();
        assert_eq!(bytes, [GERMAN.record, RUSSIAN.record].concat());
        let parsed = s7com::rules::parse_language(&bytes).unwrap();
        assert_eq!(
            parsed.iter().map(|l| l.id).collect::<Vec<_>>(),
            [1031, 1049]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_malformed_language_file_names_the_path() {
        let dir = scratch("malformed");
        std::fs::write(dir.join("Global/Language"), b"not a language\r\n").unwrap();
        let err = fix_copy_with(&dir, &[&ENGLISH]).unwrap_err();
        assert!(err.contains("Global") && err.contains("Language"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
