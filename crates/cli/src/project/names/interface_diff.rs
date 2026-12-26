//! Interface-record differences the rules excuse: the same interface as
//! `verify` reads, and the note for bytes no source can give.

use sclbench_mc7::{InterfaceDiff, interface_note};
use sclbench_s7p::Subblock;
use std::collections::BTreeSet;

/// A DB's layout: its members as the interface record decodes them (the
/// positional paths, offsets, sizes and types; the names are the source's
/// and go unread). An upload and a source compile can store the same
/// layout in records of different length, so equal members with unequal
/// bytes is a note; a record neither side decodes is compared as bytes.
pub(crate) fn db_layout_note(o: &Subblock, n: &Subblock) -> InterfaceDiff {
    if o.interface == n.interface {
        return InterfaceDiff::None;
    }
    let (om, nm) = (
        sclbench_mc7::db_contents(&o.interface, &o.code).members,
        sclbench_mc7::db_contents(&n.interface, &n.code).members,
    );
    if !(om.is_empty() && nm.is_empty()) && om == nm {
        return InterfaceDiff::Excused("SSBPART-encoding");
    }
    match db_pad_note(&o.interface, &n.interface) {
        Some(note) => InterfaceDiff::Excused(note),
        None => InterfaceDiff::Differs,
    }
}

/// The trailing alignment byte of a DB's interface record: the list and
/// values end at an odd offset and STEP 7 appends one byte, which an upload
/// or a fresh compile may leave anything or zero. No member holds it and
/// no source field sets it.
fn db_pad_note(o: &[u8], n: &[u8]) -> Option<&'static str> {
    const NOTE: &str =
        "SSBPART-pad: trailing byte after the declaration list, no member, no source sets it";
    if o.len() != n.len() || o.len() < 7 {
        return None;
    }
    let end = |b: &[u8]| {
        7usize
            + usize::from(u16::from_le_bytes([b[3], b[4]]))
            + usize::from(u16::from_le_bytes([b[5], b[6]]))
    };
    let (end_o, end_n) = (end(o), end(n));
    if end_o != end_n || end_o > o.len() || o[..end_o] != n[..end_o] {
        return None;
    }
    let pad_diff = o[end_o..] != n[end_o..];
    (pad_diff && end_o % 2 == 1 && o.len() == end_o + 1).then_some(NOTE)
}

/// The note for bytes no source can give: what they are.
pub(crate) fn unshown_note(kinds: &BTreeSet<sclbench_mc7::UnshownKind>) -> &'static str {
    use sclbench_mc7::UnshownKind::{Padding, StringTail, Weekday};
    let has = |kind| kinds.contains(&kind);
    match (has(StringTail), has(Weekday), has(Padding)) {
        (true, false, false) => "STRING tails",
        (false, true, false) => "DT weekday",
        (false, false, true) => "padding bits",
        (true, true, false) => "STRING tails, DT weekday",
        (true, false, true) => "STRING tails, padding bits",
        (false, true, true) => "DT weekday, padding bits",
        _ => "STRING tails, DT weekday, padding bits",
    }
}

/// Whether two code subblocks of one block number carry the same interface
/// by the rules verify uses (equal bytes, or only the excused `SSBPART`
/// number and pad differences); for a DB, whether its members decode alike.
pub(crate) fn same_interface(is_db: bool, number: u32, o: &Subblock, n: &Subblock) -> bool {
    let diff = match is_db {
        true => db_layout_note(o, n),
        false => interface_note(number, &o.interface, &n.interface),
    };
    diff != InterfaceDiff::Differs
}
