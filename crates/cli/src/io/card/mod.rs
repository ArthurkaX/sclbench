//! `sclbench card`: list blocks of an S7-1500 / PLCSIM Advanced memory card
//! and write their compressed XML documents to a folder. The card is read only;
//! the source is a folder store or an MBR/FAT32 card image file.

pub(crate) mod cycles;
mod image;
pub mod project;

use crate::exit::Failure;
use crate::project::platform;
use image::{CardImage, ImageFile};
use sclbench_s7card::{
    Block, BlockKind, Dictionaries, OmsFile, adler32, join_blocks, parse_body_files,
    parse_metadata_files,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const DICT_FOLDER: &str = "card-dicts";

/// One import budget for all bytes read from the card plus all inflated XML
/// bytes. The largest real card seen is about 3.6 MB of source files and
/// 20 MB of inflated documents (about 24 MB together); ten times that is
/// about 240 MB, rounded up to 256 MiB.
pub(crate) const IMPORT_BUDGET_BYTES: u64 = 256 * 1024 * 1024;

/// Resolve the three accepted folder shapes: a card root, `SIMATIC.S7S`, or `OMSSTORE`.
pub fn find_omsstore(folder: &Path) -> Result<PathBuf, String> {
    let candidates = [
        folder.join("OMSSTORE"),
        folder.join("SIMATIC.S7S").join("OMSSTORE"),
        folder
            .join("SIMATIC_MC")
            .join("SIMATIC.S7S")
            .join("OMSSTORE"),
        folder.to_path_buf(),
    ];
    for candidate in candidates {
        if candidate.is_dir() {
            let looks_like_store = candidate.join("000009FA").is_dir()
                || candidate.join("00000A0E").is_dir()
                || candidate.join("00000A12").is_dir()
                || candidate.join("00000A13").is_dir()
                || candidate.join("00000A32").is_dir()
                || candidate.join("CONSISTENCY_2").is_file()
                || candidate.join("VersionInfo").is_file();
            if looks_like_store {
                return Ok(candidate);
            }
        }
    }
    Err(format!(
        "{}: no OMSSTORE folder found (looked for OMSSTORE, SIMATIC.S7S/OMSSTORE and SIMATIC_MC/SIMATIC.S7S/OMSSTORE)",
        folder.display()
    ))
}

enum FileLocation {
    Stored(u64),
    Disk(PathBuf),
    Image(ImageFile),
}

struct FileEntry {
    display: String,
    location: FileLocation,
}

pub(crate) struct CardSource {
    kind: SourceKind,
    budget_used: u64,
}

enum SourceKind {
    Stored {
        store: sclbench_db::card::CardStore,
        prefix: String,
        files: Vec<(String, u64)>,
    },
    Folder {
        store: PathBuf,
    },
    Image {
        path: PathBuf,
        store_prefix: String,
        image: CardImage,
    },
}

impl CardSource {
    pub(crate) fn open(path: &Path) -> Result<Self, Failure> {
        if path.is_file() {
            let image = CardImage::open(path)
                .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
            let store_prefix = find_image_store(&image.files()).ok_or_else(|| {
                Failure::input(format!(
                    "{}: no OMSSTORE folder found in the card image",
                    path.display()
                ))
            })?;
            Ok(Self {
                kind: SourceKind::Image {
                    path: path.to_path_buf(),
                    store_prefix,
                    image,
                },
                budget_used: 0,
            })
        } else if path.is_dir() {
            let store = find_omsstore(path).map_err(Failure::input)?;
            Ok(Self {
                kind: SourceKind::Folder { store },
                budget_used: 0,
            })
        } else {
            Err(Failure::input(format!(
                "{}: neither a card folder nor a card image file",
                path.display()
            )))
        }
    }

    fn label(&self) -> String {
        match &self.kind {
            SourceKind::Stored { prefix, .. } => format!("card project/{prefix}"),
            SourceKind::Folder { store } => store.display().to_string(),
            SourceKind::Image {
                path, store_prefix, ..
            } => format!("{}:{store_prefix}", path.display()),
        }
    }

    fn class_dirs(&self) -> Result<Vec<String>, Failure> {
        match &self.kind {
            SourceKind::Stored { prefix, files, .. } => Ok(files
                .iter()
                .filter_map(|(name, _)| {
                    name.strip_prefix(prefix)?
                        .split_once('/')
                        .map(|(class, _)| class.to_owned())
                })
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()),
            SourceKind::Folder { store } => {
                let entries = fs::read_dir(store)
                    .map_err(|error| Failure::input(format!("{}: {error}", store.display())))?;
                let mut dirs = Vec::new();
                for entry in entries {
                    let entry = entry
                        .map_err(|error| Failure::input(format!("{}: {error}", store.display())))?;
                    if entry.path().is_dir()
                        && let Some(name) = entry.file_name().to_str()
                    {
                        dirs.push(name.to_owned());
                    }
                }
                dirs.sort();
                Ok(dirs)
            }
            SourceKind::Image {
                store_prefix,
                image,
                ..
            } => {
                let prefix = format!("{store_prefix}/");
                let mut dirs = BTreeSet::new();
                for file in image.files() {
                    let Some(relative) = file.path.strip_prefix(&prefix) else {
                        continue;
                    };
                    let parts: Vec<&str> = relative.split('/').collect();
                    if parts.len() >= 3 {
                        dirs.insert(parts[0].to_owned());
                    }
                }
                Ok(dirs.into_iter().collect())
            }
        }
    }

    fn class_files(&self, class: &str, sub: &str) -> Result<Vec<FileEntry>, Failure> {
        match &self.kind {
            SourceKind::Stored { prefix, files, .. } => {
                let start = format!("{prefix}{class}/{sub}/");
                Ok(files
                    .iter()
                    .filter(|(name, _)| {
                        name.strip_prefix(&start)
                            .is_some_and(|part| !part.contains('/'))
                    })
                    .map(|(name, len)| FileEntry {
                        display: name.clone(),
                        location: FileLocation::Stored(*len),
                    })
                    .collect())
            }
            SourceKind::Folder { store } => {
                let dir = store.join(class).join(sub);
                if !dir.is_dir() {
                    return Ok(Vec::new());
                }
                let entries = fs::read_dir(&dir)
                    .map_err(|error| Failure::input(format!("{}: {error}", dir.display())))?;
                let mut paths = Vec::new();
                for entry in entries {
                    let entry = entry
                        .map_err(|error| Failure::input(format!("{}: {error}", dir.display())))?;
                    let path = entry.path();
                    if path.is_file() {
                        paths.push(path);
                    }
                }
                paths.sort();
                Ok(paths
                    .into_iter()
                    .map(|path| {
                        let name = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or_default();
                        FileEntry {
                            display: format!("{class}/{sub}/{name}"),
                            location: FileLocation::Disk(path),
                        }
                    })
                    .collect())
            }
            SourceKind::Image {
                store_prefix,
                image,
                ..
            } => {
                let prefix = format!("{store_prefix}/");
                let mut entries = Vec::new();
                for file in image.files() {
                    let Some(relative) = file.path.strip_prefix(&prefix) else {
                        continue;
                    };
                    let parts: Vec<&str> = relative.split('/').collect();
                    if parts.len() == 3
                        && parts[0].eq_ignore_ascii_case(class)
                        && parts[1].eq_ignore_ascii_case(sub)
                    {
                        entries.push((
                            format!("{class}/{sub}/{}", parts[2]),
                            FileLocation::Image(file.clone()),
                        ));
                    }
                }
                entries.sort_by(|left, right| left.0.cmp(&right.0));
                Ok(entries
                    .into_iter()
                    .map(|(display, location)| FileEntry { display, location })
                    .collect())
            }
        }
    }

    pub(crate) fn remaining_budget(&self) -> u64 {
        IMPORT_BUDGET_BYTES.saturating_sub(self.budget_used)
    }

    fn read_file(&mut self, entry: &FileEntry) -> Result<Vec<u8>, Failure> {
        let expected = match &entry.location {
            FileLocation::Stored(len) => *len,
            FileLocation::Disk(path) => fs::metadata(path)
                .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?
                .len(),
            FileLocation::Image(file) => u64::from(file.size),
        };
        if expected > self.remaining_budget() {
            return Err(Failure::input(format!(
                "{}: card import budget of {IMPORT_BUDGET_BYTES} bytes exceeded (file needs {expected}, {} left)",
                entry.display,
                self.remaining_budget()
            )));
        }
        let bytes = match (&mut self.kind, &entry.location) {
            (SourceKind::Stored { store, .. }, FileLocation::Stored(len)) => store
                .file(&entry.display, *len)
                .map_err(|e| Failure::input(e.to_string()))?,
            (SourceKind::Folder { .. }, FileLocation::Disk(path)) => fs::read(path)
                .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?,
            (
                SourceKind::Image {
                    path: image_path,
                    image,
                    ..
                },
                FileLocation::Image(file),
            ) => image.read_file(file).map_err(|error| {
                Failure::input(format!("{}:{}: {error}", image_path.display(), file.path))
            })?,
            _ => {
                return Err(Failure::input(format!(
                    "{}: card source changed while reading",
                    entry.display
                )));
            }
        };
        self.budget_used = self.budget_used.saturating_add(bytes.len() as u64);
        if self.budget_used > IMPORT_BUDGET_BYTES {
            return Err(Failure::input(format!(
                "{}: card import budget of {IMPORT_BUDGET_BYTES} bytes exceeded",
                entry.display
            )));
        }
        Ok(bytes)
    }

    pub(crate) fn read_class_files(
        &mut self,
        class: &str,
        sub: &str,
    ) -> Result<Vec<Vec<u8>>, Failure> {
        let entries = self.class_files(class, sub)?;
        let mut files = Vec::with_capacity(entries.len());
        for entry in entries {
            files.push(self.read_file(&entry)?);
        }
        Ok(files)
    }
}

/// Find the OMSSTORE prefix in an image's FAT file list, checking the same
/// three shapes as a folder (a path segment match is case-insensitive).
fn find_image_store(files: &[ImageFile]) -> Option<String> {
    let candidates = [
        "OMSSTORE",
        "SIMATIC.S7S/OMSSTORE",
        "SIMATIC_MC/SIMATIC.S7S/OMSSTORE",
    ];
    for candidate in candidates {
        let wanted: Vec<&str> = candidate.split('/').collect();
        for file in files {
            let parts: Vec<&str> = file.path.split('/').collect();
            if parts.len() <= wanted.len() {
                continue;
            }
            if wanted
                .iter()
                .zip(parts.iter())
                .all(|(want, got)| want.eq_ignore_ascii_case(got))
            {
                let rest = &parts[wanted.len()..];
                let looks_like_store = rest.first().is_some_and(|first| {
                    BlockKind::ALL
                        .iter()
                        .any(|kind| kind.class_folder().eq_ignore_ascii_case(first))
                        || (rest.len() == 1
                            && (first.eq_ignore_ascii_case("VersionInfo")
                                || first.eq_ignore_ascii_case("CONSISTENCY_2")))
                });
                if looks_like_store {
                    return Some(parts[..wanted.len()].join("/"));
                }
            }
        }
    }
    for file in files {
        let parts: Vec<&str> = file.path.split('/').collect();
        for index in 0..parts.len() {
            if parts[index].eq_ignore_ascii_case("OMSSTORE") && parts.len() > index + 1 {
                return Some(parts[..=index].join("/"));
            }
        }
    }
    None
}

pub(crate) struct LoadedCard {
    pub(crate) blocks: Vec<Block>,
}

pub(crate) fn load_card(source: &mut CardSource) -> Result<LoadedCard, Failure> {
    let mut blocks = Vec::new();
    for kind in BlockKind::ALL {
        let class = kind.class_folder();
        let metadata_files = source.read_class_files(class, "0")?;
        let body_files = source.read_class_files(class, "1")?;
        if metadata_files.is_empty() && body_files.is_empty() {
            continue;
        }
        let label = format!("{}: {class}", source.label());
        let meta = parse_metadata_files(kind, &metadata_files)
            .map_err(|error| Failure::input(format!("{label}: {error}")))?;
        let parsed = parse_body_files(&body_files)
            .map_err(|error| Failure::input(format!("{label}: {error}")))?;
        let joined = join_blocks(&meta, &parsed)
            .map_err(|error| Failure::input(format!("{label}: {error}")))?;
        blocks.extend(joined);
    }
    blocks.sort_by(|a, b| {
        (a.meta.kind, a.meta.number, &a.meta.name).cmp(&(b.meta.kind, b.meta.number, &b.meta.name))
    });
    Ok(LoadedCard { blocks })
}

pub(crate) struct LoadedDictionaries {
    pub(crate) dir: PathBuf,
    pub(crate) dictionaries: Dictionaries,
}

pub(crate) fn load_dictionaries(explicit: Option<&Path>) -> Result<LoadedDictionaries, Failure> {
    let explicit_path = explicit.map(Path::to_path_buf);
    let dir = explicit_path.clone().unwrap_or_else(default_dict_dir);
    let mut dictionaries = Dictionaries::new();
    if dir.is_dir() {
        let entries = fs::read_dir(&dir)
            .map_err(|error| Failure::input(format!("{}: {error}", dir.display())))?;
        let mut paths = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|error| Failure::input(format!("{}: {error}", dir.display())))?;
            paths.push(entry.path());
        }
        paths.sort();
        for path in paths {
            if !path.is_file() {
                continue;
            }
            if let Some((id, bytes)) = read_dictionary_file(&path) {
                dictionaries
                    .insert(id, bytes)
                    .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
            }
        }
    }
    Ok(LoadedDictionaries { dir, dictionaries })
}

fn default_dict_dir() -> PathBuf {
    match platform::cache_dir() {
        Some(cache) => cache.join(DICT_FOLDER),
        None => PathBuf::from(DICT_FOLDER),
    }
}

/// Read a dictionary file and choose the byte form whose Adler-32 matches the
/// hex prefix of the file name (the files can have one trailing newline too many).
fn read_dictionary_file(path: &Path) -> Option<(u32, Vec<u8>)> {
    let name = path.file_name()?.to_str()?;
    let prefix = name.split('_').next()?;
    if prefix.len() != 8 {
        return None;
    }
    let id = u32::from_str_radix(prefix, 16).ok()?;
    let bytes = fs::read(path).ok()?;
    let forms: [&[u8]; 4] = [
        &bytes,
        bytes.strip_suffix(b"\n").unwrap_or(&bytes),
        bytes.strip_suffix(b"\r\n").unwrap_or(&bytes),
        if bytes.is_empty() {
            &bytes
        } else {
            &bytes[..bytes.len() - 1]
        },
    ];
    forms
        .into_iter()
        .find(|form| adler32(form) == id)
        .map(|form| (id, form.to_vec()))
}

/// Count (and, with dictionaries, decompress) wrapped documents in the store
/// classes that are not one of the five block classes. A file or document that
/// cannot be read is named in the returned failures; parsing continues.
fn scan_other_documents(
    source: &mut CardSource,
    dictionaries: &Dictionaries,
) -> Result<(usize, Vec<String>), Failure> {
    let block_classes: BTreeSet<&str> = BlockKind::ALL
        .iter()
        .map(|kind| kind.class_folder())
        .collect();
    let mut class_dirs = source.class_dirs()?;
    class_dirs.retain(|name| !block_classes.contains(name.as_str()));
    class_dirs.sort();
    class_dirs.dedup();
    let mut count = 0usize;
    let mut failures = Vec::new();
    for class_name in class_dirs {
        for sub in ["0", "1"] {
            let entries = source.class_files(&class_name, sub)?;
            for entry in entries {
                let bytes = source.read_file(&entry)?;
                if !has_compressed_wrapper(&bytes) {
                    continue;
                }
                let file = match OmsFile::parse(&bytes) {
                    Ok(file) => file,
                    Err(error) => {
                        failures.push(format!("card: {}: {error}", entry.display));
                        continue;
                    }
                };
                for object in &file.objects {
                    for document in object.documents() {
                        count += 1;
                        if !dictionaries.is_empty()
                            && let Err(error) =
                                sclbench_s7card::decompress(document.payload, dictionaries)
                        {
                            failures.push(format!(
                                "card: {} object {:02X}{:02X}{:02X}{:02X}: {}: {error}",
                                entry.display,
                                object.id[0],
                                object.id[1],
                                object.id[2],
                                object.id[3],
                                document.label(),
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok((count, failures))
}

fn has_compressed_wrapper(bytes: &[u8]) -> bool {
    bytes
        .windows(6)
        .any(|window| window == [0x98, 0x00, 0x00, 0x02, 0x78, 0x7d])
}

/// `sclbench card list`
pub fn list(folder: &Path, explicit_dicts: Option<&Path>, json: bool) -> Result<(), Failure> {
    let mut source = CardSource::open(folder)?;
    let card = load_card(&mut source)?;
    let loaded = load_dictionaries(explicit_dicts)?;
    let (other_documents, mut failures) = scan_other_documents(&mut source, &loaded.dictionaries)?;
    let mut block_documents = 0usize;
    if !loaded.dictionaries.is_empty() {
        for block in &card.blocks {
            for document in block.documents() {
                block_documents += 1;
                if let Err(error) = block.decompress(&document, &loaded.dictionaries) {
                    failures.push(format!("card: {error}"));
                }
            }
        }
    } else {
        for block in &card.blocks {
            block_documents += block.documents().len();
        }
    }
    let failed = failures.len();
    let documents = block_documents + other_documents;

    let mut by_kind: BTreeMap<&'static str, usize> = BTreeMap::new();
    for kind in BlockKind::ALL {
        by_kind.insert(kind.as_str(), 0);
    }
    for block in &card.blocks {
        *by_kind.entry(block.meta.kind.as_str()).or_default() += 1;
    }

    if json {
        let blocks: Vec<_> = card
            .blocks
            .iter()
            .map(|block| {
                serde_json::json!({
                    "kind": block.meta.kind.as_str(),
                    "number": block.meta.number,
                    "name": block.meta.name,
                    "language": block.meta.language.as_str(),
                    "networks": block.network_count(),
                    "documents": block.documents().len(),
                })
            })
            .collect();
        let value = serde_json::json!({
            "blocks": blocks,
            "totals": {
                "blocks": card.blocks.len(),
                "by_kind": by_kind,
                "documents": documents,
                "block_documents": block_documents,
                "other_documents": other_documents,
                "failed": failed,
            },
            "failures": failures,
            "dictionaries": {
                "dir": loaded.dir.display().to_string(),
                "loaded": loaded.dictionaries.len(),
            },
        });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value)
                .map_err(|error| Failure::input(error.to_string()))?
        )?;
        if !failures.is_empty() {
            return Err(Failure::input(failures.join("\n")));
        }
        return Ok(());
    }

    for block in &card.blocks {
        outln!(
            "{} {} {} {} {} networks",
            block.meta.kind,
            block.meta.number,
            block.meta.name,
            block.meta.language,
            block.network_count()
        )?;
    }
    outln!(
        "{} blocks: OB {}, FB {}, FC {}, DB {}, UDT {}",
        card.blocks.len(),
        by_kind.get("OB").copied().unwrap_or(0),
        by_kind.get("FB").copied().unwrap_or(0),
        by_kind.get("FC").copied().unwrap_or(0),
        by_kind.get("DB").copied().unwrap_or(0),
        by_kind.get("UDT").copied().unwrap_or(0),
    )?;
    if loaded.dictionaries.is_empty() {
        outln!(
            "{} documents, not read: no dictionaries in {} (put the XML dictionary files there; default is the card-dicts folder in the cache folder, beside sysif.txt)",
            documents,
            loaded.dir.display()
        )?;
        if failed > 0 {
            outln!("{} failed", failed)?;
        }
    } else {
        outln!("{} documents, {} failed", documents, failed)?;
        if other_documents > 0 {
            outln!(
                "  ({} in block objects, {} in other store objects)",
                block_documents,
                other_documents
            )?;
        }
    }
    if !failures.is_empty() {
        return Err(Failure::input(failures.join("\n")));
    }
    Ok(())
}

/// `sclbench card xml`
pub fn xml(folder: &Path, out: &Path, explicit_dicts: Option<&Path>) -> Result<(), Failure> {
    let mut source = CardSource::open(folder)?;
    let card = load_card(&mut source)?;
    let loaded = load_dictionaries(explicit_dicts)?;
    if loaded.dictionaries.is_empty() {
        return Err(Failure::input(format!(
            "no dictionaries in {}: put the XML dictionary files there (default is the card-dicts folder in the cache folder, beside sysif.txt)",
            loaded.dir.display()
        )));
    }
    prepare_output(out)?;

    let mut document_count = 0usize;
    let mut failures = Vec::new();
    let mut used_dirs = BTreeSet::new();
    for block in &card.blocks {
        let kind_dir = out.join(block.meta.kind.as_str());
        let base = format!("{}_{}", block.meta.number, safe_name(&block.meta.name));
        let mut block_dir_name = base.clone();
        let mut suffix = 2usize;
        while !used_dirs.insert((block.meta.kind, block_dir_name.clone())) {
            block_dir_name = format!("{base}_{suffix}");
            suffix += 1;
        }
        let block_dir = kind_dir.join(&block_dir_name);
        fs::create_dir_all(&block_dir)
            .map_err(|error| Failure::input(format!("{}: {error}", block_dir.display())))?;
        let mut names = BTreeSet::new();
        for document in block.documents() {
            let bytes = match block.decompress(&document, &loaded.dictionaries) {
                Ok(bytes) => bytes,
                Err(error) => {
                    failures.push(format!("card: {error}"));
                    continue;
                }
            };
            let mut file_name = document_file_name(&document);
            let mut n = 2usize;
            while !names.insert(file_name.clone()) {
                file_name = format!("{}_{}.xml", file_name.trim_end_matches(".xml"), n);
                n += 1;
            }
            let path = block_dir.join(&file_name);
            fs::write(&path, bytes)
                .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
            document_count += 1;
        }
    }
    outln!(
        "wrote {} documents of {} blocks to {}",
        document_count,
        card.blocks.len(),
        out.display()
    )?;
    if !failures.is_empty() {
        return Err(Failure::input(failures.join("\n")));
    }
    Ok(())
}

pub(crate) fn prepare_output(out: &Path) -> Result<(), Failure> {
    if out.exists() {
        if !out.is_dir() {
            return Err(Failure::input(format!(
                "{}: output path exists and is not a folder",
                out.display()
            )));
        }
        let mut entries = fs::read_dir(out)
            .map_err(|error| Failure::input(format!("{}: {error}", out.display())))?;
        if entries.next().is_some() {
            return Err(Failure::input(format!(
                "{}: output folder must be new or empty",
                out.display()
            )));
        }
    } else {
        fs::create_dir_all(out)
            .map_err(|error| Failure::input(format!("{}: {error}", out.display())))?;
    }
    Ok(())
}

fn document_file_name(document: &sclbench_s7card::Document<'_>) -> String {
    match document.key {
        Some(key) => format!("{:04x}_{}.xml", document.attribute_id, key),
        None => format!("{:04x}.xml", document.attribute_id),
    }
}

/// Make a block name safe as one Windows folder component.
pub fn safe_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim_end_matches([' ', '.']);
    let mut result: String = if trimmed.is_empty() {
        "block".into()
    } else {
        trimmed.chars().take(80).collect()
    };
    let base = result.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit()
            && base.as_bytes()[3] != b'0');
    if reserved {
        result.insert(0, '_');
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_for_windows_and_cannot_escape() {
        assert_eq!(safe_name("A/B:C*D?E"), "A_B_C_D_E");
        assert_eq!(safe_name(".."), "block");
        assert_eq!(safe_name("CON"), "_CON");
        assert_eq!(safe_name("lpt1.txt"), "_lpt1.txt");
        assert_eq!(safe_name("name. "), "name");
        assert!(!safe_name("../../escape").contains('/'));
        assert!(!safe_name("../../escape").contains('\\'));
    }

    #[test]
    fn dictionary_file_prefix_selects_the_matching_form() {
        let dir = std::env::temp_dir().join(format!("sclbench-s7card-dict-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bytes = b"<Dictionary>Synthetic</Dictionary>";
        let id = adler32(bytes);
        let path = dir.join(format!("{id:08x}_invented.xml"));
        let mut with_newline = bytes.to_vec();
        with_newline.push(b'\n');
        fs::write(&path, with_newline).unwrap();
        let (got_id, got) = read_dictionary_file(&path).unwrap();
        assert_eq!(got_id, id);
        assert_eq!(got, bytes);
        let _ = fs::remove_dir_all(&dir);
    }
}
