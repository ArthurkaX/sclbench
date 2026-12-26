//! STRING and STRUCT copies.
//!
//! STRING operations, STRUCT and ARRAY OF STRUCT copies, their elements and
//! SFC 20 row moves.

use super::super::super::*;

/// STRING_TO_CHAR and CHAR_TO_STRING touch the first double word of a
/// STRING, `SRW 8; AW W#16#FF` and `SLW 8; ..; AD DW#16#FF0000FF; OD
/// DW#16#10000; OD`, whatever its capacity and where it lives; the
/// length check Scl_SetOKFlag adds to the first (`SRD 16; AW W#16#FF; L
/// W#16#1; ==I; A flag; = flag`) is taken out (oracle lstr1204).
#[test]
fn string_chars_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_CHARS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_CHARS, &blocks);
}

/// `t := arr[i]` of an FC's ARRAY OF STRING formal (oracle lsta1204) used to
/// lift as `arr[1]`, the index lost with the pointer.
#[test]
fn string_pick_lifts_to_its_functions() {
    check_with(probes::STRING_PICK, &Blocks::default());
}

/// The compiler's STRING copy loop with an element of an ARRAY OF STRING
/// formal at a variable index as one end, `pk := arr[i]` and `arr[i] :=
/// msg` (oracle lsta1204): the loop's pointers are computed again from the
/// formal's and the index offset, and the block was refused.
#[test]
fn string_element_lifts_to_its_functions() {
    check_with(probes::STRING_ELEMENT, &Blocks::default());
}

/// The same copy loop with an element of a global DB's ARRAY OF STRING at a
/// variable index: the offset in bits is the element's address in the DB, and
/// the element is told from the DB's own layout (oracle lsta1204c).
#[test]
fn string_element_of_a_db_lifts_to_its_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_ELEMENT_DB_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_ELEMENT_DB_FCS, &blocks);
}

/// A STRING literal stored into an element of an ARRAY OF STRING at a variable
/// index, and an element copied to an element: the header and the characters
/// are stores through AR1 at their offsets in the element, told from the
/// scalar array of the same DB by the address in AR1 (oracle lstl1204).
#[test]
fn string_literal_into_an_element_lifts_to_its_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_LITERAL_ELEMENT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(
        probes::STRING_LITERAL_ELEMENT_FCS.into_iter().flatten(),
        &blocks,
    );
    check_with(probes::STRING_LITERAL_ELEMENT_FBS, &blocks);
}

/// An FB's own STRING copied to an element of a global DB's ARRAY OF STRING at
/// a variable index, optimized: the static's ANY is the instance register plus
/// its offset (oracle lacc1204 FB7105).
#[test]
fn an_instance_string_into_a_db_element_lifts_to_its_function() {
    let blocks = Blocks {
        dbs: probes::STRING_ELEMENT_INSTANCE_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_ELEMENT_INSTANCE_FBS, &blocks);
}

/// A whole row of STRUCTs in an element of an ARRAY OF STRUCT copied by SFC 20,
/// `DB.stations[2].valves := DB.stations[1].valves`, was refused as a call
/// parameter: the row is a place of its own, whose declared shape is compared
/// on both sides (oracle lblk1204b, mega11 FC152).
#[test]
fn struct_rows_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ROWS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ROWS, &blocks);
}

/// An ARRAY OF STRUCT member of an element of an ARRAY OF STRUCT copied by
/// unrolled double-word moves lifts as one copy of the member
/// (`rows[2].cells := rows[0].cells`), not as separate `DD` moves (oracle
/// lstc1204b FC36x06, FC36x08, FC36x10, VM round lsx1204b).
#[test]
fn struct_array_members_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ARRAY_MEMBERS_DBS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ARRAY_MEMBERS, &blocks);
}

/// A STRUCT with STRING members copied whole by double-word moves lifted
/// as a refusal (`Mixed`): the STRING members are leaves of the copy at their
/// own offsets (oracle lstc1204b, mega11 FC204).
#[test]
fn struct_strings_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_STRINGS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_STRINGS, &blocks);
}

/// A STRING member of an element of an ARRAY OF STRUCT at a computed
/// subscript: the capacity store through AR1 and the SFC 20 name one element
/// (oracle lstd1204, mega11 FB307).
#[test]
fn struct_text_rows_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_TEXT_ROWS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_TEXT_ROWS, &blocks);
}

/// A STRING member of an element of an ARRAY OF STRUCT among an FB's statics:
/// the Max store through AR1 and the SFC 20 name one element (oracle
/// lacc1204 FB7110).
#[test]
fn struct_text_statics_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_TEXT_STATICS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_TEXT_STATICS, &blocks);
}

/// A byte of a STRING read outside a copy, its length, is a byte of an AT view
/// over the STRING the interface does not show (oracle lacc1204).
#[test]
fn a_string_byte_lifts_through_a_view_over_the_string() {
    check_with(probes::STRING_BYTE_VIEW_FCS, &Blocks::default());
    check_with(probes::STRING_BYTE_VIEW_FBS, &Blocks::default());
}

/// A whole element of an ARRAY OF STRUCT with a STRING member copied by
/// double-word moves: the DB's STRING projection, which a variable index
/// uses, is a leaf of the copy too (oracle lstc1204b FC36233, FC36234,
/// FC36236 and their option sets; equal in the VM round lsx1204b).
#[test]
fn struct_text_elements_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRUCT_TEXT_ELEMENTS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_TEXT_ELEMENTS, &blocks);
}

/// A STRING formal copied to or from a DB STRING, an element of an ARRAY OF
/// STRING and a STRING member of an element of an ARRAY OF STRUCT: the length
/// clip of the compiler is the plain assignment (oracle lstf1204; a coverage
/// table, the family lifted already with the STRING element copies).
#[test]
fn string_formals_lift_to_their_functions() {
    let blocks = Blocks {
        dbs: probes::STRING_FORMALS_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRING_FORMALS, &blocks);
}

/// STRING_TO_CHAR and CHAR_TO_STRING of an FB's STRING IN_OUT read and write
/// the double word at the instance byte of its pointer: the STRING's head
/// (oracle lstr1204 FB26057 to FB26223).
#[test]
fn an_fb_in_out_string_head_lifts() {
    check_with(probes::FB_IN_OUT_TEXT_HEAD, &Blocks::default());
}

/// An SFC 20 between two rows of an ARRAY OF STRUCT whose RET_VAL the source
/// reads stays a call, not the assignment of the rows (oracle lstc1204b
/// FC36224, FC36324, FC36424, FC36524: `rd := SFC20(EN := go, ..)`; `IF ENO`).
#[test]
fn a_struct_row_move_whose_result_is_read_stays_a_call() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ROW_RESULT_DBS,
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_ROW_RESULT, &blocks);
}
