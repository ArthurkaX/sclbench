//! The `STRUCT ... END_STRUCT ;` text of a global DB rebuilt from its SSBPART
//! declaration list, for projects that carry no declaration text (uploads).
//! The layout follows the text STEP 7's "Generate source" writes: a tab ends
//! every STRUCT and member line, members sit one space deeper than their
//! STRUCT, and `ARRAY  [1 .. 16 ]` / `STRING  [25 ]` keep the two spaces and
//! the space before `]`. Initial values are not in the list; they are the
//! `BEGIN` section's business.

use crate::db_ssb::{DbEntry, DbShape, db_origin, parse_db_entries};
use crate::interface::Bounds;

/// The STRUCT declaration of a global DB, lines joined with `\n`; `None` when
/// the list does not parse or the DB is not a single-STRUCT global DB.
pub fn db_struct_declaration(ssbpart: &[u8]) -> Option<String> {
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
    entry_lines(root, 2, "", &mut lines);
    Some(lines.join("\n"))
}

/// `head` is `name : ` for a named member, empty for the root.
fn entry_lines(entry: &DbEntry, indent: usize, head: &str, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match &entry.shape {
        DbShape::Struct(members) => {
            out.push(format!("{pad}{head}STRUCT \t"));
            for member in members {
                let head = format!("{} : ", member.name.as_deref().unwrap_or_default());
                entry_lines(member, indent + 1, &head, out);
            }
            out.push(format!("{pad}END_STRUCT ;\t"));
        }
        DbShape::Array { bounds, element } => {
            let prefix = format!("ARRAY  [{} ] OF ", bounds_text(bounds));
            match &element.shape {
                DbShape::Struct(_) => {
                    entry_lines(element, indent, &format!("{head}{prefix}"), out);
                }
                shape => out.push(format!("{pad}{head}{prefix}{}\t", leaf_type(shape))),
            }
        }
        shape => out.push(format!("{pad}{head}{}\t", leaf_type(shape))),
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
    fn an_instance_db_has_no_struct_declaration() {
        let ssbpart = [0x0a, 7, 0, 5, 0, 0, 0, 0x11, 4, 1, 5, 4];
        assert_eq!(db_struct_declaration(&ssbpart), None);
    }
}
