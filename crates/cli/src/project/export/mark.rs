//! The proposed names of a block marked in its declarations: a declaration
//! naming a variable whose name is a proposal waiting ends
//! `// proposed #123: <comment>`, so a reader of the export tells a name
//! that is the project's from one that is a guess.

use std::collections::BTreeMap;

use sclbench_mc7::split_comment;

/// A proposal waiting that the text shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Proposal {
    pub id: i64,
    pub comment: String,
}

/// `text` with every declaration whose path (the names of the STRUCTs it
/// is in and its own, joined by `.`) is a key of `proposals` marked, and
/// one that is a key of `notes` followed by its note (`// note`, before a
/// proposal's mark). Only the declarations before `BEGIN` are read; the
/// rest is left as it is.
pub(super) fn mark_declarations(
    text: &str,
    proposals: &BTreeMap<String, Proposal>,
    notes: &BTreeMap<String, String>,
) -> String {
    if proposals.is_empty() && notes.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut stack: Vec<String> = Vec::new();
    let mut declarations = true;
    for raw in text.lines() {
        let line = raw.trim_end();
        let mut done = line.to_owned();
        if declarations {
            let (code, _) = split_comment(line);
            let code = code.trim();
            if code.eq_ignore_ascii_case("BEGIN") {
                declarations = false;
            } else if let Some(path) = step(code, &mut stack) {
                done = annotated(line, proposals.get(&path), notes.get(&path));
            }
        }
        out += &done;
        out.push('\n');
    }
    out
}

/// `line` with its note and the mark of its proposal. A note alone leaves
/// the declaration's own comment; with a proposal the comment is the
/// proposal's.
fn annotated(line: &str, proposal: Option<&Proposal>, note: Option<&String>) -> String {
    let (code, _) = split_comment(line);
    let mut done = match (proposal, note) {
        (None, Some(_)) => line.to_owned(),
        (None, None) => return line.to_owned(),
        _ => code.trim_end().to_owned(),
    };
    if let Some(note) = note {
        done += &format!(" // {note}");
    }
    if let Some(proposal) = proposal {
        done += &format!(" // proposed #{}", proposal.id);
        if !proposal.comment.is_empty() {
            done += &format!(": {}", proposal.comment);
        }
    }
    done
}

/// Follows the STRUCT nesting over one line of code; the path of the
/// declaration on it, if it is one.
fn step(code: &str, stack: &mut Vec<String>) -> Option<String> {
    let upper = code.to_ascii_uppercase();
    let bare = upper.trim_end_matches(';').trim();
    if bare == "STRUCT" {
        stack.push(String::new());
        return None;
    }
    if bare.starts_with("END_STRUCT") {
        stack.pop();
        return None;
    }
    if matches!(
        bare,
        "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR" | "VAR_TEMP" | "END_VAR"
    ) || bare.starts_with("VAR ")
    {
        stack.clear();
        return None;
    }
    let (name, ty) = declared(code)?;
    let opens = ty.to_ascii_uppercase().ends_with("STRUCT") && !code.ends_with(';');
    let path: Vec<&str> = stack
        .iter()
        .map(String::as_str)
        .chain([name])
        .filter(|part| !part.is_empty())
        .collect();
    let found = path.join(".");
    if opens {
        stack.push(name.to_owned());
    }
    Some(found)
}

/// `name : type` of a declaration line, the attributes `{...}` of the name
/// left out; none for a line that is no declaration.
fn declared(code: &str) -> Option<(&str, &str)> {
    let bytes = code.as_bytes();
    let colon = (0..bytes.len()).find(|&i| bytes[i] == b':' && bytes.get(i + 1) != Some(&b'='))?;
    let name = code[..colon].split('{').next()?.trim();
    let ty = code[colon + 1..].trim();
    (!name.is_empty() && !ty.is_empty() && !name.contains(' ')).then_some((name, ty))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proposals(list: &[(&str, i64, &str)]) -> BTreeMap<String, Proposal> {
        list.iter()
            .map(|&(path, id, comment)| {
                (
                    path.to_owned(),
                    Proposal {
                        id,
                        comment: comment.to_owned(),
                    },
                )
            })
            .collect()
    }

    fn none() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// A note stands before the mark of a proposal and keeps a comment of
    /// the declaration's own when it is alone; a STRUCT is found by its path.
    #[test]
    fn a_note_goes_before_the_mark_and_keeps_the_comment() {
        let text = "VAR_IN_OUT\n  Dev : STRUCT; // own\n  Pump : STRUCT\n   Run : BOOL ;\n  END_STRUCT ;\nEND_VAR\nBEGIN\n";
        let notes: BTreeMap<String, String> = [("Dev", "same as 1 other"), ("Pump", "same as 2")]
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        let got = mark_declarations(text, &proposals(&[("Dev", 4, "a device")]), &notes);
        assert!(
            got.contains("  Dev : STRUCT; // same as 1 other // proposed #4: a device\n"),
            "{got}"
        );
        assert!(got.contains("  Pump : STRUCT // same as 2\n"), "{got}");
        let alone = mark_declarations(text, &proposals(&[]), &notes);
        assert!(
            alone.contains("  Dev : STRUCT; // own // same as 1 other\n"),
            "{alone}"
        );
    }

    #[test]
    fn a_proposed_declaration_ends_with_its_mark() {
        let text = "VAR_INPUT\n  Speed : REAL; // set point\n  IN1 : INT;\nEND_VAR\nBEGIN\n  Speed := 1.0;\nEND_FUNCTION\n";
        let got = mark_declarations(text, &proposals(&[("Speed", 7, "set point")]), &none());
        assert_eq!(
            got,
            "VAR_INPUT\n  Speed : REAL; // proposed #7: set point\n  IN1 : INT;\nEND_VAR\nBEGIN\n  Speed := 1.0;\nEND_FUNCTION\n"
        );
    }

    #[test]
    fn a_proposal_without_comment_has_only_its_id() {
        let got = mark_declarations(
            "VAR\n  a : BOOL;\nEND_VAR\n",
            &proposals(&[("a", 3, "")]),
            &none(),
        );
        assert_eq!(got, "VAR\n  a : BOOL; // proposed #3\nEND_VAR\n");
    }

    /// A member is told apart by the STRUCTs it is in: `Pump.Run` is not
    /// the `Run` of another STRUCT, and the DB's bare STRUCT is no part of
    /// the path.
    #[test]
    fn a_member_is_found_by_its_path() {
        let text = "  STRUCT \t\n   Pump : STRUCT\n    Run : BOOL ;\t\n   END_STRUCT ;\t\n   Valve : STRUCT\n    Run : BOOL ;\t\n   END_STRUCT ;\t\n  END_STRUCT ;\t\nBEGIN\n   Run := TRUE;\n";
        let got = mark_declarations(text, &proposals(&[("Valve.Run", 9, "open")]), &none());
        assert_eq!(got.matches("proposed").count(), 1, "{got}");
        assert!(
            got.contains("    Run : BOOL ; // proposed #9: open"),
            "{got}"
        );
        assert!(got.contains("   Run := TRUE;"), "{got}");
    }

    #[test]
    fn attributes_and_code_after_begin_are_left_alone() {
        let text = "VAR\n  x {S7_m_c := 'true'} : BOOL;\nEND_VAR\nBEGIN\n  x : y;\n";
        let got = mark_declarations(text, &proposals(&[("x", 1, "c")]), &none());
        assert!(
            got.contains("{S7_m_c := 'true'} : BOOL; // proposed #1: c"),
            "{got}"
        );
        assert!(got.ends_with("  x : y;\n"), "{got}");
    }
}
