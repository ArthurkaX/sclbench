//! What the system's multi-select file dialog leaves in its buffer: one path, or the folder
//! followed by the file names (`OFN_ALLOWMULTISELECT`).

use std::path::{Path, PathBuf};

/// The paths the dialog chose from its NUL-separated buffer: a single full path, or a folder
/// followed by each file's name; nothing when the buffer is empty.
pub fn parse_multi(buf: &[u16]) -> Vec<PathBuf> {
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0;
    for (i, &unit) in buf.iter().enumerate() {
        if unit != 0 {
            continue;
        }
        if i == start {
            break;
        }
        parts.push(String::from_utf16_lossy(&buf[start..i]));
        start = i + 1;
    }
    match parts.split_first() {
        None => Vec::new(),
        Some((only, [])) => vec![PathBuf::from(only)],
        Some((dir, names)) => names.iter().map(|name| Path::new(dir).join(name)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn one_path_and_several_names() {
        let mut one = wide(r"D:\backup\line1.psb");
        one.extend([0, 0]);
        assert_eq!(parse_multi(&one), [PathBuf::from(r"D:\backup\line1.psb")]);

        let mut many = wide(r"D:\backup");
        many.push(0);
        many.extend(wide("line1.psb"));
        many.push(0);
        many.extend(wide("line2.fwx"));
        many.extend([0, 0]);
        assert_eq!(
            parse_multi(&many),
            [
                PathBuf::from(r"D:\backup").join("line1.psb"),
                PathBuf::from(r"D:\backup").join("line2.fwx")
            ]
        );
        assert!(parse_multi(&[]).is_empty());
        assert!(parse_multi(&[0, 0]).is_empty());
    }
}
