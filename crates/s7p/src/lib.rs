use serde::Serialize;
use std::fmt;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

mod codes;
mod dbf;
mod device;
mod files;
mod hierarchy;
mod symlist;
mod timestamp;
pub use codes::{Language, SubblockKind};
pub use dbf::{Dbf, DbfError, Dbt, Field, FieldType, Record, Value};
pub use device::{CpuDevice, NoCpuDevice};
pub use files::{Files, read_tree};
pub use hierarchy::{Placement, S7Program, Source, program_links};
pub use symlist::{SymbolRow, field_bytes, program_symbol_list, symbol_lists, symbol_rows};
pub use timestamp::{FileTime, Timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockType {
    Ob,
    Db,
    Fc,
    Fb,
    Sfc,
    Sfb,
    Vat,
    Udt,
    Unknown(u32),
}

impl BlockType {
    pub fn from_code(code: u32) -> Self {
        match code {
            8 => Self::Ob,
            10 => Self::Db,
            12 => Self::Fc,
            14 => Self::Fb,
            13 => Self::Sfc,
            15 => Self::Sfb,
            27 => Self::Vat,
            0 => Self::Udt,
            _ => Self::Unknown(code),
        }
    }
    /// The code `BAUSTEIN.DBF` stores (`TYP`); [`BlockType::from_code`] of it
    /// gives the type back.
    pub fn code(self) -> u32 {
        match self {
            Self::Ob => 8,
            Self::Db => 10,
            Self::Fc => 12,
            Self::Fb => 14,
            Self::Sfc => 13,
            Self::Sfb => 15,
            Self::Vat => 27,
            Self::Udt => 0,
            Self::Unknown(code) => code,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ob => "OB",
            Self::Db => "DB",
            Self::Fc => "FC",
            Self::Fb => "FB",
            Self::Sfc => "SFC",
            Self::Sfb => "SFB",
            Self::Vat => "VAT",
            Self::Udt => "UDT",
            Self::Unknown(_) => "UNKNOWN",
        }
    }
}

impl fmt::Display for BlockType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for BlockType {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

#[derive(Debug)]
pub enum Error {
    /// Reading `path` failed.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// A table the folder must hold is not there (`name` as asked for).
    Missing { path: PathBuf, name: String },
    /// A table is malformed as a whole.
    Table { path: PathBuf, source: DbfError },
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Missing { path, name } => write!(f, "{}: missing {name}", path.display()),
            Self::Table { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Table { source, .. } => Some(source),
            Self::Missing { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// A field of one record that could not be read as its type says.
pub struct FieldProblem {
    pub table: &'static str,
    pub record: usize,
    pub field: &'static str,
    pub kind: FieldProblemKind,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum FieldProblemKind {
    /// Not blank and not a decimal number; the raw text.
    NotANumber(String),
    /// The memo pointer text is not blank and not a number; the raw text.
    BadMemoPointer(String),
    /// A numeric code with no known meaning.
    UnknownCode(u32),
    /// The memo pointer points outside the memo file or at a bad memo.
    MemoUnreadable(u32),
}
impl fmt::Display for FieldProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} record {} {}: ", self.table, self.record, self.field)?;
        match &self.kind {
            FieldProblemKind::NotANumber(raw) => write!(f, "not a number {raw:?}"),
            FieldProblemKind::BadMemoPointer(raw) => write!(f, "bad memo pointer {raw:?}"),
            FieldProblemKind::UnknownCode(code) => write!(f, "unknown code {code}"),
            FieldProblemKind::MemoUnreadable(id) => write!(f, "memo {id} unreadable"),
        }
    }
}

fn get<'a>(r: &'a Record, k: &str) -> Option<&'a Value> {
    r.fields
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(k))
        .map(|(_, v)| v)
}
fn raw(r: &Record, k: &str) -> Vec<u8> {
    match get(r, k) {
        Some(Value::Bytes(b)) => b.clone(),
        Some(Value::Number(b)) => b.clone(),
        _ => vec![],
    }
}
fn num(r: &Record, k: &'static str, table: &'static str, problems: &mut Vec<FieldProblem>) -> u32 {
    let text = String::from_utf8_lossy(&raw(r, k)).trim().to_string();
    match text.parse() {
        Ok(value) => value,
        Err(_) => match text.is_empty() {
            true => 0,
            false => {
                problems.push(FieldProblem {
                    table,
                    record: r.index,
                    field: k,
                    kind: FieldProblemKind::NotANumber(text),
                });
                0
            }
        },
    }
}
fn instance_access(r: &Record, problems: &mut Vec<FieldProblem>) -> Option<InstanceAccess> {
    let text = String::from_utf8_lossy(&raw(r, "AGRESERVED"))
        .trim()
        .to_string();
    match text.parse::<u32>() {
        Ok(0) => Some(InstanceAccess::Absolute),
        Ok(1) => Some(InstanceAccess::Ar2Relative),
        Ok(code) => {
            problems.push(FieldProblem {
                table: "SUBBLK.DBF",
                record: r.index,
                field: "AGRESERVED",
                kind: FieldProblemKind::UnknownCode(code),
            });
            None
        }
        Err(_) if text.is_empty() => None,
        Err(_) => {
            problems.push(FieldProblem {
                table: "SUBBLK.DBF",
                record: r.index,
                field: "AGRESERVED",
                kind: FieldProblemKind::NotANumber(text),
            });
            None
        }
    }
}
/// A block folder id as the project lists it: `1`, `0x1` and `00000001` are one folder.
pub fn normalize_folder_id(id: &str) -> String {
    let trimmed = id.trim();
    u32::from_str_radix(trimmed.trim_start_matches("0x"), 16)
        .map(|n| format!("{n:08x}"))
        .unwrap_or_else(|_| trimmed.to_ascii_lowercase())
}
fn memo(
    r: &Record,
    k: &'static str,
    table: &'static str,
    dbt: &Dbt,
    problems: &mut Vec<FieldProblem>,
) -> Vec<u8> {
    match get(r, k) {
        Some(Value::MemoPointer { value: Some(i), .. }) => match dbt.read(*i) {
            Some(bytes) => bytes,
            None => {
                problems.push(FieldProblem {
                    table,
                    record: r.index,
                    field: k,
                    kind: FieldProblemKind::MemoUnreadable(*i),
                });
                vec![]
            }
        },
        Some(Value::MemoPointer { value: None, raw }) => {
            match String::from_utf8_lossy(raw).trim().is_empty() {
                true => vec![],
                false => {
                    problems.push(FieldProblem {
                        table,
                        record: r.index,
                        field: k,
                        kind: FieldProblemKind::BadMemoPointer(
                            String::from_utf8_lossy(raw).trim().to_string(),
                        ),
                    });
                    vec![]
                }
            }
        }
        _ => vec![],
    }
}
fn table(files: &Files, dir: &Path, name: &str) -> Result<Dbf, Error> {
    let path = files.locate(dir, name)?.ok_or_else(|| Error::Missing {
        path: files.display(&dir.join(name)),
        name: name.to_owned(),
    })?;
    let bytes = files.read(&path)?;
    Dbf::parse(&bytes).map_err(|source| Error::Table {
        path: files.display(&path),
        source,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub problems: Vec<FieldProblem>,
    pub id: String,
    pub name: Vec<u8>,
    pub counts: BTreeMap<String, u32>,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Subblock {
    pub kind: SubblockKind,
    /// ATTRIBUTE: bit 0 is set on code blocks and DBs whether or not their
    /// source has `CODE_VERSION1`, so its meaning is not known; bit 1 is set
    /// on standard-library blocks (`STANDARD` in their source). Bit 6 is set
    /// on other blocks whose source has `KNOW_HOW_PROTECT`; standard-library
    /// sources carry that header too without bit 6.
    pub attributes: u32,
    pub instance_access: Option<InstanceAccess>,
    pub language: Language,
    pub code: Vec<u8>,
    pub interface: Vec<u8>,
    pub extra: Vec<u8>,
    pub lengths: [usize; 3],
    /// LOCDATALEN: the bytes of local data the block needs (`#TEMP` and the
    /// call frames), which a loader reserves; a code block cannot be
    /// swapped for one that needs another amount.
    pub local_data_length: u32,
    /// PASSWORD: the raw number the record holds; 3 marks a block protected
    /// in STEP 7, other values seen are 0 (not protected).
    pub password: u32,
    pub timestamp1: Vec<u8>,
    pub timestamp2: Vec<u8>,
    pub author: Vec<u8>,
    pub family: Vec<u8>,
    pub name: Vec<u8>,
    pub version: Vec<u8>,
}

impl Subblock {
    /// Decoded code timestamp (`TIMESTAMP1`), if valid and non-zero.
    pub fn code_timestamp(&self) -> Option<Timestamp> {
        Timestamp::decode(&self.timestamp1)
    }

    /// Decoded interface timestamp (`TIMESTAMP2`), if valid and non-zero.
    pub fn interface_timestamp(&self) -> Option<Timestamp> {
        Timestamp::decode(&self.timestamp2)
    }
}

/// How an FB's code addresses its own instance data, as recorded by STEP 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum InstanceAccess {
    Absolute,
    Ar2Relative,
}

#[derive(Debug, Clone, Serialize)]
pub struct Block {
    pub problems: Vec<FieldProblem>,
    pub id: String,
    /// `TYP`, kept as read: an unknown code stays in [`BlockType::Unknown`].
    pub kind: BlockType,
    pub number: u32,
    pub language: Language,
    pub family: Vec<u8>,
    pub name: Vec<u8>,
    pub author: Vec<u8>,
    pub version: Vec<u8>,
    pub subblocks: Vec<Subblock>,
}
pub struct Project {
    /// The folder the block tables are in (`ombstx/offline`), as messages
    /// show it.
    pub root: PathBuf,
    folders: Vec<Folder>,
    /// The project folder the tables were read from.
    files: Files,
    /// [`Project::root`] relative to [`Project::files`].
    base: PathBuf,
}

struct FolderBlockTables {
    blocks: Dbf,
    subblocks: Dbf,
    memos: Dbt,
}

fn read_block_tables(files: &Files, directory: &Path) -> Result<FolderBlockTables, Error> {
    let blocks = table(files, directory, "BAUSTEIN.DBF")?;
    let subblocks = table(files, directory, "SUBBLK.DBF")?;
    let memo_path = files
        .locate(directory, "SUBBLK.DBT")?
        .or(files.locate(directory, "BAUSTEIN.DBT")?);
    let memos = Dbt::parse(
        memo_path
            .map(|path| files.read(&path))
            .transpose()?
            .unwrap_or_else(|| vec![0; 512]),
    );
    Ok(FolderBlockTables {
        blocks,
        subblocks,
        memos,
    })
}

impl Project {
    /// The project in a folder on disk, given as the folder or a file in it
    /// (the `.s7p`).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let p = path.as_ref();
        let root = if p.is_file() {
            p.parent().unwrap_or(Path::new(".")).to_path_buf()
        } else {
            p.to_path_buf()
        };
        Self::from_files(Files::Disk(root))
    }

    /// The project in `files`, the project folder.
    pub fn from_files(files: Files) -> Result<Self, Error> {
        let top = PathBuf::new();
        let base = match files.locate(&top, "ombstx")? {
            Some(ombstx) => files.locate(&ombstx, "offline")?.unwrap_or(top),
            None => top,
        };
        let dbf = table(&files, &base, "BSTCNTOF.DBF")?;
        let mut folders = Vec::new();
        for r in dbf.records {
            let mut problems = Vec::new();
            let id = format!("{:08x}", num(&r, "ID", "BSTCNTOF.DBF", &mut problems));
            let mut counts = BTreeMap::new();
            for k in ["ANZFB", "ANZFC", "ANZDB", "ANZOB", "ANZUDT"] {
                counts.insert(k.into(), num(&r, k, "BSTCNTOF.DBF", &mut problems));
            }
            folders.push(Folder {
                problems,
                id,
                name: raw(&r, "NAME"),
                counts,
                deleted: r.deleted,
            });
        }
        Ok(Self {
            root: files.display(&base),
            folders,
            files,
            base,
        })
    }

    /// A file of the project folder, by its path in that folder.
    pub fn read(&self, rel: &Path) -> Result<Vec<u8>, Error> {
        self.files.read(rel)
    }

    /// The entry of directory `dir` named `name`, compared case-insensitively.
    pub fn locate(&self, dir: &Path, name: &str) -> Result<Option<PathBuf>, Error> {
        self.files.locate(dir, name)
    }

    /// The block folders the project table lists, deleted ones included.
    pub fn folders(&self) -> impl Iterator<Item = &Folder> {
        self.folders.iter()
    }

    /// The block folders that are not deleted.
    pub fn live_folders(&self) -> impl Iterator<Item = &Folder> {
        self.folders().filter(|f| !f.deleted)
    }

    /// The live block folder with the id `folder` (`1`, `0x1` or `00000001`).
    pub fn live_folder(&self, folder: &str) -> Option<&Folder> {
        let id = normalize_folder_id(folder);
        self.live_folders().find(|f| f.id.eq_ignore_ascii_case(&id))
    }

    /// Every `SYMLIST.DBF` under the project's `YDBs`, whichever program it
    /// belongs to.
    pub fn symbol_lists(&self) -> Vec<PathBuf> {
        symbol_lists(&self.files)
    }

    /// The `SYMLIST.DBF` of the S7 program `program_id`.
    pub fn program_symbol_list(&self, program_id: u32, single_program: bool) -> Option<PathBuf> {
        program_symbol_list(&self.files, program_id, single_program)
    }

    pub fn blocks(&self, folder: Option<&str>) -> Result<Vec<Block>, Error> {
        let mut out = Vec::new();
        for f in self.live_folders().filter(|f| {
            !f.deleted
                && (folder.is_none_or(|id| f.id.eq_ignore_ascii_case(&normalize_folder_id(id))))
        }) {
            let d = self.base.join(&f.id);
            if !self.files.is_dir(&d) {
                continue;
            }
            let tables = read_block_tables(&self.files, &d)?;
            let mut by_object = BTreeMap::<String, Vec<&Record>>::new();
            for record in tables.subblocks.records.iter().filter(|r| !r.deleted) {
                by_object
                    .entry(
                        String::from_utf8_lossy(&raw(record, "OBJECTID"))
                            .trim()
                            .to_string(),
                    )
                    .or_default()
                    .push(record);
            }
            for r in tables.blocks.records.into_iter().filter(|r| !r.deleted) {
                let id = String::from_utf8_lossy(&raw(&r, "ID")).trim().to_string();
                let related = by_object
                    .get(&id)
                    .into_iter()
                    .flatten()
                    .copied()
                    .collect::<Vec<_>>();
                out.push(build_block(&r, &related, &tables.memos));
            }
        }
        Ok(out)
    }
}

fn build_block(record: &Record, related: &[&Record], dbt: &Dbt) -> Block {
    let mut problems = Vec::new();
    let kind = BlockType::from_code(num(record, "TYP", "BAUSTEIN.DBF", &mut problems));
    let subblocks = related
        .iter()
        .map(|s| build_subblock(s, dbt, &mut problems))
        .collect::<Vec<_>>();
    let number = num(record, "NUMMER", "BAUSTEIN.DBF", &mut problems);
    // Name, family, author, version and language live in each subblock
    // record; the one of the block's own type speaks for the block (a DB's
    // 10, an FB's 14), the others hold language 1 and no attributes. Their
    // order is not kept: a DB copied back by STEP 7 has its 10 last (import of
    // a rebuilt upload, DB297), an uploaded one first.
    let first = (subblocks.iter())
        .find(|s| s.kind.code() == kind.code())
        .or(subblocks.first());
    Block {
        problems,
        id: String::from_utf8_lossy(&raw(record, "ID"))
            .trim()
            .to_string(),
        kind,
        number,
        // No subblock at all: code 0, no editor known.
        language: first.map_or(Language::Other(0), |s| s.language),
        family: first.map(|s| s.family.clone()).unwrap_or_default(),
        name: first.map(|s| s.name.clone()).unwrap_or_default(),
        author: first.map(|s| s.author.clone()).unwrap_or_default(),
        version: first.map(|s| s.version.clone()).unwrap_or_default(),
        subblocks,
    }
}

fn build_subblock(record: &Record, dbt: &Dbt, problems: &mut Vec<FieldProblem>) -> Subblock {
    let code = memo(record, "MC5CODE", "SUBBLK.DBF", dbt, problems);
    let interface = memo(record, "SSBPART", "SUBBLK.DBF", dbt, problems);
    let extra = memo(record, "ADDINFO", "SUBBLK.DBF", dbt, problems);
    Subblock {
        kind: SubblockKind::from_code(num(record, "SUBBLKTYP", "SUBBLK.DBF", problems)),
        attributes: num(record, "ATTRIBUTE", "SUBBLK.DBF", problems),
        instance_access: instance_access(record, problems),
        language: Language::from_code(num(record, "BLKLANG", "SUBBLK.DBF", problems)),
        lengths: [code.len(), interface.len(), extra.len()],
        local_data_length: num(record, "LOCDATALEN", "SUBBLK.DBF", problems),
        password: num(record, "PASSWORD", "SUBBLK.DBF", problems),
        code,
        interface,
        extra,
        timestamp1: raw(record, "TIMESTAMP1"),
        timestamp2: raw(record, "TIMESTAMP2"),
        author: raw(record, "USERNAME"),
        family: raw(record, "BLOCKFNAME"),
        name: raw(record, "BLOCKNAME"),
        version: raw(record, "VERSION"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_fields_are_reported_without_stopping_load() {
        for (bytes, expected, problem) in [
            (b"  12".as_slice(), 12, None),
            (b"    ".as_slice(), 0, None),
            (
                b"  x1".as_slice(),
                0,
                Some(FieldProblemKind::NotANumber("x1".into())),
            ),
        ] {
            let record = Record {
                index: 3,
                deleted: false,
                fields: BTreeMap::from([("N".into(), Value::Number(bytes.to_vec()))]),
            };
            let mut problems = Vec::new();
            assert_eq!(num(&record, "N", "BAUSTEIN.DBF", &mut problems), expected);
            match problem {
                Some(kind) => assert_eq!(
                    problems,
                    vec![FieldProblem {
                        table: "BAUSTEIN.DBF",
                        record: 3,
                        field: "N",
                        kind
                    }]
                ),
                None => assert!(problems.is_empty()),
            }
        }

        let dbt = Dbt::parse(vec![0; 512]);
        for (bytes, value, expected) in [
            (b"          ".as_slice(), None, None),
            (
                b"       abc".as_slice(),
                None,
                Some(FieldProblemKind::BadMemoPointer("abc".into())),
            ),
            (
                b"         9".as_slice(),
                Some(9),
                Some(FieldProblemKind::MemoUnreadable(9)),
            ),
        ] {
            let record = Record {
                index: 4,
                deleted: false,
                fields: BTreeMap::from([(
                    "M".into(),
                    Value::MemoPointer {
                        value,
                        raw: bytes.to_vec(),
                    },
                )]),
            };
            let mut problems = Vec::new();
            assert!(memo(&record, "M", "SUBBLK.DBF", &dbt, &mut problems).is_empty());
            match expected {
                Some(kind) => assert_eq!(
                    problems,
                    vec![FieldProblem {
                        table: "SUBBLK.DBF",
                        record: 4,
                        field: "M",
                        kind
                    }]
                ),
                None => assert!(problems.is_empty()),
            }
        }
    }

    /// A DB's subblock rows in the order STEP 7 left them after copying the
    /// block back (import of a rebuilt upload): its own 10 last, after the 6
    /// and the 20 of language 1 without attributes; and in an upload's order.
    #[test]
    fn the_subblock_of_the_block_type_speaks_for_the_block() {
        let row = |kind: &str, language: &str, author: &str| Record {
            index: 0,
            deleted: false,
            fields: BTreeMap::from([
                ("SUBBLKTYP".into(), Value::Number(kind.into())),
                ("BLKLANG".into(), Value::Number(language.into())),
                ("USERNAME".into(), Value::Bytes(author.into())),
            ]),
        };
        let block = Record {
            index: 0,
            deleted: false,
            fields: BTreeMap::from([
                ("TYP".into(), Value::Number(b"10".to_vec())),
                ("NUMMER".into(), Value::Number(b"297".to_vec())),
            ]),
        };
        let dbt = Dbt::parse(vec![0; 512]);
        let (six, twenty, ten) = (row("6", "1", ""), row("20", "1", ""), row("10", "5", "A1"));
        for rows in [[&six, &twenty, &ten], [&ten, &twenty, &six]] {
            let b = build_block(&block, &rows, &dbt);
            assert_eq!(
                (b.language, b.author.as_slice()),
                (Language::Db, b"A1".as_slice())
            );
        }
    }

    #[test]
    fn parses_password_as_the_raw_number() {
        let dbt = Dbt::parse(vec![0; 512]);
        for (raw, expected) in [("0", 0), ("3", 3), ("7", 7)] {
            let record = Record {
                index: 5,
                deleted: false,
                fields: BTreeMap::from([(
                    "PASSWORD".into(),
                    Value::Number(raw.as_bytes().to_vec()),
                )]),
            };
            let mut problems = Vec::new();
            assert_eq!(
                build_subblock(&record, &dbt, &mut problems).password,
                expected
            );
            assert!(problems.is_empty(), "{problems:?}");
        }
    }

    #[test]
    fn parses_agreserved_as_typed_instance_access() {
        for (raw, expected) in [
            (b"0".as_slice(), Some(InstanceAccess::Absolute)),
            (b"1".as_slice(), Some(InstanceAccess::Ar2Relative)),
            (b" ".as_slice(), None),
            (b"x".as_slice(), None),
        ] {
            let record = Record {
                index: 7,
                deleted: false,
                fields: BTreeMap::from([("AGRESERVED".into(), Value::Number(raw.to_vec()))]),
            };
            let mut problems = Vec::new();
            assert_eq!(instance_access(&record, &mut problems), expected);
            assert_eq!(problems.is_empty(), raw != b"x");
        }
    }

    #[test]
    fn errors_display_paths_and_preserve_io_source() {
        let io = Error::Io {
            path: PathBuf::from("broken/project"),
            source: std::io::Error::other("denied"),
        };
        assert!(io.to_string().contains("broken/project"));
        assert!(std::error::Error::source(&io).is_some());
        let table = Error::Table {
            path: PathBuf::from("broken/table.dbf"),
            source: DbfError::ShortHeader { length: 4 },
        };
        assert_eq!(
            table.to_string(),
            "broken/table.dbf: short DBF header (4 bytes)"
        );
        assert!(std::error::Error::source(&table).is_some());
        let missing = Error::Missing {
            path: PathBuf::from("broken/SUBBLK.DBF"),
            name: "SUBBLK.DBF".into(),
        };
        assert_eq!(missing.to_string(), "broken/SUBBLK.DBF: missing SUBBLK.DBF");
        assert!(std::error::Error::source(&missing).is_none());
    }

    #[test]
    fn codes_round_trip_to_legacy_text() {
        for (code, kind, text) in [
            (8, BlockType::Ob, "OB"),
            (10, BlockType::Db, "DB"),
            (12, BlockType::Fc, "FC"),
            (14, BlockType::Fb, "FB"),
            (13, BlockType::Sfc, "SFC"),
            (15, BlockType::Sfb, "SFB"),
            (27, BlockType::Vat, "VAT"),
            (0, BlockType::Udt, "UDT"),
        ] {
            let parsed = BlockType::from_code(code);
            assert_eq!(parsed, kind);
            assert_eq!(parsed.as_str(), text);
            assert_eq!(parsed.to_string(), text);
            assert_eq!(parsed.code(), code);
        }
        assert_eq!(BlockType::Unknown(99).code(), 99);
        assert_eq!(BlockType::from_code(99), BlockType::Unknown(99));
        assert_eq!(BlockType::from_code(99).as_str(), "UNKNOWN");
        assert_eq!(
            serde_json::to_string(&BlockType::Unknown(99)).unwrap(),
            "\"UNKNOWN\""
        );
    }
}
