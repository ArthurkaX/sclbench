//! The `STRUCT ... END_STRUCT ;` text of a global DB rebuilt from its SSBPART
//! declaration list, for projects that carry no declaration text (uploads).
//! The layout follows the text STEP 7's "Generate source" writes: a tab ends
//! every STRUCT and member line, members sit one space deeper than their
//! STRUCT, and `ARRAY  [1 .. 16 ]` / `STRING  [25 ]` keep the two spaces and
//! the space before `]`. Explicit initializers follow the list. Only
//! db_struct_with_initials includes them. BEGIN holds the actual image.

use crate::db_ssb::{DbEntry, DbShape, db_origin, parse_db_entries};
use crate::interface::{Bounds, Datum, InitialValue, Interface, Section};

/// The STRUCT declaration of a global DB, lines joined with `\n`; `None` when
/// the list does not parse or the DB is not a single-STRUCT global DB.
pub fn db_struct_declaration(ssbpart: &[u8]) -> Option<String> {
    global_declaration(ssbpart, None)
}

/// GenerateSource prints explicit initializers from the tail of the declaration
/// record even on an upload. Never synthesize them from the current DB image.
pub fn db_struct_with_initials(ssbpart: &[u8]) -> Option<String> {
    let interface = Interface::try_from_ssbpart(ssbpart)?;
    let values = interface.initial_values()?;
    if values.keys().any(|&i| i != 0) {
        return None;
    }
    global_declaration(ssbpart, values.get(&0))
}

fn global_declaration(ssbpart: &[u8], value: Option<&InitialValue>) -> Option<String> {
    if !db_origin(ssbpart)?.is_global() {
        return None;
    }
    let roots = parse_db_entries(ssbpart)?;
    let [root] = roots.as_slice() else {
        return None;
    };
    let DbShape::Struct(_) = root.shape else {
        return None;
    };
    let mut lines = Vec::new();
    entry_lines(root, 2, "", &mut lines, value)?;
    Some(lines.join("\n"))
}

/// A global DB's declaration list that decoded to no members at all: a
/// really empty DB, which a build copies since STEP 7 rejects an empty
/// `STRUCT` and `BEGIN` straight after the header.
pub fn db_struct_is_empty(ssbpart: &[u8]) -> bool {
    db_origin(ssbpart).is_some_and(|origin| origin.is_global())
        && parse_db_entries(ssbpart).is_some_and(|roots| roots.is_empty())
}

/// The declarations of any DB (global, UDT-declared or an instance DB) rebuilt from its
/// SSBPART list, without initial or actual values: global DBs as one `STRUCT`, instance DBs
/// grouped by their declaration sections (`VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT`, `VAR`).
/// `None` when the list does not parse or has no declarations this crate can render.
pub fn db_declaration(ssbpart: &[u8]) -> Option<String> {
    let origin = db_origin(ssbpart)?;
    let roots = parse_db_entries(ssbpart)?;
    if origin.is_global() {
        let [root] = roots.as_slice() else {
            return None;
        };
        let DbShape::Struct(_) = root.shape else {
            return None;
        };
        let mut lines = Vec::new();
        entry_lines(root, 2, "", &mut lines, None)?;
        return Some(lines.join("\n"));
    }
    let mut out = Vec::new();
    let mut section: Option<Section> = None;
    for entry in &roots {
        if entry.section == Section::Temp {
            continue;
        }
        if section != Some(entry.section) {
            if section.is_some() {
                out.push("END_VAR".to_string());
            }
            let heading = entry.section.heading()?;
            out.push(heading.to_string());
            section = Some(entry.section);
        }
        let head = match &entry.name {
            Some(name) => format!("{name} : "),
            None => String::new(),
        };
        entry_lines(entry, 2, &head, &mut out, None)?;
    }
    if section.is_some() {
        out.push("END_VAR".to_string());
    }
    Some(out.join("\n"))
}

/// `head` is `name : ` for a named member, empty for the root.
fn entry_lines(
    entry: &DbEntry,
    indent: usize,
    head: &str,
    out: &mut Vec<String>,
    value: Option<&InitialValue>,
) -> Option<()> {
    let pad = " ".repeat(indent);
    let mut prefix = format!("{pad}{head}");
    let (shape, value) = match &entry.shape {
        DbShape::Array { bounds, element } => {
            prefix.push_str(&format!("ARRAY  [{} ] OF ", bounds_text(bounds)));
            let value = match value {
                Some(InitialValue::Element(v)) => Some(v.as_ref()),
                other => other,
            };
            (&element.shape, value)
        }
        shape => (shape, value),
    };
    if let DbShape::Struct(members) = shape {
        let values = match value {
            None => None,
            Some(InitialValue::Struct(map)) if map.keys().all(|&i| i < members.len()) => Some(map),
            _ => return None,
        };
        out.push(format!("{prefix}STRUCT \t"));
        for (i, member) in members.iter().enumerate() {
            let head = format!("{} : ", member.name.as_deref().unwrap_or_default());
            entry_lines(
                member,
                indent + 1,
                &head,
                out,
                values.and_then(|m| m.get(&i)),
            )?;
        }
        out.push(format!("{pad}END_STRUCT ;\t"));
    } else {
        let ty = leaf_type(shape);
        let line = match value {
            None => ty,
            Some(v) => format!("{} := {};", ty.strip_suffix(';')?, generated_initial(v)?),
        };
        out.push(format!("{prefix}{line}\t"));
    }
    Some(())
}

fn generated_initial(value: &InitialValue) -> Option<String> {
    // STEP 7's spelling of a NAN or an infinity here has no evidence
    let finite = |datum: &Datum| !matches!(datum, Datum::Real(real) if !real.is_finite());
    match value {
        InitialValue::Scalar(datum) if !finite(datum) => None,
        InitialValue::Scalar(_) => value.awl_text(),
        InitialValue::Array(runs) => {
            // Only a single run has a verified spelling. In particular a
            // CHAR array may instead be written as a quoted string.
            let [run] = runs.as_slice() else { return None };
            if matches!(run.value, Datum::Char(_)) || !finite(&run.value) {
                return None;
            }
            let text = run.value.awl_literal()?;
            Some(if run.repeat == 1 {
                text
            } else {
                format!("{} ({text}) ", run.repeat)
            })
        }
        _ => None,
    }
}

fn bounds_text(bounds: &[Bounds]) -> String {
    bounds
        .iter()
        .map(|b| format!("{} .. {}", b.lower, b.upper))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A non-STRUCT, non-ARRAY type with its `;` (STEP 7 writes `STRING  [25 ];`
/// without the space the other types have).
fn leaf_type(shape: &DbShape) -> String {
    match shape {
        DbShape::Scalar(ty) => format!("{} ;", ty.declaration_name()),
        DbShape::String { capacity } => format!("STRING  [{capacity} ];"),
        DbShape::Pointer => "ANY ;".to_string(),
        // Nested composites are handled by the caller.
        DbShape::Struct(_) | DbShape::Array { .. } => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_initializers_are_typed_and_keep_the_repeat_count() {
        let mut ssb = vec![
            5, 1, 0, 16, 0, 11, 0, 17, 4, 3, 1, 12, 5, 12, 16, 12, 1, 0, 0, 3, 0, 5, 4, 1, 0xff,
            0xff, 1, 0, 0, 1, 3, 0, 5, 0,
        ];
        let text = db_struct_with_initials(&ssb).unwrap();
        assert!(text.contains("STAT0 : BOOL  := TRUE;\t"));
        assert!(text.contains("STAT1 : INT  := -1;\t"));
        assert!(text.contains("STAT2 : ARRAY  [0 .. 3 ] OF INT  := 3 (5) ;\t"));
        assert!(!db_struct_declaration(&ssb).unwrap().contains(":="));
        ssb.pop();
        assert_eq!(db_struct_with_initials(&ssb), None);
    }

    #[test]
    fn a_non_finite_real_initializer_needs_step7() {
        for (value, written) in [
            (1.5, true),
            (f32::NAN, false),
            (f32::INFINITY, false),
            (f32::NEG_INFINITY, false),
        ] {
            let scalar = InitialValue::Scalar(Datum::Real(value));
            assert_eq!(generated_initial(&scalar).is_some(), written, "{value}");
        }
    }

    #[test]
    fn char_array_initializer_needs_step7() {
        let ssb = [
            5, 1, 0, 12, 0, 7, 0, 17, 4, 1, 16, 12, 1, 1, 0, 2, 0, 3, 4, 1, 0, 0, 1, 1, 0, 32,
        ];
        assert!(db_struct_declaration(&ssb).is_some());
        assert_eq!(db_struct_with_initials(&ssb), None);
    }

    /// A global DB declared from UDT 41 (`0c 29 00`): the records are a
    /// STRUCT global DB's (oracle: PLCSIM upload of the synthetic mega project, DB40).
    #[test]
    fn rebuilds_the_struct_of_a_udt_declared_db() {
        let ssbpart = [
            0x0c, 0x29, 0, 0x0d, 0, 0, 0, 0x11, 4, 5, 7, 4, 8, 4, 8, 4, 8, 4, 8, 4,
        ];
        let expected = [
            "  STRUCT \t",
            "   STAT0 : DINT ;\t",
            "   STAT1 : REAL ;\t",
            "   STAT2 : REAL ;\t",
            "   STAT3 : REAL ;\t",
            "   STAT4 : REAL ;\t",
            "  END_STRUCT ;\t",
        ]
        .join("\n");
        assert_eq!(db_struct_declaration(&ssbpart), Some(expected));
    }

    /// Synthetic list: INT, BOOL, ARRAY [1 .. 3] OF INT, STRING [25], and a
    /// nested STRUCT with one INT. Spacing follows Generate source texts of
    /// the corpus (aligned by eye, no customer bytes here).
    #[test]
    fn rebuilds_a_global_struct_with_positional_names() {
        let ssbpart = [
            5, 0, 0, 24, 0, 0, 0, // header, list length 24
            0x11, 4, 5, // root STRUCT, 5 members
            5, 4, // INT
            1, 4, // BOOL
            0x10, 4, 1, 1, 0, 3, 0, 5, 4, // ARRAY [1 .. 3] OF INT
            0x13, 4, 25, // STRING [25]
            0x11, 4, 1, 5, 4, // STRUCT { INT }
        ];
        let expected = [
            "  STRUCT \t",
            "   STAT0 : INT ;\t",
            "   STAT1 : BOOL ;\t",
            "   STAT2 : ARRAY  [1 .. 3 ] OF INT ;\t",
            "   STAT3 : STRING  [25 ];\t",
            "   STAT4 : STRUCT \t",
            "    STAT5 : INT ;\t",
            "   END_STRUCT ;\t",
            "  END_STRUCT ;\t",
        ]
        .join("\n");
        assert_eq!(db_struct_declaration(&ssbpart), Some(expected));
    }

    #[test]
    fn an_instance_db_renders_its_fields_by_section() {
        // FB 1 instance: IN INT (section 1), STAT BOOL (section 4)
        let list = [0x05, 0x01, 0x01, 0x04];
        let mut ssbpart = vec![0x0a, 1, 0, list.len() as u8, 0, 0, 0];
        ssbpart.extend_from_slice(&list);
        assert_eq!(
            db_declaration(&ssbpart).as_deref(),
            Some("VAR_INPUT\n  IN0 : INT ;\t\nEND_VAR\nVAR\n  STAT1 : BOOL ;\t\nEND_VAR")
        );
        assert_eq!(db_struct_declaration(&ssbpart), None);
    }

    #[test]
    fn an_instance_db_has_no_struct_declaration() {
        let ssbpart = [0x0a, 7, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
        assert_eq!(db_struct_declaration(&ssbpart), None);
    }
}
