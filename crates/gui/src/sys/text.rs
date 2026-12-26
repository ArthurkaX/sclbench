//! Small words shared by the cards.

use std::path::Path;

/// `1 list`, `2 lists`: a count with its noun, the noun regular.
pub fn plural(n: usize, noun: &str) -> String {
    match n {
        1 => format!("1 {noun}"),
        _ => format!("{n} {noun}s"),
    }
}

/// How long something runs, to the second while it is short: `45 s`, `1 min 05 s`, `2 h 03 min`.
pub fn elapsed(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min {:02} s", secs / 60, secs % 60),
        _ => format!("{} h {:02} min", secs / 3600, secs % 3600 / 60),
    }
}

/// The last part of `path` as text (`plant.sclb`); empty for a path without one.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// `<folder>.sclb` beside the folder: where a project file made from a STEP 7 folder goes.
pub fn beside(folder: &Path) -> std::path::PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(".sclb");
    folder.with_file_name(name)
}

/// `Plant_A-2.sclb`, `Plant_A-3.sclb` ...: the first beside `store` that is not there, for a
/// project file made again (the old one keeps its names; nothing is replaced).
pub fn next_free(store: &Path) -> std::path::PathBuf {
    let stem = store.file_stem().unwrap_or_default().to_string_lossy();
    (2..)
        .map(|n| store.with_file_name(format!("{stem}-{n}.sclb")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| store.to_path_buf())
}

/// `2026-12-02T10:00:00Z` as the local time with its offset,
/// `2026-12-02 13:00:00 +03:00`; `None` for an empty stamp (a store older
/// than schema 7). A stamp that is not RFC 3339 is shown as it is. Every
/// stamp the window shows goes through here, so that the cards agree.
pub fn at_of(stamp: &str) -> Option<String> {
    at_in(stamp, &chrono::Local)
}

/// [`at_of`] for a place that always shows something: an empty stamp is empty text.
pub fn at_text(stamp: &str) -> String {
    at_of(stamp).unwrap_or_default()
}

fn at_in<Tz: chrono::TimeZone>(stamp: &str, zone: &Tz) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let stamp = stamp.trim();
    if stamp.is_empty() {
        return None;
    }
    Some(match chrono::DateTime::parse_from_rfc3339(stamp) {
        Ok(at) => at
            .with_timezone(zone)
            .format("%Y-%m-%d %H:%M:%S %:z")
            .to_string(),
        Err(_) => stamp.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{at_in, beside, elapsed, next_free, plural};

    #[test]
    fn elapsed_as_words() {
        let table = [
            (0, "0 s"),
            (59, "59 s"),
            (65, "1 min 05 s"),
            (3599, "59 min 59 s"),
            (3600 + 180 + 9, "1 h 03 min"),
        ];
        for (secs, want) in table {
            assert_eq!(elapsed(secs), want);
        }
    }
    use std::path::Path;

    #[test]
    fn a_project_file_beside_its_folder_and_the_next_free_one() {
        let root = std::env::temp_dir().join(format!("sclbench-text-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let store = beside(&root.join("Plant1"));
        assert_eq!(store, root.join("Plant1.sclb"));
        assert_eq!(
            beside(Path::new("/s7/Plant_A/")),
            Path::new("/s7/Plant_A.sclb")
        );
        assert_eq!(next_free(&store), root.join("Plant1-2.sclb"));
        std::fs::write(root.join("Plant1-2.sclb"), "").unwrap();
        assert_eq!(next_free(&store), root.join("Plant1-3.sclb"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_count_agrees_with_its_noun() {
        assert_eq!(plural(0, "block"), "0 blocks");
        assert_eq!(plural(1, "block"), "1 block");
        assert_eq!(plural(2, "IO list"), "2 IO lists");
    }

    #[test]
    fn a_stamp_is_shown_in_the_zone_asked_for() {
        use chrono::FixedOffset;
        let plus3 = FixedOffset::east_opt(3 * 3600).unwrap();
        assert_eq!(
            at_in("2026-12-02T10:00:00Z", &plus3).as_deref(),
            Some("2026-12-02 13:00:00 +03:00")
        );
        assert_eq!(at_in("  ", &plus3), None);
        assert_eq!(at_in("soon", &plus3).as_deref(), Some("soon"));
    }

    #[test]
    fn a_stamp_without_an_offset_is_shown_as_it_is() {
        let plus3 = chrono::FixedOffset::east_opt(3 * 3600).unwrap();
        assert_eq!(
            at_in("2026-12-02 10:00:00", &plus3).as_deref(),
            Some("2026-12-02 10:00:00")
        );
        assert_eq!(super::at_text(""), "");
    }
}
