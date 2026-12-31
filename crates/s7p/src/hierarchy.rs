//! The S7 programs of a project as SIMATIC Manager shows them: each with
//! the station and CPU it runs on, its block folder and its source folder,
//! and the sources in that folder.
//!
//! Evidence (two corpus projects, one S7-300 station with one CPU and one
//! S7-400 station with two CPUs and two programs, read against what SIMATIC
//! Manager shows of them):
//! - `hrs/S7RESOFF.DBF` lists the S7 programs (`ID`, `NAME`).
//! - A CPU is an object of some `hOmSave7/*/HOBJECT1.DBF` whose relation
//!   table holds relation 52 to an object of type 1331969: that object's id
//!   is the program's `ID`. Each object names the object it sits in
//!   (`UNITTYP`, `UNITID`: CPU in rack, rack in station); the station is the
//!   one that sits in the project itself (unit type 1122305).
//! - `hrs/linkhrs.lnk` is a file of 512-byte pages. The page of a program
//!   holds the program (type 1122308, kind 0x62), its symbol table (type
//!   1126401, kind 0x18) and its block folder (type 1138689, kind 0x1e), each
//!   as type, id, kind in three little-endian words. Pages of other objects
//!   name a program and a block folder too, but no symbol table.
//! - The source folder of a program is `s7asrcom/<ID as 8 hex digits>`: the
//!   same ids are live and deleted in `s7asrcom/S7CNTREF.DBF` as in
//!   `S7RESOFF.DBF`. Its `S7CONTAI.DBF` lists the sources (`NAME`,
//!   `FILENAME` in the folder).
//! - A recovered project can have the program id of `S7RESOFF.DBF` differ
//!   from the id its source container and its link page carry (one had a
//!   live program 2, a live source container 3 and a live block folder 6
//!   whose link page named program 3). Live programs and live source
//!   containers pair one to one in id order when their ids do not match; the
//!   source folder and the link page use the container's id.

use crate::{Dbf, Error, FileTime, Files, Project, Record, Timestamp, num, raw};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The relation from a CPU to its S7 program.
const CPU_PROGRAM_RELATION: u32 = 52;
/// The object type a CPU's program relation points at.
const PROGRAM_OBJECT: u32 = 1_331_969;
/// The unit type of the project: a station sits in it.
const PROJECT_UNIT: u32 = 1_122_305;
/// `OBJTYP` of an S7-300 station (`hOmSave7/s7hstatx`): only its id names a file there,
/// ids of other station kinds are counted on their own.
const S7_300_STATION: u32 = 1_314_969;
const LINK_PAGE: usize = 512;
/// The words before a page's first entry: its offset, a zero, the count of
/// its entries and three zeros.
const LINK_HEADER: usize = 24;

/// What an entry of the link file names, known by its type and kind words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Linked {
    Program,
    Symbols,
    Blocks,
}

impl Linked {
    const ALL: [Self; 3] = [Self::Program, Self::Symbols, Self::Blocks];

    /// The type and kind words of its entry.
    const fn words(self) -> (u32, u32) {
        match self {
            Self::Program => (0x0011_2004, 0x62),
            Self::Symbols => (0x0011_3001, 0x18),
            Self::Blocks => (0x0011_6001, 0x1e),
        }
    }
}

/// One known entry of a link page: what it names and the id of that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LinkEntry {
    linked: Linked,
    id: u32,
}

/// An object of the hardware tables by its type and id, as relations and
/// the unit an object sits in name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ObjectKey {
    kind: u32,
    id: u32,
}

/// A CPU's relation to the S7 program running on it.
struct CpuProgram {
    cpu: ObjectKey,
    program: u32,
}

/// One S7 program of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7Program {
    pub id: u32,
    pub name: Vec<u8>,
    /// The block folder, as [`crate::Folder::id`] spells it.
    pub blocks: Option<String>,
    /// The source folder, relative to the project folder.
    pub sources: Option<PathBuf>,
    pub placement: Option<Placement>,
}

/// Where a program runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub station: Vec<u8>,
    pub cpu: Vec<u8>,
}

/// One source of a program's source folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: Vec<u8>,
    /// The file, relative to the project folder.
    pub path: PathBuf,
    /// When it was created (`CRDATE1`/`CRDATE2`), in UTC.
    pub created: Option<FileTime>,
    /// When the editor last saved it (`RES03`), in local time as block
    /// time stamps are; `None` for a source never saved in the editor.
    pub saved: Option<Timestamp>,
}

impl Source {
    /// The file's extension in upper case (`SCL`, `AWL`), empty for none.
    pub fn extension(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default()
    }
}

impl Project {
    /// The live S7 programs in id order; none when the project has no
    /// program table (an oracle run's copy). A table that does not read is
    /// as good as missing: the programs are a view, not data to build from.
    pub fn programs(&self) -> Vec<S7Program> {
        let top = PathBuf::new();
        let Some(table) = read_table(&self.files, &top, &["hrs", "S7RESOFF.DBF"]) else {
            return Vec::new();
        };
        let cpus = cpus(&self.files);
        let links = self.link_pages();
        let live_folders: Vec<&str> = (self.folders.iter())
            .filter(|f| !f.deleted)
            .map(|f| f.id.as_str())
            .collect();
        let mut entries: Vec<(u32, Vec<u8>)> = live(&table)
            .map(|r| (number(r, "ID"), get_text(r, "NAME")))
            .collect();
        entries.sort_by_key(|(id, _)| *id);
        let containers = self.source_folders().unwrap_or_else(|| self.source_dirs());
        let paired = pair_containers(
            entries.iter().map(|(id, _)| *id).collect(),
            containers.keys().copied().collect(),
        );
        let live_link = |program: u32| {
            let folder = format!("{:08x}", links.get(&program)?);
            live_folders.contains(&folder.as_str()).then_some(folder)
        };
        let mut programs: Vec<S7Program> = entries
            .into_iter()
            .map(|(id, name)| {
                let object = paired.get(&id).copied();
                let sources = match object {
                    Some(object) => containers.get(&object).cloned(),
                    None => self.source_folder(id),
                };
                let link_id = object.unwrap_or(id);
                S7Program {
                    id,
                    name,
                    blocks: live_link(link_id).or_else(|| live_link(id)),
                    sources,
                    placement: cpus.get(&id).cloned(),
                }
            })
            .collect();
        // A project without the link file: one program, one block folder.
        if let ([program], [folder]) = (programs.as_mut_slice(), live_folders.as_slice())
            && program.blocks.is_none()
        {
            program.blocks = Some((*folder).to_owned());
        }
        programs
    }

    /// The sources of `program`'s source folder, in the table's order.
    pub fn sources(&self, program: &S7Program) -> Result<Vec<Source>, Error> {
        let Some(dir) = &program.sources else {
            return Ok(Vec::new());
        };
        let table = crate::table(&self.files, dir, "S7CONTAI.DBF")?;
        let mut sources = Vec::new();
        for r in live(&table) {
            let file = String::from_utf8_lossy(&get_text(r, "FILENAME"))
                .trim()
                .to_owned();
            if let Some(path) = self.files.locate(dir, &file)? {
                sources.push(Source {
                    name: get_text(r, "NAME"),
                    path,
                    created: created(r),
                    saved: saved(r),
                });
            }
        }
        Ok(sources)
    }

    /// The bytes of `source`.
    pub fn source_text(&self, source: &Source) -> Result<Vec<u8>, Error> {
        self.files.read(&source.path)
    }

    /// The project's own name: its `.s7p` file's, as SIMATIC Manager opens it.
    pub fn file_name(&self) -> Option<String> {
        let names = self.files.entries(Path::new("")).ok()?;
        names.into_iter().find_map(|name| {
            let (stem, ext) = name.rsplit_once('.')?;
            ext.eq_ignore_ascii_case("s7p").then(|| stem.to_owned())
        })
    }

    fn source_folder(&self, id: u32) -> Option<PathBuf> {
        let top = self.files.locate(Path::new(""), "s7asrcom").ok()??;
        let dir = self.files.locate(&top, &format!("{id:08x}")).ok()??;
        self.files.is_dir(&dir).then_some(dir)
    }

    /// The live source containers of `s7asrcom/S7CNTREF.DBF` whose folder
    /// exists, by their id; none when the table is missing (a fixture's
    /// folders then stand for themselves).
    fn source_folders(&self) -> Option<BTreeMap<u32, PathBuf>> {
        let top = self.files.locate(Path::new(""), "s7asrcom").ok()??;
        let table = crate::table(&self.files, &top, "S7CNTREF.DBF").ok()?;
        let mut out = BTreeMap::new();
        for r in live(&table) {
            let id = number(r, "ID");
            let dir = self.files.locate(&top, &format!("{id:08x}")).ok().flatten();
            if let Some(dir) = dir.filter(|dir| self.files.is_dir(dir)) {
                out.insert(id, dir);
            }
        }
        Some(out)
    }

    /// The numeric source folders under `s7asrcom`, for a project without
    /// the `S7CNTREF.DBF` table.
    fn source_dirs(&self) -> BTreeMap<u32, PathBuf> {
        let mut out = BTreeMap::new();
        let Ok(Some(top)) = self.files.locate(Path::new(""), "s7asrcom") else {
            return out;
        };
        for dir in self.files.subdirs(&top) {
            let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.len() == 8
                && let Ok(id) = u32::from_str_radix(name, 16)
            {
                out.insert(id, dir);
            }
        }
        out
    }

    /// Program id to block folder id, from the link file's program pages.
    fn link_pages(&self) -> BTreeMap<u32, u32> {
        let path = (self.files.locate(Path::new(""), "hrs").ok().flatten())
            .and_then(|hrs| self.files.locate(&hrs, "linkhrs.lnk").ok().flatten());
        match path.and_then(|path| self.files.read(&path).ok()) {
            Some(bytes) => program_links(&bytes),
            None => BTreeMap::new(),
        }
    }
}

/// Each program's object id: its own when a live source container has that
/// id, else the unclaimed container paired with it in id order when the
/// unpaired counts agree.
fn pair_containers(programs: Vec<u32>, containers: Vec<u32>) -> BTreeMap<u32, u32> {
    let mut unclaimed: BTreeSet<u32> = containers.into_iter().collect();
    let mut pairs = BTreeMap::new();
    let mut alone = Vec::new();
    for program in programs {
        match unclaimed.remove(&program) {
            true => {
                pairs.insert(program, program);
            }
            false => alone.push(program),
        }
    }
    if !alone.is_empty() && alone.len() == unclaimed.len() {
        for (program, container) in alone.into_iter().zip(unclaimed) {
            pairs.insert(program, container);
        }
    }
    pairs
}

/// Program id to block folder id, from the pages of `bytes` (a link file)
/// that hold a program, its symbol table and its block folder.
pub fn program_links(bytes: &[u8]) -> BTreeMap<u32, u32> {
    let mut links = BTreeMap::new();
    for page in bytes.as_chunks::<LINK_PAGE>().0.iter().skip(1) {
        let entries = link_entries(page);
        let find = |want: Linked| {
            (entries.iter())
                .find(|entry| entry.linked == want)
                .map(|entry| entry.id)
        };
        if let (Some(program), Some(_), Some(blocks)) = (
            find(Linked::Program),
            find(Linked::Symbols),
            find(Linked::Blocks),
        ) {
            links.entry(program).or_insert(blocks);
        }
    }
    links
}

/// Each known entry in a page.
fn link_entries(page: &[u8]) -> Vec<LinkEntry> {
    let word = |at: usize| {
        page.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    (LINK_HEADER..page.len().saturating_sub(8))
        .step_by(4)
        .filter_map(|at| {
            let words = (word(at)?, word(at + 8)?);
            let linked = Linked::ALL.into_iter().find(|l| l.words() == words)?;
            Some(LinkEntry {
                linked,
                id: word(at + 4)?,
            })
        })
        .collect()
}

/// An object of the hardware tables: its name and what it sits in.
struct Object {
    name: Vec<u8>,
    unit: ObjectKey,
}

struct PlacementWithId {
    station: ObjectKey,
    placement: Placement,
}

impl Project {
    /// The id of the S7-300 station owning block folder `folder`, if linked to one.
    pub(crate) fn s7_300_station_of_folder(&self, folder: &str) -> Option<u32> {
        let program = self.programs().into_iter().find(|p| {
            p.blocks
                .as_deref()
                .is_some_and(|b| b.eq_ignore_ascii_case(folder))
        })?;
        let map = cpus_with_id(&self.files);
        map.get(&program.id)
            .map(|p| p.station)
            .filter(|station| station.kind == S7_300_STATION)
            .map(|station| station.id)
    }
}

/// Program id to the station (with object id) and CPU it runs on.
fn cpus_with_id(files: &Files) -> BTreeMap<u32, PlacementWithId> {
    let Ok(Some(top)) = files.locate(Path::new(""), "hOmSave7") else {
        return BTreeMap::new();
    };
    let mut objects = BTreeMap::new();
    let mut runs = Vec::new();
    for dir in files.subdirs(&top) {
        if let Some(table) = read_table(files, &dir, &["HOBJECT1.DBF"]) {
            for r in live(&table) {
                let key = object_key(r, "OBJTYP", "ID");
                let unit = object_key(r, "UNITTYP", "UNITID");
                let name = get_text(r, "NAME");
                objects.insert(key, Object { name, unit });
            }
        }
        if let Some(table) = read_table(files, &dir, &["HRELATI1.DBF"]) {
            runs.extend(live(&table).filter_map(program_relation));
        }
    }
    runs.into_iter()
        .filter_map(|run| Some((run.program, placement_with_id(&objects, run.cpu)?)))
        .collect()
}

/// Program id to the station and CPU it runs on.
fn cpus(files: &Files) -> BTreeMap<u32, Placement> {
    cpus_with_id(files)
        .into_iter()
        .map(|(k, v)| (k, v.placement))
        .collect()
}

/// The CPU and program of a CPU's relation to its program.
fn program_relation(r: &Record) -> Option<CpuProgram> {
    let wanted =
        number(r, "RELID") == CPU_PROGRAM_RELATION && number(r, "TOBJTYP") == PROGRAM_OBJECT;
    wanted.then(|| CpuProgram {
        cpu: object_key(r, "SOBJTYP", "SOBJID"),
        program: number(r, "TOBJID"),
    })
}

/// The object a record names by its fields `kind` and `id`.
fn object_key(r: &Record, kind: &'static str, id: &'static str) -> ObjectKey {
    ObjectKey {
        kind: number(r, kind),
        id: number(r, id),
    }
}

/// The CPU `cpu` and the station it sits in, by way of its rack.
fn placement_with_id(
    objects: &BTreeMap<ObjectKey, Object>,
    cpu: ObjectKey,
) -> Option<PlacementWithId> {
    let own = objects.get(&cpu)?;
    let mut unit = own.unit;
    // a station holds a rack holds a CPU; a few more steps for a CPU in a
    // subrack, and no endless walk on a table that points in a circle
    for _ in 0..8 {
        let object = objects.get(&unit)?;
        if object.unit.kind == PROJECT_UNIT {
            return Some(PlacementWithId {
                station: unit,
                placement: Placement {
                    station: object.name.clone(),
                    cpu: own.name.clone(),
                },
            });
        }
        unit = object.unit;
    }
    None
}

/// Table `path` (directories, then the file) under `dir`, if it reads.
fn read_table(files: &Files, dir: &Path, path: &[&str]) -> Option<Dbf> {
    let (file, dirs) = path.split_last()?;
    let mut at = dir.to_path_buf();
    for name in dirs {
        at = files.locate(&at, name).ok()??;
    }
    crate::table(files, &at, file).ok()
}

fn live(table: &Dbf) -> impl Iterator<Item = &Record> {
    table.records.iter().filter(|r| !r.deleted)
}

/// A text field up to its first NUL, without the padding.
fn get_text(r: &Record, field: &str) -> Vec<u8> {
    let mut bytes = raw(r, field);
    if let Some(end) = bytes.iter().position(|b| *b == 0) {
        bytes.truncate(end);
    }
    while bytes.last().is_some_and(|b| *b == b' ') {
        bytes.pop();
    }
    bytes
}

/// A source's creation time from its two signed words.
fn created(r: &Record) -> Option<FileTime> {
    let word = |field| {
        let text = String::from_utf8_lossy(&raw(r, field)).trim().to_owned();
        text.parse::<i32>().ok()
    };
    FileTime::from_words(word("CRDATE1")?, word("CRDATE2")?)
}

/// A source's save time: blanks never decode (their milliseconds pass a
/// day), so each 6-byte slot of the field is tried and the latest one wins.
fn saved(r: &Record) -> Option<Timestamp> {
    let field = raw(r, "RES03");
    (field.as_chunks::<6>().0.iter())
        .filter_map(|slot| Timestamp::decode(slot))
        .max()
}

/// A number field; 0 for a blank or unreadable one, which matches nothing.
fn number(r: &Record, field: &'static str) -> u32 {
    num(r, field, "hierarchy", &mut Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Value;
    use std::sync::Arc;

    /// A DBF table of character fields, one row per record (`*` first marks
    /// a deleted one).
    fn dbf(fields: &[(&str, usize)], rows: &[&[&str]]) -> Vec<u8> {
        let record_len = 1 + fields.iter().map(|(_, len)| len).sum::<usize>();
        let header_len = 32 + 32 * fields.len() + 1;
        let mut b = vec![0; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        b[8..10].copy_from_slice(&(header_len as u16).to_le_bytes());
        b[10..12].copy_from_slice(&(record_len as u16).to_le_bytes());
        for (name, len) in fields {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name.as_bytes());
            f[11] = b'C';
            f[16] = *len as u8;
            b.extend(f);
        }
        b.push(0x0d);
        for row in rows {
            let (deleted, values) = match row.first() {
                Some(&"*") => (b'*', &row[1..]),
                _ => (b' ', *row),
            };
            b.push(deleted);
            for ((_, len), value) in fields.iter().zip(values) {
                b.extend(format!("{value:<len$}").as_bytes());
            }
        }
        b.push(0x1a);
        b
    }

    fn page(offset: usize, entries: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut p = vec![0u8; LINK_PAGE];
        p[0..4].copy_from_slice(&(offset as u32).to_le_bytes());
        p[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        let mut at = LINK_HEADER;
        for (kind, id, code) in entries {
            for word in [*kind, *id, *code, 2] {
                p[at..at + 4].copy_from_slice(&word.to_le_bytes());
                at += 4;
            }
            at += 8;
        }
        p
    }

    fn link_file(pages: &[&[(u32, u32, u32)]]) -> Vec<u8> {
        let mut b = vec![0u8; LINK_PAGE];
        b[..4].copy_from_slice(b"KNIL");
        for (i, entries) in pages.iter().enumerate() {
            b.extend(page((i + 1) * LINK_PAGE, entries));
        }
        b
    }

    const PROGRAM: u32 = Linked::Program.words().0;
    const SYMBOLS: u32 = Linked::Symbols.words().0;
    const BLOCKS: u32 = Linked::Blocks.words().0;

    #[test]
    fn a_program_page_holds_the_program_its_symbols_and_its_blocks() {
        let bytes = link_file(&[
            // another object's page: program and folder, no symbol table
            &[(PROGRAM, 7, 0x62), (BLOCKS, 22, 0x1e)],
            &[
                (BLOCKS, 13, 0x1e),
                (SYMBOLS, 31274, 0x18),
                (PROGRAM, 7, 0x62),
            ],
            &[
                (PROGRAM, 11, 0x62),
                (BLOCKS, 21, 0x1e),
                (SYMBOLS, 2036, 0x18),
            ],
            // the right type with another kind word is no entry
            &[(PROGRAM, 12, 0x99), (BLOCKS, 30, 0x1e), (SYMBOLS, 1, 0x18)],
        ]);
        let links = program_links(&bytes);
        assert_eq!(links, BTreeMap::from([(7, 13), (11, 21)]));
        assert!(program_links(&bytes[..100]).is_empty());
    }

    fn stored(files: Vec<(&str, Vec<u8>)>) -> Project {
        let files = files.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        Project::from_files(Files::Stored {
            label: PathBuf::from("test.sclb"),
            files: Arc::new(files),
        })
        .unwrap()
    }

    const OBJECT: &[(&str, usize)] = &[
        ("ID", 11),
        ("OBJTYP", 11),
        ("UNITID", 11),
        ("UNITTYP", 11),
        ("NAME", 40),
    ];
    const RELATION: &[(&str, usize)] = &[
        ("SOBJID", 11),
        ("SOBJTYP", 11),
        ("RELID", 11),
        ("TOBJID", 11),
        ("TOBJTYP", 11),
    ];

    /// Two programs on two CPUs of one station; a third program nowhere;
    /// two block folders linked, one left over.
    fn two_cpus() -> Vec<(&'static str, Vec<u8>)> {
        let folders = dbf(
            &[("ID", 11), ("NAME", 24)],
            &[&["13", "Blocks"], &["21", "Blocks"], &["14", "Blocks"]],
        );
        let programs = dbf(
            &[("ID", 11), ("NAME", 24)],
            &[
                &["7", "Line A"],
                &["11", "Line B"],
                &["*", "9", "Gone"],
                &["12", "Spare"],
            ],
        );
        let station = dbf(OBJECT, &[&["22", "1314970", "115", "1122305", "Station 1"]]);
        let racks = dbf(
            OBJECT,
            &[
                &["202", "1314866", "22", "1314970", "UR1"],
                &["352", "1314866", "22", "1314970", "UR2"],
            ],
        );
        let cpus = dbf(
            OBJECT,
            &[
                &["4", "2364736", "202", "1314866", "CPU A"],
                &["6", "2364736", "352", "1314866", "CPU B"],
            ],
        );
        let relations = dbf(
            RELATION,
            &[
                &["4", "2364736", "52", "7", "1331969"],
                &["4", "2364736", "16", "7", "1327361"],
                &["6", "2364736", "52", "11", "1331969"],
            ],
        );
        let sources = dbf(
            &[("ID", 11), ("NAME", 24), ("FILENAME", 12)],
            &[
                &["1", "Main", "00000001.SCL"],
                &["*", "2", "Old", "00000002.AWL"],
                &["3", "Values", "00000003.AWL"],
            ],
        );
        let link = link_file(&[
            &[(PROGRAM, 7, 0x62), (SYMBOLS, 1, 0x18), (BLOCKS, 13, 0x1e)],
            &[(PROGRAM, 11, 0x62), (SYMBOLS, 2, 0x18), (BLOCKS, 21, 0x1e)],
        ]);
        vec![
            ("Plant.s7p", Vec::new()),
            ("ombstx/offline/BSTCNTOF.DBF", folders),
            ("hrs/S7RESOFF.DBF", programs),
            ("hrs/linkhrs.lnk", link),
            ("hOmSave7/s7hstatx/HOBJECT1.DBF", station),
            ("hOmSave7/s7hss30x/HOBJECT1.DBF", racks),
            ("hOmSave7/S7HK41AX/HOBJECT1.DBF", cpus),
            ("hOmSave7/S7HK41AX/HRELATI1.DBF", relations),
            ("s7asrcom/00000007/S7CONTAI.DBF", sources),
            ("s7asrcom/00000007/00000001.SCL", b"FUNCTION FC1".to_vec()),
            ("s7asrcom/00000007/00000003.AWL", b"DATA_BLOCK DB1".to_vec()),
        ]
    }

    #[test]
    fn the_cpu_device_is_read_from_the_programs_own_s7_300_station() {
        use crate::{CpuDevice, NoCpuDevice};
        let record = b"\x00\x01\x136ES7 315-2EH14-0AB0\x04V3.2\x00".to_vec();
        let kind = |kind: &str| {
            let mut files = two_cpus();
            for (path, bytes) in &mut files {
                if path.eq_ignore_ascii_case("hOmSave7/s7hstatx/HOBJECT1.DBF") {
                    *bytes = dbf(OBJECT, &[&["22", kind, "115", "1122305", "Station 1"]]);
                } else if path.eq_ignore_ascii_case("hOmSave7/s7hss30x/HOBJECT1.DBF") {
                    *bytes = dbf(OBJECT, &[&["202", "1314866", "22", kind, "UR1"]]);
                }
            }
            files
        };
        let mut files = kind("1314969");
        assert_eq!(
            stored(files.clone()).cpu_device("0000000d").unwrap(),
            Err(NoCpuDevice::NoStationFile { station_id: 22 })
        );
        files.push(("hOmSave7/s7hstatx/22.s7h", record.clone()));
        let project = stored(files);
        assert_eq!(
            project.cpu_device("0000000d").unwrap(),
            Ok(CpuDevice {
                order_number: "6ES7 315-2EH14-0AB0".into(),
                firmware: "V3.2".into(),
            })
        );
        // a folder no program links, and a station of another kind with the same id
        assert_eq!(
            project.cpu_device("0000000e").unwrap(),
            Err(NoCpuDevice::NoStation)
        );
        let mut other = kind("1314970");
        other.push(("hOmSave7/s7hstatx/22.s7h", record));
        assert_eq!(
            stored(other).cpu_device("0000000d").unwrap(),
            Err(NoCpuDevice::NoStation)
        );
    }

    #[test]
    fn programs_sit_on_their_cpus_with_their_folders() {
        let project = stored(two_cpus());
        let programs = project.programs();
        let placed = |station: &str, cpu: &str| {
            Some(Placement {
                station: station.as_bytes().to_vec(),
                cpu: cpu.as_bytes().to_vec(),
            })
        };
        let shown: Vec<_> = programs
            .iter()
            .map(|p| {
                (
                    p.id,
                    String::from_utf8_lossy(&p.name).into_owned(),
                    p.blocks.clone(),
                    p.placement.clone(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                (
                    7,
                    "Line A".to_owned(),
                    Some("0000000d".to_owned()),
                    placed("Station 1", "CPU A")
                ),
                (
                    11,
                    "Line B".to_owned(),
                    Some("00000015".to_owned()),
                    placed("Station 1", "CPU B")
                ),
                (12, "Spare".to_owned(), None, None),
            ]
        );
        assert_eq!(
            programs[0].sources,
            Some(PathBuf::from("s7asrcom/00000007"))
        );
        assert_eq!(programs[1].sources, None);
        assert_eq!(project.file_name().as_deref(), Some("Plant"));
    }

    #[test]
    fn a_source_folder_lists_its_live_sources() {
        let project = stored(two_cpus());
        let programs = project.programs();
        let sources = project.sources(&programs[0]).unwrap();
        let names: Vec<_> = sources
            .iter()
            .map(|s| (String::from_utf8_lossy(&s.name).into_owned(), s.extension()))
            .collect();
        assert_eq!(
            names,
            [
                ("Main".to_owned(), "SCL".to_owned()),
                ("Values".to_owned(), "AWL".to_owned())
            ]
        );
        assert_eq!(project.source_text(&sources[1]).unwrap(), b"DATA_BLOCK DB1");
        assert!(project.sources(&programs[1]).unwrap().is_empty());
    }

    /// A recovered project whose program id, link page id and source
    /// container id differ: the program takes the folder and sources of its
    /// paired container.
    #[test]
    fn a_program_takes_the_folder_and_sources_of_its_paired_container() {
        let files = vec![
            ("Plant.s7p", Vec::new()),
            (
                "ombstx/offline/BSTCNTOF.DBF",
                dbf(
                    &[("ID", 11), ("NAME", 24)],
                    &[&["*", "3", "Old"], &["4", "Empty"], &["6", "Blocks"]],
                ),
            ),
            (
                "hrs/S7RESOFF.DBF",
                dbf(
                    &[("ID", 11), ("NAME", 24)],
                    &[&["*", "1", "Old"], &["2", "Plant"]],
                ),
            ),
            (
                "hrs/linkhrs.lnk",
                link_file(&[&[
                    (PROGRAM, 3, 0x62),
                    (SYMBOLS, 28618, 0x18),
                    (BLOCKS, 6, 0x1e),
                ]]),
            ),
            (
                "s7asrcom/S7CNTREF.DBF",
                dbf(
                    &[("ID", 11), ("NAME", 24)],
                    &[&["*", "1", "Old"], &["*", "2", "Old"], &["3", "Sources"]],
                ),
            ),
            (
                "s7asrcom/00000003/S7CONTAI.DBF",
                dbf(
                    &[("ID", 11), ("NAME", 24), ("FILENAME", 12)],
                    &[&["1", "Main", "00000001.SCL"]],
                ),
            ),
            ("s7asrcom/00000003/00000001.SCL", b"FUNCTION FC7".to_vec()),
        ];
        let project = stored(files);
        let programs = project.programs();
        assert_eq!(programs.len(), 1);
        let program = &programs[0];
        assert_eq!(program.id, 2);
        assert_eq!(String::from_utf8_lossy(&program.name), "Plant");
        assert_eq!(program.blocks.as_deref(), Some("00000006"));
        assert_eq!(program.sources, Some(PathBuf::from("s7asrcom/00000003")));
        let sources = project.sources(program).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(String::from_utf8_lossy(&sources[0].name), "Main");
    }

    /// A source table's record of `CRDATE1`, `CRDATE2` and `RES03` as read.
    fn times(low: &str, high: &str, res03: &[u8]) -> Record {
        let fields = [
            ("CRDATE1", Value::Number(low.as_bytes().to_vec())),
            ("CRDATE2", Value::Number(high.as_bytes().to_vec())),
            ("RES03", Value::Bytes(res03.to_vec())),
        ];
        Record {
            index: 0,
            deleted: false,
            fields: fields.map(|(k, v)| (k.to_owned(), v)).into_iter().collect(),
        }
    }

    /// The field after a save on the VM: 6 blanks, the time stamp, blanks.
    fn res03(stamp: [u8; 6]) -> Vec<u8> {
        let mut field = vec![b' '; 24];
        field[6..12].copy_from_slice(&stamp);
        field
    }

    #[test]
    fn a_source_keeps_its_creation_time() {
        let cases: &[(&str, &str, Option<i64>)] = &[
            ("0", "0", None),
            ("", "", None),
            // 2024-10-08 10:20:30 UTC
            ("-1284723968", "31136107", Some(1_728_382_830_000)),
            ("1", "0", Some(-11_644_473_600_000)),
        ];
        for (low, high, want) in cases {
            let r = times(low, high, &[b' '; 24]);
            assert_eq!(created(&r).map(FileTime::unix_ms), *want, "{low} {high}");
        }
    }

    #[test]
    fn a_source_keeps_its_save_time() {
        // day 15002 (2025-01-27), 18:00:00.000
        let stamp = [0x03, 0xdc, 0xc5, 0x00, 0x3a, 0x9a];
        let cases: &[(Vec<u8>, Option<&str>)] = &[
            (vec![b' '; 24], None),
            (Vec::new(), None),
            (res03([0; 6]), None),
            (res03(stamp), Some("2025-01-27 18:00:00")),
        ];
        for (field, want) in cases {
            let got = saved(&times("0", "0", field)).map(|t| t.to_string());
            assert_eq!(got.as_deref(), *want, "{field:02x?}");
        }
    }

    #[test]
    fn without_a_link_file_one_program_takes_the_one_folder() {
        let mut files = two_cpus();
        files.retain(|(path, _)| !path.starts_with("hrs/linkhrs"));
        files[1].1 = dbf(&[("ID", 11), ("NAME", 24)], &[&["1", "Blocks"]]);
        files[2].1 = dbf(&[("ID", 11), ("NAME", 24)], &[&["1", "Program"]]);
        let programs = stored(files.clone()).programs();
        assert_eq!(programs[0].blocks.as_deref(), Some("00000001"));
        // two programs: which folder is whose is not known
        files[2].1 = dbf(&[("ID", 11), ("NAME", 24)], &[&["1", "A"], &["2", "B"]]);
        let programs = stored(files).programs();
        assert!(programs.iter().all(|p| p.blocks.is_none()));
    }

    #[test]
    fn a_project_without_a_program_table_has_no_programs() {
        let folders = dbf(&[("ID", 11), ("NAME", 24)], &[&["1", "Blocks"]]);
        let project = stored(vec![("ombstx/offline/BSTCNTOF.DBF", folders)]);
        assert!(project.programs().is_empty());
        assert_eq!(project.file_name(), None);
    }
}
