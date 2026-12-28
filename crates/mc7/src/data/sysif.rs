//! The interfaces of the system blocks in STEP 7's Standard Library, as
//! declaration texts (`sysif.txt`, written by `tools/gen_sysif.py`). A
//! program uploaded from a CPU holds its SFCs and SFBs as stubs of one
//! subblock: the record has the sections and types of the members but no
//! names, and the call is printed with `IN0`, `OUT5`. The library's text
//! names them. The hand-written table of [`crate::calls`] (written from the
//! system function reference, checked against calls in oracle runs) goes
//! first where it has the block; this table covers the rest.

use crate::calls::{SystemFormal, system_formals};
use crate::interface::*;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!(concat!(env!("OUT_DIR"), "/sysif.txt"));

/// A table read from outside this build: the kept table on this PC or one
/// made from the user's Standard Library. Installed once before a decode.
static EXTERNAL: OnceLock<String> = OnceLock::new();

fn has_blocks(text: &str) -> bool {
    text.lines().any(|line| line.starts_with("== "))
}

/// Whether this build holds the library's table (`build.rs`: a checkout
/// without `src/sysif.txt` has none).
pub fn built_in_system_library() -> bool {
    has_blocks(TABLE)
}

/// Whether a table is in use: built in or installed from outside.
pub fn system_library_present() -> bool {
    built_in_system_library() || EXTERNAL.get().is_some_and(|text| has_blocks(text))
}

/// Installs the table read outside this crate once, before any decode. A
/// table built into this build wins and ignores the call; a second call is
/// ignored too, so a decode never changes in the middle of a run.
pub fn install_system_library(text: &str) -> bool {
    if built_in_system_library() {
        return false;
    }
    EXTERNAL.set(text.to_owned()).is_ok()
}

fn table_text() -> &'static str {
    if built_in_system_library() {
        TABLE
    } else {
        EXTERNAL.get().map(String::as_str).unwrap_or("")
    }
}

/// Whether the table this process uses has texts. The tests that read its
/// texts return early without one.
#[cfg(test)]
pub(crate) fn library_present() -> bool {
    has_blocks(table_text())
}

/// The declaration text of SFC (`is_sfc`) or SFB `number`: the sections as
/// `project stl` prints them, an SFB's instance members under `VAR`.
pub(crate) fn declaration_text(is_sfc: bool, number: u16) -> Option<&'static str> {
    static INDEX: OnceLock<BTreeMap<(bool, u16), &'static str>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        // Each block is a line `== SFC58` and its text, up to the next one.
        let mut index = BTreeMap::new();
        for (i, chunk) in table_text().split("\n== ").enumerate() {
            let chunk = match i {
                0 => match chunk.strip_prefix("== ") {
                    Some(rest) => rest,
                    None => continue,
                },
                _ => chunk,
            };
            let Some((name, text)) = chunk.split_once('\n') else {
                continue;
            };
            let key = match (name.strip_prefix("SFC"), name.strip_prefix("SFB")) {
                (Some(digits), _) => digits.parse().ok().map(|n| (true, n)),
                (_, Some(digits)) => digits.parse().ok().map(|n| (false, n)),
                _ => None,
            };
            if let Some(key) = key {
                index.insert(key, text);
            }
        }
        index
    });
    index.get(&(is_sfc, number)).copied()
}

const IEC_TABLE: &str = include_str!("iec.txt");

/// The declaration text of the IEC function called `name`.
fn iec_text(name: &str) -> Option<&'static str> {
    IEC_TABLE
        .split("\n== ")
        .skip(1)
        .filter_map(|chunk| chunk.split_once('\n'))
        .find_map(|(head, text)| (head == name).then_some(text))
}

/// The top-level members of the library's text as formals, in text order.
/// An SFB's members are laid out in its instance by their types, which the
/// table knows only for the elementary ones: an SFB with another type
/// (STRUCT, ARRAY, a nested SFB) has none.
///
/// The text lists the sections one after another, the record and the call
/// frame in the order of the declaration: for SFC 15 the hand-written table
/// (a real upload's frame) has its IN_OUT member before the result, which the
/// text lists under VAR_OUTPUT first. A block with outputs and IN_OUT members
/// both has no order from the text.
fn text_formals(is_sfc: bool, number: u16) -> Option<Vec<SystemFormal>> {
    let parsed = parse_interface_text(declaration_text(is_sfc, number)?);
    let has = |name: &str| parsed.roots.iter().any(|(section, _)| section == name);
    if has("VAR_OUTPUT") && has("VAR_IN_OUT") {
        return None;
    }
    parsed
        .roots
        .iter()
        .map(|(section, index)| {
            let node = &parsed.nodes[*index];
            let declared = DeclaredType::parse(&node.ty);
            let ty = match (&declared, declared.data_type()) {
                (_, Some(ty)) => ty,
                (DeclaredType::Struct, _) if is_sfc => DataType::Struct,
                (DeclaredType::Array { .. }, _) if is_sfc => DataType::Array,
                (DeclaredType::String(_), _) if is_sfc => DataType::String,
                _ => return None,
            };
            let section = match section.as_str() {
                "VAR_INPUT" => Section::In,
                "VAR_OUTPUT" => Section::Out,
                "VAR_IN_OUT" => Section::InOut,
                "VAR" => Section::Stat,
                _ => return None,
            };
            Some(SystemFormal {
                name: node.name.clone(),
                section,
                ty,
            })
        })
        .collect()
}

/// The formals of a system block the program does not hold: the
/// hand-written table, else the library's.
pub(crate) fn library_formals(is_sfc: bool, number: u16) -> Option<Vec<SystemFormal>> {
    system_formals(is_sfc, number).or_else(|| text_formals(is_sfc, number))
}

impl Interface {
    /// Name the members of a system block's stub from the library's text:
    /// the record has their sections and types, the text their names. Only
    /// when the two agree member by member within each section, so that a
    /// block of another version keeps its positional names rather than
    /// getting wrong ones. Returns whether the names were applied.
    ///
    /// An SFC's result is a member of the record (`05 06`: INT, return) that
    /// the text lists only when the SFC names it `RET_VAL` among its outputs
    /// (SFC 58); without it (SFC 6, 52) the result keeps no name and the
    /// outputs pair from the first.
    pub fn apply_system_text(&mut self, is_sfc: bool, number: u16) -> bool {
        match declaration_text(is_sfc, number) {
            Some(text) => self.apply_library_text(text),
            None => false,
        }
    }

    /// The same for an upload's stub of an IEC function (`AD_DT_TM`, family
    /// IEC), found by its name: the numbers of the IEC functions are the
    /// library's, but a program may renumber a copy.
    pub fn apply_iec_text(&mut self, name: &str) -> bool {
        match iec_text(name) {
            Some(text) => self.apply_library_text(text),
            None => false,
        }
    }

    fn apply_library_text(&mut self, text: &str) -> bool {
        let parsed = parse_interface_text(text);
        let listed = self.agrees_with_text(&parsed, true);
        if !listed && !self.agrees_with_text(&parsed, false) {
            return false;
        }
        // A result the text does not list is out of the pairing.
        let result = |declaration: &Declaration| declaration.section == Section::Return;
        let unlisted: Vec<usize> = match listed {
            true => Vec::new(),
            false => (0..self.declarations.len())
                .filter(|&i| result(&self.declarations[i]))
                .collect(),
        };
        for &i in &unlisted {
            self.declarations[i].section = Section::Other(u8::MAX);
        }
        self.apply_declaration_text(text);
        for &i in &unlisted {
            self.declarations[i].section = Section::Return;
        }
        true
    }

    /// Whether the record's members, by section, have the types the text
    /// gives; `with_result` counts a result among the outputs, as the text
    /// lists it when it names it.
    fn agrees_with_text(&self, parsed: &ParsedInterfaceText, with_result: bool) -> bool {
        let mut wanted = BTreeMap::<u8, Vec<Option<DataType>>>::new();
        for (section, index) in &parsed.roots {
            let code = match section.as_str() {
                "VAR_INPUT" => 1,
                "VAR_OUTPUT" => 2,
                "VAR_IN_OUT" => 3,
                "VAR" => 4,
                _ => continue,
            };
            let declared = DeclaredType::parse(&parsed.nodes[*index].ty);
            wanted.entry(code).or_default().push(declared.data_type());
        }
        let mut have = BTreeMap::<u8, Vec<DataType>>::new();
        for declaration in &self.declarations {
            let code = match (declaration.section, with_result) {
                (Section::Return, true) => Section::Out.code(),
                (Section::Return, false) => continue,
                (section, _) => section.code(),
            };
            if (1..=4).contains(&code) {
                have.entry(code).or_default().push(declaration.ty);
            }
        }
        wanted.len() == have.len()
            && wanted.iter().all(|(code, types)| {
                have.get(code).is_some_and(|have| {
                    have.len() == types.len()
                        && have
                            .iter()
                            .zip(types)
                            .all(|(have, want)| want.is_none_or(|want| want == *have))
                })
            })
    }

    /// The interface of SFC `number` as the program would hold it, from the
    /// library's text: for an SFC the program lacks. `RET_VAL` is the
    /// result, as in the record ([`Self::system_function`]).
    pub fn library_function(number: u16) -> Option<Self> {
        let formals = library_formals(true, number)?;
        Some(Self::named_from(formals, |formal| {
            match formal.name.as_str() {
                "RET_VAL" => Section::Return,
                _ => formal.section,
            }
        }))
    }

    /// The interface of SFB `number` for one the program lacks (as
    /// [`Self::system_signature`], which the hand-written table gives).
    pub fn library_signature(number: u16) -> Option<Self> {
        let formals = library_formals(false, number)?;
        Some(Self::named_from(formals, |formal| formal.section))
    }

    fn named_from(formals: Vec<SystemFormal>, section: impl Fn(&SystemFormal) -> Section) -> Self {
        let mut interface = Self::from_formals(formals.iter().map(|formal| FormalSpec {
            name: formal.name.clone(),
            section: section(formal),
            ty: formal.ty,
        }));
        interface.names_declared = true;
        interface.system_table = true;
        interface
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The records of an upload's stubs (megaupl2: SFC 58, SFC 52 and SFB 4,
    /// one subblock each, the members without names).
    const SFC58: [u8; 22] = [
        0x01, 0, 0, 0x0e, 0, 0, 0, 0x01, 0x01, 0x02, 0x01, 0x04, 0x01, 0x02, 0x01, 0x16, 0x01,
        0x05, 0x06, 0x01, 0x02, 0,
    ];
    const SFC52: [u8; 18] = [
        0x01, 0, 0, 0x0a, 0, 0, 0, 0x01, 0x01, 0x04, 0x01, 0x16, 0x01, 0x16, 0x01, 0x05, 0x06, 0,
    ];
    const SFB4: [u8; 22] = [
        0x01, 0, 0, 0x0e, 0, 0, 0, 0x01, 0x01, 0x0b, 0x01, 0x01, 0x02, 0x0b, 0x02, 0x02, 0x04,
        0x0b, 0x04, 0x0b, 0x04, 0,
    ];

    fn names(interface: &Interface) -> Vec<(&str, Section)> {
        interface
            .declarations()
            .iter()
            .map(|d| (d.name.as_str(), d.section))
            .collect()
    }

    /// The upload's FC 1 (megaupl2, AD_DT_TM, family IEC): two inputs, the
    /// result and the temporaries of its code.
    const FC1: [u8; 48] = [
        0x01, 0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x0e, 0x01, 0x0b, 0x01, 0x0e, 0x06, 0x06, 0x05,
        0x04, 0x05, 0x04, 0x05, 0x07, 0x05, 0x02, 0x05, 0x02, 0x05, 0x02, 0x05, 0x02, 0x05, 0x02,
        0x05, 0x02, 0x05, 0x02, 0x05, 0x02, 0x05, 0x02, 0x05, 0x01, 0x05, 0x01, 0x05, 0x01, 0x05,
        0x06, 0x05, 0x64,
    ];

    #[test]
    fn an_iec_stub_is_named_by_its_function() {
        let mut stub = Interface::from_ssbpart(&FC1);
        assert!(stub.apply_iec_text("AD_DT_TM"));
        let named = names(&stub);
        assert_eq!(&named[..2], [("T", Section::In), ("D", Section::In)]);
        assert!(!Interface::from_ssbpart(&FC1).apply_iec_text("NO_SUCH"));
    }

    #[test]
    fn the_library_text_names_an_sfc_stub_with_its_result_listed() {
        if !library_present() {
            return;
        }
        let mut stub = Interface::from_ssbpart(&SFC58);
        assert!(stub.apply_system_text(true, 58));
        assert_eq!(
            names(&stub),
            [
                ("REQ", Section::In),
                ("IOID", Section::In),
                ("LADDR", Section::In),
                ("RECNUM", Section::In),
                ("RECORD", Section::In),
                ("RET_VAL", Section::Return),
                ("BUSY", Section::Out),
            ]
        );
    }

    /// SFC 52 lists no RET_VAL in the library: the result of the record
    /// stays out of the pairing.
    #[test]
    fn a_result_the_text_does_not_list_keeps_its_slot() {
        if !library_present() {
            return;
        }
        let mut stub = Interface::from_ssbpart(&SFC52);
        assert!(stub.apply_system_text(true, 52));
        let named: Vec<_> = names(&stub).into_iter().map(|(name, _)| name).collect();
        assert_eq!(&named[..4], ["SEND", "EVENTN", "INFO1", "INFO2"]);
        assert_eq!(stub.declarations()[4].section, Section::Return);
    }

    #[test]
    fn the_library_text_names_the_members_of_an_sfb_stub() {
        if !library_present() {
            return;
        }
        let mut stub = Interface::from_ssbpart(&SFB4);
        assert!(stub.apply_system_text(false, 4));
        assert_eq!(
            names(&stub),
            [
                ("IN", Section::In),
                ("PT", Section::In),
                ("Q", Section::Out),
                ("ET", Section::Out),
                ("STATE", Section::Stat),
                ("STIME", Section::Stat),
                ("ATIME", Section::Stat),
            ]
        );
    }

    /// A record of another shape than the library's is not named: wrong
    /// names that look right are worse than positional ones.
    #[test]
    fn a_stub_of_another_shape_keeps_its_positional_names() {
        let mut stub = Interface::from_ssbpart(&SFC52);
        assert!(!stub.apply_system_text(true, 58));
        assert!(!stub.apply_system_text(true, 4242));
        assert_eq!(stub.declarations()[0].name, "IN0");
    }

    /// An SFC the program lacks has the library's formals: SFC 52 is not in
    /// the hand-written table.
    #[test]
    fn an_sfc_the_program_lacks_has_the_library_formals() {
        if !library_present() {
            return;
        }
        assert!(system_formals(true, 52).is_none());
        let interface = Interface::library_function(52).unwrap();
        let formals: Vec<_> = interface
            .call_formals()
            .iter()
            .map(|formal| (formal.name.clone(), formal.ty))
            .collect();
        assert_eq!(
            formals,
            [
                ("SEND".to_owned(), DataType::Bool),
                ("EVENTN".to_owned(), DataType::Word),
                ("INFO1".to_owned(), DataType::Any),
                ("INFO2".to_owned(), DataType::Any),
            ]
        );
    }

    /// An SFB whose members need a layout the table lacks (SFB 32 holds a
    /// STRUCT) has no formals from the text.
    #[test]
    fn an_sfb_with_composite_members_has_no_text_formals() {
        assert!(text_formals(false, 32).is_none());
        assert!(Interface::library_signature(32).is_none());
    }

    /// The hand-written table and the library name the same members of the
    /// blocks both list; the exception is known: SFC 51's SZL_HEADER, a
    /// STRUCT in the reference, is a BYTE in the library's record.
    #[test]
    fn the_hand_written_table_agrees_with_the_library() {
        if !library_present() {
            return;
        }
        let mut differing = Vec::new();
        for is_sfc in [true, false] {
            for number in 0..=130 {
                let (Some(hand), Some(library)) =
                    (system_formals(is_sfc, number), text_formals(is_sfc, number))
                else {
                    continue;
                };
                if hand != library {
                    differing.push((is_sfc, number));
                }
            }
        }
        // The library text of SFC 21 and 22 omits the implicit result the
        // record and STEP 7's own calls carry; the hand table adds it.
        assert_eq!(differing, [(true, 21), (true, 22), (true, 51)]);
    }
}
