//! The taken DB's declaration text rewritten name by name from its parsed
//! tree. The rewriter never searches the text: it replaces the span of a
//! declaration's name and the spans of the path segments of `BEGIN`
//! assignments.

use crate::project::core::layout::{Node, ParsedText, unquote_name};
use std::collections::BTreeMap;

/// Formats a new member name for a declaration and its references.
pub fn format_name(name: &str) -> Result<String, String> {
    if name.contains('"') || name.contains('\n') || name.contains('\r') {
        return Err(format!("name {name:?} cannot be quoted in SCL"));
    }
    if crate::project::name_check::identifier_refusal(name).is_none() {
        Ok(name.to_owned())
    } else {
        Ok(format!("\"{name}\""))
    }
}

/// The new text with each selected path's leaf name changed and its
/// declaration comment added where there was none. Every other byte stays.
pub fn rename_text(
    parsed: &ParsedText,
    selected: &BTreeMap<String, String>,
    comments: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut ops: Vec<(usize, usize, String)> = Vec::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (path, new) in selected {
        names.insert(path.clone(), format_name(new)?);
    }
    collect_decl_ops(&parsed.roots, &names, comments, &mut ops);
    for a in &parsed.assignments {
        for depth in 0..a.segments.len() {
            let path = a.segments[..=depth]
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(".");
            if let Some(new) = names.get(&path) {
                ops.push((
                    a.segments[depth].span.0,
                    a.segments[depth].span.1,
                    new.clone(),
                ));
            }
        }
    }
    check_duplicates(&parsed.roots, &names)?;
    ops.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut text = parsed.text.clone();
    let mut last_start = usize::MAX;
    for (start, end, rep) in ops {
        if end > text.len() || start > end {
            return Err("internal: span outside text".into());
        }
        if end > last_start && start != end {
            return Err("internal: overlapping rename spans".into());
        }
        if start == end {
            text.insert_str(start, &rep);
        } else {
            text.replace_range(start..end, &rep);
        }
        last_start = start;
    }
    Ok(text)
}

fn collect_decl_ops(
    nodes: &[Node],
    names: &BTreeMap<String, String>,
    comments: &BTreeMap<String, String>,
    ops: &mut Vec<(usize, usize, String)>,
) {
    for node in nodes {
        if let Some(new) = names.get(&node.path) {
            ops.push((node.name_span.0, node.name_span.1, new.clone()));
        }
        if !node.has_comment
            && let Some(comment) = comments.get(&node.path)
            && !comment.trim().is_empty()
            && crate::text::cp1252_missing(comment).is_none()
        {
            ops.push((
                node.comment_at,
                node.comment_at,
                format!(" // {}", comment.trim()),
            ));
        }
        collect_decl_ops(&node.children, names, comments, ops);
    }
}

fn check_duplicates(nodes: &[Node], names: &BTreeMap<String, String>) -> Result<(), String> {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for node in nodes {
        let name = names
            .get(&node.path)
            .map(|s| unquote_name(s))
            .unwrap_or_else(|| node.name.clone());
        let key = name.to_ascii_lowercase();
        if let Some(other) = seen.insert(key, node.path.clone()) {
            return Err(format!(
                "two members would be named {name}: {} and {}",
                other, node.path
            ));
        }
    }
    for node in nodes {
        let child_names: BTreeMap<String, String> = node
            .children
            .iter()
            .filter_map(|c| names.get(&c.path).map(|n| (c.path.clone(), n.clone())))
            .collect();
        let mut all = names.clone();
        all.extend(child_names);
        check_duplicates(&node.children, &all)?;
    }
    Ok(())
}

/// A current field path's leaf, indexes excluded.
pub fn positional_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper
        .strip_prefix("STAT")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::core::layout::{fields, parse_declarations_text};

    const SRC: &str = "DATA_BLOCK DB 1\nVERSION : 0.1\nSTRUCT\n\
        s : STRUCT\n a : INT ;\n b : BOOL ; // keep this\nEND_STRUCT ;\n\
        arr : ARRAY [1 .. 2] OF STRUCT\n x : INT := 5;\n y : ARRAY [1 .. 3] OF CHAR ;\nEND_STRUCT ;\n\
        END_STRUCT ;\nBEGIN\n s.a := 7;\n arr[2].x := 9;\n arr[1].y[2] := 'A';\nEND_DATA_BLOCK\n";

    fn parsed(text: &str) -> ParsedText {
        let p = parse_declarations_text(text).unwrap();
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p
    }

    #[test]
    fn nested_structs_arrays_and_begin_paths_are_renamed_by_span_only() {
        let p = parsed(SRC);
        let mut names = BTreeMap::new();
        names.insert("s".to_string(), "Header".to_string());
        names.insert("s.a".to_string(), "Two words".to_string());
        names.insert("arr".to_string(), "Items".to_string());
        names.insert("arr.x".to_string(), "Value".to_string());
        let mut comments = BTreeMap::new();
        comments.insert("s.a".to_string(), "old comment".to_string());
        comments.insert("s.b".to_string(), "must not replace".to_string());
        let new = rename_text(&p, &names, &comments).unwrap();
        assert!(new.contains("Header : STRUCT"), "{new}");
        assert!(
            new.contains("\"Two words\" : INT ; // old comment"),
            "{new}"
        );
        assert!(new.contains("b : BOOL ; // keep this"), "{new}");
        assert!(!new.contains("must not replace"), "{new}");
        assert!(
            new.contains("Items : ARRAY [1 .. 2 ] OF STRUCT")
                || new.contains("Items : ARRAY [1 .. 2] OF STRUCT"),
            "{new}"
        );
        assert!(new.contains("Value : INT := 5;"), "{new}");
        assert!(
            new.contains("y : ARRAY [1 .. 3 ] OF CHAR ;")
                || new.contains("y : ARRAY [1 .. 3] OF CHAR ;"),
            "{new}"
        );
        assert!(new.contains("Header.\"Two words\" := 7;"), "{new}");
        assert!(new.contains("Items[2].Value := 9;"), "{new}");
        assert!(new.contains("Items[1].y[2] := 'A';"), "{new}");
        // Only spans changed: the old declaration tree still has the old names.
        let again = parsed(&new);
        let f = fields(&again, &BTreeMap::new()).unwrap();
        let mut flat = Vec::new();
        for x in &f {
            x.walk(&mut flat);
        }
        let paths: Vec<(&str, &str)> = flat
            .iter()
            .map(|x| (x.path.as_str(), x.name.as_str()))
            .collect();
        assert!(
            paths.contains(&("Header.Two words", "Two words")),
            "{paths:?}"
        );
    }

    #[test]
    fn two_siblings_getting_one_name_refuse_the_whole_rename() {
        let p = parsed(SRC);
        let mut names = BTreeMap::new();
        names.insert("s.a".to_string(), "b".to_string());
        let why = rename_text(&p, &names, &BTreeMap::new()).unwrap_err();
        assert!(why.contains("s.a") && why.contains("s.b"), "{why}");
        names.clear();
        names.insert("arr.x".to_string(), "Same".to_string());
        names.insert("arr.y".to_string(), "same".to_string());
        let why = rename_text(&p, &names, &BTreeMap::new()).unwrap_err();
        assert!(why.contains("arr.x") && why.contains("arr.y"), "{why}");
    }
}
