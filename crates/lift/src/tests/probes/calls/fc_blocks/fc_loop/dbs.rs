//! The DBs indexed by the FOR loops: DB9006, DB9200 and DB8790.

use crate::tests::DbCase;

pub(in crate::tests) const LOOP_DBS: &[DbCase] = &[
    DbCase {
        number: 9006,
        ssb: "05 2e 23 07 00 00 00 11 04 02 05 04 05 04",
        image: "00 00 00 00",
        names: &["src", "dst"],
    },
    DbCase {
        number: 9200,
        ssb: "05 f0 23 05 00 00 00 11 04 01 05 04",
        image: "00 00",
        names: &["src"],
    },
    DbCase {
        number: 8790,
        ssb: "05 56 22 07 00 00 00 11 04 02 05 04 05 04",
        image: "00 00 00 00",
        names: &["src", "other"],
    },
];
