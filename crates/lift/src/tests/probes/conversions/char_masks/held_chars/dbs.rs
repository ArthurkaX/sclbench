//! DB 15130 holding the global CHAR and BYTE used by the held-char probes.

use crate::tests::DbCase;

pub(in crate::tests) const HELD_CHAR_DBS: &[DbCase] = &[DbCase {
    number: 15130,
    ssb: "05 1a 3b 07 00 00 00 11 04 02 03 04 02 04",
    image: "20 00",
    names: &["gchar", "gbyte"],
}];
