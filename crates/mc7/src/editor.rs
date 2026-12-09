//! The STL editor's own record of a code block, kept in the ADDINFO memo of
//! the declaration-text subblock (FC 5, FB 4, OB 3): every CALL statement
//! with its actuals as they were written, network by network, and the
//! symbols the block uses. A POINTER actual `MD 12` and `P#M 12.0` compile
//! to the same MC7, and so do `M 10.3` and `P#M 10.3 BOOL 1` for an ANY;
//! STEP 7 shows the one this record holds (oracle cat_call2 FC 530, 533).
//!
//! Layout (oracle runs cat_call1-4, checked against every record of an
//! offline project): the network count at 0x74, one u32 byte size per
//! network, a list of u32 ids, a list of 16-byte block references, then
//! the networks' CALL records and the symbol list `F3 .. F4`. The list holds
//! the global operands and blocks the code names and the member paths of the
//! block's own composite declarations (L, DI and FC formal entries).

use crate::datatype::{DataType, Section};
use crate::instr::{Area, BlockKind, Operand, ParamArea, TimerCounter, Width};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorRecord {
    /// The CALL statements of each network, in statement order.
    pub networks: Vec<Vec<WrittenCall>>,
    /// Global operands and blocks; never an L or DI entry, which the symbol
    /// table does not name.
    pub symbols: Vec<EditorSymbol>,
    /// Member paths of the block's own declarations.
    pub members: Vec<EditorMember>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenCall {
    /// The callee's interface time stamp when the caller was written; `None`
    /// when the record holds zeros.
    pub stamp: Option<InterfaceStamp>,
    /// Which frame of the network the record belongs to.
    pub binding: Binding,
    pub callee: Callee,
    pub parameters: Vec<WrittenParameter>,
}

/// The 6-byte interface time stamp of a block (STEP 7's `TIMESTAMP2` of its
/// interface subblocks). A caller's CALL record holds the callee's as it was
/// when the caller was written; the callee's interface is current when the
/// two are equal (oracle probes s1fci/s1fcj: callee recompiled after its
/// callers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterfaceStamp([u8; 6]);

impl InterfaceStamp {
    /// `None` for anything but 6 bytes and for all zeros (never set).
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let bytes: [u8; 6] = bytes.try_into().ok()?;
        (bytes != [0; 6]).then_some(Self(bytes))
    }

    /// The order of stamps: the days word (bytes 4..6) first, then the
    /// milliseconds of the day (bytes 0..4), both big-endian.
    pub fn order_key(self) -> (u16, u32) {
        (
            u16::from_be_bytes([self.0[4], self.0[5]]),
            u32::from_be_bytes([self.0[0], self.0[1], self.0[2], self.0[3]]),
        )
    }
}

/// The kind byte after the interface time stamp: `0x42` names the statement
/// of the frame's opening `BLD`, `0x40` names none and takes the next frame
/// tried (clean-room hypothesis Q10; corpus check in the tests' comment).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    /// `0x40`.
    Next,
    /// `0x42` and the 1-based statement number inside the network.
    Statement(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callee {
    /// `FC 5`, `SFC 46`, `FB 200 , DB 200`.
    Block {
        kind: BlockKind,
        number: u16,
        instance: Option<u16>,
    },
    /// `#inst`: a multi-instance; the record names it by its local address
    /// and holds the FB's number after the `15` type byte (oracle probe
    /// s1fc, and the records of cat_udtrec2 FB 1532, cat_minest FB 1551).
    MultiInstance { number: u16 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenParameter {
    pub formal: String,
    /// The section byte that precedes the type (see `written_parameter`).
    pub section: Section,
    /// The formal's type as the callee declares it: `POINTER`, `ANY`, a
    /// `STRUCT`, ...
    pub formal_type: DataType,
    /// `None` for the forms this reading does not take (locals, constants,
    /// blocks).
    pub actual: Option<WrittenActual>,
    /// The type of the name an absolute actual was written by, a symbol or
    /// an elementary DB member: `DB7.n` is recorded as DBW 20 of type INT
    /// and compiles to an ANY of INT 1 (oracle cat_nest3 FC 734).
    pub declared: Option<DataType>,
    /// The type and address STEP 7 recorded for a caller-local actual.
    pub local: Option<WrittenLocal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalSpace {
    Temp,
    Instance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrittenLocal {
    pub space: LocalSpace,
    pub bit_address: u16,
    pub ty: DataType,
}

/// The 31-byte descriptor of an actual in the caller's own memory: the bit
/// address at d[9..11] (little-endian), the member's type at d[17], d[26] 1
/// for a temporary and 0 for the instance (oracle cat_fbv5, cat_fbv6). The
/// other bytes are not understood (d[18..20] differ for temporaries).
fn written_local(descriptor: &[u8]) -> Option<WrittenLocal> {
    let space = match descriptor.get(26)? {
        0 => LocalSpace::Instance,
        1 => LocalSpace::Temp,
        _ => return None,
    };
    Some(WrittenLocal {
        space,
        bit_address: u16::from_le_bytes([*descriptor.get(9)?, *descriptor.get(10)?]),
        ty: DataType::from_code(*descriptor.get(17)?),
    })
}

/// An actual as the record keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenActual {
    /// An absolute operand, a pointer or an ANY constant, which STEP 7
    /// shows as written.
    Operand(Operand),
    /// A path to a composite DB member (`DB1280.s.arr[1]`), kept as the ANY
    /// of its extent and not as the path: STEP 7 shows the member that
    /// extent names, or the elementary address of a one-element extent no
    /// composite covers. The ANY constant written as such is an `Operand`
    /// and stays a constant, so the two must not share a variant.
    MemberPath(Operand),
}

/// One entry of the symbol list: an operand or a block and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSymbol {
    pub operand: Operand,
    pub name: String,
}

/// One entry of the symbol list: what it names and the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorEntry {
    Symbol(EditorSymbol),
    Member(EditorMember),
}

/// A member path of a composite declaration of the block (`t_u.st.b`) with
/// the place STEP 7 recorded it at (oracle runs cat_udtrec, cat_udtrec2). An
/// entry for a whole elementary declaration does not exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorMember {
    pub place: MemberPlace,
    /// The width of the access, from the high nibble of the kind byte.
    pub width: Width,
    /// The member's type, byte 11 of the entry.
    pub ty: DataType,
    pub name: String,
}

/// Where a member lies, by the area nibble of the kind byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberPlace {
    /// Area 7: a byte and bit of the temporaries.
    Local { byte: u16, bit: u8 },
    /// Area 6 with no pointee offset: a byte and bit of the instance. A
    /// member at bit 0 may also be the first bit of what an IN_OUT pointer
    /// at that byte reaches; only the declarations tell the two apart.
    Instance { byte: u16, bit: u8 },
    /// Area 6 with a pointee offset: the IN_OUT formal whose pointer lies at
    /// `byte` of the instance, and a bit offset inside what it reaches.
    InstancePointee { byte: u16, pointee_bit: u16 },
    /// Area b, an FC's formal: its 1-based position among the formals (IN,
    /// OUT and IN_OUT in declaration order) and a bit offset inside what its
    /// pointer reaches.
    FormalPointee { formal: u16, pointee_bit: u16 },
}

const MAGIC: [u8; 4] = [0xf7, 0xfc, 0xf7, 0xfc];
const NETWORK_COUNT: usize = 0x74;
const BLOCK_REFERENCE: usize = 16;
const CALL_HEADER: usize = 27;
/// The interface record's code of a multi-instance declaration.
const MULTI_INSTANCE: u8 = 0x15;
const MULTI_INSTANCE_COUNT: usize = 36;
const MULTI_INSTANCE_HEADER: usize = 38;
const SYMBOLS_START: u8 = 0xf3;
const SYMBOLS_END: u8 = 0xf4;

impl EditorRecord {
    /// `None` for any layout that does not add up: other STEP 7 versions
    /// write a different record, and a misread one would rename actuals.
    pub fn parse(addinfo: &[u8]) -> Option<Self> {
        if addinfo.get(..4)? != MAGIC {
            return None;
        }
        let mut reader = Reader::at(addinfo, NETWORK_COUNT);
        let count = reader.count()?;
        let sizes = (0..count)
            .map(|_| reader.count())
            .collect::<Option<Vec<_>>>()?;
        let ids = reader.count()?;
        reader.skip(ids.checked_mul(4)?)?;
        let references = reader.count()?;
        reader.skip(references.checked_mul(BLOCK_REFERENCE)?)?;
        let networks = sizes
            .into_iter()
            .map(|size| network_calls(reader.take(size)?))
            .collect::<Option<Vec<_>>>()?;
        let entries = match reader.rest() {
            [] => Vec::new(),
            [SYMBOLS_START, entries @ .., SYMBOLS_END] => symbol_list(entries)?,
            _ => return None,
        };
        let mut record = Self {
            networks,
            ..Self::default()
        };
        for entry in entries {
            match entry {
                EditorEntry::Symbol(symbol) => record.symbols.push(symbol),
                EditorEntry::Member(member) => record.members.push(member),
            }
        }
        Some(record)
    }
}

/// A network's records: each a u32 length and that many bytes.
fn network_calls(bytes: &[u8]) -> Option<Vec<WrittenCall>> {
    let mut reader = Reader::at(bytes, 0);
    let mut calls = Vec::new();
    while !reader.rest().is_empty() {
        let length = reader.count()?;
        calls.push(written_call(reader.take(length)?)?);
    }
    Some(calls)
}

/// The kind byte at 6: `0x42` is followed by the statement number, `0x40`
/// is not; a `0x40` record comes back with two filler bytes where the
/// number would be, so that every later offset is the same for both.
fn binding_of(record: &[u8]) -> Option<(Binding, Vec<u8>)> {
    match record.get(6)? {
        0x42 => {
            let statement = u16::from_le_bytes([*record.get(7)?, *record.get(8)?]);
            Some((Binding::Statement(statement), record.to_vec()))
        }
        0x40 => {
            let mut padded = record.to_vec();
            padded.splice(7..7, [0, 0]);
            Some((Binding::Next, padded))
        }
        _ => None,
    }
}

/// The callee's timestamp, `42` and the statement number, the callee kind
/// and number at 12, the instance DB at 20; then the parameter count and
/// the parameters, and one closing byte. A block call counts its
/// parameters at 25 and lists them after the 27-byte header. A
/// multi-instance (kind 0, `15` and its FB at 18 as in the interface
/// record) has a longer header: the count is a word at 36 and the list
/// starts at 38 (oracle cat_udtrec2 FB 1532 with one parameter, cat_minest
/// FB 1551 with three and FB 1552 with none).
fn written_call(record: &[u8]) -> Option<WrittenCall> {
    let (binding, record) = binding_of(record)?;
    let record = record.as_slice();
    let header = record.get(..CALL_HEADER)?;
    let number = u16::from_le_bytes([header[13], header[14]]);
    let instance = (header[20] == 0xa5).then(|| u16::from_le_bytes([header[21], header[22]]));
    let (callee, count, list) = match (header[12], header[18]) {
        (0x00, MULTI_INSTANCE) => {
            let count = record.get(MULTI_INSTANCE_COUNT..MULTI_INSTANCE_HEADER)?;
            (
                Callee::MultiInstance {
                    number: u16::from_le_bytes([header[19], header[20]]),
                },
                u16::from_le_bytes([count[0], count[1]]),
                MULTI_INSTANCE_HEADER,
            )
        }
        (kind, _) => (
            Callee::Block {
                kind: block_kind(kind)?,
                number,
                instance,
            },
            u16::from(header[25]),
            CALL_HEADER,
        ),
    };
    let mut reader = Reader::at(record, list);
    let parameters = (0..count)
        .map(|_| written_parameter(&mut reader))
        .collect::<Option<Vec<_>>>()?;
    reader.skip(1)?;
    reader.rest().is_empty().then_some(WrittenCall {
        stamp: InterfaceStamp::from_bytes(&header[..6]),
        binding,
        callee,
        parameters,
    })
}

/// The formal's name, its section and type, then the actual's descriptor:
/// 31 bytes for a local of the caller (flag at 8), 25 for anything else.
/// The type is the interface's code: 14 for a POINTER, 16 for an ANY, 11
/// for a STRUCT (oracle cat_ptrpath FC 1296, 1316, cat_nest1 FC 707).
fn written_parameter(reader: &mut Reader) -> Option<WrittenParameter> {
    let formal = reader.c_string()?;
    let (section, formal_type) = {
        let code = reader.take(2)?;
        (Section::from_code(code[0]), DataType::from_code(code[1]))
    };
    let local = *reader.rest().get(8)? == 1;
    let descriptor = reader.take(if local { 31 } else { 25 })?;
    let actual = (!local).then(|| written_actual(descriptor)).flatten();
    let declared = (!local).then(|| declared(descriptor)).flatten();
    let local = local.then(|| written_local(descriptor)).flatten();
    Some(WrittenParameter {
        formal,
        section,
        formal_type,
        actual,
        declared,
        local,
    })
}

/// The DB number at 9, the operand kind at 11, its address from 12. An
/// absolute operand carries at 16 the type of the name it was written by,
/// 0 for none: 1 for a BOOL symbol (cat_call1 FC 500), 3 for `DB3.cx` of
/// CHAR (cat_call2 FB 604), 2 and 5 for `DB7.y` and `DB7.n` (cat_nest3
/// FC 734, 735); STEP 7 shows each by its address. A composite member's
/// path is kind 0x8a with the ANY constant's layout (oracle cat_ptrpath FC
/// 1296-1300, cat_ptrpath2 FC 1333-1334: `DB1280.s.arr[1]` is `P#DB1280.DBX
/// 4.0 BYTE 8`).
fn written_actual(d: &[u8]) -> Option<WrittenActual> {
    let db = u16::from_le_bytes([d[9], d[10]]);
    let address = u16::from_le_bytes([d[12], d[13]]);
    match d[11] {
        0xca => pointer(db, &d[12..16])
            .map(|pointer| WrittenActual::Operand(Operand::PointerTo(Box::new(pointer)))),
        0xea => any_constant(db, d).map(WrittenActual::Operand),
        0x8a => any_constant(db, d).map(WrittenActual::MemberPath),
        kind => qualified(db, absolute(kind, address, d[14])?).map(WrittenActual::Operand),
    }
}

/// The area pointer at 12, the element type at 16, the count at 19.
fn any_constant(db: u16, d: &[u8]) -> Option<Operand> {
    Some(Operand::Any {
        pointer: Box::new(Operand::PointerTo(Box::new(pointer(db, &d[12..16])?))),
        ty: any_element(d[16])?,
        count: u16::from_le_bytes([d[19], d[20]]),
    })
}

/// For a pointer, an ANY constant or a member path byte 16 is the element
/// type instead.
fn declared(d: &[u8]) -> Option<DataType> {
    match (d[11], d[16]) {
        (0xca | 0xea | 0x8a, _) | (_, 0) => None,
        (_, code) => Some(DataType::from_code(code)),
    }
}

/// `P#M 10.0`, `P#DB1.DBX 2.3`: a 24-bit bit address and the area byte of
/// a parameter pointer (`ca 50 00 00 83` is P#M 10.0, cat_call2 FC 534).
fn pointer(db: u16, bytes: &[u8]) -> Option<Operand> {
    let bit_address = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]);
    let area = match ParamArea::from_code(bytes[3])? {
        ParamArea::I => Area::I,
        ParamArea::Q => Area::Q,
        ParamArea::M => Area::M,
        ParamArea::Db => Area::Db,
        ParamArea::Di => Area::Di,
        ParamArea::L => Area::L,
        ParamArea::P | ParamArea::V => return None,
    };
    let bit = Operand::Bit {
        area,
        byte: u16::try_from(bit_address >> 3).ok()?,
        bit: (bit_address & 7) as u8,
    };
    qualified(db, bit)
}

/// The DB number qualifies a DB address and must be 0 elsewhere.
fn qualified(db: u16, operand: Operand) -> Option<Operand> {
    let in_db = matches!(
        operand,
        Operand::Bit { area: Area::Db, .. } | Operand::Cell { area: Area::Db, .. }
    );
    match (db, in_db) {
        (0, _) => Some(operand),
        (db, true) => Some(Operand::Qualified {
            db,
            inner: Box::new(operand),
        }),
        (_, false) => None,
    }
}

/// The operand kind byte, shared with the symbol list: the high nibble is
/// the width (2 bit, 4 byte, 6 word, 8 dword), the low nibble the area
/// (2 I, 3 Q, 4 M, 5 DB, 6 DI, 7 L); 08 and 09 a timer and a counter
/// (cat_call2: 24 M 1.0, 44 MB 10, 84 MD 12, 25 DB1.DBX 2.3, 27 L 20.1).
/// The peripheral has a nibble pair of its own, the width code plus one and
/// area 7 for inputs, 8 for outputs: 57 `PIB`, 77 `PIW`, 97 `PID`, 58
/// `PQB`, 78 `PQW`, 98 `PQD` (oracle cat_call2 FC 530, cat_call_p1 FC 910,
/// 914, 916).
fn absolute(kind: u8, address: u16, bit: u8) -> Option<Operand> {
    let timer_counter = |kind| Operand::TimerCounter {
        kind,
        number: address,
    };
    let (area, code) = match (kind >> 4, kind & 0x0f) {
        (0x5 | 0x7 | 0x9, 0x7) => (Area::Pi, (kind >> 4) - 1),
        (0x5 | 0x7 | 0x9, 0x8) => (Area::Pq, (kind >> 4) - 1),
        (code, 0x2) => (Area::I, code),
        (code, 0x3) => (Area::Q, code),
        (code, 0x4) => (Area::M, code),
        (code, 0x5) => (Area::Db, code),
        (code, 0x6) => (Area::Di, code),
        (code, 0x7) => (Area::L, code),
        (0x0, 0x8) => return Some(timer_counter(TimerCounter::Timer)),
        (0x0, 0x9) => return Some(timer_counter(TimerCounter::Counter)),
        _ => return None,
    };
    let width = match code {
        0x2 if bit <= 7 => {
            return Some(Operand::Bit {
                area,
                byte: address,
                bit,
            });
        }
        0x4 => Width::Byte,
        0x6 => Width::Word,
        0x8 => Width::Dword,
        _ => return None,
    };
    (bit == 0).then_some(Operand::Cell {
        area,
        width,
        offset: address,
    })
}

/// The element types of an ANY constant this reading takes.
fn any_element(code: u8) -> Option<DataType> {
    let ty = DataType::from_code(code);
    matches!(
        ty,
        DataType::Bool
            | DataType::Byte
            | DataType::Char
            | DataType::Word
            | DataType::Int
            | DataType::DWord
            | DataType::DInt
            | DataType::Real
    )
    .then_some(ty)
}

fn block_kind(code: u8) -> Option<BlockKind> {
    Some(match code {
        0xa5 => BlockKind::Db,
        0xac => BlockKind::Fc,
        0xad => BlockKind::Fb,
        0xae => BlockKind::Sfc,
        0xaf => BlockKind::Sfb,
        _ => return None,
    })
}

/// Entries of 14 bytes and a NUL-terminated name: the pointee bit offset at
/// 0 (LE), the operand kind at 2, the address or block number at 3, the bit
/// or an FC formal's index at 5, the type at 11 (`22 00 00 01` "Sorting
/// switch" I 0.1, `ae 2e 00` "STP" SFC 46). An entry of area 7, 6 or b names
/// a member of the block's own declarations.
fn symbol_list(bytes: &[u8]) -> Option<Vec<EditorEntry>> {
    let mut reader = Reader::at(bytes, 0);
    let mut entries = Vec::new();
    while !reader.rest().is_empty() {
        let entry = reader.take(14)?;
        let name = reader.c_string()?;
        entries.extend(entry_of(entry, name));
    }
    Some(entries)
}

/// What one entry is; `None` for an entry whose fields do not fit its area.
fn entry_of(entry: &[u8], name: String) -> Option<EditorEntry> {
    let kind = entry[2];
    let address = u16::from_le_bytes([entry[3], entry[4]]);
    let (width, area) = (kind >> 4, kind & 0x0f);
    // The peripheral shares area 7 and 8 with other widths, so L and DI
    // members take the widths of bit, byte, word and double word only.
    if let (Some(width), 0x6 | 0x7 | 0xb) = (member_width(width), area) {
        let place = member_place(entry, area, width, address)?;
        let ty = DataType::from_code(entry[11]);
        return Some(EditorEntry::Member(EditorMember {
            place,
            width,
            ty,
            name,
        }));
    }
    let operand = match block_kind(kind) {
        Some(kind) => Operand::Block {
            kind,
            number: address,
        },
        None => absolute(kind, address, entry[5])?,
    };
    Some(EditorEntry::Symbol(EditorSymbol { operand, name }))
}

fn member_width(code: u8) -> Option<Width> {
    Some(match code {
        0x2 => Width::Bit,
        0x4 => Width::Byte,
        0x6 => Width::Word,
        0x8 => Width::Dword,
        _ => return None,
    })
}

/// The place by area (cat_udtrec FC 1510, FB 1520, cat_udtrec2 FC 1530,
/// FB 1531). A bit lies in byte 5 for a BOOL in L or DI and in the pointee
/// offset behind a pointer; any other width starts on a byte. An FC formal's
/// position is written like a bit address: bytes 3..4 count eights and byte 5
/// the rest, so the eighth formal is `01 00 00` (oracle run cat_udtrec3
/// FC 1540: formals 9, 12 and 21, RET_VAL counted first among the outputs).
fn member_place(entry: &[u8], area: u8, width: Width, address: u16) -> Option<MemberPlace> {
    let pointee_bit = u16::from_le_bytes([entry[0], entry[1]]);
    let bit = entry[5];
    let bit_fits = |bit: u16| match width {
        Width::Bit => bit <= 7,
        _ => bit == 0,
    };
    let pointee_fits = match width {
        Width::Bit => true,
        _ => pointee_bit.is_multiple_of(8),
    };
    match area {
        0x7 if pointee_bit == 0 && bit_fits(u16::from(bit)) => {
            Some(MemberPlace::Local { byte: address, bit })
        }
        0x6 if pointee_bit == 0 && bit_fits(u16::from(bit)) => {
            Some(MemberPlace::Instance { byte: address, bit })
        }
        0x6 if bit == 0 && pointee_fits => Some(MemberPlace::InstancePointee {
            byte: address,
            pointee_bit,
        }),
        0xb if bit <= 7 && pointee_fits => {
            let formal = address.checked_mul(8)?.checked_add(u16::from(bit))?;
            (formal >= 1).then_some(MemberPlace::FormalPointee {
                formal,
                pointee_bit,
            })
        }
        _ => None,
    }
}

/// A bounds-checked little-endian reader.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn at(bytes: &'a [u8], at: usize) -> Self {
        Self { bytes, at }
    }

    fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.at..).unwrap_or_default()
    }

    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let taken = self.rest().get(..length)?;
        self.at += length;
        Some(taken)
    }

    fn skip(&mut self, length: usize) -> Option<()> {
        self.take(length).map(|_| ())
    }

    fn count(&mut self) -> Option<usize> {
        let bytes = self.take(4)?;
        usize::try_from(u32::from_le_bytes(bytes.try_into().ok()?)).ok()
    }

    fn c_string(&mut self) -> Option<String> {
        let length = self.rest().iter().position(|byte| *byte == 0)?;
        let text = String::from_utf8_lossy(self.take(length)?).into_owned();
        self.skip(1)?;
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::hex;

    /// Records of oracle cat_call2: FC 533 network 6 calls FC 143 with
    /// `x := MD 12` for its POINTER, FC 530 network 8 calls FC 140 with
    /// `x := P#M 10.3 BOOL 1` for its ANY.
    const FC533_N6: &str = "02e8a7ae3d1e420100000000ac8f0000000000000000000000010078000114
        0000000000000000000000840c00000000000000000300000000";
    const FC530_N8: &str = "02e885ce3d1e420100000000ac8c0000000000000000000000010078000116
        0000000000000000000000ea5300008301000001000300000000";

    fn addinfo(networks: &[&[&str]], symbols: &str) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.resize(NETWORK_COUNT, 0);
        let records = networks
            .iter()
            .map(|calls| {
                calls
                    .iter()
                    .flat_map(|call| {
                        let record = hex(call);
                        let length = u32::try_from(record.len()).unwrap().to_le_bytes();
                        length.into_iter().chain(record)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let count = u32::try_from(networks.len()).unwrap();
        bytes.extend(count.to_le_bytes());
        for network in &records {
            bytes.extend(u32::try_from(network.len()).unwrap().to_le_bytes());
        }
        // One id (0x1f), no block references.
        bytes.extend(hex("01000000 1f000000 00000000"));
        bytes.extend(records.concat());
        bytes.extend(hex(symbols));
        bytes
    }

    fn written_text(actual: &WrittenActual) -> String {
        match actual {
            WrittenActual::Operand(operand) => operand.to_string(),
            WrittenActual::MemberPath(any) => format!("path {any}"),
        }
    }

    #[test]
    fn reads_the_calls_of_each_network_and_the_symbol_list() {
        // The symbol list of oracle cat_call1 FC 500 and cat_tcb2 FC 632.
        let symbols = "f3 0000 22 0000 01 0000000000 01 0000 536f7274696e6720737769746368 00
            0000 ae 2e00 00 0000000000 21 2e00 535450 00 f4";
        let record = EditorRecord::parse(&addinfo(&[&[FC533_N6], &[], &[FC530_N8]], symbols))
            .expect("record");
        let calls = record
            .networks
            .iter()
            .map(|calls| {
                calls
                    .iter()
                    .map(|call| {
                        let actuals = call.parameters.iter().map(|parameter| {
                            let actual = parameter.actual.as_ref().map(written_text);
                            let (formal, ty) = (&parameter.formal, parameter.formal_type);
                            format!("{formal} {ty:?} := {}", actual.unwrap_or_default())
                        });
                        format!(
                            "{:?} {}",
                            call.callee,
                            actuals.collect::<Vec<_>>().join(", ")
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            calls,
            [
                vec!["Block { kind: Fc, number: 143, instance: None } x Pointer := MD 12"],
                vec![],
                vec!["Block { kind: Fc, number: 140, instance: None } x Any := P#M 10.3 BOOL 1"],
            ]
        );
        let symbols = record
            .symbols
            .iter()
            .map(|symbol| format!("{} {}", symbol.operand, symbol.name))
            .collect::<Vec<_>>();
        assert_eq!(symbols, ["I 0.1 Sorting switch", "SFC 46 STP"]);
    }

    /// `CALL #inst` records: oracle cat_udtrec2 FB 1532 (`inst : FB 1531`,
    /// `u_out` written), cat_minest FB 1551 (`inner : FB 1550` with three
    /// actuals) and FB 1552 (`mid : FB 1551` with none).
    #[test]
    fn a_multi_instance_call_counts_its_parameters_after_a_longer_header() {
        let rows: [(&str, u16, &[&str]); 3] = [
            (
                "01a9986c3d1f42010001000000000000000015fb055001000025000000000000
                000000000100755f6f757400021fdc0500000000000000000000000000000000
                0000000000000000",
                1531,
                &["u_out"],
            ),
            (
                "01e3897d3d1f420100011000000000000000150e066000000008000000000000
                000000000300695f780001010000010000000000017000000000000000010e06
                0100000001000008000000695f77000105000001000000000001000000000000
                0000050000100000000100000a000000715f7700020500000100000000000000
                00000000000000000000000000000000",
                1550,
                &["i_x", "i_w", "q_w"],
            ),
            (
                "01e392573d1f420100011000000000000000150f06710000000a000000000000
                00000000000000",
                1551,
                &[],
            ),
        ];
        for (record, number, formals) in rows {
            let call = written_call(&hex(record)).expect("call");
            assert_eq!(call.callee, Callee::MultiInstance { number });
            let written: Vec<_> = call.parameters.iter().map(|p| p.formal.as_str()).collect();
            assert_eq!(written, formals);
        }
    }

    /// Entries of the oracle runs cat_udtrec and cat_udtrec2, as the 14
    /// bytes before the name, and the entry they make. The last rows are
    /// entries whose fields do not fit their area.
    #[test]
    fn the_symbol_list_tells_members_from_global_operands() {
        let rows = [
            // Global operands and blocks.
            (
                "00 00 22 00 00 01 00 01 00 01 00 01 00 00",
                "sw",
                "I 0.1 sw",
            ),
            (
                "00 00 ae 2e 00 00 00 00 00 00 00 21 00 00",
                "STP",
                "SFC 46 STP",
            ),
            // L (cat_udtrec2 FC 1530).
            (
                "00 00 27 00 00 01 00 01 00 01 00 01 00 00",
                "t_u.st.b",
                "Local 0.1 Bit Bool t_u.st.b",
            ),
            (
                "00 00 67 0e 00 00 00 02 00 01 00 04 00 00",
                "t_s.u.w",
                "Local 14.0 Word Word t_s.u.w",
            ),
            // DI by value (cat_udtrec2 FB 1531, FB 1532).
            (
                "00 00 66 16 00 00 00 02 00 01 00 04 00 00",
                "s_arr[2].w",
                "Instance 22.0 Word Word s_arr[2].w",
            ),
            (
                "00 00 66 02 00 00 00 02 00 01 00 04 00 00",
                "inst.u_out.w",
                "Instance 2.0 Word Word inst.u_out.w",
            ),
            // DI through an IN_OUT pointer (cat_udtrec FB 1520).
            (
                "01 00 26 0a 00 00 00 01 00 01 00 01 00 00",
                "u_io.st.b",
                "InstancePointee 10+1 Bit Bool u_io.st.b",
            ),
            (
                "30 00 86 0a 00 00 00 04 00 01 00 08 00 00",
                "u_io.sub.r",
                "InstancePointee 10+48 Dword Real u_io.sub.r",
            ),
            // FC formals (cat_udtrec FC 1510, cat_udtrec2 FC 1530).
            (
                "01 00 2b 00 00 01 00 01 00 01 00 01 00 00",
                "u_in.st.b",
                "FormalPointee 1+1 Bit Bool u_in.st.b",
            ),
            (
                "30 00 8b 00 00 03 00 04 00 01 00 08 00 00",
                "u_io.sub.r",
                "FormalPointee 3+48 Dword Real u_io.sub.r",
            ),
            (
                "20 00 6b 00 00 01 00 02 00 01 00 05 00 00",
                "u_out.sub.i",
                "FormalPointee 1+32 Word Int u_out.sub.i",
            ),
            // The position counts eights in bytes 3..4 (cat_udtrec3 FC
            // 1540: eight INT inputs, then u_a, RET_VAL, q, u_b, eight INT
            // IN_OUTs, u_c).
            (
                "01 00 2b 01 00 01 00 01 00 01 00 01 00 00",
                "u_a.st.b",
                "FormalPointee 9+1 Bit Bool u_a.st.b",
            ),
            (
                "00 00 2b 01 00 04 00 01 00 01 00 01 00 00",
                "u_b.st.a",
                "FormalPointee 12+0 Bit Bool u_b.st.a",
            ),
            (
                "30 00 8b 02 00 05 00 04 00 01 00 08 00 00",
                "u_c.sub.r",
                "FormalPointee 21+48 Dword Real u_c.sub.r",
            ),
            // A DI entry with a bit and a pointee offset, an L bit past 7, an
            // L word at a bit, an L entry with a pointee offset, an FC
            // formal 0 and a formal with a bit past 7.
            ("01 00 26 0a 00 01 00 01 00 01 00 01 00 00", "x", ""),
            ("00 00 27 00 00 09 00 01 00 01 00 01 00 00", "x", ""),
            ("00 00 67 02 00 01 00 02 00 01 00 04 00 00", "x", ""),
            ("08 00 27 00 00 00 00 01 00 01 00 01 00 00", "x", ""),
            ("00 00 2b 00 00 00 00 01 00 01 00 01 00 00", "x", ""),
            ("00 00 2b 00 00 08 00 01 00 01 00 01 00 00", "x", ""),
        ];
        for (entry, name, expected) in rows {
            let mut bytes = hex(entry);
            bytes.extend(name.bytes().chain([0]));
            let shown = symbol_list(&bytes)
                .expect("well-formed list")
                .iter()
                .map(|entry| match entry {
                    EditorEntry::Symbol(symbol) => format!("{} {}", symbol.operand, symbol.name),
                    EditorEntry::Member(member) => {
                        let place = match member.place {
                            MemberPlace::Local { byte, bit } => format!("Local {byte}.{bit}"),
                            MemberPlace::Instance { byte, bit } => format!("Instance {byte}.{bit}"),
                            MemberPlace::InstancePointee { byte, pointee_bit } => {
                                format!("InstancePointee {byte}+{pointee_bit}")
                            }
                            MemberPlace::FormalPointee {
                                formal,
                                pointee_bit,
                            } => format!("FormalPointee {formal}+{pointee_bit}"),
                        };
                        format!("{place} {:?} {:?} {}", member.width, member.ty, member.name)
                    }
                })
                .collect::<Vec<_>>()
                .join(";");
            assert_eq!(shown, expected, "{entry}");
        }
    }

    /// An L or DI entry never reaches the symbol table: the record keeps it
    /// as a member and `symbols` holds the global operands only.
    #[test]
    fn an_l_or_di_entry_is_a_member_and_never_a_symbol() {
        let symbols = "f3 00 00 66 02 00 00 00 02 00 01 00 04 00 00 6900
            00 00 27 00 00 01 00 01 00 01 00 01 00 00 7400
            00 00 22 00 00 01 00 01 00 01 00 01 00 00 7300 f4";
        let record = EditorRecord::parse(&addinfo(&[], symbols)).expect("record");
        let names = |names: Vec<&str>| names.join(",");
        assert_eq!(
            names(record.symbols.iter().map(|s| &*s.name).collect()),
            "s"
        );
        assert_eq!(
            names(record.members.iter().map(|m| &*m.name).collect()),
            "i,t"
        );
    }

    #[test]
    fn a_record_that_does_not_add_up_is_rejected() {
        let good = addinfo(&[&[FC533_N6]], "f3 f4");
        assert!(EditorRecord::parse(&good).is_some());
        // No symbol list at all is a complete record (oracle r17_multi FB 972).
        assert!(EditorRecord::parse(&good[..good.len() - 2]).is_some());
        let mut cases = vec![
            good[..good.len() - 1].to_vec(),
            good[..good.len() - 3].to_vec(),
            [&good[..4], &[0u8; 0x80]].concat(),
        ];
        let mut wrong_magic = good.clone();
        wrong_magic[0] = 0;
        cases.push(wrong_magic);
        // A network count far past the memo (an older layout).
        let mut huge = good.clone();
        huge[NETWORK_COUNT + 2] = 0x48;
        cases.push(huge);
        for case in cases {
            assert_eq!(EditorRecord::parse(&case), None);
        }
    }

    #[test]
    fn descriptors_read_as_the_written_actual() {
        // 25-byte descriptors of oracle cat_call2, by the source's actual.
        let cases: &[(&str, Option<&str>)] = &[
            (
                "0000000000000000000000 840c 0000 00 00 0000000000000000",
                Some("MD 12"),
            ),
            (
                "0000000000000000000000 2414 0007 00 00 0000000000000000",
                Some("M 20.7"),
            ),
            (
                "0000000000000000000000 2414 0007 01 00 0000000000000000",
                Some("M 20.7"),
            ),
            (
                "0000000000000000000000 2714 0001 00 00 0000000000000000",
                Some("L 20.1"),
            ),
            (
                "0000000000000000000000 2604 0005 00 00 0000000000000000",
                Some("DIX 4.5"),
            ),
            (
                "0000000000000000000000 0805 0000 00 00 0000000003000000",
                Some("T 5"),
            ),
            (
                "0000000000000000000000 0903 0000 00 00 0000000003000000",
                Some("C 3"),
            ),
            (
                "0000000000000000000100 2502 0003 00 00 0000000000000600",
                Some("DB1.DBX 2.3"),
            ),
            (
                "0000000000000000000100 6504 0000 00 00 0000000000000000",
                Some("DB1.DBW 4"),
            ),
            (
                "0000000000000000000000 6504 0000 00 00 0000000000000000",
                Some("DBW 4"),
            ),
            // Peripheral by width code plus one and area 7 or 8 (oracle
            // cat_call2 FC 530, cat_call_p1 FC 910, 914, 916).
            (
                "0000000000000000000000 5700 0100 00 00 0000000003000000",
                Some("PIB 256"),
            ),
            (
                "0000000000000000000000 7700 0100 00 00 0000000003000000",
                Some("PIW 256"),
            ),
            (
                "0000000000000000000000 9700 0100 00 00 0000000003000000",
                Some("PID 256"),
            ),
            (
                "0000000000000000000000 5800 0100 00 00 0000000003000000",
                Some("PQB 256"),
            ),
            (
                "0000000000000000000000 7800 0100 00 00 0000000003000000",
                Some("PQW 256"),
            ),
            (
                "0000000000000000000000 9800 0100 00 00 0000000003000000",
                Some("PQD 256"),
            ),
            (
                "0000000000000000000000 ca50 0000 83 14 0000000003000000",
                Some("P#M 10.0"),
            ),
            (
                "0000000000000000000100 ca13 0000 84 14 0000000003000000",
                Some("P#DB1.DBX 2.3"),
            ),
            (
                "0000000000000000000000 eaa0 0000 86 02 00000400 03000000",
                Some("P#L 20.0 BYTE 4"),
            ),
            (
                "0000000000000000000100 ea00 0000 84 02 00000a00 03000000",
                Some("P#DB1.DBX 0.0 BYTE 10"),
            ),
            (
                "0000000000000000000000 ea00 0000 82 01 00000800 04000000",
                Some("P#Q 0.0 BOOL 8"),
            ),
            // An elementary DB member written by its path is its address
            // (cat_call2 FB 604 `DB3.cx`, cat_nest3 FC 734 `DB7.n`).
            (
                "0000000000000000000300 453a 0100 00 03 0000000000050000",
                Some("DB3.DBB 314"),
            ),
            (
                "0000000000000000000700 6514 0000 00 05 0000000000000000",
                Some("DB7.DBW 20"),
            ),
            // A composite member written by its path is the ANY of its
            // extent (oracle cat_ptrpath FC 1296, 1298-1300, cat_ptrpath2
            // FC 1333-1334, by their actual).
            (
                "000002000000000000 0005 8a 80000084 02 0000 0400 03000000",
                Some("path P#DB1280.DBX 16.0 BYTE 4"),
            ),
            (
                "000007000000000000 0005 8a 20000084 02 0000 0800 03000000",
                Some("path P#DB1280.DBX 4.0 BYTE 8"),
            ),
            (
                "000008000000000000 0005 8a 20000084 02 0000 1000 03000000",
                Some("path P#DB1280.DBX 4.0 BYTE 16"),
            ),
            (
                "00000c000000000000 0005 8a 10000084 02 0000 1200 03000000",
                Some("path P#DB1280.DBX 2.0 BYTE 18"),
            ),
            (
                "000002000000000000 0605 8a 40000084 02 0000 0200 03000000",
                Some("path P#DB1286.DBX 8.0 BYTE 2"),
            ),
            (
                "000007000000000000 0605 8a 20000084 02 0000 0600 03000000",
                Some("path P#DB1286.DBX 4.0 BYTE 6"),
            ),
            // A constant, a block: not taken.
            (
                "0000000000000000000000 6a10 0000 00 0c 0000000004000000",
                None,
            ),
            (
                "0000000000000000000000 a501 0000 00 00 0000000000000000",
                None,
            ),
            // A DB number beside an M address is no operand STL has.
            (
                "0000000000000000000100 840c 0000 00 00 0000000000000000",
                None,
            ),
        ];
        for (descriptor, expected) in cases {
            let bytes = hex(descriptor);
            assert_eq!(bytes.len(), 25, "{descriptor}");
            let actual = written_actual(&bytes).as_ref().map(written_text);
            assert_eq!(actual.as_deref(), *expected, "{descriptor}");
        }
    }

    #[test]
    fn byte_16_is_the_type_of_the_name_or_the_element_type() {
        let cases = [
            (
                "0000000000000000000700 6514 0000 00 05 0000000000000000",
                Some(DataType::Int),
            ),
            (
                "0000000000000000000000 840c 0000 00 00 0000000000000000",
                None,
            ),
            (
                "0000000000000000000000 ea00 0000 82 01 00000800 04000000",
                None,
            ),
            (
                "000007000000000000 0005 8a 20000084 02 0000 0800 03000000",
                None,
            ),
        ];
        for (descriptor, expected) in cases {
            assert_eq!(declared(&hex(descriptor)), expected, "{descriptor}");
        }
    }

    #[test]
    fn local_descriptors_record_space_bit_address_and_type() {
        // The non-zero bytes (index:value) of 31-byte descriptors, oracle
        // runs cat_fbv5 / cat_fbv6.
        let rows = [
            // FB 1374 p := #s_s
            (
                "2:05 8:01 9:40 17:11 20:50 24:05 27:02",
                LocalSpace::Instance,
                64,
                DataType::Struct,
            ),
            // FB 1375 p := #s_s.a
            (
                "2:01 8:01 9:40 17:05 18:2b 20:10 24:01 27:02",
                LocalSpace::Instance,
                64,
                DataType::Int,
            ),
            // FB 1374 x := #s_s.arr
            (
                "2:02 8:01 9:50 17:10 18:2b 20:40 24:02 27:06",
                LocalSpace::Instance,
                80,
                DataType::Array,
            ),
            // FB 1391 p := #s_s.a (byte 42)
            (
                "2:01 8:01 9:50 10:01 17:05 18:2b 20:10 24:01 27:04",
                LocalSpace::Instance,
                336,
                DataType::Int,
            ),
            // FB 1391 x := #t_s.arr[3]
            (
                "2:01 8:01 9:38 17:02 18:08 20:08 24:01 26:01 27:0a",
                LocalSpace::Temp,
                56,
                DataType::Byte,
            ),
            // FC 1394 p := #t_s.a
            (
                "2:01 8:01 9:10 17:05 18:5c 19:4f 20:10 24:01 26:01 27:03",
                LocalSpace::Temp,
                16,
                DataType::Int,
            ),
            // FC 1394 x := #t_w
            (
                "2:01 8:01 17:04 20:10 24:01 26:01 27:07",
                LocalSpace::Temp,
                0,
                DataType::Word,
            ),
        ];
        for (bytes, space, bit_address, ty) in rows {
            let mut descriptor = [0u8; 31];
            for pair in bytes.split(' ') {
                let (index, value) = pair.split_once(':').unwrap();
                descriptor[index.parse::<usize>().unwrap()] =
                    u8::from_str_radix(value, 16).unwrap();
            }
            let record = [b"x\0".as_slice(), &[0, 0x14], &descriptor].concat();
            let parameter = written_parameter(&mut Reader::at(&record, 0)).unwrap();
            assert_eq!(parameter.actual, None, "{bytes}");
            assert_eq!(
                parameter.local,
                Some(WrittenLocal {
                    space,
                    bit_address,
                    ty,
                }),
                "{bytes}"
            );
        }
    }

    /// The byte before the type is the formal's section: 1, 2 and 3 are the
    /// input, output and in/out parameters (checked against the callee's
    /// interface on every written call of four corpus projects).
    #[test]
    fn a_written_parameter_keeps_its_section() {
        let cases = [
            ([1, 0x01], Section::In, DataType::Bool),
            ([2, 0x05], Section::Out, DataType::Int),
            ([3, 0x16], Section::InOut, DataType::Any),
            ([9, 0x05], Section::Other(9), DataType::Int),
        ];
        for (code, section, formal_type) in cases {
            let record = [b"x\0".as_slice(), &code, &[0; 25]].concat();
            let parameter = written_parameter(&mut Reader::at(&record, 0)).unwrap();
            assert_eq!(
                (parameter.section, parameter.formal_type),
                (section, formal_type)
            );
        }
    }

    /// The kind byte after the interface time stamp (oracle probe s1 and
    /// the corpus check in `frames/written.rs`: every record of four
    /// projects is `0x42`): `0x42` carries the 1-based statement number,
    /// `0x40` none, and both give the same call after it.
    #[test]
    fn a_zero_stamp_is_none() {
        assert_eq!(InterfaceStamp::from_bytes(&[0; 6]), None);
        assert_eq!(InterfaceStamp::from_bytes(&[1; 5]), None);
    }

    #[test]
    fn a_written_call_keeps_its_binding() {
        let callee = [0, 0, 0, 0xae, 0x49, 0xfe, 0, 0];
        let rest = [
            &callee[..],
            &[0; 8],
            &[1, 0],
            b"A\0",
            &[1, 1],
            &[0; 25],
            &[0],
        ]
        .concat();
        let cases = [
            ([0x42, 28, 0].as_slice(), Some(Binding::Statement(28))),
            ([0x42, 0, 1].as_slice(), Some(Binding::Statement(256))),
            ([0x40].as_slice(), Some(Binding::Next)),
            ([0x41, 28, 0].as_slice(), None),
        ];
        for (kind, binding) in cases {
            let record = [&[1, 2, 3, 4, 5, 6][..], kind, &rest].concat();
            let call = written_call(&record);
            assert_eq!(call.as_ref().map(|call| call.binding), binding, "{kind:?}");
            if let Some(call) = call {
                assert_eq!(call.parameters.len(), 1);
                assert_eq!(call.parameters[0].formal, "A");
                // The first six bytes are the callee's interface stamp (oracle
                // probes s1fci/s1fcj); all zeros is no stamp.
                assert_eq!(call.stamp, InterfaceStamp::from_bytes(&[1, 2, 3, 4, 5, 6]));
            }
        }
    }
}
