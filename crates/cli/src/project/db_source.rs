//! A DB as STEP 7's "Generate source" writes it: header, the STRUCT (or the
//! FB/SFB an instance DB belongs to), `BEGIN`, the named actual values.

use super::{
    db_layout::Instances,
    names::{InstanceNames, RootName, rename_root},
    subblocks::declaration_text,
};
use crate::{
    project::{
        blocks,
        db_names::{db_value_names, name_declared},
    },
    text::stored_text,
};
use sclbench_mc7::{DbContents, DbMembers, DbOrigin, DbValue};
use sclbench_s7p::{Block, Subblock};
use std::collections::BTreeMap;

/// The DB's stored values, named from its declaration text when the names
/// line up one to one with the stored values; positional otherwise. The
/// layer's names rename the paths: the DB's own or its FB's variables, and
/// below a multi-instance the variables of that FB, which the source of an
/// instance DB has to name as the FB compiled from the layer declares them.
pub fn named_values(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
) -> Vec<DbValue> {
    let positional =
        sclbench_mc7::db_contents_with(&code.interface, &code.code, instances.stamps.as_ref());
    let mut contents = positional.clone();
    let declared = !fb_missing(code, interface_texts)
        && declaration_text(b)
            .is_some_and(|text| name_declared(&mut contents, &text, interface_texts));
    let roots = instances.of_db(b.number, &code.interface);
    renamed_values(&positional, contents, declared, roots, &|fb| {
        instances.of_fb(fb)
    })
}

/// An instance DB whose FB has no declaration text among `interface_texts`:
/// STEP 7 names its members by section and position (`IN0`, `OUT2`, `IO3`),
/// not as the DB's own text does (oracle probe s1fc, DB 9203 after its FB
/// was deleted from a copy).
fn fb_missing(code: &Subblock, interface_texts: &BTreeMap<String, String>) -> bool {
    matches!(
        sclbench_mc7::db_origin(&code.interface),
        Some(DbOrigin::Fb(number)) if !interface_texts.contains_key(&format!("FB{number}"))
    )
}

/// The values of `named` (`positional` under the declared names when
/// `declared`) with the DB's `roots` renamed, and below each
/// multi-instance its FB's `fb_roots`.
pub(super) fn renamed_values<'r>(
    positional: &DbContents,
    mut named: DbContents,
    declared: bool,
    roots: &[RootName],
    fb_roots: &dyn Fn(u16) -> &'r [RootName],
) -> Vec<DbValue> {
    let multi = Instances::of(&positional.members);
    for (value, at) in named.values.iter_mut().zip(&positional.values) {
        let shown = std::mem::take(&mut value.path);
        value.path = multi.renamed(shown, &at.path, declared, roots, fb_roots);
    }
    named.values
}

/// The DB's members under their declared paths. Without a declaration
/// the positional ones a composite actual may name: STEP 7 names a
/// DATE_AND_TIME actual `DB12.STAT4` in an uploaded project
/// ([`DbMembers::positional`]). `roots` as in [`named_values`].
pub fn declared_members(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    roots: &[RootName],
) -> DbMembers {
    let mut contents = sclbench_mc7::db_contents(&code.interface, &code.code);
    let mut members = match declaration_text(b) {
        Some(text) if name_declared(&mut contents, &text, interface_texts) => {
            DbMembers::Declared(contents.members)
        }
        _ => DbMembers::positional(contents),
    };
    match &mut members {
        DbMembers::Declared(list) => list
            .iter_mut()
            .for_each(|m| rename_root(&mut m.path, roots, true)),
        DbMembers::Positional(list) => list
            .iter_mut()
            .for_each(|m| rename_root(&mut m.path, roots, false)),
    }
    members
}

/// The members of a DB whose declaration text does not line up with its
/// stored values as a whole (edited after the DB was compiled): those
/// before the two part by their declared paths, which SCL compiles to the
/// same address, the rest positional, which SCL does not take
/// ([`sclbench_mc7::DbContents::name_lined_up`]). A real project's FB read
/// `DBX 40.2` of such a DB as `STAT10.STAT13`, and SCL gave no block.
pub fn lined_up_members(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
) -> Vec<sclbench_mc7::DbMember> {
    let mut contents = sclbench_mc7::db_contents(&code.interface, &code.code);
    if let Some(text) = declaration_text(b) {
        let names = db_value_names(&text, interface_texts, contents.values.len());
        contents.name_lined_up(&names);
    }
    contents.members
}

/// [`lined_up_members`] under the layer's names (`roots`). An upload's DB
/// has no declaration text, so its members are all positional, and the
/// layer names them by the paths STEP 7 prints. Before this the lifter left
/// them positional while the build's DB source renamed them, and SCL said
/// "Non-existent component" of `"param".STAT11` (upload round e2e6).
pub fn lined_up_renamed(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    roots: &[RootName],
) -> Vec<sclbench_mc7::DbMember> {
    let positional = sclbench_mc7::db_contents(&code.interface, &code.code).members;
    let mut members = lined_up_members(b, code, interface_texts);
    for (member, stored) in members.iter_mut().zip(&positional) {
        rename_lined_up(&mut member.path, &stored.path, roots);
    }
    members
}

/// A member the declaration text named shows a declared path, renamed by
/// the declared roots; one past the parting keeps its positional path,
/// renamed by the positional ones.
fn rename_lined_up(path: &mut String, positional: &str, roots: &[RootName]) {
    let declared = path != positional;
    rename_root(path, roots, declared);
}

/// A member of a global DB as the name layer keys it: by its positional
/// path without indexes (`STAT5.STAT6`, the path STEP 7 prints for a DB
/// without declaration text), with the path its declaration text gives.
#[derive(Debug, Clone)]
pub struct DbVariable {
    pub positional: String,
    pub declared: String,
    pub member: sclbench_mc7::DbMember,
}

/// Every member of DB `b` at every depth, once per path without indexes,
/// in storage order.
pub fn db_variables(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
) -> Vec<DbVariable> {
    let positional = sclbench_mc7::db_contents(&code.interface, &code.code);
    let mut declared = positional.clone();
    if let Some(text) = declaration_text(b) {
        name_declared(&mut declared, &text, interface_texts);
    }
    let mut variables: Vec<DbVariable> = Vec::new();
    for (p, d) in positional.members.into_iter().zip(declared.members) {
        let key = super::names::plain_path(&p.path);
        let variable = DbVariable {
            declared: super::names::plain_path(&d.path),
            positional: key,
            member: p,
        };
        // an ARRAY's elements come before the ARRAY itself; the type
        // listed is the whole member's
        match variables
            .iter_mut()
            .find(|v| v.positional == variable.positional)
        {
            Some(seen) if !variable.member.path.ends_with(']') => *seen = variable,
            Some(_) => {}
            None => variables.push(variable),
        }
    }
    // a STRUCT is listed after its members; it is shown before them
    variables.sort_by_key(|v| {
        (
            v.member.byte,
            v.member.bit,
            v.positional.matches('.').count(),
        )
    });
    variables
}

/// The declaration text of a global DB with the layer's names of its
/// members (`roots`, by declared path) in it.
fn renamed_declaration(lines: Vec<String>, roots: &[RootName]) -> Vec<String> {
    if roots.is_empty() {
        return lines;
    }
    let mut open: Vec<Option<String>> = Vec::new();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let code = sclbench_mc7::split_comment(&line).0.trim();
        let upper = code.to_ascii_uppercase();
        if upper.starts_with("END_STRUCT") {
            open.pop();
            out.push(line);
            continue;
        }
        let declared = code
            .split_once(':')
            .filter(|(name, rest)| !rest.starts_with('=') && is_identifier(name.trim()))
            .map(|(name, _)| name.trim().to_owned());
        let opens = upper.ends_with("STRUCT");
        let Some(name) = declared else {
            if opens {
                open.push(None);
            }
            out.push(line);
            continue;
        };
        let path = open
            .iter()
            .flatten()
            .chain([&name])
            .cloned()
            .collect::<Vec<_>>()
            .join(".");
        if opens {
            open.push(Some(name.clone()));
        }
        match roots.iter().find(|r| r.declared == path) {
            Some(root) => {
                let at = line.find(name.as_str()).unwrap_or(0);
                out.push(format!(
                    "{}{}{}",
                    &line[..at],
                    root.name,
                    &line[at + name.len()..]
                ));
            }
            None => out.push(line),
        }
    }
    out
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The whole DB source, lines joined with `\n`.
pub fn render(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
    exact_reals: bool,
) -> String {
    let roots = instances.of_db(b.number, &code.interface);
    let mut lines = vec![format!("DATA_BLOCK DB {}", b.number)];
    lines.extend(header_lines(b));
    lines.push(String::new());
    lines.extend(body_lines(b, &code.interface, roots));
    lines.push("BEGIN".to_string());
    lines.extend(
        named_values(b, code, interface_texts, instances)
            .iter()
            .filter_map(|v| {
                if exact_reals {
                    v.exact_line()
                } else {
                    v.line()
                }
            })
            .map(|line| format!("   {line}")),
    );
    lines.push("END_DATA_BLOCK".to_string());
    lines.join("\n")
}

/// `TITLE =` always, then the block record's fields.
fn header_lines(b: &Block) -> Vec<String> {
    let mut lines = vec!["TITLE =".to_string()];
    lines.extend(header_fields(b));
    lines
}

/// AUTHOR, FAMILY and NAME when the block record has them, and VERSION.
pub(super) fn header_fields(b: &Block) -> Vec<String> {
    let field = |label: &str, bytes: &[u8]| {
        let value = stored_text(bytes);
        let value = value.trim();
        (!value.is_empty()).then(|| format!("{label} : {value}"))
    };
    let mut lines = Vec::new();
    lines.extend(field("AUTHOR", &b.author));
    lines.extend(field("FAMILY", &b.family));
    lines.extend(field("NAME", &b.name));
    lines.push(format!("VERSION : {}", blocks::display_version(&b.version)));
    lines
}

/// What goes between the header and `BEGIN`: the STRUCT of a global DB (as
/// stored when the project has the text, rebuilt from the declaration list
/// otherwise) or the line naming the FB/SFB of an instance DB.
fn body_lines(b: &Block, ssbpart: &[u8], roots: &[RootName]) -> Vec<String> {
    match sclbench_mc7::db_origin(ssbpart) {
        Some(DbOrigin::Fb(number)) => vec![format!(" FB {number}")],
        Some(DbOrigin::Sfb(number)) => vec![format!(" SFB {number}")],
        // the UDT itself is in the folder, or the build writes it from the layout
        Some(DbOrigin::Udt(number)) => vec![format!(" UDT {number}")],
        Some(DbOrigin::Global) => declaration_text(b)
            .or_else(|| sclbench_mc7::db_struct_declaration(ssbpart))
            .map(|text| renamed_declaration(stored_lines(&text), roots))
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

/// The STRUCT lines of a global DB laid out by its declaration list under
/// the layer's names (`roots`): what a UDT rebuilt from the DB declares.
pub(super) fn layout_lines(ssbpart: &[u8], roots: &[RootName]) -> Option<Vec<String>> {
    let text = sclbench_mc7::db_struct_declaration(ssbpart)?;
    Some(renamed_declaration(stored_lines(&text), roots))
}

/// Stored text without its leading line breaks, CRLF read as LF, in the
/// spelling "Generate source" prints: an element type on the line of its
/// `ARRAY … OF`, REAL exponents with two digits (the stored text keeps what
/// was typed, `2.764800e+004`; the generated one has `2.764800e+04`, only
/// its comments keep three digits).
pub(super) fn stored_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::<String>::new();
    for line in text.trim_start_matches(['\r', '\n']).trim_end().lines() {
        let line = two_digit_exponents(line);
        match lines.last_mut() {
            Some(open) if open.trim_end().ends_with(" OF") => {
                open.truncate(open.trim_end().len());
                open.push(' ');
                open.push_str(line.trim_start());
            }
            _ => lines.push(line),
        }
    }
    lines
}

/// `1.0e+004` → `1.0e+04` before a `//` comment; the comment stays as typed.
fn two_digit_exponents(line: &str) -> String {
    let (code, comment) = sclbench_mc7::split_comment(line);
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut start = 0;
    for i in 1..bytes.len().saturating_sub(4) {
        let exponent = bytes[i - 1].is_ascii_digit()
            && matches!(bytes[i], b'e' | b'E')
            && matches!(bytes[i + 1], b'+' | b'-')
            && bytes[i + 2] == b'0'
            && bytes[i + 3].is_ascii_digit()
            && bytes[i + 4].is_ascii_digit()
            && !bytes.get(i + 5).is_some_and(u8::is_ascii_digit);
        if exponent {
            out.push_str(&code[start..i + 2]);
            start = i + 3;
        }
    }
    out.push_str(&code[start..]);
    out.push_str(comment);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_lined_up_member_is_renamed_under_the_path_it_shows() {
        let root = |positional: &str, declared: &str, name: &str| super::RootName {
            positional: positional.into(),
            declared: declared.into(),
            name: name.into(),
        };
        let roots = [
            root("STAT0", "cfg", "recipe"),
            root("STAT0.STAT5", "cfg.zones", "zones"),
            root("STAT11", "first", "lowest"),
        ];
        // (path the lifter shows, positional path, renamed)
        let cases = [
            ("STAT11", "STAT11", "lowest"),
            (
                "STAT0.STAT5[3].STAT6",
                "STAT0.STAT5[3].STAT6",
                "recipe.zones[3].STAT6",
            ),
            ("cfg.zones[2]", "STAT0.STAT5[2]", "recipe.zones[2]"),
            ("STAT12", "STAT12", "STAT12"),
        ];
        for (shown, positional, want) in cases {
            let mut path = shown.to_owned();
            super::rename_lined_up(&mut path, positional, &roots);
            assert_eq!(path, want, "{shown}");
        }
    }

    #[test]
    fn the_declaration_of_a_global_db_shows_the_layer_names() {
        let root = |declared: &str, name: &str| super::RootName {
            positional: String::new(),
            declared: declared.into(),
            name: name.into(),
        };
        let roots = [
            root("cfg", "recipe"),
            root("cfg.arr.speed", "rpm"),
            root("speed", "v"),
        ];
        let text = "  STRUCT \n   cfg : STRUCT \n    arr : ARRAY  [1 .. 4 ] OF STRUCT \n     speed : INT  := 1;\t// speed\n    END_STRUCT ;\n   END_STRUCT ;\n   speed : INT ;\n  END_STRUCT ;";
        let want = "  STRUCT \n   recipe : STRUCT \n    arr : ARRAY  [1 .. 4 ] OF STRUCT \n     rpm : INT  := 1;\t// speed\n    END_STRUCT ;\n   END_STRUCT ;\n   v : INT ;\n  END_STRUCT ;";
        let lines = text.lines().map(str::to_owned).collect();
        assert_eq!(super::renamed_declaration(lines, &roots).join("\n"), want);
    }
    use super::stored_lines;

    #[test]
    fn stored_text_is_spelled_as_generate_source_prints_it() {
        let stored = "\r\n  STRUCT \t\r\n   GAIN : REAL := 2.764800e+004;\t//was 1.0e+000\r\n   \
                      FLAGS : ARRAY  [1 .. 4 ] OF \r\n   BOOL ;\t\r\n  END_STRUCT ;\t\r\n";
        assert_eq!(
            stored_lines(stored),
            [
                "  STRUCT \t",
                "   GAIN : REAL := 2.764800e+04;\t//was 1.0e+000",
                "   FLAGS : ARRAY  [1 .. 4 ] OF BOOL ;\t",
                "  END_STRUCT ;",
            ]
        );
    }
}
