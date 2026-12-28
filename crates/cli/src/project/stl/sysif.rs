//! The Standard Library interface table (`sysif.txt`): built into this build
//! when `crates/mc7/src/sysif.txt` exists, else the table kept in the user's
//! cache, else (on Windows) one made once from STEP 7's Standard Library.
//! `mc7` itself does no I/O: this module reads the text and installs it once
//! before the first decode.

use super::super::{folders, open_project};
use super::render_library_blocks;
use crate::project::platform;
use sclbench_s7p::BlockType;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The table file and the mark naming the library it came from, in the
/// user's cache folder.
pub const TABLE_FILE: &str = "sysif.txt";
pub const MARKER_FILE: &str = "sysif.meta";
/// The table format's mark and version.
const MARKER_VERSION: u32 = 1;
/// The header `tools/gen_sysif.py` wrote; the Rust port keeps it so the text
/// is byte for byte the same.
const HEADER: &str =
    "# Interfaces of the SFCs and SFBs of STEP 7's Standard Library, from tools/gen_sysif.py.\n";
const LOST: &str = "SFC/SFB stubs keep positional names";
const WHAT_TO_DO: &str = "run `sclbench sysif build STDLIB` with STEP 7's Standard Library folder";

/// Where the table in use came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Embedded in this build (`crates/mc7/src/sysif.txt`).
    BuiltIn,
    /// Kept in the user's cache folder.
    Cache {
        path: PathBuf,
        library: String,
        blocks: usize,
    },
    /// Made from a library this run but not kept (no writable cache folder).
    Made { library: String, blocks: usize },
    /// No table.
    None,
}

/// The table selected for this process and the short line to show when one
/// is missing or unusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub source: Source,
    pub warning: Option<String>,
    /// No table and no kept table problem: only no library found on this PC.
    /// Ordinary commands stay quiet about it on platforms without discovery
    /// (the table was empty before this change); `sysif status` still says so.
    missing_library_only: bool,
}

impl Prepared {
    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// The short line ordinary commands print at startup; on Windows a
    /// missing library is worth the line, elsewhere only a kept-table problem.
    pub fn startup_warning(&self) -> Option<&str> {
        if self.missing_library_only && !cfg!(windows) {
            None
        } else {
            self.warning.as_deref()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Marker {
    version: u32,
    library: String,
    fingerprint: String,
    table_sha256: String,
    blocks: usize,
}

/// One block found in more than one library folder with different texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub kind: BlockType,
    pub number: u32,
    pub kept: String,
    pub other: String,
}

/// A table made from a library folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub table: String,
    pub blocks: usize,
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Cached {
    table: String,
    marker: Marker,
    path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CacheState {
    Missing,
    Broken(String),
    Stale(String),
    Valid(Cached),
}

fn sha256_hex(text: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(text.as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn missing_warning(detail: &str) -> String {
    one_line(&format!(
        "no Standard Library interface table ({detail}): {LOST}; {WHAT_TO_DO}"
    ))
}

/// Normalizes a block's rendered text as `tools/gen_sysif.py` did: no
/// trailing blanks, no empty lines, one final newline.
fn normalize(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    format!("{}\n", lines.join("\n"))
}

fn render_table(table: &BTreeMap<(bool, u32), String>) -> String {
    let mut out = String::from(HEADER);
    for ((is_sfb, number), text) in table {
        let kind = if *is_sfb { "SFB" } else { "SFC" };
        out.push_str(&format!("== {kind}{number}\n{text}"));
    }
    out
}

/// The table text from a STEP 7 Standard Library folder (or `.s7l` file),
/// byte for byte as `tools/gen_sysif.py` wrote it: SFCs by number, then SFBs;
/// the first folder's text is kept when two differ.
pub(crate) fn generate(library: &Path) -> Result<Built, String> {
    let project = open_project(library)?;
    let mut table: BTreeMap<(bool, u32), String> = BTreeMap::new();
    let mut conflicts = Vec::new();
    for folder in folders::ordered(&project) {
        let mut rendered = match render_library_blocks(library, &project, &folder.id) {
            Ok(rendered) => rendered,
            Err(_) => continue,
        };
        // As `project stl --out` writes them, read back by file name.
        rendered.sort_by_key(|(kind, number, _)| format!("{kind}{number}.awl"));
        for (kind, number, text) in rendered {
            let text = normalize(&text);
            if text.trim().is_empty() {
                continue;
            }
            let key = (kind == BlockType::Sfb, number);
            match table.get(&key) {
                None => {
                    table.insert(key, text);
                }
                Some(kept) if kept == &text => {}
                Some(kept) => conflicts.push(Conflict {
                    kind,
                    number,
                    kept: kept.clone(),
                    other: text,
                }),
            }
        }
    }
    if table.is_empty() {
        return Err(format!("no SFC or SFB in {}", library.display()));
    }
    let blocks = table.len();
    Ok(Built {
        table: render_table(&table),
        blocks,
        conflicts,
    })
}

fn valid_table(text: &str) -> bool {
    let mut found = false;
    for (i, chunk) in text.split("\n== ").enumerate() {
        let chunk = match i {
            0 => match chunk.strip_prefix("== ") {
                Some(rest) => rest,
                None => continue,
            },
            _ => chunk,
        };
        let Some((head, body)) = chunk.split_once('\n') else {
            continue;
        };
        let digits = head
            .strip_prefix("SFC")
            .or_else(|| head.strip_prefix("SFB"))
            .unwrap_or("");
        if !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && !body.trim().is_empty()
        {
            found = true;
        }
    }
    found
}

fn library_root(path: &Path) -> &Path {
    if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    }
}

fn hash_tree(root: &Path, dir: &Path, out: &mut Sha256) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut entries: Vec<_> = entries
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let meta = fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut h = Sha256::new();
        h.update(rel.to_string_lossy().as_bytes());
        h.update([0]);
        h.update(meta.len().to_le_bytes());
        if let Ok(modified) = meta.modified()
            && let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH)
        {
            h.update(duration.as_secs().to_le_bytes());
            h.update(duration.subsec_nanos().to_le_bytes());
        }
        let digest = h.finalize();
        out.update(digest);
        if meta.is_dir() {
            hash_tree(root, &path, out)?;
        }
    }
    Ok(())
}

/// A cheap stamp of the library folder's files: names, sizes and times, so a
/// later change makes the kept table stale.
fn library_fingerprint(path: &Path) -> Result<String, String> {
    let root = library_root(path);
    let mut hash = Sha256::new();
    hash_tree(root, root, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn cache_paths(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join(TABLE_FILE), dir.join(MARKER_FILE))
}

fn read_cache(dir: &Path) -> CacheState {
    let (table_path, marker_path) = cache_paths(dir);
    let table = match fs::read_to_string(&table_path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CacheState::Missing,
        Err(e) => return CacheState::Broken(format!("{}: {e}", table_path.display())),
    };
    if !valid_table(&table) {
        return CacheState::Broken(format!("{} is not a table", table_path.display()));
    }
    let marker_text = match fs::read_to_string(&marker_path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return CacheState::Broken(format!("{} is missing", marker_path.display()));
        }
        Err(e) => return CacheState::Broken(format!("{}: {e}", marker_path.display())),
    };
    let marker: Marker = match serde_json::from_str(&marker_text) {
        Ok(marker) => marker,
        Err(e) => {
            return CacheState::Broken(format!("{} is unreadable: {e}", marker_path.display()));
        }
    };
    if marker.version != MARKER_VERSION || marker.library.trim().is_empty() {
        return CacheState::Stale("its mark is from another version".into());
    }
    if marker.table_sha256 != sha256_hex(&table) {
        return CacheState::Stale("the kept table does not match its mark".into());
    }
    let library = Path::new(&marker.library);
    if library.exists() {
        match library_fingerprint(library) {
            Ok(now) if now != marker.fingerprint => {
                return CacheState::Stale(format!(
                    "the library changed since the table was made ({})",
                    library.display()
                ));
            }
            Ok(_) => {}
            Err(e) => {
                return CacheState::Stale(format!("the library cannot be read: {e}"));
            }
        }
    }
    CacheState::Valid(Cached {
        table,
        marker,
        path: table_path,
    })
}

fn write_cache(dir: &Path, built: &Built, library: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (table_path, marker_path) = cache_paths(dir);
    let fingerprint = library_fingerprint(library)?;
    let library_text = platform::canonicalize(library)
        .unwrap_or_else(|_| library.to_path_buf())
        .display()
        .to_string();
    let marker = Marker {
        version: MARKER_VERSION,
        library: library_text,
        fingerprint,
        table_sha256: sha256_hex(&built.table),
        blocks: built.blocks,
    };
    fs::write(&table_path, &built.table).map_err(|e| format!("{}: {e}", table_path.display()))?;
    let marker_text = serde_json::to_string_pretty(&marker)
        .map_err(|e| format!("cannot write the sysif mark: {e}"))?;
    fs::write(&marker_path, format!("{marker_text}\n"))
        .map_err(|e| format!("{}: {e}", marker_path.display()))?;
    Ok(table_path)
}

struct Resolved {
    prepared: Prepared,
    install: Option<String>,
}

fn resolve_with(
    built_in: bool,
    cache_dir: Option<&Path>,
    discover: impl FnOnce() -> Option<PathBuf>,
    build: impl FnOnce(&Path) -> Result<Built, String>,
) -> Resolved {
    if built_in {
        return Resolved {
            prepared: Prepared {
                source: Source::BuiltIn,
                warning: None,
                missing_library_only: false,
            },
            install: None,
        };
    }
    let mut cache_issue = None;
    if let Some(dir) = cache_dir {
        match read_cache(dir) {
            CacheState::Valid(cached) => {
                let source = Source::Cache {
                    path: cached.path,
                    library: cached.marker.library,
                    blocks: cached.marker.blocks,
                };
                return Resolved {
                    prepared: Prepared {
                        source,
                        warning: None,
                        missing_library_only: false,
                    },
                    install: Some(cached.table),
                };
            }
            CacheState::Missing => {}
            CacheState::Broken(why) => cache_issue = Some(format!("kept table is broken: {why}")),
            CacheState::Stale(why) => cache_issue = Some(format!("kept table is stale: {why}")),
        }
    }
    let mut library_error = None;
    if let Some(library) = discover() {
        match build(&library) {
            Ok(built) => {
                let library_text = platform::canonicalize(&library)
                    .unwrap_or_else(|_| library.clone())
                    .display()
                    .to_string();
                if let Some(dir) = cache_dir
                    && let Ok(path) = write_cache(dir, &built, &library)
                {
                    return Resolved {
                        prepared: Prepared {
                            source: Source::Cache {
                                path,
                                library: library_text,
                                blocks: built.blocks,
                            },
                            warning: None,
                            missing_library_only: false,
                        },
                        install: Some(built.table),
                    };
                }
                let warning = one_line(&format!(
                    "Standard Library interface table made from {library_text} but not kept in the cache folder; table in use for this run"
                ));
                return Resolved {
                    prepared: Prepared {
                        source: Source::Made {
                            library: library_text,
                            blocks: built.blocks,
                        },
                        warning: Some(warning),
                        missing_library_only: false,
                    },
                    install: Some(built.table),
                };
            }
            Err(why) => library_error = Some(format!("Standard Library unreadable: {why}")),
        }
    }
    let missing_library_only = cache_issue.is_none() && library_error.is_none();
    let detail = cache_issue
        .or(library_error)
        .unwrap_or_else(|| "no Standard Library folder found on this PC".into());
    Resolved {
        prepared: Prepared {
            source: Source::None,
            warning: Some(missing_warning(&detail)),
            missing_library_only,
        },
        install: None,
    }
}

static PREPARED: OnceLock<Prepared> = OnceLock::new();

/// Selects and installs the table for this process, once. The built-in table
/// wins; else a valid kept table is used; else on Windows one is made from
/// STEP 7's Standard Library and kept in the cache. Without one the process
/// carries on and the result has a short line saying what is lost.
pub fn prepare() -> &'static Prepared {
    PREPARED.get_or_init(|| {
        let cache_dir = platform::cache_dir();
        let resolved = resolve_with(
            sclbench_mc7::built_in_system_library(),
            cache_dir.as_deref(),
            discover_library,
            generate,
        );
        if let Some(text) = resolved.install {
            sclbench_mc7::install_system_library(&text);
        }
        resolved.prepared
    })
}

/// `sclbench sysif build`: builds and writes the table, reports conflicts
/// and the block count, and exits 1 when two folders differed.
pub fn build_command(library: &Path, out: Option<&Path>) -> Result<(), crate::exit::Failure> {
    let (built, _path) = build(library, out).map_err(crate::exit::Failure::input)?;
    for conflict in &built.conflicts {
        eprint!(
            "conflict {}{}: the first folder's text kept\n--- kept\n{}--- other\n{}\n",
            conflict.kind, conflict.number, conflict.kept, conflict.other
        );
    }
    outln!(
        "{} blocks, {} conflicts",
        built.blocks,
        built.conflicts.len()
    )?;
    if built.conflicts.is_empty() {
        Ok(())
    } else {
        Err(crate::exit::Failure::input_reported())
    }
}

/// Writes the table: to `out` when given, else into the user's cache folder
/// with its mark. Returns what was built and where it went.
pub fn build(library: &Path, out: Option<&Path>) -> Result<(Built, PathBuf), String> {
    let built = generate(library)?;
    let path = match out {
        Some(out) => {
            fs::write(out, &built.table).map_err(|e| format!("{}: {e}", out.display()))?;
            out.to_path_buf()
        }
        None => {
            let dir = platform::cache_dir()
                .ok_or("no home folder for the cache: give --out FILE or set the cache folder")?;
            write_cache(&dir, &built, library)?
        }
    };
    Ok((built, path))
}

/// The Standard Library folder(s) under a STEP 7 installation:
/// `S7LIBS\*\*.s7l`; one named stdlib/standard wins, else a sole `.s7l`.
#[cfg_attr(not(windows), allow(dead_code))]
fn find_library_in(step7: &Path) -> Option<PathBuf> {
    let libs = step7.join("S7LIBS");
    let mut all = Vec::new();
    for library in fs::read_dir(&libs).ok()?.flatten() {
        let dir = library.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if (path.is_file() || path.is_dir())
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("s7l"))
            {
                all.push(path);
            }
        }
    }
    all.sort();
    let standard = |path: &Path| {
        let lower = path.to_string_lossy().to_ascii_lowercase();
        lower.contains("stdlib") || lower.contains("standard")
    };
    if let Some(path) = all.iter().find(|path| standard(path)) {
        return Some(path.clone());
    }
    if all.len() == 1 {
        return Some(all.remove(0));
    }
    None
}

#[cfg(windows)]
fn registry_step7_dir() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    const KEY: &str = r"SOFTWARE\WOW6432Node\Siemens\AUTSW\STEP7";
    const VALUE: &str = "Path";
    let key: Vec<u16> = KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = VALUE.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 4096];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: both strings are NUL-terminated, REG_SZ out, and the buffer size is in bytes.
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
    let text = String::from_utf16_lossy(&buf[..len]);
    (!text.trim().is_empty()).then(|| PathBuf::from(text))
}

fn discover_library() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut dirs = Vec::new();
        if let Some(dir) = registry_step7_dir() {
            dirs.push(dir);
        }
        if let Ok(config) = crate::project::vm::config::load(None) {
            let dir = PathBuf::from(config.step7_dir);
            if !dirs.iter().any(|d| d == &dir) {
                dirs.push(dir);
            }
        }
        dirs.push(PathBuf::from(r"C:\Program Files (x86)\Siemens\Step7"));
        for dir in dirs {
            if let Some(path) = find_library_in(&dir) {
                return Some(path);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// `sclbench sysif status`: says which table this process uses.
pub fn status() -> Result<(), crate::exit::Failure> {
    let prepared = prepare();
    match &prepared.source {
        Source::BuiltIn => {
            outln!("table: built-in")?;
        }
        Source::Cache {
            path,
            library,
            blocks,
        } => {
            outln!("table: kept at {}", path.display())?;
            outln!("library: {library}")?;
            outln!("blocks: {blocks}")?;
        }
        Source::Made { library, blocks } => {
            outln!("table: made from {library} (not kept)")?;
            outln!("blocks: {blocks}")?;
        }
        Source::None => {
            outln!("table: none")?;
        }
    }
    if let Some(warning) = &prepared.warning {
        eprintln!("{warning}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sclbench-sysif-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    const GOOD: &str = "# Interfaces of the SFCs and SFBs of STEP 7's Standard Library, from tools/gen_sysif.py.\n== SFC58\nVAR_INPUT\n   REQ : BOOL;\nEND_VAR\n";
    fn made(text: &str) -> Built {
        Built {
            table: text.to_string(),
            blocks: 1,
            conflicts: Vec::new(),
        }
    }

    #[test]
    fn built_in_table_wins_without_touching_cache_or_library() {
        let base = scratch("builtin");
        fs::write(base.join(TABLE_FILE), "garbage\n").unwrap();
        let resolved = resolve_with(
            true,
            Some(&base),
            || panic!("the library must not be looked for"),
            |_| panic!("the library must not be read"),
        );
        assert_eq!(resolved.prepared.source, Source::BuiltIn);
        assert!(resolved.prepared.warning.is_none());
        assert!(resolved.install.is_none());
        assert!(!base.join(MARKER_FILE).exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_valid_kept_table_is_used() {
        let base = scratch("kept");
        let library = base.join("lib");
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("Stdlib30.s7l"), b"").unwrap();
        let built = made(GOOD);
        let path = write_cache(&base, &built, &library).unwrap();
        let resolved = resolve_with(
            false,
            Some(&base),
            || panic!("a kept table needs no library search"),
            |_| panic!("a kept table needs no rebuild"),
        );
        assert_eq!(resolved.install.as_deref(), Some(GOOD));
        match resolved.prepared.source {
            Source::Cache {
                path: p, blocks, ..
            } => {
                assert_eq!(p, path);
                assert_eq!(blocks, 1);
            }
            other => panic!("{other:?}"),
        }
        assert!(resolved.prepared.warning.is_none());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn broken_or_stale_kept_files_are_not_used() {
        let base = scratch("broken");
        let library = base.join("lib");
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("Stdlib30.s7l"), b"").unwrap();
        // broken: the table is not a table
        fs::write(base.join(TABLE_FILE), "garbage\n").unwrap();
        let resolved = resolve_with(false, Some(&base), || None, |_| Err("not built".into()));
        assert!(resolved.install.is_none());
        assert!(matches!(resolved.prepared.source, Source::None));
        assert!(
            resolved
                .prepared
                .warning
                .as_deref()
                .unwrap()
                .contains("broken"),
            "{:?}",
            resolved.prepared.warning
        );
        // stale: the kept table no longer matches its mark
        let built = made(GOOD);
        write_cache(&base, &built, &library).unwrap();
        fs::write(base.join(TABLE_FILE), format!("{GOOD}   EXTRA : INT;\n")).unwrap();
        let resolved = resolve_with(false, Some(&base), || None, |_| Err("not built".into()));
        assert!(resolved.install.is_none());
        assert!(
            resolved
                .prepared
                .warning
                .as_deref()
                .unwrap()
                .contains("stale"),
            "{:?}",
            resolved.prepared.warning
        );
        // stale: the library folder changed after the table was made
        write_cache(&base, &built, &library).unwrap();
        fs::write(library.join("Stdlib30.s7l"), b"changed").unwrap();
        let resolved = resolve_with(false, Some(&base), || None, |_| Err("not built".into()));
        assert!(resolved.install.is_none());
        assert!(
            resolved
                .prepared
                .warning
                .as_deref()
                .unwrap()
                .contains("stale"),
            "{:?}",
            resolved.prepared.warning
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn no_library_works_on_with_one_short_line() {
        let base = scratch("none");
        let resolved = resolve_with(false, Some(&base), || None, |_| Err("not built".into()));
        assert!(resolved.install.is_none());
        assert_eq!(resolved.prepared.source, Source::None);
        let warning = resolved.prepared.warning.as_deref().unwrap();
        assert!(
            warning.contains("SFC/SFB stubs keep positional names"),
            "{warning}"
        );
        assert!(warning.contains("sclbench sysif build"), "{warning}");
        assert!(!warning.contains('\n'), "{warning}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_windows_library_is_made_once_and_kept() {
        let base = scratch("made");
        let library = base.join("lib");
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("Stdlib30.s7l"), b"").unwrap();
        let cache = base.join("cache");
        let resolved = resolve_with(
            false,
            Some(&cache),
            || Some(library.clone()),
            |_| Ok(made(GOOD)),
        );
        assert_eq!(resolved.install.as_deref(), Some(GOOD));
        assert!(matches!(resolved.prepared.source, Source::Cache { .. }));
        assert!(cache.join(TABLE_FILE).exists());
        assert!(cache.join(MARKER_FILE).exists());
        // the next run takes the kept table and calls neither callback
        let resolved = resolve_with(
            false,
            Some(&cache),
            || panic!("kept table found"),
            |_| panic!("kept table found"),
        );
        assert_eq!(resolved.install.as_deref(), Some(GOOD));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn two_library_files_and_a_standard_library_folder_choose_stdlib() {
        let base = scratch("folders");
        let libs = base.join("S7LIBS");
        fs::create_dir_all(libs.join("other")).unwrap();
        fs::create_dir_all(libs.join("Stdlib30")).unwrap();
        fs::write(libs.join("other").join("other.s7l"), b"").unwrap();
        fs::write(libs.join("Stdlib30").join("Stdlib30.s7l"), b"").unwrap();
        assert_eq!(
            find_library_in(&base),
            Some(libs.join("Stdlib30").join("Stdlib30.s7l"))
        );
        let _ = fs::remove_dir_all(&base);
    }
}
