//! The declaration text STEP 7 stores beside a block (`VAR_INPUT ...
//! END_VAR`, or a `STRUCT ... END_STRUCT` for global DBs and UDTs), read
//! as a tree of named, typed declarations: `sclbench_decl`'s reading of
//! the sections, names without their quotes.

use super::{Bounds, DeclaredType, TypeShape};
use sclbench_decl::{Decl, Declarations};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct TextDeclaration {
    /// As declared, without quotes.
    pub name: String,
    /// The type as written, without the initial value.
    pub ty: String,
    /// The raw `{ ... }` attribute blocks written after the name.
    pub attributes: Vec<Vec<u8>>,
    pub children: Vec<usize>,
}

pub struct ParsedInterfaceText {
    /// Every declaration in text order, members after the one they are of.
    pub nodes: Vec<TextDeclaration>,
    /// Top-level declarations with their section (`VAR_INPUT`, ... or
    /// `GLOBAL` for a bare `STRUCT`).
    pub roots: Vec<(String, usize)>,
}

impl ParsedInterfaceText {
    /// Adds `decl` and its members; its index.
    fn add(&mut self, decl: Decl) -> usize {
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let index = self.nodes.len();
        self.nodes.push(TextDeclaration {
            name: text(&decl.name).trim_matches('"').to_owned(),
            ty: text(&decl.ty),
            attributes: decl.attributes,
            children: Vec::new(),
        });
        for child in decl.children {
            let child = self.add(child);
            self.nodes[index].children.push(child);
        }
        index
    }
}

/// The text's declarations; a constant (`CONST`) declares no member, and
/// a line that is not one is skipped.
pub fn parse_interface_text(text: &str) -> ParsedInterfaceText {
    let mut lines = Declarations::new();
    for (index, line) in text.lines().enumerate() {
        lines.line(index + 1, line.as_bytes());
    }
    let mut parsed = ParsedInterfaceText {
        nodes: Vec::new(),
        roots: Vec::new(),
    };
    for section in lines.finish().0 {
        let section_name = match String::from_utf8_lossy(&section.name).to_ascii_uppercase() {
            name if name == "STRUCT" => "GLOBAL".to_owned(),
            name if name == "CONST" => continue,
            name => name,
        };
        for decl in section.declarations {
            let index = parsed.add(decl);
            parsed.roots.push((section_name.clone(), index));
        }
    }
    parsed
}

/// The names declared in each `VAR...` section, in text order and upper
/// case, members of a `STRUCT` after the member that opens it.
pub fn section_names(text: &str) -> BTreeMap<String, Vec<String>> {
    fn walk(parsed: &ParsedInterfaceText, index: usize, names: &mut Vec<String>) {
        let node = &parsed.nodes[index];
        names.push(node.name.to_ascii_uppercase());
        for child in &node.children {
            walk(parsed, *child, names);
        }
    }
    let parsed = parse_interface_text(text);
    let mut sections = BTreeMap::<String, Vec<String>>::new();
    for (section, index) in parsed
        .roots
        .iter()
        .filter(|(section, _)| section != "GLOBAL")
    {
        walk(
            &parsed,
            *index,
            sections.entry(section.clone()).or_default(),
        );
    }
    sections
}

// The shape of a UDT read from its declaration text (`STRUCT a : INT; ...
// END_STRUCT`), to compare with a record that expanded it: the record of an
// FC returning a UDT holds RET_VAL as the STRUCT the UDT is, the UDT's
// number nowhere (oracle lq43c, `FUNCTION FC60300 : UDT60300`, RET_VAL
// `11 06 02 05 02 08 02`).

/// The UDTs a text may name besides its own members.
pub struct UdtTexts<'a> {
    /// The declaration text of each UDT, by number: its `STRUCT ...
    /// END_STRUCT`, or a whole source with `TYPE` and `END_TYPE` around it.
    pub texts: &'a BTreeMap<u16, String>,
    /// The UDT a quoted symbol names.
    pub symbol: &'a dyn Fn(&str) -> Option<u16>,
}

/// A UDT as a caller of an FC returning it sees it: the STRUCT it expands
/// to, and its members' names. SCL takes an FC's UDT result into a target
/// of the same member names and types, whatever its number, and refuses
/// one of the same layout under other names (oracle lq44a: FC60320 :
/// UDT60320 assigned to a UDT60321 of the same names compiles to the same
/// code, to a UDT60322 of other names "Invalid data type").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UdtLayout {
    pub shape: TypeShape,
    /// Every member's path in text order, a nested one after the member
    /// holding it (`inner`, `inner.a`, `inner.b`, `c`); an ARRAY's element
    /// members under the ARRAY's name. With equal shapes, equal paths are
    /// equal names throughout. Upper case: SCL identifiers are not
    /// case-sensitive (manual "S7-SCL V5.3", Identifiers: AnNa and AnnA are
    /// identical).
    pub names: Vec<String>,
}

impl UdtLayout {
    /// UDT `number` as declared, the UDTs it holds expanded as a record
    /// expands them; `None` when a text is missing, a type in it has no
    /// shape here (an FB, an unknown keyword, a symbol not a UDT's) or the
    /// UDT holds itself.
    pub fn of(number: u16, udts: &UdtTexts<'_>) -> Option<UdtLayout> {
        let mut reader = Reader {
            udts,
            open: BTreeSet::new(),
            names: Vec::new(),
        };
        let shape = reader.udt(number, "")?;
        Some(UdtLayout {
            shape,
            names: reader.names,
        })
    }
}

struct Reader<'u, 'a> {
    udts: &'u UdtTexts<'a>,
    /// The UDTs being read, outermost first: one of them again is a cycle.
    open: BTreeSet<u16>,
    /// The member paths read so far.
    names: Vec<String>,
}

impl Reader<'_, '_> {
    /// `path`: the member holding the UDT, empty for the UDT itself.
    fn udt(&mut self, number: u16, path: &str) -> Option<TypeShape> {
        if !self.open.insert(number) {
            return None;
        }
        let parsed = parse_interface_text(self.udts.texts.get(&number)?);
        let members = (parsed.roots.iter())
            .map(|&(_, index)| self.node(&parsed, index, path))
            .collect::<Option<Vec<_>>>();
        self.open.remove(&number);
        Some(TypeShape::Struct(members?))
    }

    fn node(
        &mut self,
        parsed: &ParsedInterfaceText,
        index: usize,
        outer: &str,
    ) -> Option<TypeShape> {
        let node = parsed.nodes.get(index)?;
        let path = match outer {
            "" => node.name.clone(),
            outer => format!("{outer}.{}", node.name),
        };
        self.names.push(path.to_ascii_uppercase());
        self.declared(
            &DeclaredType::parse(&node.ty),
            parsed,
            &node.children,
            &path,
        )
    }

    /// `children`: the members a STRUCT (or an ARRAY of one) opens.
    fn declared(
        &mut self,
        ty: &DeclaredType,
        parsed: &ParsedInterfaceText,
        children: &[usize],
        path: &str,
    ) -> Option<TypeShape> {
        Some(match ty {
            DeclaredType::Struct => TypeShape::Struct(
                (children.iter())
                    .map(|&child| self.node(parsed, child, path))
                    .collect::<Option<_>>()?,
            ),
            DeclaredType::Array { bounds, element } => TypeShape::Array {
                bounds: (bounds.iter())
                    .map(|&(lower, upper)| {
                        Some(Bounds {
                            lower: i16::try_from(lower).ok()?,
                            upper: i16::try_from(upper).ok()?,
                        })
                    })
                    .collect::<Option<_>>()?,
                element: Box::new(self.declared(element.as_deref()?, parsed, children, path)?),
            },
            DeclaredType::Udt(number) => self.udt(*number, path)?,
            DeclaredType::Symbol(symbol) => self.udt((self.udts.symbol)(symbol)?, path)?,
            // a STRING without a length holds 254 characters
            DeclaredType::String(capacity) => TypeShape::String {
                capacity: u8::try_from(capacity.unwrap_or(254)).ok()?,
            },
            DeclaredType::Fb(_) | DeclaredType::Sfb(_) => return None,
            keyword @ DeclaredType::Keyword(_) => TypeShape::Scalar(keyword.data_type()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DataType::{Bool, DateAndTime, Int, Real};

    /// A continuation line (`BOOL := FALSE;` after `ARRAY [..] OF`) names
    /// nothing; STRUCT members follow the member that opens them; a UDT's
    /// bare STRUCT and the code after the sections name nothing.
    /// A `//` in a string or a quoted symbol does not start the comment.
    #[test]
    fn section_names_list_the_declarations_in_text_order() {
        let text = "TYPE UDT 5\r\n  STRUCT \r\n   u : INT ;\r\n  END_STRUCT ;\r\nEND_TYPE\r\nFUNCTION_BLOCK FB 6\r\nVAR_INPUT\r\n  a : ARRAY  [1 .. 2 ] OF //bits\r\n  BOOL  := FALSE;\t//init\r\n  b : INT ;\r\nEND_VAR\r\nVAR\r\n  s : STRUCT \r\n   x : INT ;\r\n   y : BOOL ;\r\n  END_STRUCT ;\t\r\n  z : WORD ;\r\nEND_VAR\r\nBEGIN\r\nM1:   L     #b;\r\nEND_FUNCTION_BLOCK\r\n";
        let names = section_names(text);
        assert_eq!(
            names,
            BTreeMap::from([
                ("VAR_INPUT".to_owned(), vec!["A".to_owned(), "B".to_owned()]),
                (
                    "VAR".to_owned(),
                    ["S", "X", "Y", "Z"].map(str::to_owned).to_vec()
                ),
            ])
        );
    }

    /// The tree of a text, one line each: `[section] name : type`, members
    /// indented under theirs.
    fn render(text: &str) -> String {
        fn node(parsed: &ParsedInterfaceText, index: usize, depth: usize, out: &mut String) {
            let n = &parsed.nodes[index];
            out.push_str(&format!("{}{} : {}\n", " ".repeat(depth), n.name, n.ty));
            for child in &n.children {
                node(parsed, *child, depth + 1, out);
            }
        }
        let parsed = parse_interface_text(text);
        let mut out = String::new();
        for (section, index) in &parsed.roots {
            out.push_str(&format!("[{section}] "));
            node(&parsed, *index, 0, &mut out);
        }
        out
    }

    /// Members nest by STRUCT and END_STRUCT, not by indentation; the body
    /// of a UDT after the member typed by it is that member's.
    #[test]
    fn nesting_follows_the_keywords() {
        let cases: &[(&str, &str)] = &[
            // no indentation at all
            (
                "VAR\ns : STRUCT\nx : INT;\nEND_STRUCT;\nz : INT;\nEND_VAR\n",
                "[VAR] s : STRUCT\n x : INT\n[VAR] z : INT\n",
            ),
            // indented as members, but the STRUCT is not closed
            (
                "VAR\n  s : STRUCT\n   x : INT ;\n  z : INT ;\nEND_VAR\n  w : INT ;\n",
                "[VAR] s : STRUCT\n x : INT\n z : INT\n",
            ),
            // the body of a UDT after the member typed by it (an upload's text)
            (
                "VAR\n  u : UDT 5\n  STRUCT\n   x : INT ;\n  END_STRUCT ;\n  v : ARRAY [1..2 ] OF \"Ud\";\n  STRUCT\n   y : BOOL ;\n  END_STRUCT ;\n  z : INT ;\nEND_VAR\n",
                "[VAR] u : UDT 5\n x : INT\n[VAR] v : ARRAY [1..2 ] OF \"Ud\"\n y : BOOL\n[VAR] z : INT\n",
            ),
            // the body of a UDT typing the first member of a STRUCT
            (
                "VAR\n  s : STRUCT\n   u : UDT 5\n   STRUCT\n    x : INT ;\n   END_STRUCT ;\n   z : INT ;\n  END_STRUCT ;\nEND_VAR\n",
                "[VAR] s : STRUCT\n u : UDT 5\n  x : INT\n z : INT\n",
            ),
            // a bare STRUCT after another type names nothing
            (
                "VAR\n  a : INT ;\n  STRUCT\n   b : INT ;\n  END_STRUCT ;\n  c : INT ;\nEND_VAR\n",
                "[VAR] a : INT\n[VAR] b : INT\n[VAR] c : INT\n",
            ),
            // a global DB's whole STRUCT, nested members
            (
                "STRUCT\n  a : INT ;\n  s : STRUCT\n   b : BOOL ;\n  END_STRUCT ;\n  c : ARRAY [1..2] OF STRUCT\n   d : INT ;\n  END_STRUCT ;\nEND_STRUCT ;\nBEGIN\n  a := 1;\n",
                "[GLOBAL] a : INT\n[GLOBAL] s : STRUCT\n b : BOOL\n[GLOBAL] c : ARRAY [1..2] OF STRUCT\n d : INT\n",
            ),
            // a line comment `(* *)` declares nothing
            (
                "VAR\n  (* a : b *)\n  c : INT ;\nEND_VAR\n",
                "[VAR] c : INT\n",
            ),
            // quotes and attributes are not of the name
            (
                "VAR_INPUT\n  \"Motor\" : INT  := 5;\n  ID {S7_co := 'pbk'}: WORD ;\nEND_VAR\n",
                "[VAR_INPUT] Motor : INT\n[VAR_INPUT] ID : WORD\n",
            ),
        ];
        for (text, tree) in cases {
            assert_eq!(render(text), *tree, "{text}");
        }
    }

    fn texts(rows: &[(u16, &str)]) -> BTreeMap<u16, String> {
        rows.iter().map(|&(n, t)| (n, t.to_owned())).collect()
    }

    fn layout(number: u16, texts: &BTreeMap<u16, String>) -> Option<UdtLayout> {
        let symbol = |name: &str| (name == "Inner").then_some(1);
        UdtLayout::of(
            number,
            &UdtTexts {
                texts,
                symbol: &symbol,
            },
        )
    }

    fn shape(number: u16, texts: &BTreeMap<u16, String>) -> Option<TypeShape> {
        layout(number, texts).map(|layout| layout.shape)
    }

    /// The UDT texts as a project stores them (oracle lq43c: UDT60301 is
    /// `STRUCT \t / inner : UDT 60300;\t / c : BOOL ;\t / END_STRUCT ;\t`)
    /// and as a build writes them, `TYPE` and `END_TYPE` around; a member
    /// UDT by number or by symbol, ARRAY, STRING with and without length,
    /// initial values ignored. One row per case.
    #[test]
    fn a_udt_text_reads_as_the_struct_it_expands_to() {
        let pair = || TypeShape::Struct(vec![TypeShape::Scalar(Int), TypeShape::Scalar(Real)]);
        let defs = texts(&[
            (
                1,
                "\r\n  STRUCT \t\r\n   a : INT ;\t\r\n   b : REAL ;\t\r\n  END_STRUCT ;\t",
            ),
            (
                2,
                "\r\n  STRUCT \t\r\n   inner : UDT 1;\t\r\n   c : BOOL ;\t\r\n  END_STRUCT ;\t",
            ),
            (
                3,
                "TYPE UDT 3\nVERSION : 0.0\n\n  STRUCT \t\n   inner : \"Inner\";\t\n   \
                 c : BOOL := TRUE;\t\n  END_STRUCT ;\t\nEND_TYPE",
            ),
            (
                4,
                "STRUCT\n s : STRING [8];\n t : STRING;\n d : DATE_AND_TIME;\n \
                 v : ARRAY [1 .. 2, 0 .. 1 ] OF INT;\n w : ARRAY [1 .. 2 ] OF STRUCT\n  \
                 x : INT;\n END_STRUCT;\nEND_STRUCT",
            ),
            (5, "STRUCT\n f : FB 7;\nEND_STRUCT"),
            (6, "STRUCT\n me : UDT 6;\nEND_STRUCT"),
            (7, "STRUCT\n gone : UDT 99;\nEND_STRUCT"),
        ]);
        let array = |bounds: &[(i16, i16)], element: TypeShape| TypeShape::Array {
            bounds: (bounds.iter())
                .map(|&(lower, upper)| Bounds { lower, upper })
                .collect(),
            element: Box::new(element),
        };
        let nested = TypeShape::Struct(vec![pair(), TypeShape::Scalar(Bool)]);
        let rows: [(u16, Option<TypeShape>); 8] = [
            (1, Some(pair())),
            (2, Some(nested.clone())),
            (3, Some(nested)),
            (
                4,
                Some(TypeShape::Struct(vec![
                    TypeShape::String { capacity: 8 },
                    TypeShape::String { capacity: 254 },
                    TypeShape::Scalar(DateAndTime),
                    array(&[(1, 2), (0, 1)], TypeShape::Scalar(Int)),
                    array(&[(1, 2)], TypeShape::Struct(vec![TypeShape::Scalar(Int)])),
                ])),
            ),
            (5, None),
            (6, None),
            (7, None),
            (8, None),
        ];
        for (number, expected) in rows {
            assert_eq!(shape(number, &defs), expected, "UDT {number}");
        }
    }

    /// The member paths, nested ones after the member holding them, a
    /// member UDT's under the member's name, an ARRAY's element members
    /// under the ARRAY's (the UDTs of the shapes test above).
    #[test]
    fn a_udt_layout_names_every_member_by_its_path() {
        let defs = texts(&[
            (1, "STRUCT\n a : INT;\n b : REAL;\nEND_STRUCT"),
            (2, "STRUCT\n Inner : UDT 1;\n c : BOOL;\nEND_STRUCT"),
            (
                3,
                "STRUCT\n w : ARRAY [1 .. 2 ] OF STRUCT\n  x : INT;\n END_STRUCT;\n \
                 i : \"Inner\";\nEND_STRUCT",
            ),
        ]);
        let rows: [(u16, &[&str]); 3] = [
            (1, &["A", "B"]),
            (2, &["INNER", "INNER.A", "INNER.B", "C"]),
            (3, &["W", "W.X", "I", "I.A", "I.B"]),
        ];
        for (number, names) in rows {
            let read = layout(number, &defs).expect("a layout");
            assert_eq!(read.names, names, "UDT {number}");
        }
    }
}
