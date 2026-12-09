//! The result type a build gives an FC whose source STEP 7 does not generate
//! (`decl/FCn.ret`, read by `tools/step7/import_build.ps1` `Declared-Only`):
//! the record's type, and for a STRUCT the UDT of the program it lays out as.
//! An FC returns a STRUCT only as a UDT (SCL refuses `: STRUCT`, oracle
//! lq43b), and its record holds that UDT expanded, the number nowhere (oracle
//! lq43c): written as BYTE, the header compiled, and every caller assigning
//! the result to a variable of the UDT failed.
//!
//! SCL takes the result into a target of the same member names and types,
//! whatever its number, and refuses the same layout under other names
//! (oracle lq44a): of several UDTs of the layout, those of equal names give
//! the callers the same code, those of other names do not.

use sclbench_mc7::{ReturnType, UdtLayout, UdtTexts};
use std::collections::BTreeMap;

/// What the build knows of an FC's result type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FcReturn {
    /// The type as the header writes it: `INT`, `STRING [254]`.
    Type(String),
    /// A STRUCT of the layout of UDT `udt`; `alike`: the other UDTs of that
    /// layout, of the same member names (the lowest number is taken).
    Udt { udt: u16, alike: Vec<u16> },
    /// A STRUCT no UDT of the program gives the callers' code for: the UDTs
    /// of its layout (none, or several of other member names).
    Unnamed(Vec<u16>),
}

impl FcReturn {
    /// The record's result type; a STRUCT as the UDT of `udts` whose layout
    /// it is (types and nesting: an upload's record names no member), of
    /// several the lowest when their member names are all equal.
    /// `symbol` gives the UDT a quoted symbol in a UDT's text names.
    pub fn of(
        result: ReturnType,
        udts: &BTreeMap<u16, String>,
        symbol: &dyn Fn(&str) -> Option<u16>,
    ) -> FcReturn {
        let Some(shape) = (match result {
            ReturnType::Named(ty) => return FcReturn::Type(ty),
            ReturnType::Struct(shape) => shape,
        }) else {
            return FcReturn::Unnamed(Vec::new());
        };
        let texts = UdtTexts {
            texts: udts,
            symbol,
        };
        // by number, lowest first
        let candidates: Vec<(u16, UdtLayout)> = (udts.keys())
            .filter_map(|&n| Some((n, UdtLayout::of(n, &texts)?)))
            .filter(|(_, layout)| layout.shape == shape)
            .collect();
        match candidates.as_slice() {
            [(udt, first), rest @ ..] if rest.iter().all(|(_, l)| l.names == first.names) => {
                FcReturn::Udt {
                    udt: *udt,
                    alike: rest.iter().map(|(n, _)| *n).collect(),
                }
            }
            _ => FcReturn::Unnamed(candidates.iter().map(|(n, _)| *n).collect()),
        }
    }

    /// The type as `decl/FCn.ret` holds it for the header (a UDT by number,
    /// as the build's DB sources name theirs); `None` for a STRUCT of no
    /// UDT.
    pub fn header(&self) -> Option<String> {
        match self {
            FcReturn::Type(ty) => Some(ty.clone()),
            FcReturn::Udt { udt, .. } => Some(format!("UDT {udt}")),
            FcReturn::Unnamed(_) => None,
        }
    }

    /// The build's note for an FC `block` returning a STRUCT: of no UDT, or
    /// of one taken from several.
    pub fn note(&self, block: &str) -> Option<String> {
        let list = |udts: &[u16]| {
            (udts.iter())
                .map(|n| format!("UDT{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let unnamed = |which: String| {
            format!(
                "{block} returns a STRUCT whose UDT the record does not name, and {which}: \
                 no result type written for it (an import writing its source from the \
                 declarations declares it VOID)"
            )
        };
        match self {
            FcReturn::Type(_) => None,
            FcReturn::Udt { alike, .. } if alike.is_empty() => None,
            FcReturn::Udt { udt, alike } => Some(format!(
                "{block} returns a STRUCT whose UDT the record does not name: UDT{udt} taken, \
                 as {} lay out as it with the same member names, which gives its callers \
                 the same code",
                list(&[&[*udt], alike.as_slice()].concat())
            )),
            FcReturn::Unnamed(none) if none.is_empty() => {
                Some(unnamed("no UDT of the program lays out as it".to_owned()))
            }
            FcReturn::Unnamed(several) => Some(unnamed(format!(
                "{} lay out as it with other member names",
                list(several)
            ))),
        }
    }

    /// The UDT the header names, which compiles before the FC.
    pub fn udt(&self) -> Option<u16> {
        match self {
            FcReturn::Udt { udt, .. } => Some(*udt),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::Interface;

    /// The record of an FC with IN x INT whose RET_VAL is `ret`, the bytes
    /// of oracle lq43c around it (FC60300: `11 06 02 05 02 08 02`, a UDT of
    /// INT and REAL).
    fn returning(ret: &str) -> ReturnType {
        let entries = format!("05 01 {ret}");
        let bytes: Vec<u8> = (entries.split_whitespace())
            .map(|b| u8::from_str_radix(b, 16).expect("hex"))
            .collect();
        let mut ssb = vec![1, 0, 0, bytes.len() as u8, 0, 0, 0];
        ssb.extend(bytes);
        ssb.push(0);
        Interface::from_ssbpart(&ssb)
            .return_type()
            .expect("an FC with a result")
    }

    /// One row per case: an elementary result, a STRING, a STRUCT one UDT
    /// lays out as (by number, and by a symbol in a nested UDT), none, two
    /// of other member names, two of the same names (the lowest taken,
    /// oracle lq44a: UDT60320 and UDT60321 alike; names differing only in
    /// case are the same names), and those with a third of other names.
    #[test]
    fn a_struct_result_takes_the_udt_of_its_layout_and_names() {
        let udts = |rows: &[(u16, &str)]| -> BTreeMap<u16, String> {
            rows.iter().map(|&(n, t)| (n, t.to_owned())).collect()
        };
        let pair = "STRUCT\n a : INT;\n b : REAL;\nEND_STRUCT";
        let other_names = "STRUCT\n p : INT;\n q : REAL;\nEND_STRUCT";
        let swapped = "STRUCT\n a : REAL;\n b : INT;\nEND_STRUCT";
        let upper = "STRUCT\n A : INT;\n B : REAL;\nEND_STRUCT";
        let nested = "STRUCT\n inner : \"Pair\";\n c : BOOL;\nEND_STRUCT";
        let unnamed = |c: &[u16]| FcReturn::Unnamed(c.to_vec());
        let udt = |udt: u16, alike: &[u16]| FcReturn::Udt {
            udt,
            alike: alike.to_vec(),
        };
        let ty = |t: &str| FcReturn::Type(t.to_owned());
        let struct_ = "11 06 02 05 02 08 02";
        let rows: [(&str, BTreeMap<u16, String>, FcReturn); 9] = [
            ("05 06", udts(&[(1, pair)]), ty("INT")),
            ("13 06 10", udts(&[(1, pair)]), ty("STRING [16]")),
            (
                struct_,
                udts(&[(1, swapped), (7, other_names)]),
                udt(7, &[]),
            ),
            (
                "11 06 02 11 02 02 05 02 08 02 01 02",
                udts(&[(3, pair), (4, nested)]),
                udt(4, &[]),
            ),
            (struct_, udts(&[(1, swapped)]), unnamed(&[])),
            (
                struct_,
                udts(&[(1, pair), (2, other_names)]),
                unnamed(&[1, 2]),
            ),
            (
                struct_,
                udts(&[(9, pair), (2, pair), (5, pair)]),
                udt(2, &[5, 9]),
            ),
            (struct_, udts(&[(6, pair), (4, upper)]), udt(4, &[6])),
            (
                struct_,
                udts(&[(1, pair), (2, pair), (3, other_names)]),
                unnamed(&[1, 2, 3]),
            ),
        ];
        let symbol = |name: &str| (name == "Pair").then_some(3);
        for (ret, udts, expected) in rows {
            let returns = FcReturn::of(returning(ret), &udts, &symbol);
            assert_eq!(returns, expected, "{ret} {:?}", udts.keys());
        }
    }

    #[test]
    fn the_header_and_the_note() {
        let udt = |udt: u16, alike: &[u16]| FcReturn::Udt {
            udt,
            alike: alike.to_vec(),
        };
        assert_eq!(udt(7, &[]).header().as_deref(), Some("UDT 7"));
        assert_eq!(udt(2, &[5]).header().as_deref(), Some("UDT 2"));
        assert_eq!(
            FcReturn::Type("INT".into()).header().as_deref(),
            Some("INT")
        );
        assert_eq!(FcReturn::Unnamed(vec![1, 2]).header(), None);
        assert_eq!(FcReturn::Type("INT".into()).note("FC1"), None);
        assert_eq!(udt(7, &[]).note("FC1"), None);
        let alike = udt(2, &[5]).note("FC1").expect("a note");
        assert!(
            alike.contains("UDT2 taken, as UDT2, UDT5 lay out as it with the same member names")
        );
        let none = FcReturn::Unnamed(Vec::new()).note("FC1").expect("a note");
        assert!(none.starts_with("FC1 returns a STRUCT whose UDT the record does not name"));
        assert!(none.contains("no UDT of the program lays out as it"));
        let two = FcReturn::Unnamed(vec![1, 2]).note("FC1").expect("a note");
        assert!(two.contains("UDT1, UDT2 lay out as it with other member names"));
    }
}
