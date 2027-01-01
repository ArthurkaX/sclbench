//! Separate format marker so older Classic writers also fail closed.
//! Large disk images exceed SQLite's single-value limit.
use super::{BUSY_TIMEOUT, Document, Error, SCHEMA, Store, add_document_in, documents_in};
use rusqlite::{Connection, OpenFlags, params};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

pub(super) const FORMAT: &str = "sclbench S7-1500 card";
pub const REFUSAL: &str =
    "S7-1500 card project: only status, export, docs and build --target tia are supported";
pub struct CardStore(Connection);

impl CardStore {
    pub fn open(path: &Path) -> Result<Option<Self>, Error> {
        Self::open_with(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
    }

    pub fn open_read_write(path: &Path) -> Result<Option<Self>, Error> {
        Self::open_with(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
    }

    fn open_with(path: &Path, flags: OpenFlags) -> Result<Option<Self>, Error> {
        if !path.is_file() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(path, flags)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        let header = conn.query_row("SELECT value FROM meta WHERE key='format'", [], |row| {
            row.get::<_, String>(0)
        });
        if !matches!(header.as_deref(), Ok(FORMAT)) {
            return Ok(None);
        }
        let schema: String =
            conn.query_row("SELECT value FROM meta WHERE key='schema'", [], |r| {
                r.get(0)
            })?;
        if !schema
            .parse::<i64>()
            .is_ok_and(|n| (11..=SCHEMA).contains(&n))
        {
            return Err(Error::NotAProject {
                path: path.to_owned(),
                why: format!("unsupported S7-1500 card schema {schema}"),
            });
        }
        Ok(Some(Self(conn)))
    }

    /// The plant's documents kept in this card project, oldest first.
    pub fn documents(&self) -> Result<Vec<Document>, Error> {
        documents_in(&self.0)
    }

    /// Keeps a plant document in this card project using the same rules and
    /// tables as a STEP 7 Classic project.
    pub fn add_document(
        &mut self,
        name: &str,
        from: &Path,
        bytes: &[u8],
        replace: bool,
    ) -> Result<(i64, bool), Error> {
        add_document_in(&mut self.0, name, from, bytes, replace)
    }

    /// The caller owns a fresh temporary file until validation succeeds.
    pub fn write(
        path: &Path,
        source: &Path,
        files: &[(String, std::path::PathBuf)],
        prefix: &str,
    ) -> io::Result<()> {
        let mut store = Store::init(Connection::open(path).map_err(io::Error::other)?)
            .map_err(io::Error::other)?;
        let tx = store.conn.transaction().map_err(io::Error::other)?;
        let kind = if source.is_file() {
            "card-image"
        } else {
            "card-folder"
        };
        tx.execute("UPDATE meta SET value=? WHERE key='format'", [FORMAT])
            .map_err(io::Error::other)?;
        tx.execute(
            "INSERT INTO original(id,kind,imported_from) VALUES(1,?,?)",
            params![kind, source.to_string_lossy()],
        )
        .map_err(io::Error::other)?;
        tx.execute_batch(
            "CREATE TABLE card_chunk (
                path TEXT, part INTEGER, bytes BLOB NOT NULL,
                PRIMARY KEY(path,part)
            ) WITHOUT ROWID;
            INSERT INTO history(source,action,detail) VALUES('user','import','S7-1500 card');",
        )
        .map_err(io::Error::other)?;
        tx.execute("INSERT INTO meta VALUES('oms-prefix',?)", [prefix])
            .map_err(io::Error::other)?;
        let mut buffer = Vec::with_capacity(CHUNK as usize);
        for (name, file) in files {
            let mut input = File::open(file)?;
            for part in 0i64.. {
                buffer.clear();
                let n = input.by_ref().take(CHUNK).read_to_end(&mut buffer)?;
                if n == 0 && part > 0 {
                    break;
                }
                tx.execute(
                    "INSERT INTO card_chunk VALUES(?,?,?)",
                    params![name, part, &buffer[..n]],
                )
                .map_err(io::Error::other)?;
                if n == 0 {
                    break;
                }
            }
        }
        tx.commit().map_err(io::Error::other)
    }

    pub fn prefix(&self) -> rusqlite::Result<String> {
        self.0
            .query_row("SELECT value FROM meta WHERE key='oms-prefix'", [], |r| {
                r.get(0)
            })
    }
    pub fn original(&self) -> rusqlite::Result<(String, String)> {
        self.0.query_row(
            "SELECT kind, imported_from FROM original WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    pub fn files(&self) -> rusqlite::Result<Vec<(String, u64)>> {
        self.0
            .prepare("SELECT path,sum(length(bytes)) FROM card_chunk GROUP BY path ORDER BY path")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    pub fn file(&self, path: &str, size: u64) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut stmt = self
            .0
            .prepare("SELECT bytes FROM card_chunk WHERE path=? ORDER BY part")
            .map_err(io::Error::other)?;
        let mut rows = stmt.query([path]).map_err(io::Error::other)?;
        while let Some(row) = rows.next().map_err(io::Error::other)? {
            bytes.extend(row.get::<_, Vec<u8>>(0).map_err(io::Error::other)?);
            if bytes.len() as u64 > size {
                return Err(io::Error::other("card file grew"));
            }
        }
        if bytes.len() as u64 != size {
            return Err(io::Error::other("short card file"));
        }
        Ok(bytes)
    }

    pub fn image(self) -> rusqlite::Result<Image> {
        let len = self.0.query_row(
            "SELECT sum(length(bytes)) FROM card_chunk WHERE path='card.img'",
            [],
            |r| r.get(0),
        )?;
        Ok(Image {
            store: self,
            len,
            pos: 0,
            cached: None,
        })
    }
}

const CHUNK: u64 = 1024 * 1024;

/// Random access for the FAT reader. Adjacent sectors share a chunk.
pub struct Image {
    store: CardStore,
    len: u64,
    pos: u64,
    cached: Option<(u64, Vec<u8>)>,
}

impl Seek for Image {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .ok_or_else(|| io::Error::other("invalid card image seek"))?;
        Ok(self.pos)
    }
}
impl Read for Image {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || out.is_empty() {
            return Ok(0);
        }
        let part = self.pos / CHUNK;
        if self.cached.as_ref().is_none_or(|(id, _)| *id != part) {
            let bytes = self
                .store
                .0
                .query_row(
                    "SELECT bytes FROM card_chunk WHERE path='card.img' AND part=?",
                    [part],
                    |r| r.get(0),
                )
                .map_err(io::Error::other)?;
            self.cached = Some((part, bytes));
        }
        let mut data = self
            .cached
            .as_ref()
            .and_then(|(_, bytes)| bytes.get((self.pos % CHUNK) as usize..))
            .ok_or_else(|| io::Error::other("short image chunk"))?;
        let n = data.read(out)?;
        self.pos += n as u64;
        Ok(n)
    }
}
