//! Names for the values of a DB: its declaration text flattened to one
//! dotted path per stored value, in storage order, so that decoded values
//! (`<slot> := value`) can carry the names STEP 7 shows.

use sclbench_mc7::{DbContents, DeclaredName, DeclaredType, array_indices};
use sclbench_mc7::{ParsedInterfaceText, parse_interface_text};
use std::collections::BTreeMap;

/// One name per value of the DB declared by `text`, an opaque one for a
/// member whose type text is missing. `interfaces` holds the declaration
/// texts of the FBs, SFBs and UDTs a member may refer to, keyed `FB7`,
/// `SFB4`, `UDT5`.
///
/// The DB holds `values` values and each name takes at least one of them
/// (`DbContents::name`), so the walk stops after `values + 1` names: a
/// text declaring more than the DB holds still names it not at all, and
/// an array declared larger than any DB (`ARRAY [1..60000, 1..60000]`)
/// costs no more than the DB's own values.
pub fn db_value_names(
    text: &str,
    interfaces: &BTreeMap<String, String>,
    values: usize,
) -> Vec<DeclaredName> {
    db_value_names_bounded(text, interfaces, values.saturating_add(1)).0
}

/// A membership check needs the whole declaration, not the values' names
/// in order: a declaration may expand to more names than the DB has value
/// lines (an instance with a multi-instance whose tail is beyond them).
/// The bound keeps a huge expansion (`ARRAY [1..60000, 1..60000]`) finite;
/// hitting it returns `None`, meaning the declaration cannot be checked,
/// which is not the same as a path being missing.
const CHECKED_NAMES: usize = 100_000;

pub fn db_value_names_checked(
    text: &str,
    interfaces: &BTreeMap<String, String>,
) -> Option<Vec<DeclaredName>> {
    let (names, complete) = db_value_names_bounded(text, interfaces, CHECKED_NAMES);
    complete.then_some(names)
}

/// Names up to `most`, and whether the walk ended before the declaration
/// did (false when it may have been cut at `most`).
fn db_value_names_bounded(
    text: &str,
    interfaces: &BTreeMap<String, String>,
    most: usize,
) -> (Vec<DeclaredName>, bool) {
    let (names, complete, _) = flatten(text, interfaces, most, false);
    (names, complete)
}

/// GenerateSource requires a known type for every value, including STRING.
/// Keep ordinary naming's conservative treatment of composite types.
pub fn source_names(
    text: &str,
    interfaces: &BTreeMap<String, String>,
    values: usize,
) -> Vec<DeclaredName> {
    flatten(text, interfaces, values.saturating_add(1), true).0
}

fn flatten(
    text: &str,
    interfaces: &BTreeMap<String, String>,
    most: usize,
    type_strings: bool,
) -> (Vec<DeclaredName>, bool, Vec<Option<bool>>) {
    let mut flattener = Flattener {
        type_strings,
        interfaces,
        active: Vec::new(),
        names: Vec::new(),
        udts: Vec::new(),
        most,
    };
    let parsed = parse_interface_text(text);
    for (section, index) in &parsed.roots {
        flattener.node(&parsed, *index, section, "", false);
    }
    let mut names = flattener.names;
    let complete = names.len() < most;
    names.truncate(most);
    flattener.udts.truncate(most);
    (names, complete, flattener.udts)
}

/// Names the values of `contents` by the declaration `text`
/// ([`DbContents::name`]); false, nothing renamed, when they differ.
pub fn name_declared(
    contents: &mut DbContents,
    text: &str,
    interfaces: &BTreeMap<String, String>,
) -> bool {
    let (names, _, udts) = flatten(
        text,
        interfaces,
        contents.values.len().saturating_add(1),
        false,
    );
    if contents.name_with_udts(names, &udts) {
        contents.apply_declaration_attributes(text, interfaces);
        true
    } else {
        false
    }
}

struct Flattener<'a> {
    type_strings: bool,
    interfaces: &'a BTreeMap<String, String>,
    /// Referenced types being expanded, to stop on a reference cycle.
    active: Vec<String>,
    names: Vec<DeclaredName>,
    /// Whether each name's path crosses a UDT.
    udts: Vec<Option<bool>>,
    /// The names past which the DB has no value left to name.
    most: usize,
}

impl Flattener<'_> {
    fn full(&self) -> bool {
        self.names.len() >= self.most
    }

    fn node(
        &mut self,
        parsed: &ParsedInterfaceText,
        index: usize,
        section: &str,
        prefix: &str,
        crossed_udt: bool,
    ) {
        if self.full() {
            return;
        }
        let node = &parsed.nodes[index];
        let path = if prefix.is_empty() {
            node.name.clone()
        } else {
            format!("{prefix}.{}", node.name)
        };
        let declared = DeclaredType::parse(&node.ty);
        let crossed_udt = crossed_udt || declared.udt().is_some();
        // A symbol names a UDT, FB or SFB, composite whichever it is.
        let composite = match &declared {
            DeclaredType::Struct
            | DeclaredType::Array { .. }
            | DeclaredType::Udt(_)
            | DeclaredType::Fb(_)
            | DeclaredType::Sfb(_)
            | DeclaredType::String(_)
            | DeclaredType::Symbol(_) => true,
            DeclaredType::Keyword(k) => k == "DATE_AND_TIME",
        };
        let ty = node.ty.to_ascii_uppercase();
        // An IN_OUT of these types is a pointer to the caller's data and
        // keeps no value of its own (a UDT one too: oracle cat_call_io1,
        // DB 1020 of FB 1010 `u : UDT 1000` has no `u`); an IN_OUT ANY
        // keeps the ANY itself.
        if section == "VAR_IN_OUT" && composite {
            return;
        }
        // VAR_TEMP is local storage: an instance DB does not keep it, so it
        // must not take a slot in the value list.
        if section == "VAR_TEMP" {
            return;
        }
        if let DeclaredType::Array { bounds, .. } = &declared {
            let bounds = if bounds.is_empty() {
                vec![(0, 0)]
            } else {
                bounds.clone()
            };
            let element_type = ty
                .split_once(" OF ")
                .map_or("BYTE", |(_, element)| element.trim());
            for item in array_indices(&bounds) {
                let before = self.names.len();
                let item_path = format!("{path}[{}]", index_text(&item));
                if node.children.is_empty() {
                    self.leaf(element_type, item_path, crossed_udt);
                } else {
                    self.children(parsed, &node.children, section, &item_path, crossed_udt);
                }
                // Every element has the same type, so one that names no
                // value means none does (an array of an empty STRUCT).
                if self.full() || self.names.len() == before {
                    break;
                }
            }
            return;
        }
        if !node.children.is_empty() {
            self.children(parsed, &node.children, section, &path, crossed_udt);
            return;
        }
        // A global DB may declare `member : UDT n;` directly; its members
        // are named by the UDT, not by the member itself.
        self.leaf(&ty, path, crossed_udt);
    }

    fn children(
        &mut self,
        parsed: &ParsedInterfaceText,
        children: &[usize],
        section: &str,
        prefix: &str,
        crossed_udt: bool,
    ) {
        for child in children {
            self.node(parsed, *child, section, prefix, crossed_udt);
        }
    }

    /// A member without declared children: a value of its own, or an FB,
    /// SFB or UDT instance expanded through that type's declaration text.
    fn leaf(&mut self, ty: &str, path: String, crossed_udt: bool) {
        if let Some(reference) = block_type(ty).or_else(|| udt_type(ty)) {
            self.referenced(reference, &path, crossed_udt);
        } else {
            let ty = match DeclaredType::parse(ty) {
                DeclaredType::String(Some(_)) if self.type_strings => {
                    Some(sclbench_mc7::DataType::String)
                }
                other => other.data_type(),
            };
            self.names.push(DeclaredName::Path { path, ty });
            self.udts.push(Some(crossed_udt));
        }
    }

    fn referenced(&mut self, reference: String, prefix: &str, crossed_udt: bool) {
        if self.active.contains(&reference) {
            return;
        }
        let crossed_udt = crossed_udt || reference.starts_with("UDT");
        let Some(text) = self.interfaces.get(&reference) else {
            // System blocks are rarely in a project folder; their instance
            // layout is fixed by the system function reference.
            let interface = reference
                .strip_prefix("SFB")
                .and_then(|number| number.parse().ok())
                .and_then(sclbench_mc7::sfb_member_names);
            let Some(interface) = interface else {
                // No text for the type (a UDT the folder does not keep):
                // Generate Source prints the declared member and, below
                // it, the positional names of the stored record.
                self.names.push(DeclaredName::Opaque(prefix.to_owned()));
                self.udts.push(None);
                return;
            };
            for name in interface {
                self.names.push(DeclaredName::Path {
                    path: format!("{prefix}.{name}"),
                    ty: None,
                });
                self.udts.push(None);
            }
            return;
        };
        self.active.push(reference);
        let parsed = parse_interface_text(text);
        for (section, index) in &parsed.roots {
            self.node(&parsed, *index, section, prefix, crossed_udt);
        }
        self.active.pop();
    }
}

/// An index as STEP 7 writes it between the brackets: `1, 0, 2`.
fn index_text(index: &[i32]) -> String {
    index
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn block_type(ty: &str) -> Option<String> {
    let mut parts = ty.split_whitespace();
    let kind = parts.next()?.to_ascii_uppercase();
    if !matches!(kind.as_str(), "FB" | "SFB") {
        return None;
    }
    Some(format!("{kind}{}", parts.next()?))
}

fn udt_type(ty: &str) -> Option<String> {
    let mut parts = ty.split_whitespace();
    if !parts.next()?.eq_ignore_ascii_case("UDT") {
        return None;
    }
    Some(format!("UDT{}", parts.next()?.trim_end_matches(';')))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_mc7::DataType;

    /// The names without their types, which only [`declares_the_type_of_each_value`] checks.
    fn untyped(text: &str, interfaces: &BTreeMap<String, String>) -> Vec<DeclaredName> {
        db_value_names(text, interfaces, usize::MAX)
            .into_iter()
            .map(|name| match name {
                DeclaredName::Path { path, .. } => DeclaredName::Path { path, ty: None },
                opaque => opaque,
            })
            .collect()
    }

    #[test]
    fn db_value_names_record_which_char_array_paths_cross_a_udt() {
        let interfaces = BTreeMap::from([(
            "UDT7".to_owned(),
            "STRUCT\n body : ARRAY [1..2] OF CHAR;\nEND_STRUCT;".to_owned(),
        )]);
        let text = "STRUCT\n direct : ARRAY [1..2] OF CHAR;\n inline : STRUCT\n  a : ARRAY [1..2] OF CHAR;\n END_STRUCT;\n u : UDT 7;\nEND_STRUCT;";
        let (names, _, udts) = flatten(text, &interfaces, 100, false);
        let flag = |path: &str| {
            let index = names
                .iter()
                .position(|name| matches!(name, DeclaredName::Path { path: p, .. } if p == path))
                .unwrap_or_else(|| panic!("no {path} in {names:?}"));
            udts[index]
        };
        assert_eq!(flag("direct[1]"), Some(false));
        assert_eq!(flag("inline.a[1]"), Some(false));
        assert_eq!(flag("u.body[1]"), Some(true));
    }

    /// The walk ends one name past the DB's values: a declaration of more
    /// elements than any DB holds costs no more than the DB, an array of
    /// elements without values is not walked element by element, and a
    /// budget the text fits in changes nothing.
    #[test]
    fn names_no_more_than_one_past_the_values() {
        const EMPTY: &str = "STRUCT\nEND_STRUCT ;";
        struct Case {
            db: &'static str,
            values: usize,
            expected: &'static [&'static str],
        }
        let cases = [
            Case {
                db: "STRUCT\n  big : ARRAY [1..60000, 1..60000, 1..60000] OF BOOL;\nEND_STRUCT ;",
                values: 2,
                expected: &["big[1, 1, 1]", "big[1, 1, 2]", "big[1, 1, 3]"],
            },
            Case {
                db: "STRUCT\n  wide : ARRAY [-2147483648..2147483647] OF INT;\nEND_STRUCT ;",
                values: 0,
                expected: &["wide[-2147483648]"],
            },
            Case {
                db: "STRUCT\n  e : ARRAY [1..2000000000, 1..2000000000] OF UDT 9;\n  n : INT;\nEND_STRUCT ;",
                values: 1,
                expected: &["n"],
            },
            Case {
                db: "STRUCT\n  s : STRUCT\n    a : INT;\n    b : INT;\n  END_STRUCT ;\n  c : INT;\nEND_STRUCT ;",
                values: 1,
                expected: &["s.a", "s.b"],
            },
            Case {
                db: "STRUCT\n  a : ARRAY [0..1] OF INT;\n  c : INT;\nEND_STRUCT ;",
                values: 3,
                expected: &["a[0]", "a[1]", "c"],
            },
        ];
        let interfaces = BTreeMap::from([("UDT9".to_owned(), EMPTY.to_owned())]);
        for Case {
            db,
            values,
            expected,
        } in cases
        {
            let names: Vec<_> = db_value_names(db, &interfaces, values)
                .into_iter()
                .map(|name| match name {
                    DeclaredName::Path { path, .. } => path,
                    DeclaredName::Opaque(prefix) => prefix,
                })
                .collect();
            assert_eq!(names, expected, "{db}");
        }
    }

    /// A check needs the whole declaration: stopping at `values + 1`
    /// names cut off the tail and made a good path look missing.
    #[test]
    fn a_check_sees_past_the_values_count_and_stops_at_its_bound() {
        let db = "STRUCT\n  e : ARRAY [1..10] OF INT;\nEND_STRUCT ;";
        let interfaces = BTreeMap::new();
        let (names, complete) = super::db_value_names_bounded(db, &interfaces, 5);
        assert_eq!(names.len(), 5);
        assert!(!complete);
        let (names, complete) = super::db_value_names_bounded(db, &interfaces, 11);
        assert_eq!(names.len(), 10);
        assert!(complete);
        assert!(matches!(
            names.last(),
            Some(DeclaredName::Path { path, .. }) if path == "e[10]"
        ));
    }

    #[test]
    fn source_checks_distinguish_strings_from_unrecognized_types() {
        let db = "STRUCT\n  x : ARRAY [1..2] OF STRING [25 ];\n  y : UNKNOWN;\nEND_STRUCT ;";
        let names = source_names(db, &BTreeMap::new(), 3);
        assert!(matches!(
            names.as_slice(),
            [
                DeclaredName::Path {
                    ty: Some(DataType::String),
                    ..
                },
                DeclaredName::Path {
                    ty: Some(DataType::String),
                    ..
                },
                DeclaredName::Path { ty: None, .. },
            ]
        ));
    }

    #[test]
    fn declares_the_type_of_each_value() {
        let db = "STRUCT\n  s : STRUCT\n    on : BOOL;\n    n : INT;\n  END_STRUCT ;\n  b : ARRAY [1..2] OF BYTE;\n  t : STRING [8 ];\n  d : DATE_AND_TIME;\nEND_STRUCT ;";
        let types: Vec<_> = db_value_names(db, &BTreeMap::new(), usize::MAX)
            .into_iter()
            .map(|name| match name {
                DeclaredName::Path { ty, .. } => ty,
                DeclaredName::Opaque(_) => None,
            })
            .collect();
        use DataType::{Bool, Byte, DateAndTime, Int};
        assert_eq!(
            types,
            [
                Some(Bool),
                Some(Int),
                Some(Byte),
                Some(Byte),
                None,
                Some(DateAndTime)
            ]
        );
    }

    #[test]
    fn names_every_element_of_a_multi_dimensional_array() {
        let db = "VAR\n  m : ARRAY [0 .. 1, -1 .. 0 ] OF BOOL;\nEND_VAR";
        assert_eq!(
            untyped(db, &BTreeMap::new()),
            DeclaredName::paths(["m[0, -1]", "m[0, 0]", "m[1, -1]", "m[1, 0]"])
        );
    }

    #[test]
    fn expands_synthetic_db_interface_names_through_arrays_and_fb_types() {
        let db = "VAR_IN_OUT\n  io_data : STRUCT\n    hidden : INT;\n  END_STRUCT\nEND_VAR\nVAR\n  item : ARRAY [0..1] OF FB 7;\n  total : WORD;\nEND_VAR";
        let fb = "VAR_INPUT\n  ready : BOOL;\nEND_VAR\nVAR_OUTPUT\n  result : BYTE;\nEND_VAR";
        let interfaces = BTreeMap::from([("FB7".to_owned(), fb.to_owned())]);
        assert_eq!(
            untyped(db, &interfaces),
            DeclaredName::paths([
                "item[0].ready",
                "item[0].result",
                "item[1].ready",
                "item[1].result",
                "total",
            ])
        );
    }

    /// Oracle run cat_call_io1, DB 1020 of FB 1010: the IN_OUT UDT keeps
    /// no value, the IN UDT and the scalar IN_OUT do.
    #[test]
    fn an_in_out_udt_keeps_no_value() {
        let fb = "VAR_INPUT\n  i_u : UDT 1000;\nEND_VAR\nVAR_IN_OUT\n  u : UDT 1000;\n  n : INT;\nEND_VAR";
        let udt = "STRUCT\n  x : BOOL;\n  y : INT;\nEND_STRUCT ;";
        let interfaces = BTreeMap::from([("UDT1000".to_owned(), udt.to_owned())]);
        assert_eq!(
            untyped(fb, &interfaces),
            DeclaredName::paths(["i_u.x", "i_u.y", "n"])
        );
    }

    /// An IN_OUT POINTER is a stored 6-byte value (`P#P 0.0`), not a
    /// passed-by-pointer composite; only STRUCT, ARRAY, STRING, UDT/FB and
    /// DATE_AND_TIME take a pointer slot instead.
    #[test]
    fn an_in_out_pointer_keeps_its_value() {
        let fb = "VAR_INPUT\n  p_in : POINTER;\nEND_VAR\nVAR_IN_OUT\n  p_out : POINTER;\n  n : INT;\nEND_VAR";
        assert_eq!(
            untyped(fb, &BTreeMap::new()),
            DeclaredName::paths(["p_in", "p_out", "n"])
        );
    }

    #[test]
    fn expands_global_db_struct_declaration_names() {
        let db = "STRUCT\n  state : STRUCT\n    enabled : BOOL;\n    count : INT;\n  END_STRUCT ;\n  reserve : BOOL;\nEND_STRUCT ;";
        assert_eq!(
            untyped(db, &BTreeMap::new()),
            DeclaredName::paths(["state.enabled", "state.count", "reserve"])
        );
    }

    #[test]
    fn expands_array_element_type_split_over_lines() {
        // STEP 7 breaks a long ARRAY declaration before OF and puts the
        // element type on the following line, as in global DBs built from
        // UDTs: the type must survive the line break.
        let db = "STRUCT\n  drives : ARRAY [0..1] OF\n  UDT 5;\n  tail : WORD;\nEND_STRUCT ;";
        let udt = "STRUCT\n  status : STRUCT\n    word_1 : WORD;\n    word_2 : WORD;\n  END_STRUCT ;\nEND_STRUCT ;";
        let interfaces = BTreeMap::from([("UDT5".to_owned(), udt.to_owned())]);
        assert_eq!(
            untyped(db, &interfaces),
            DeclaredName::paths([
                "drives[0].status.word_1",
                "drives[0].status.word_2",
                "drives[1].status.word_1",
                "drives[1].status.word_2",
                "tail",
            ])
        );
    }

    #[test]
    fn expands_split_array_type_inside_nested_struct() {
        let db = "STRUCT\n  rack : STRUCT\n    slots : ARRAY [0..1] OF\n    UDT 5;\n  END_STRUCT ;\nEND_STRUCT ;";
        let udt = "STRUCT\n  word_1 : WORD;\nEND_STRUCT ;";
        let interfaces = BTreeMap::from([("UDT5".to_owned(), udt.to_owned())]);
        assert_eq!(
            untyped(db, &interfaces),
            DeclaredName::paths(["rack.slots[0].word_1", "rack.slots[1].word_1"])
        );
    }

    #[test]
    fn expands_array_element_type_after_comment() {
        let db = "STRUCT\n  drives : ARRAY [0..1] OF\n  UDT 5;\n  pads : ARRAY [2..3] OF\n  // two elements\n  BOOL ;\nEND_STRUCT ;";
        let udt = "STRUCT\n  word_1 : WORD;\nEND_STRUCT ;";
        let interfaces = BTreeMap::from([("UDT5".to_owned(), udt.to_owned())]);
        assert_eq!(
            untyped(db, &interfaces),
            DeclaredName::paths(["drives[0].word_1", "drives[1].word_1", "pads[2]", "pads[3]"])
        );
    }

    #[test]
    fn a_string_array_ends_its_declaration() {
        // The `]` of `STRING [n ]` is not the array's: the next line is a
        // member of its own.
        let db =
            "STRUCT\n  texts : ARRAY  [1 .. 2 ] OF STRING  [8 ];\n  save : BOOL ;\nEND_STRUCT ;";
        assert_eq!(
            untyped(db, &BTreeMap::new()),
            DeclaredName::paths(["texts[1]", "texts[2]", "save"])
        );
    }

    #[test]
    fn attributes_do_not_name_a_member() {
        let db =
            "VAR_INPUT\n  req : BOOL ;\n  id { S7_co := 'x:y'; S7_server := 'z' }: WORD ;\nEND_VAR";
        assert_eq!(
            untyped(db, &BTreeMap::new()),
            DeclaredName::paths(["req", "id"])
        );
    }

    /// A member whose UDT text is missing is declared by prefix alone, one
    /// per array element; a UDT whose text is there is expanded, and an SFB
    /// without a built-in table is as opaque as a missing UDT.
    #[test]
    fn a_type_without_text_gives_an_opaque_name() {
        use DeclaredName::{Opaque, Path};
        const UDT: &str = "STRUCT\n  a : BOOL;\nEND_STRUCT ;";
        struct Case {
            db: &'static str,
            texts: &'static [(&'static str, &'static str)],
            expected: Vec<DeclaredName>,
        }
        let case = |db, texts, expected| Case {
            db,
            texts,
            expected,
        };
        let cases = [
            case(
                "STRUCT\n  x : UDT 2;\n  n : INT;\nEND_STRUCT ;",
                &[],
                vec![
                    Opaque("x".into()),
                    Path {
                        path: "n".into(),
                        ty: None,
                    },
                ],
            ),
            case(
                "STRUCT\n  arr : ARRAY [0..1] OF UDT 4;\nEND_STRUCT ;",
                &[],
                vec![Opaque("arr[0]".into()), Opaque("arr[1]".into())],
            ),
            case(
                "STRUCT\n  x : UDT 2;\n  n : INT;\nEND_STRUCT ;",
                &[("UDT2", UDT)],
                DeclaredName::paths(["x.a", "n"]),
            ),
            case(
                "STRUCT\n  arr : ARRAY [0..1] OF UDT 4;\nEND_STRUCT ;",
                &[("UDT3", UDT)],
                vec![Opaque("arr[0]".into()), Opaque("arr[1]".into())],
            ),
            case(
                "STRUCT\n  f : FB 9;\nEND_STRUCT ;",
                &[],
                vec![Opaque("f".into())],
            ),
        ];
        for Case {
            db,
            texts,
            expected,
        } in cases
        {
            let interfaces = texts
                .iter()
                .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
                .collect();
            assert_eq!(untyped(db, &interfaces), expected, "{db}");
        }
    }
}
