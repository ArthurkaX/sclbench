//! A comparison of two types where a conversion is no code: the conversion is
//! on the operand loaded first, `L #d; L #w; TAK; ==I` for `w =
//! DINT_TO_WORD(d)` and `L #t; L #d; ==D` for `TIME_TO_DINT(t) = d`. Generated
//! by gen_tests.py from oracle runs lift679.
//!
//! The family is split by theme: WORD and INT conversions (`word_int.rs`), TIME
//! and DINT conversions (`time_dint.rs`), the remaining width conversions
//! (`widths.rs`), and the CHAR conversion, IF condition and repeated variants
//! (`conditions.rs`). `gen_tests.py` still writes one
//! `probes/converted_comparisons.rs`; generate it into a scratch directory and
//! copy changed cases into the matching module, keeping manual edits.

mod conditions;
mod time_dint;
mod widths;
mod word_int;

use crate::tests::Case;

/// The table in the order gen_tests.py writes it: the four parts below.
pub(in crate::tests) const CONVERTED_COMPARISONS: [&[Case]; 4] = [
    word_int::CONVERTED_COMPARISONS_WORD_INT,
    time_dint::CONVERTED_COMPARISONS_TIME_DINT,
    widths::CONVERTED_COMPARISONS_WIDTHS,
    conditions::CONVERTED_COMPARISONS_CONDITIONS,
];
