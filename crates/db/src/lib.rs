//! The project store: one SQLite file (`.sclb`) holding the originals of a
//! plant, stored once and never changed, and later the layers recovered on
//! top of them (names, comments), every change in a history table.
//!
//! An original is a file set: a STEP 7 project folder is kept whole, every
//! file by its path relative to the folder, so the readers parse the stored
//! copy exactly as they parse the folder, and a better reader later reads
//! more out of the same bytes. An IO list and a document are one file each,
//! kept as they came, in the encoding they came in.

mod accept;
pub mod card;
mod edits;
mod keep;
mod merge;
mod names;
mod runs;

pub use accept::AcceptDecision;
pub use edits::{Edit, NewEdit, Rows};
pub use keep::KeepDecision;
pub use merge::{MergeChoice, MergeDecision, NewMergeDecision};
pub use names::{Batch, NameRow, NameSource, NameStatus, NewName, VarRef};
pub use runs::{HistoryRow, NewRun, Run, RunItem, RunKind, Verdict};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

/// What `meta.format` holds in every `.sclb`.
const FORMAT: &str = "sclbench project";
/// The schema this version writes; an older file is upgraded on open
/// ([`UPGRADES`]), a newer one is refused.
const SCHEMA: i64 = 11;

/// How long an open waits for another command's write lock.
const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

/// What takes schema `n` to `n + 1`, at index `n - 1`; a new project runs
/// [`CREATE`] and then all of them.
const UPGRADES: [&str; 10] = [
    names::CREATE,
    names::SUPERSEDED_BY,
    names::DATA_TYPE,
    runs::CREATE,
    names::BATCHES,
    names::DECIDED_AT,
    merge::CREATE,
    edits::CREATE,
    accept::CREATE,
    keep::CREATE,
];

const CREATE: &str = "
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
-- What the user handed over, as it was.
CREATE TABLE original (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,             -- 'step7-project', 'io-list', 'document'
    imported_from TEXT NOT NULL,    -- the path it was read from
    imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE TABLE original_file (
    original INTEGER NOT NULL REFERENCES original(id),
    path TEXT NOT NULL,             -- relative to the original's folder, '/' between parts
    bytes BLOB NOT NULL,
    PRIMARY KEY (original, path)
) WITHOUT ROWID;
-- Every change to the project, newest last.
CREATE TABLE history (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    source TEXT NOT NULL,           -- 'user', 'agent', 'sclbench'
    action TEXT NOT NULL,
    detail TEXT NOT NULL
);
";

/// The kinds of original a project holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalKind {
    /// A STEP 7 Classic project folder (the one holding the `.s7p`).
    Step7Project,
    /// A paired offline STEP 7 Classic project folder for reconciliation.
    Step7Offline,
    /// A list of the plant's IO the user handed over (a table of addresses,
    /// tags and descriptions), kept as the one file it came in.
    IoList,
    /// A text of the plant the user handed over (a manual, a description, an
    /// alarm list), kept as the file it came in: one original per file, its
    /// name in the project being the file's own.
    Document,
    /// A WinCC flexible panel project (PDATA.FWX), kept whole byte for byte,
    /// including the user administration sclbench never reads.
    HmiPanel,
    /// A WinCC flexible project database (`.hmi`), kept whole byte for byte,
    /// including the user administration sclbench never reads.
    HmiProject,
}

impl OriginalKind {
    pub fn code(self) -> &'static str {
        match self {
            OriginalKind::Step7Project => "step7-project",
            OriginalKind::Step7Offline => "step7-offline",
            OriginalKind::IoList => "io-list",
            OriginalKind::Document => "document",
            OriginalKind::HmiPanel => "hmi-panel",
            OriginalKind::HmiProject => "hmi-project",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "step7-project" => Some(OriginalKind::Step7Project),
            "step7-offline" => Some(OriginalKind::Step7Offline),
            "io-list" => Some(OriginalKind::IoList),
            "document" => Some(OriginalKind::Document),
            "hmi-panel" => Some(OriginalKind::HmiPanel),
            "hmi-project" => Some(OriginalKind::HmiProject),
            _ => None,
        }
    }

    /// Whether this original is an HMI panel or project database.
    pub fn is_hmi(self) -> bool {
        matches!(self, Self::HmiPanel | Self::HmiProject)
    }
}

/// An IO list as stored: the file's bytes, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoList {
    pub id: i64,
    pub imported_from: String,
    pub imported_at: String,
    pub bytes: Vec<u8>,
    /// The columns the user named (`address=1,name=2`), empty when the
    /// list's header gives them.
    pub options: String,
}

/// An HMI panel project as stored: the file's bytes whole, as they came,
/// and where they came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HmiPanel {
    pub id: i64,
    /// `hmi-panel` or `hmi-project`.
    pub kind: OriginalKind,
    /// The panel's name in the project.
    pub name: String,
    pub imported_from: String,
    pub imported_at: String,
    pub bytes: Vec<u8>,
}

/// One HMI original (panel or project database) as the store lists it, without
/// loading its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HmiOriginal {
    pub id: i64,
    pub kind: OriginalKind,
    pub name: String,
    pub imported_from: String,
    pub imported_at: String,
    pub bytes: u64,
}

/// A document as stored: the file's bytes whole, as they came, and where
/// they came from. The bytes are decoded by the reader, never changed here:
/// a better decoder later reads more out of the same file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub id: i64,
    /// The file's name in the project, its last path part (`manual.txt`).
    pub name: String,
    pub imported_from: String,
    pub imported_at: String,
    pub bytes: Vec<u8>,
}

/// One original as the project lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Original {
    pub id: i64,
    pub kind: OriginalKind,
    pub imported_from: String,
    pub imported_at: String,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug)]
pub enum Error {
    CardProject(PathBuf),
    Sqlite(rusqlite::Error),
    /// The file is no `.sclb`, or one this version cannot read.
    NotAProject {
        path: PathBuf,
        why: String,
    },
    /// `create` met an existing file.
    Exists(PathBuf),
    /// The project holds an original of this kind already.
    AlreadyImported(OriginalKind),
    /// The project holds a document of this name; only `--replace` keeps a
    /// new one in its place.
    DocumentExists(String),
    /// The project holds an HMI panel of this name; only `--replace` keeps a
    /// new one in its place.
    HmiPanelExists(String),
    /// The project holds an HMI project database of this name; only `--replace`
    /// keeps a new one in its place.
    HmiProjectExists(String),
    /// The name is kept by the other HMI kind; `--name` picks another name.
    HmiOtherKind {
        name: String,
        kept: OriginalKind,
        asked: OriginalKind,
    },
    /// More than one HMI original of one name was found on reading.
    DuplicateHmiName {
        name: String,
        rows: Vec<(i64, OriginalKind)>,
    },
    /// No proposal waits under this id.
    NoProposal(i64),
    /// A stored merge decision carries a choice this version does not know.
    UnknownMergeChoice {
        folder: String,
        block: String,
        choice: String,
    },
    /// An edit with text was asked for a block whose original is kept.
    EditWhileKept {
        folder: String,
        block: String,
    },
    /// A keep (or its undo) was asked for a block with an edit in force.
    KeepWhileEdited {
        folder: String,
        block: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(error) => write!(f, "project store: {error}"),
            Error::CardProject(path) => write!(f, "{}: {}", path.display(), card::REFUSAL),
            Error::NotAProject { path, why } => {
                write!(f, "{}: not a sclbench project: {why}", path.display())
            }
            Error::Exists(path) => write!(f, "{}: exists already", path.display()),
            Error::AlreadyImported(kind) => {
                write!(f, "the project holds a {} already", kind.code())
            }
            Error::DocumentExists(name) => {
                write!(f, "the project holds a document named {name} already")
            }
            Error::HmiPanelExists(name) => {
                write!(
                    f,
                    "the project holds an HMI panel named {name}; pass --replace to replace it"
                )
            }
            Error::HmiProjectExists(name) => {
                write!(
                    f,
                    "the project holds an HMI project database named {name}; pass --replace to replace it"
                )
            }
            Error::HmiOtherKind { name, kept, asked } => write!(
                f,
                "the project holds {} named {name}, not {}; pass --name NAME to keep this one under another name",
                kept.code(),
                asked.code()
            ),
            Error::DuplicateHmiName { name, rows } => {
                let rows = rows
                    .iter()
                    .map(|(id, kind)| format!("#{id} {}", kind.code()))
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(
                    f,
                    "the HMI name `{name}` is kept more than once ({rows}); no one is picked"
                )
            }
            Error::NoProposal(id) => write!(f, "no proposal #{id} waits for a decision"),
            Error::UnknownMergeChoice {
                folder,
                block,
                choice,
            } => write!(
                f,
                "merge decision {folder} {block}: unknown choice `{choice}`"
            ),
            Error::EditWhileKept { folder, block } => write!(
                f,
                "{folder} {block}: its original is kept; an edit cannot be in force"
            ),
            Error::KeepWhileEdited { folder, block } => write!(
                f,
                "{folder} {block}: an edit is in force; its original cannot be kept"
            ),
        }
    }
}

pub(crate) fn add_document_in(
    conn: &mut Connection,
    name: &str,
    from: &Path,
    bytes: &[u8],
    replace: bool,
) -> Result<(i64, bool), Error> {
    let existing = find_named_original_in(conn, OriginalKind::Document, name)?;
    if existing.is_some() && !replace {
        return Err(Error::DocumentExists(name.to_owned()));
    }
    keep_named_original_in(conn, OriginalKind::Document, name, existing, from, bytes)
}

pub(crate) fn documents_in(conn: &Connection) -> Result<Vec<Document>, Error> {
    let mut select = conn.prepare(
        "SELECT o.id, f.path, o.imported_from, o.imported_at, f.bytes
         FROM original o JOIN original_file f ON f.original = o.id
         WHERE o.kind = ?1 ORDER BY o.id",
    )?;
    let rows = select.query_map([OriginalKind::Document.code()], |row| {
        Ok(Document {
            id: row.get(0)?,
            name: row.get(1)?,
            imported_from: row.get(2)?,
            imported_at: row.get(3)?,
            bytes: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn find_named_original_in(
    conn: &Connection,
    kind: OriginalKind,
    name: &str,
) -> Result<Option<i64>, Error> {
    let mut select = conn.prepare(
        "SELECT o.id FROM original o JOIN original_file f ON f.original = o.id
         WHERE o.kind = ?1 AND f.path = ?2 ORDER BY o.id",
    )?;
    let mut rows = select.query([kind.code(), name])?;
    Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
}

fn keep_named_original_in(
    conn: &mut Connection,
    kind: OriginalKind,
    name: &str,
    existing: Option<i64>,
    from: &Path,
    bytes: &[u8],
) -> Result<(i64, bool), Error> {
    let tx = conn.transaction()?;
    let replaced = match existing {
        Some(old) => {
            tx.execute("DELETE FROM original_file WHERE original = ?1", [old])?;
            tx.execute("DELETE FROM original WHERE id = ?1", [old])?;
            true
        }
        None => false,
    };
    tx.execute(
        "INSERT INTO original (kind, imported_from) VALUES (?1, ?2)",
        params![kind.code(), from.display().to_string()],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO original_file (original, path, bytes) VALUES (?1, ?2, ?3)",
        params![id, name, bytes],
    )?;
    let action = match replaced {
        true => "replace",
        false => "import",
    };
    tx.execute(
        "INSERT INTO history (source, action, detail) VALUES ('user', ?1, ?2)",
        params![
            action,
            format!(
                "{} {name} from {} ({} bytes){}",
                kind.code(),
                from.display(),
                bytes.len(),
                match replaced {
                    true => ", in place of the one kept before",
                    false => "",
                },
            )
        ],
    )?;
    tx.commit()?;
    Ok((id, replaced))
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Error::Sqlite(error)
    }
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// A new, empty project at `path`; an existing file is left alone.
    pub fn create(path: &Path) -> Result<Self, Error> {
        if path.exists() {
            return Err(Error::Exists(path.to_owned()));
        }
        Self::init(Connection::open(path)?)
    }

    /// A new project in memory, for tests.
    pub fn in_memory() -> Result<Self, Error> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, Error> {
        conn.execute_batch(CREATE)?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('format', ?1), ('schema', '1')",
            [FORMAT],
        )?;
        let mut store = Store { conn };
        store.upgrade()?;
        Ok(store)
    }

    /// Takes the file to [`SCHEMA`], in one transaction holding the write
    /// lock from its start. The schema is read again under the lock: several
    /// commands started at once on an old file each saw the old schema
    /// before one of them upgraded it, and an `ALTER TABLE` run twice fails
    /// (`duplicate column name`).
    fn upgrade(&mut self) -> Result<(), Error> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let from: i64 = tx
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |row| {
                row.get::<_, String>(0)
            })?
            .parse()
            .unwrap_or(SCHEMA);
        if from >= SCHEMA {
            return Ok(());
        }
        for step in UPGRADES.iter().skip(usize::try_from(from - 1).unwrap_or(0)) {
            tx.execute_batch(step)?;
        }
        tx.execute(
            "UPDATE meta SET value = ?1 WHERE key = 'schema'",
            [SCHEMA.to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// An existing project; a file that is not one is refused, not changed.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let not = |why: String| Error::NotAProject {
            path: path.to_owned(),
            why,
        };
        if !path.is_file() {
            return Err(not("no such file".into()));
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        // another command may hold the write lock (an upgrade, a rename):
        // wait for it instead of failing with `database is locked`
        conn.busy_timeout(BUSY_TIMEOUT)?;
        Self::checked(conn, path)
    }

    /// Opens an existing project without writing to it: no schema upgrade
    /// runs; a schema this version cannot read is refused as for [`Self::open`].
    pub fn open_read_only(path: &Path) -> Result<Self, Error> {
        let not = |why: String| Error::NotAProject {
            path: path.to_owned(),
            why,
        };
        if !path.is_file() {
            return Err(not("no such file".into()));
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        Self::checked_with(conn, path, false)
    }

    /// The project `conn` holds, upgraded to [`SCHEMA`]; `path` names it in
    /// a refusal.
    fn checked(conn: Connection, path: &Path) -> Result<Self, Error> {
        Self::checked_with(conn, path, true)
    }

    /// The project `conn` holds; when `upgrade` is set an older schema is
    /// taken to [`SCHEMA`], otherwise it stays as it is.
    fn checked_with(conn: Connection, path: &Path, upgrade: bool) -> Result<Self, Error> {
        let not = |why: String| Error::NotAProject {
            path: path.to_owned(),
            why,
        };
        let meta = |key: &str| {
            conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
                row.get::<_, String>(0)
            })
            .optional()
        };
        match meta("format") {
            Ok(Some(format)) if format == FORMAT => {}
            Ok(Some(format)) if format == card::FORMAT => {
                return Err(Error::CardProject(path.to_owned()));
            }
            _ => return Err(not("no sclbench header".into())),
        }
        let schema = meta("schema")?.and_then(|s| s.parse::<i64>().ok());
        let schema = match schema {
            Some(n) if (1..=SCHEMA).contains(&n) => n,
            _ => {
                return Err(not(format!(
                    "schema {} (this version reads 1 to {SCHEMA})",
                    schema.map_or("unknown".into(), |s| s.to_string())
                )));
            }
        };
        let mut store = Store { conn };
        if upgrade && schema < SCHEMA {
            store.upgrade()?;
        }
        Ok(store)
    }

    /// Keeps a STEP 7 project folder whole: `files` by their path relative
    /// to the folder. A project holds one; `from` is recorded as where it
    /// came from.
    pub fn import_step7(
        &mut self,
        from: &Path,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<i64, Error> {
        self.import_step7_kind(OriginalKind::Step7Project, from, files, false)
            .map(|(id, _)| id)
    }

    /// Keeps an offline STEP 7 project folder whole alongside the upload.
    /// Refuses a second offline project unless `replace` is true.
    pub fn import_step7_offline(
        &mut self,
        from: &Path,
        files: &BTreeMap<String, Vec<u8>>,
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        self.import_step7_kind(OriginalKind::Step7Offline, from, files, replace)
    }

    fn import_step7_kind(
        &mut self,
        kind: OriginalKind,
        from: &Path,
        files: &BTreeMap<String, Vec<u8>>,
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        let existing = self.original_id(kind)?;
        if existing.is_some() && !replace {
            return Err(Error::AlreadyImported(kind));
        }
        let tx = self.conn.transaction()?;
        let replaced = match existing {
            Some(old_id) => {
                tx.execute("DELETE FROM original_file WHERE original = ?1", [old_id])?;
                tx.execute("DELETE FROM original WHERE id = ?1", [old_id])?;
                true
            }
            None => false,
        };
        tx.execute(
            "INSERT INTO original (kind, imported_from) VALUES (?1, ?2)",
            params![kind.code(), from.display().to_string()],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut insert = tx
                .prepare("INSERT INTO original_file (original, path, bytes) VALUES (?1, ?2, ?3)")?;
            for (path, bytes) in files {
                insert.execute(params![id, path, bytes])?;
            }
        }
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', 'import', ?1)",
            [format!(
                "{} {} ({} files)",
                kind.code(),
                from.display(),
                files.len()
            )],
        )?;
        tx.commit()?;
        Ok((id, replaced))
    }

    /// A value of the `meta` table (`export_dirs`, say), `None` when unset.
    pub fn meta(&self, key: &str) -> Result<Option<String>, Error> {
        let mut select = self.conn.prepare("SELECT value FROM meta WHERE key = ?1")?;
        let mut rows = select.query_map([key], |row| row.get(0))?;
        Ok(rows.next().transpose()?)
    }

    /// Sets `key` of the `meta` table, an empty `value` removes it.
    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), Error> {
        match value.is_empty() {
            true => self
                .conn
                .execute("DELETE FROM meta WHERE key = ?1", [key])?,
            false => self.conn.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )?,
        };
        Ok(())
    }

    /// The files of the STEP 7 project folder, or `None` when none was
    /// imported.
    pub fn step7_files(&self) -> Result<Option<BTreeMap<String, Vec<u8>>>, Error> {
        self.original_files(OriginalKind::Step7Project)
    }

    /// The files of the paired offline STEP 7 project folder, if imported.
    pub fn step7_offline_files(&self) -> Result<Option<BTreeMap<String, Vec<u8>>>, Error> {
        self.original_files(OriginalKind::Step7Offline)
    }

    fn original_files(
        &self,
        kind: OriginalKind,
    ) -> Result<Option<BTreeMap<String, Vec<u8>>>, Error> {
        let Some(id) = self.original_id(kind)? else {
            return Ok(None);
        };
        let mut select = self
            .conn
            .prepare("SELECT path, bytes FROM original_file WHERE original = ?1")?;
        let rows = select.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(Some(rows.collect::<Result<_, _>>()?))
    }

    /// Keeps an IO list file as it came, with the `options` it is read
    /// with. A list given again with the same bytes and options is the one
    /// stored: its id comes back, nothing is added.
    pub fn add_io_list(&mut self, from: &Path, bytes: &[u8], options: &str) -> Result<i64, Error> {
        let kind = OriginalKind::IoList;
        let same = |l: &IoList| l.bytes == bytes && l.options == options;
        if let Some(list) = self.io_lists()?.into_iter().find(same) {
            return Ok(list.id);
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO original (kind, imported_from) VALUES (?1, ?2)",
            params![kind.code(), from.display().to_string()],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO original_file (original, path, bytes) VALUES (?1, 'list', ?2)",
            params![id, bytes],
        )?;
        tx.execute(
            "INSERT INTO original_file (original, path, bytes) VALUES (?1, 'options', ?2)",
            params![id, options.as_bytes()],
        )?;
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', 'import', ?1)",
            [format!(
                "{} {} ({} bytes)",
                kind.code(),
                from.display(),
                bytes.len()
            )],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// The IO lists, oldest first.
    pub fn io_lists(&self) -> Result<Vec<IoList>, Error> {
        let mut select = self.conn.prepare(
            "SELECT o.id, o.imported_from, o.imported_at, f.bytes,
                    (SELECT bytes FROM original_file WHERE original = o.id AND path = 'options')
             FROM original o JOIN original_file f ON f.original = o.id AND f.path = 'list'
             WHERE o.kind = ?1 ORDER BY o.id",
        )?;
        let rows = select.query_map([OriginalKind::IoList.code()], |row| {
            Ok(IoList {
                id: row.get(0)?,
                imported_from: row.get(1)?,
                imported_at: row.get(2)?,
                bytes: row.get(3)?,
                options: String::from_utf8_lossy(&row.get::<_, Vec<u8>>(4)?).into_owned(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Keeps a document: its bytes whole under the file `name` (its last path
    /// part). A document of that name is refused, or with `replace` taken out
    /// and this one kept in its place — the earlier bytes are not changed, so
    /// one does not stand beside the other. `from` is recorded as where it
    /// came from; an id and whether an earlier document made way.
    pub fn add_document(
        &mut self,
        name: &str,
        from: &Path,
        bytes: &[u8],
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        add_document_in(&mut self.conn, name, from, bytes, replace)
    }

    /// Keeps an HMI panel: its bytes whole under `name`. A name kept by
    /// either HMI kind is unique over both; `--replace` replaces only the
    /// same kind. `from` is recorded as where it came from; an id and whether
    /// an earlier panel of the same kind made way.
    pub fn add_hmi_panel(
        &mut self,
        name: &str,
        from: &Path,
        bytes: &[u8],
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        self.add_hmi_named(OriginalKind::HmiPanel, name, from, bytes, replace)
    }

    /// Keeps an HMI project database: its bytes whole under `name`, the same
    /// name rules as [`Self::add_hmi_panel`].
    pub fn add_hmi_project(
        &mut self,
        name: &str,
        from: &Path,
        bytes: &[u8],
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        self.add_hmi_named(OriginalKind::HmiProject, name, from, bytes, replace)
    }

    fn add_hmi_named(
        &mut self,
        kind: OriginalKind,
        name: &str,
        from: &Path,
        bytes: &[u8],
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        if !kind.is_hmi() {
            unreachable!("add_hmi_named is only for HMI kinds");
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = {
            let mut select = tx.prepare(
                "SELECT o.id, o.kind FROM original o JOIN original_file f ON f.original = o.id
                 WHERE f.path = ?1 AND o.kind IN (?2, ?3) ORDER BY o.id",
            )?;
            let mut rows = select.query([
                name,
                OriginalKind::HmiPanel.code(),
                OriginalKind::HmiProject.code(),
            ])?;
            let mut found = Vec::new();
            while let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                let code: String = row.get(1)?;
                if let Some(found_kind) = OriginalKind::from_code(&code) {
                    found.push((id, found_kind));
                }
            }
            found
        };
        if existing.len() > 1 {
            return Err(Error::DuplicateHmiName {
                name: name.to_owned(),
                rows: existing,
            });
        }
        let replaced = match existing.first().copied() {
            Some((_old_id, old_kind)) if old_kind != kind => {
                return Err(Error::HmiOtherKind {
                    name: name.to_owned(),
                    kept: old_kind,
                    asked: kind,
                });
            }
            Some((_old_id, _)) if !replace => {
                return Err(match kind {
                    OriginalKind::HmiPanel => Error::HmiPanelExists(name.to_owned()),
                    OriginalKind::HmiProject => Error::HmiProjectExists(name.to_owned()),
                    _ => unreachable!("add_hmi_named is only for HMI kinds"),
                });
            }
            Some((old_id, _)) => {
                tx.execute("DELETE FROM original_file WHERE original = ?1", [old_id])?;
                tx.execute("DELETE FROM original WHERE id = ?1", [old_id])?;
                true
            }
            None => false,
        };
        tx.execute(
            "INSERT INTO original (kind, imported_from) VALUES (?1, ?2)",
            params![kind.code(), from.display().to_string()],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO original_file (original, path, bytes) VALUES (?1, ?2, ?3)",
            params![id, name, bytes],
        )?;
        let hash = sha256_hex(bytes);
        let action = match replaced {
            true => "replace",
            false => "import",
        };
        tx.execute(
            "INSERT INTO history (source, action, detail) VALUES ('user', ?1, ?2)",
            params![
                action,
                format!(
                    "{} {name} from {} ({} bytes, sha256 {hash}){}",
                    kind.code(),
                    from.display(),
                    bytes.len(),
                    match replaced {
                        true => ", in place of the one kept before",
                        false => "",
                    },
                )
            ],
        )?;
        tx.commit()?;
        Ok((id, replaced))
    }

    /// The HMI originals (both kinds), oldest first, without loading bytes.
    /// Two rows of one name are an error naming both.
    pub fn hmi_originals(&self) -> Result<Vec<HmiOriginal>, Error> {
        let mut select = self.conn.prepare(
            "SELECT o.id, o.kind, f.path, o.imported_from, o.imported_at, LENGTH(f.bytes)
             FROM original o JOIN original_file f ON f.original = o.id
             WHERE o.kind IN (?1, ?2) ORDER BY o.id",
        )?;
        let rows = select.query_map(
            [
                OriginalKind::HmiPanel.code(),
                OriginalKind::HmiProject.code(),
            ],
            |row| {
                let code: String = row.get(1)?;
                let Some(kind) = OriginalKind::from_code(&code) else {
                    return Ok(None);
                };
                Ok(Some(HmiOriginal {
                    id: row.get(0)?,
                    kind,
                    name: row.get(2)?,
                    imported_from: row.get(3)?,
                    imported_at: row.get(4)?,
                    bytes: u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0),
                }))
            },
        )?;
        let originals: Vec<HmiOriginal> = rows
            .collect::<Result<Vec<Option<_>>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        let mut by_name: BTreeMap<&str, Vec<(i64, OriginalKind)>> = BTreeMap::new();
        for original in &originals {
            by_name
                .entry(original.name.as_str())
                .or_default()
                .push((original.id, original.kind));
        }
        if let Some((name, rows)) = by_name.into_iter().find(|(_, rows)| rows.len() > 1) {
            return Err(Error::DuplicateHmiName {
                name: name.to_owned(),
                rows,
            });
        }
        Ok(originals)
    }

    /// The bytes of one HMI original by id; no other blob is loaded.
    pub fn hmi_original_bytes(&self, id: i64) -> Result<Option<Vec<u8>>, Error> {
        Ok(self
            .conn
            .query_row(
                "SELECT f.bytes FROM original o JOIN original_file f ON f.original = o.id
                 WHERE o.id = ?1 AND o.kind IN (?2, ?3) LIMIT 1",
                params![
                    id,
                    OriginalKind::HmiPanel.code(),
                    OriginalKind::HmiProject.code()
                ],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// One HMI original by id, with its bytes.
    pub fn hmi_original(&self, id: i64) -> Result<Option<HmiPanel>, Error> {
        let originals = self.hmi_originals()?;
        let Some(meta) = originals.into_iter().find(|o| o.id == id) else {
            return Ok(None);
        };
        let Some(bytes) = self.hmi_original_bytes(id)? else {
            return Ok(None);
        };
        Ok(Some(HmiPanel {
            id: meta.id,
            kind: meta.kind,
            name: meta.name,
            imported_from: meta.imported_from,
            imported_at: meta.imported_at,
            bytes,
        }))
    }

    /// One HMI original by name across both kinds, with its bytes; a duplicate
    /// name is an error naming both rows.
    pub fn hmi_named(&self, name: &str) -> Result<Option<HmiPanel>, Error> {
        let originals = self.hmi_originals()?;
        let Some(meta) = originals.into_iter().find(|o| o.name == name) else {
            return Ok(None);
        };
        let Some(bytes) = self.hmi_original_bytes(meta.id)? else {
            return Ok(None);
        };
        Ok(Some(HmiPanel {
            id: meta.id,
            kind: meta.kind,
            name: meta.name,
            imported_from: meta.imported_from,
            imported_at: meta.imported_at,
            bytes,
        }))
    }

    /// The HMI panels (PDATA.FWX only), oldest first, each under the name it
    /// was kept as. A duplicate HMI name of either kind is an error.
    pub fn hmi_panels(&self) -> Result<Vec<HmiPanel>, Error> {
        let _ = self.hmi_originals()?;
        let mut select = self.conn.prepare(
            "SELECT o.id, f.path, o.imported_from, o.imported_at, f.bytes
             FROM original o JOIN original_file f ON f.original = o.id
             WHERE o.kind = ?1 ORDER BY o.id",
        )?;
        let rows = select.query_map([OriginalKind::HmiPanel.code()], |row| {
            Ok(HmiPanel {
                id: row.get(0)?,
                kind: OriginalKind::HmiPanel,
                name: row.get(1)?,
                imported_from: row.get(2)?,
                imported_at: row.get(3)?,
                bytes: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The documents, oldest first, each under the name it was kept as.
    pub fn documents(&self) -> Result<Vec<Document>, Error> {
        documents_in(&self.conn)
    }

    /// The originals, oldest first.
    pub fn originals(&self) -> Result<Vec<Original>, Error> {
        let mut select = self.conn.prepare(
            "SELECT o.id, o.kind, o.imported_from, o.imported_at,
                    COUNT(f.path), COALESCE(SUM(LENGTH(f.bytes)), 0)
             FROM original o LEFT JOIN original_file f ON f.original = o.id
             GROUP BY o.id ORDER BY o.id",
        )?;
        let rows = select.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?;
        let mut originals = Vec::new();
        for row in rows {
            let (id, kind, imported_from, imported_at, files, bytes) = row?;
            // a kind a newer version wrote is skipped, not misread
            let Some(kind) = OriginalKind::from_code(&kind) else {
                continue;
            };
            originals.push(Original {
                id,
                kind,
                imported_from,
                imported_at,
                files: usize::try_from(files).unwrap_or(0),
                bytes: u64::try_from(bytes).unwrap_or(0),
            });
        }
        Ok(originals)
    }

    fn original_id(&self, kind: OriginalKind) -> Result<Option<i64>, Error> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM original WHERE kind = ?1 ORDER BY id LIMIT 1",
                [kind.code()],
                |row| row.get(0),
            )
            .optional()?)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(rows: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
        rows.iter()
            .map(|(p, b)| ((*p).to_owned(), b.to_vec()))
            .collect()
    }

    #[test]
    fn a_step7_folder_reads_back_as_it_went_in() {
        let mut store = Store::in_memory().unwrap();
        assert_eq!(store.step7_files().unwrap(), None);
        let files = tree(&[
            ("p.s7p", b"\x00\x01"),
            ("ombstx/offline/BSTCNTOF.DBF", b"dbf"),
            ("YDBs/1/SYMLIST.DBF", b""),
        ]);
        store.import_step7(Path::new("/x/p"), &files).unwrap();
        assert_eq!(store.step7_files().unwrap(), Some(files.clone()));
        let originals = store.originals().unwrap();
        assert_eq!(originals.len(), 1);
        assert_eq!(
            (originals[0].kind, originals[0].files, originals[0].bytes),
            (OriginalKind::Step7Project, 3, 5)
        );
        assert!(matches!(
            store.import_step7(Path::new("/y"), &files),
            Err(Error::AlreadyImported(OriginalKind::Step7Project))
        ));
    }

    /// `meta` keeps a value per key and forgets it when set empty.
    #[test]
    fn meta_values_are_set_read_and_removed() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.meta("export_dirs").unwrap(), None);
        store.set_meta("export_dirs", "/a\n/b").unwrap();
        store.set_meta("export_dirs", "/a").unwrap();
        assert_eq!(store.meta("export_dirs").unwrap().as_deref(), Some("/a"));
        store.set_meta("export_dirs", "").unwrap();
        assert_eq!(store.meta("export_dirs").unwrap(), None);
    }

    /// An IO list is kept as it came with its options; the same bytes and
    /// options again are the list stored, other options are another read.
    #[test]
    fn an_io_list_is_kept_once_per_bytes_and_options() {
        let mut store = Store::in_memory().unwrap();
        let a = store.add_io_list(Path::new("/io.csv"), b"a;b", "").unwrap();
        let again = store
            .add_io_list(Path::new("/other.csv"), b"a;b", "")
            .unwrap();
        let cols = store
            .add_io_list(Path::new("/io.csv"), b"a;b", "address=1,name=2")
            .unwrap();
        assert_eq!((a, again == a, cols != a), (a, true, true));
        let lists = store.io_lists().unwrap();
        assert_eq!(
            lists.iter().map(|l| l.options.as_str()).collect::<Vec<_>>(),
            ["", "address=1,name=2"]
        );
        assert_eq!(lists[0].bytes, b"a;b");
        // not a STEP 7 original
        assert!(store.step7_files().unwrap().is_none());
    }

    /// An HMI panel is an original of its own kind, one per name: the same
    /// name again is refused, or with `replace` the earlier one makes way.
    #[test]
    fn an_hmi_panel_is_kept_once_per_name_and_replaced_only_when_asked() {
        let mut store = Store::in_memory().unwrap();
        assert_eq!(store.hmi_panels().unwrap(), []);
        let (id, replaced) = store
            .add_hmi_panel("P1", Path::new("/in/P1.fwx"), b"one", false)
            .unwrap();
        assert!(!replaced && id > 0);
        store
            .add_hmi_panel("P2", Path::new("/in/P2.fwx"), b"two", false)
            .unwrap();
        assert!(matches!(
            store.add_hmi_panel("P1", Path::new("/in/P1.fwx"), b"new", false),
            Err(Error::HmiPanelExists(name)) if name == "P1"
        ));
        let (_, replaced) = store
            .add_hmi_panel("P1", Path::new("/in/P1.fwx"), b"new", true)
            .unwrap();
        assert!(replaced);
        let panels = store.hmi_panels().unwrap();
        assert_eq!(
            panels
                .iter()
                .map(|p| (p.name.as_str(), p.bytes.as_slice()))
                .collect::<Vec<_>>(),
            [("P2", &b"two"[..]), ("P1", &b"new"[..])]
        );
        assert_eq!(panels[1].imported_from, "/in/P1.fwx");
        assert_eq!(
            store
                .originals()
                .unwrap()
                .iter()
                .map(|o| o.kind)
                .collect::<Vec<_>>(),
            [OriginalKind::HmiPanel, OriginalKind::HmiPanel]
        );
        assert_eq!(store.documents().unwrap(), []);
    }

    /// An HMI project database is its own kind: names are unique over both
    /// HMI kinds, replace is only the same kind, and the receipt carries the
    /// SHA-256 of the kept bytes.
    #[test]
    fn an_hmi_project_is_kept_with_its_kind_name_rules_and_hash() {
        let mut store = Store::in_memory().unwrap();
        let bytes = b"hmi project bytes";
        let (id, replaced) = store
            .add_hmi_project("Project1", Path::new("/in/PROJECT_1.hmi"), bytes, false)
            .unwrap();
        assert!(!replaced);
        let originals = store.hmi_originals().unwrap();
        assert_eq!(
            originals
                .iter()
                .map(|o| (o.id, o.kind, o.name.as_str(), o.bytes))
                .collect::<Vec<_>>(),
            [(id, OriginalKind::HmiProject, "Project1", bytes.len() as u64)]
        );
        let loaded = store.hmi_named("Project1").unwrap().unwrap();
        assert_eq!(loaded.bytes, bytes);
        assert_eq!(loaded.kind, OriginalKind::HmiProject);
        assert_eq!(store.hmi_panels().unwrap(), []);
        assert_eq!(store.hmi_original_bytes(id).unwrap().unwrap(), bytes);
        let history = store
            .conn
            .query_row(
                "SELECT detail FROM history WHERE action = 'import' ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert!(history.contains("hmi-project"), "{history}");
        assert!(history.contains(&sha256_hex(bytes)), "{history}");
        assert!(history.contains("17 bytes"), "{history}");
        // same kind needs replace; the earlier row makes way
        assert!(matches!(
            store.add_hmi_project("Project1", Path::new("/in/PROJECT_1.hmi"), b"new", false),
            Err(Error::HmiProjectExists(name)) if name == "Project1"
        ));
        let (_, replaced) = store
            .add_hmi_project("Project1", Path::new("/in/PROJECT_1.hmi"), b"new", true)
            .unwrap();
        assert!(replaced);
        let history = store
            .conn
            .query_row(
                "SELECT detail FROM history WHERE action = 'replace' ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert!(
            history.contains("hmi-project") && history.contains("in place of"),
            "{history}"
        );
        // the other HMI kind shares the name space and does not replace
        assert!(matches!(
            store.add_hmi_panel("Project1", Path::new("/in/PDATA.FWX"), b"fwx", false),
            Err(Error::HmiOtherKind { name, kept, asked })
                if name == "Project1"
                    && kept == OriginalKind::HmiProject
                    && asked == OriginalKind::HmiPanel
        ));
        assert!(matches!(
            store.add_hmi_panel("Project1", Path::new("/in/PDATA.FWX"), b"fwx", true),
            Err(Error::HmiOtherKind {
                kept: OriginalKind::HmiProject,
                ..
            })
        ));
        store
            .add_hmi_panel("Panel1", Path::new("/in/PDATA.FWX"), b"fwx", false)
            .unwrap();
        assert!(matches!(
            store.add_hmi_project("Panel1", Path::new("/in/PROJECT_1.hmi"), b"hmi", true),
            Err(Error::HmiOtherKind {
                kept: OriginalKind::HmiPanel,
                ..
            })
        ));
        // both kinds are listed by metadata, and only FWX panels by hmi_panels
        assert_eq!(
            store
                .hmi_originals()
                .unwrap()
                .iter()
                .map(|o| (o.name.as_str(), o.kind))
                .collect::<Vec<_>>(),
            [
                ("Project1", OriginalKind::HmiProject),
                ("Panel1", OriginalKind::HmiPanel)
            ]
        );
        assert_eq!(
            store
                .hmi_panels()
                .unwrap()
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["Panel1"]
        );
    }

    /// Two rows of one HMI name are refused, naming both rows; a kind a
    /// newer version wrote is skipped by the older reader's metadata views.
    #[test]
    fn duplicate_hmi_names_are_refused_and_unknown_kinds_are_skipped() {
        let store = Store::in_memory().unwrap();
        for (kind, name) in [
            (OriginalKind::HmiPanel, "Same"),
            (OriginalKind::HmiProject, "Same"),
        ] {
            let tx = store.conn.unchecked_transaction().unwrap();
            tx.execute(
                "INSERT INTO original (kind, imported_from) VALUES (?1, ?2)",
                params![kind.code(), format!("/in/{name}")],
            )
            .unwrap();
            let id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO original_file (original, path, bytes) VALUES (?1, ?2, ?3)",
                params![id, name, b"x".as_slice()],
            )
            .unwrap();
            tx.commit().unwrap();
        }
        for result in [
            store.hmi_originals().map(|_| ()),
            store.hmi_panels().map(|_| ()),
            store.hmi_named("Same").map(|_| ()),
        ] {
            assert!(
                matches!(&result, Err(Error::DuplicateHmiName { name, rows })
                    if name == "Same" && rows.len() == 2 && rows[0].0 != rows[1].0),
                "{result:?}"
            );
        }
        let store = Store::in_memory().unwrap();
        let tx = store.conn.unchecked_transaction().unwrap();
        tx.execute(
            "INSERT INTO original (kind, imported_from) VALUES ('hmi-future', '/in/x')",
            [],
        )
        .unwrap();
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO original_file (original, path, bytes) VALUES (?1, 'x', ?2)",
            params![id, b"x".as_slice()],
        )
        .unwrap();
        tx.commit().unwrap();
        assert_eq!(store.originals().unwrap(), []);
        assert_eq!(store.hmi_originals().unwrap(), []);
    }

    /// A document is an original of its own kind, one per name: the same
    /// name again is refused, or with `replace` the earlier one makes way.
    #[test]
    fn a_document_is_kept_once_per_name_and_replaced_only_when_asked() {
        let mut store = Store::in_memory().unwrap();
        assert_eq!(store.documents().unwrap(), []);
        let (id, replaced) = store
            .add_document("a.txt", Path::new("/in/a.txt"), b"one", false)
            .unwrap();
        assert!(!replaced && id > 0);
        store
            .add_document("b.txt", Path::new("/in/b.txt"), b"two", false)
            .unwrap();
        let names = |store: &Store| {
            store
                .documents()
                .unwrap()
                .into_iter()
                .map(|d| d.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&store), ["a.txt", "b.txt"]);
        assert!(matches!(
            store.add_document("a.txt", Path::new("/in/a.txt"), b"new", false),
            Err(Error::DocumentExists(name)) if name == "a.txt"
        ));
        assert_eq!(names(&store), ["a.txt", "b.txt"]);
        let (id, replaced) = store
            .add_document("a.txt", Path::new("/in/a.txt"), b"new", true)
            .unwrap();
        assert!(replaced);
        let docs = store.documents().unwrap();
        assert_eq!(
            docs.iter()
                .map(|d| (d.name.as_str(), d.bytes.as_slice()))
                .collect::<Vec<_>>(),
            [("b.txt", &b"two"[..]), ("a.txt", &b"new"[..])]
        );
        // the name is the file's own and stays as it came
        assert_eq!(docs[1].id, id);
        assert_eq!(docs[1].imported_from, "/in/a.txt");
        // a document is no project and no IO list
        assert!(store.step7_files().unwrap().is_none());
        assert_eq!(store.io_lists().unwrap(), []);
        assert_eq!(
            store
                .originals()
                .unwrap()
                .iter()
                .map(|o| o.kind)
                .collect::<Vec<_>>(),
            [OriginalKind::Document, OriginalKind::Document]
        );
    }

    /// A project written at schema 2 (names without `superseded_by`) opens:
    /// its names read back, and a proposal of it can be withdrawn.
    #[test]
    fn a_schema_2_project_is_upgraded_on_open() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(CREATE).unwrap();
        conn.execute_batch(UPGRADES[0]).unwrap();
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '2');
             INSERT INTO name (program, block, var, name, source, status)
             VALUES ('00000001', 'FB10', 'STAT3', 'speed', 'agent', 'proposed');",
        )
        .unwrap();
        let mut store = Store::checked(conn, Path::new("old.sclb")).unwrap();
        let rows = store.names(None).unwrap();
        assert_eq!(
            (
                rows.len(),
                rows[0].superseded_by,
                rows[0].data_type.as_str()
            ),
            (1, None, "")
        );
        let row = store.withdraw(rows[0].id, NameSource::Agent).unwrap();
        assert_eq!(row.status, NameStatus::Withdrawn);
        let schema: String = store
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(schema, SCHEMA.to_string());
    }

    /// Commands started at once on a schema-2 file: each opens it, one
    /// upgrades it, the others wait for the lock and find it done.
    #[test]
    fn concurrent_opens_upgrade_once() {
        let path = std::env::temp_dir().join(format!(
            "sclbench-db-concurrent-{}.sclb",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(CREATE).unwrap();
        conn.execute_batch(UPGRADES[0]).unwrap();
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '2');",
        )
        .unwrap();
        drop(conn);
        let start = std::sync::Arc::new(std::sync::Barrier::new(8));
        let opens: Vec<_> = (0..8)
            .map(|_| {
                let (path, start) = (path.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    Store::open(&path).map(|_| ()).map_err(|e| e.to_string())
                })
            })
            .collect();
        for open in opens {
            assert_eq!(open.join().unwrap(), Ok(()));
        }
        let store = Store::open(&path).unwrap();
        let schema: String = store
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(schema, SCHEMA.to_string());
        assert_eq!(store.names(None).unwrap().len(), 0);
        drop(store);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_schema_7_project_is_upgraded_on_open() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(CREATE).unwrap();
        for step in &UPGRADES[..6] {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '7');",
        )
        .unwrap();
        let mut store = Store::checked(conn, Path::new("old7.sclb")).unwrap();
        let schema: String = store
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(schema, SCHEMA.to_string());
        store
            .set_merge_decision(&NewMergeDecision {
                folder: "00000001",
                block: "FB10",
                choice: MergeChoice::Offline,
                reason: "tested",
                offline_hash: "aa",
                upload_hash: "bb",
            })
            .unwrap();
        assert_eq!(store.merge_decisions(Some("00000001")).unwrap().len(), 1);
    }

    #[test]
    fn a_schema_8_project_gets_the_edits_table() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(CREATE).unwrap();
        for step in &UPGRADES[..7] {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '8');",
        )
        .unwrap();
        let mut store = Store::checked(conn, Path::new("old8.sclb")).unwrap();
        store
            .add_edit(&NewEdit {
                folder: "00000001",
                block: "FC5",
                text: Some("FUNCTION FC5 : VOID\nBEGIN\nEND_FUNCTION\n"),
                base: "h",
                note: "",
            })
            .unwrap();
        assert_eq!(store.edits(None, Rows::InForce).unwrap().len(), 1);
    }

    #[test]
    fn offline_project_import_and_replace() {
        let mut store = Store::in_memory().unwrap();
        let upl = BTreeMap::from([("a.s7p".to_owned(), vec![1])]);
        let off1 = BTreeMap::from([("b.s7p".to_owned(), vec![2])]);
        let off2 = BTreeMap::from([("b.s7p".to_owned(), vec![3])]);
        store.import_step7(Path::new("/upl"), &upl).unwrap();
        let (_, rep1) = store
            .import_step7_offline(Path::new("/off1"), &off1, false)
            .unwrap();
        assert!(!rep1);
        assert!(matches!(
            store.import_step7_offline(Path::new("/off2"), &off2, false),
            Err(Error::AlreadyImported(OriginalKind::Step7Offline))
        ));
        let (_, rep2) = store
            .import_step7_offline(Path::new("/off2"), &off2, true)
            .unwrap();
        assert!(rep2);
        assert_eq!(store.step7_files().unwrap(), Some(upl));
        assert_eq!(store.step7_offline_files().unwrap(), Some(off2));
    }

    #[test]
    fn merge_decision_set_update_unset_logs_history() {
        let mut store = Store::in_memory().unwrap();
        store
            .set_merge_decision(&NewMergeDecision {
                folder: "00000001",
                block: "FC1",
                choice: MergeChoice::Offline,
                reason: "first",
                offline_hash: "11",
                upload_hash: "22",
            })
            .unwrap();
        store
            .set_merge_decision(&NewMergeDecision {
                folder: "00000001",
                block: "FC1",
                choice: MergeChoice::Upload,
                reason: "second",
                offline_hash: "11",
                upload_hash: "22",
            })
            .unwrap();
        let rows = store.merge_decisions(None).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].choice, MergeChoice::Upload);
        assert_eq!(rows[0].reason, "second");
        assert!(store.unset_merge_decision("00000001", "FC1").unwrap());
        assert!(!store.unset_merge_decision("00000001", "FC1").unwrap());
        assert!(store.merge_decisions(None).unwrap().is_empty());
        let hist = store.history(10).unwrap();
        assert!(hist.iter().any(|h| h.action == "merge-set"));
        assert!(hist.iter().any(|h| h.action == "merge-unset"));
    }

    #[test]
    fn a_schema_9_project_gets_the_accept_decisions_table() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(CREATE).unwrap();
        for step in &UPGRADES[..8] {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '9');",
        )
        .unwrap();
        let mut store = Store::checked(conn, Path::new("old9.sclb")).unwrap();
        let decision = AcceptDecision {
            folder: "00000001".into(),
            block: "FC5".into(),
            original_hash: "aa".into(),
            new_hash: "bb".into(),
            hash_version: 1,
            fields: "MC5CODE".into(),
            original_code: "L 1".into(),
            new_code: "L 2".into(),
            detail: "differs MC5CODE".into(),
            reason: "tested".into(),
            decided_by: "user".into(),
            decided_at: String::new(),
        };
        store.set_accept_decision(&decision).unwrap();
        let saved = store.accept_decision("00000001", "FC5").unwrap().unwrap();
        assert_eq!(saved.new_code, "L 2");
        assert_eq!(saved.reason, "tested");
        assert_eq!(saved.hash_version, 1);
        assert_eq!(saved.fields, "MC5CODE");
        assert!(!saved.decided_at.is_empty());
        assert!(store.unset_accept_decision("00000001", "FC5").unwrap());
        assert!(!store.unset_accept_decision("00000001", "FC5").unwrap());
    }

    #[test]
    fn a_schema_10_project_gets_the_keep_original_table() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(CREATE).unwrap();
        for step in &UPGRADES[..9] {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '10');",
        )
        .unwrap();
        let mut store = Store::checked(conn, Path::new("old10.sclb")).unwrap();
        // existing schema-10 data stays: a set acceptance is still there
        store
            .set_accept_decision(&AcceptDecision {
                folder: "00000001".into(),
                block: "FC5".into(),
                original_hash: "aa".into(),
                new_hash: "bb".into(),
                hash_version: 1,
                fields: "MC5CODE".into(),
                original_code: "L 1".into(),
                new_code: "L 2".into(),
                detail: "differs".into(),
                reason: "tested".into(),
                decided_by: "user".into(),
                decided_at: String::new(),
            })
            .unwrap();
        let kept = KeepDecision {
            folder: "00000001".into(),
            block: "FB10".into(),
            content_hash: "hash".into(),
            hash_version: 1,
            reason: "keep".into(),
            kept_by: "user".into(),
            kept_at: String::new(),
        };
        store.set_keep_decision(&kept).unwrap();
        let saved = store.keep_decision("00000001", "FB10").unwrap().unwrap();
        assert_eq!(saved.content_hash, "hash");
        assert_eq!(saved.reason, "keep");
        assert_eq!(saved.hash_version, 1);
        assert!(!saved.kept_at.is_empty());
        assert_eq!(store.keep_decisions().unwrap().len(), 1);
        assert!(store.keep_decision("00000001", "FC5").unwrap().is_none());
        assert!(store.accept_decision("00000001", "FC5").unwrap().is_some());
        assert!(store.unset_keep_decision("00000001", "FB10").unwrap());
        assert!(!store.unset_keep_decision("00000001", "FB10").unwrap());
        let restored = KeepDecision {
            reason: "kept as it was".into(),
            kept_by: "alice".into(),
            kept_at: "2020-01-02T03:04:05Z".into(),
            ..kept
        };
        store.restore_keep_decision(&restored).unwrap();
        assert_eq!(
            store.keep_decision("00000001", "FB10").unwrap().unwrap(),
            restored
        );
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(CREATE).unwrap();
        for step in &UPGRADES {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '12');",
        )
        .unwrap();
        assert!(matches!(
            Store::checked(conn, Path::new("new12.sclb")),
            Err(Error::NotAProject { .. })
        ));
    }

    #[test]
    fn unknown_merge_choice_is_an_error() {
        let store = Store::in_memory().unwrap();
        store
            .conn
            .execute(
                "INSERT INTO merge_decision (folder, block, choice, offline_hash, upload_hash)
                 VALUES ('00000001', 'FB10', 'future', 'aa', 'bb')",
                [],
            )
            .unwrap();
        assert!(matches!(
            store.merge_decisions(None),
            Err(Error::UnknownMergeChoice { .. })
        ));
    }
    #[test]
    fn read_only_open_reads_an_older_schema_and_leaves_it_alone() {
        let path = std::env::temp_dir().join(format!(
            "sclbench-db-readonly-old-{}.sclb",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(CREATE).unwrap();
            conn.execute_batch(
                "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '10');
                 INSERT INTO original (id, kind, imported_from) VALUES (7, 'hmi-panel', '/in/Panel.fwx');
                 INSERT INTO original_file (original, path, bytes) VALUES (7, 'Panel', x'010203');",
            )
            .unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        let store = Store::open_read_only(&path).unwrap();
        assert_eq!(store.hmi_originals().unwrap().len(), 1);
        drop(store);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let conn =
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let schema: String = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(schema, "10");
        drop(conn);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn read_only_open_refuses_a_schema_this_version_cannot_read() {
        let path = std::env::temp_dir().join(format!(
            "sclbench-db-readonly-new-{}.sclb",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(CREATE).unwrap();
            conn.execute_batch(
                "INSERT INTO meta (key, value) VALUES ('format', 'sclbench project'), ('schema', '12');",
            )
            .unwrap();
        }
        let error = match Store::open_read_only(&path) {
            Ok(_) => panic!("schema 12 must be refused"),
            Err(error) => error,
        };
        assert!(
            matches!(&error, Error::NotAProject { why, .. } if why.contains("schema 12 (this version reads 1 to 11)")),
            "{error}"
        );
        std::fs::remove_file(&path).unwrap();
    }
}
