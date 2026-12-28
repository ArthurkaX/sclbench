//! A DB as STEP 7's "Generate source" writes it: header, the STRUCT (or the
//! FB/SFB an instance DB belongs to), `BEGIN`, the named actual values.

use super::super::core::{
    naming::{InstanceNames, RootName, rename_root},
    subblocks::declaration_text,
};
use super::db_layout::Instances;
use crate::{
    project::{
        db_names::{db_value_names, db_value_names_checked, name_declared},
        display_version,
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
    let declaration = value_declaration(b, code, interface_texts);
    let declared = declaration
        .as_ref()
        .is_some_and(|(text, _)| name_declared(&mut contents, text, interface_texts));
    let roots = instances.of_db(b.number, &code.interface);
    let apply_roots = declaration.as_ref().is_none_or(|(_, roots)| *roots);
    let roots = if apply_roots { roots } else { &[][..] };
    renamed_values(&positional, contents, declared, roots, &|fb| {
        instances.of_fb(fb)
    })
}

/// The declaration text that names a DB's values, and whether the layer's
/// roots rename its paths once they are named. A global DB's own declaration
/// (stored or rebuilt from SSBPART); an instance DB's FB declaration or a
/// UDT-typed DB's UDT declaration as the TARGET project will hold it. An FB
/// lifted to SCL is named by the layer, so its paths take the roots; a UDT
/// source and a copied FB keep their own names and take none.
fn value_declaration(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
) -> Option<(String, bool)> {
    match sclbench_mc7::db_origin(&code.interface) {
        Some(DbOrigin::Fb(number)) => {
            let key = format!("FB{number}");
            let text = interface_texts
                .get(&key)
                .cloned()
                .or_else(|| sclbench_mc7::db_declaration(&code.interface))?;
            Some((text, true))
        }
        Some(DbOrigin::Sfb(number)) => {
            let key = format!("SFB{number}");
            let text = interface_texts
                .get(&key)
                .cloned()
                .or_else(|| sclbench_mc7::db_declaration(&code.interface))?;
            Some((text, true))
        }
        Some(DbOrigin::Udt(number)) => {
            let key = format!("UDT{number}");
            match interface_texts.get(&key) {
                Some(text) => Some((text.clone(), false)),
                None => Some((sclbench_mc7::db_declaration(&code.interface)?, true)),
            }
        }
        Some(DbOrigin::Global) | None => {
            let text = declaration_text(b)
                .or_else(|| sclbench_mc7::db_struct_declaration(&code.interface))?;
            Some((text, true))
        }
    }
}

/// The values of `named` (`positional` under the declared names when
/// `declared`) with the DB's `roots` renamed, and below each
/// multi-instance its FB's `fb_roots`.
pub(in crate::project) fn renamed_values<'r>(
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
    let origin = sclbench_mc7::db_origin(&code.interface);
    let mut members = match declaration_text(b) {
        Some(text) if name_declared(&mut contents, &text, interface_texts) => {
            if matches!(origin, Some(sclbench_mc7::DbOrigin::Udt(_))) {
                contents.mark_udt_members();
            }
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
    if matches!(
        sclbench_mc7::db_origin(&code.interface),
        Some(sclbench_mc7::DbOrigin::Udt(_))
    ) {
        contents.mark_udt_members();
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
        let key = super::super::core::naming::plain_path(&p.path);
        let variable = DbVariable {
            declared: super::super::core::naming::plain_path(&d.path),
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
    // An `ARRAY .. OF // comment` line names the array, and the `STRUCT` of its
    // element follows on the next line: that line opens the array's own path.
    let mut of_array: Option<String> = None;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let code = sclbench_mc7::split_comment(&line).0.trim();
        let upper = code.to_ascii_uppercase();
        if upper.starts_with("END_STRUCT") {
            open.pop();
            of_array = None;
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
                open.push(of_array.take());
            } else {
                of_array = None;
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
            of_array = None;
        } else if upper.ends_with(" OF") {
            of_array = Some(name.clone());
        } else {
            of_array = None;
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
    render_lines(b, code, interface_texts, instances, exact_reals, false).0
}

/// The whole DB source and every BEGIN value path that does not exist in
/// its declaration. STEP 7 rejects the whole source for one such path, so a
/// build checks this before writing; an empty list means every path exists.
pub fn render_checked(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
    exact_reals: bool,
) -> Result<String, Vec<String>> {
    let (source, missing) = render_lines(b, code, interface_texts, instances, exact_reals, true);
    match missing.is_empty() {
        true => Ok(source),
        false => Err(missing),
    }
}

fn render_lines(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
    exact_reals: bool,
    check_missing: bool,
) -> (String, Vec<String>) {
    let roots = instances.of_db(b.number, &code.interface);
    let mut lines = vec![format!("DATA_BLOCK DB {}", b.number)];
    lines.extend(header_lines(b));
    lines.push(String::new());
    let body = body_lines(b, &code.interface, roots);
    lines.extend(body.clone());
    lines.push("BEGIN".to_string());
    let values = named_values(b, code, interface_texts, instances);
    lines.extend(
        values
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
    let missing = match check_missing {
        true => missing_value_paths(b, code, interface_texts, roots, &body, &values, instances),
        false => Vec::new(),
    };
    (lines.join("\n"), missing)
}

/// Checks a final DB source (after edits and interface retyping): every
/// `BEGIN` value path must exist in the declaration the source itself writes
/// (global DB) or in the target FB/UDT declaration. Empty when all exist.
pub fn source_missing_paths(
    source: &str,
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    instances: &InstanceNames,
) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let begin = lines
        .iter()
        .position(|line| line.trim().eq_ignore_ascii_case("BEGIN"));
    let Some(begin) = begin else {
        return Vec::new();
    };
    let values: Vec<String> = lines[begin + 1..]
        .iter()
        .take_while(|line| !line.trim().eq_ignore_ascii_case("END_DATA_BLOCK"))
        .filter_map(|line| {
            let (path, _) = line.trim().split_once(":=")?;
            Some(path.trim().to_owned())
        })
        .collect();
    if values.is_empty() {
        return values;
    }
    let origin = sclbench_mc7::db_origin(&code.interface);
    let roots = instances.of_db(b.number, &code.interface);
    let (declaration, apply_roots) = match origin {
        Some(DbOrigin::Global) | None => {
            let start = lines
                .iter()
                .position(|line| line.starts_with("VERSION :"))
                .map_or(0, |at| at + 1);
            let body = lines[start..begin].join("\n");
            (body, false)
        }
        _ => match value_declaration(b, code, interface_texts) {
            Some(found) => found,
            None => return values,
        },
    };
    let paths: Vec<&str> = values.iter().map(String::as_str).collect();
    let layer =
        apply_roots.then(|| LayerNames::of(code, &declaration, interface_texts, roots, instances));
    missing_paths(&declaration, interface_texts, layer.as_ref(), &paths)
}

/// The layer's names of an instance DB's declared paths, as
/// [`renamed_values`] gives them to its values: the DB's roots, and below
/// each multi-instance its FB's.
struct LayerNames<'a> {
    roots: &'a [RootName],
    multi: Instances,
    instances: &'a InstanceNames,
}

impl<'a> LayerNames<'a> {
    fn of(
        code: &Subblock,
        declaration: &str,
        interface_texts: &BTreeMap<String, String>,
        roots: &'a [RootName],
        instances: &'a InstanceNames,
    ) -> Self {
        // the multi-instances under their declared paths, before any renaming
        let mut contents =
            sclbench_mc7::db_contents_with(&code.interface, &code.code, instances.stamps.as_ref());
        name_declared(&mut contents, declaration, interface_texts);
        LayerNames {
            roots,
            multi: Instances::of(&contents.members),
            instances,
        }
    }

    fn rename(&self, names: &mut [sclbench_mc7::DeclaredName]) {
        for name in names {
            match name {
                sclbench_mc7::DeclaredName::Path { path, .. }
                | sclbench_mc7::DeclaredName::Opaque(path) => {
                    let declared = std::mem::take(path);
                    *path =
                        self.multi
                            .renamed(declared.clone(), &declared, true, self.roots, &|fb| {
                                self.instances.of_fb(fb)
                            });
                }
            }
        }
    }
}

/// Which `paths` the declaration does not name. A prefix of the declared
/// names as long as the values themselves settles the usual case without
/// expanding a huge array or multi-instance tail; only a path not yet seen
/// asks for the complete checked declaration.
fn missing_paths(
    declaration: &str,
    interface_texts: &BTreeMap<String, String>,
    layer: Option<&LayerNames<'_>>,
    paths: &[&str],
) -> Vec<String> {
    let mut prefix = db_value_names(declaration, interface_texts, paths.len());
    if let Some(layer) = layer {
        layer.rename(&mut prefix);
    }
    if undeclared(&prefix, paths).is_empty() {
        return Vec::new();
    }
    let Some(mut names) = db_value_names_checked(declaration, interface_texts) else {
        return Vec::new();
    };
    if let Some(layer) = layer {
        layer.rename(&mut names);
    }
    undeclared(&names, paths)
}

/// The paths `names` does not declare, in their order.
fn undeclared(names: &[sclbench_mc7::DeclaredName], paths: &[&str]) -> Vec<String> {
    use std::collections::HashSet;
    let exact: HashSet<&str> = names
        .iter()
        .filter_map(|name| match name {
            sclbench_mc7::DeclaredName::Path { path, .. } => Some(path.as_str()),
            sclbench_mc7::DeclaredName::Opaque(_) => None,
        })
        .collect();
    let opaque: Vec<&str> = names
        .iter()
        .filter_map(|name| match name {
            sclbench_mc7::DeclaredName::Opaque(prefix) => Some(prefix.as_str()),
            sclbench_mc7::DeclaredName::Path { .. } => None,
        })
        .collect();
    paths
        .iter()
        .filter(|path| {
            !exact.contains(*path)
                && !opaque.iter().any(|prefix| {
                    **path == *prefix
                        || path
                            .strip_prefix(*prefix)
                            .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['))
                })
        })
        .map(|path| (*path).to_owned())
        .collect()
}

/// Every value path that is not one its source declaration names. A global
/// DB is checked against the declaration lines the source itself writes
/// (already renamed by the layer); an instance or UDT-typed DB against the
/// FB/UDT declaration the target project holds, with the same root renames
/// its values took.
fn missing_value_paths(
    b: &Block,
    code: &Subblock,
    interface_texts: &BTreeMap<String, String>,
    roots: &[RootName],
    body: &[String],
    values: &[DbValue],
    instances: &InstanceNames,
) -> Vec<String> {
    let origin = sclbench_mc7::db_origin(&code.interface);
    let (declaration, apply_roots) = match origin {
        Some(DbOrigin::Global) | None => (body.join("\n"), false),
        _ => match value_declaration(b, code, interface_texts) {
            Some(found) => found,
            None => return values.iter().map(|v| v.path.clone()).collect(),
        },
    };
    let paths: Vec<&str> = values.iter().map(|v| v.path.as_str()).collect();
    let layer =
        apply_roots.then(|| LayerNames::of(code, &declaration, interface_texts, roots, instances));
    missing_paths(&declaration, interface_texts, layer.as_ref(), &paths)
}

/// A DB for the online difference view: its attributes (the `DATA_BLOCK` line, header
/// fields, the FB/SFB/UDT origin), its structure/types (the stored declaration text with
/// initial values when that side has it, else the declaration list rebuilt from SSBPART) and
/// its initial values — never the `BEGIN` section's actual/online values. `without_initial`
/// strips `:=` initial values and renders the declaration list without them; the bool says
/// whether this side has initial values (stored declaration text).
pub fn diff_text(
    b: &Block,
    code: &Subblock,
    instances: &InstanceNames,
    without_initial: bool,
    had_stored_text: bool,
) -> (String, bool) {
    let origin = sclbench_mc7::db_origin(&code.interface);
    let declared = declaration_text(b);
    let has_initials = had_stored_text
        && matches!(origin, Some(DbOrigin::Global | DbOrigin::Udt(_)))
        && declared.is_some();
    let roots = instances.of_db(b.number, &code.interface);
    let mut lines = vec![format!("DATA_BLOCK DB {}", b.number)];
    lines.extend(header_lines(b));
    lines.push(String::new());
    match origin {
        Some(DbOrigin::Fb(number)) => lines.push(format!(" FB {number}")),
        Some(DbOrigin::Sfb(number)) => lines.push(format!(" SFB {number}")),
        Some(DbOrigin::Udt(number)) => lines.push(format!(" UDT {number}")),
        _ => {}
    }
    let structure = if let Some(text) = declared.as_deref() {
        let stored = stored_lines(text);
        if without_initial || !had_stored_text {
            Some(without_initial_values(stored))
        } else if matches!(origin, Some(DbOrigin::Global | DbOrigin::Udt(_))) {
            Some(stored)
        } else {
            // an instance DB's stored text, when any, is not its field list
            sclbench_mc7::db_declaration(&code.interface).map(|t| stored_lines(&t))
        }
    } else {
        sclbench_mc7::db_declaration(&code.interface).map(|t| stored_lines(&t))
    };
    if let Some(structure) = structure {
        lines.extend(renamed_declaration(structure, roots));
    }
    lines.push("END_DATA_BLOCK".to_string());
    (lines.join("\n"), has_initials)
}

/// Stored declaration lines without `:= initial` values: the type, name and comment stay,
/// an initial value (one line or continued) and its `;` are dropped.
fn without_initial_values(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in lines {
        let (code, comment) = sclbench_mc7::split_comment(&line);
        if open {
            if sclbench_decl::find_code(code.as_bytes(), b";").is_some() {
                if let Some(last) = out.last_mut() {
                    last.push_str(" ;");
                    last.push_str(comment);
                }
                open = false;
            }
            continue;
        }
        if let Some(at) = sclbench_decl::find_code(code.as_bytes(), b":=") {
            let before = code[..at].trim_end();
            let rest = &code[at + 2..];
            if let Some(semi) = sclbench_decl::find_code(rest.as_bytes(), b";") {
                let after = &rest[semi + 1..];
                out.push(format!("{before} ;{after}{comment}"));
            } else {
                out.push(before.to_string());
                open = true;
            }
        } else {
            out.push(line);
        }
    }
    out
}

/// `TITLE =` always, then the block record's fields.
fn header_lines(b: &Block) -> Vec<String> {
    let mut lines = vec!["TITLE =".to_string()];
    lines.extend(header_fields(b));
    lines
}

/// AUTHOR, FAMILY and NAME when the block record has them, and VERSION.
pub(in crate::project) fn header_fields(b: &Block) -> Vec<String> {
    let field = |label: &str, bytes: &[u8]| {
        let value = stored_text(bytes);
        let value = value.trim();
        (!value.is_empty()).then(|| format!("{label} : {}", header_value(value)))
    };
    let mut lines = Vec::new();
    lines.extend(field("AUTHOR", &b.author));
    lines.extend(field("FAMILY", &b.family));
    lines.extend(field("NAME", &b.name));
    lines.push(format!("VERSION : {}", display_version(&b.version)));
    lines
}

/// The type names a declaration is written with, which STEP 7 reads as
/// keywords in any case.
const TYPE_WORDS: &[&str] = &[
    "ANY",
    "ARRAY",
    "BLOCK_DB",
    "BLOCK_FB",
    "BLOCK_FC",
    "BLOCK_SDB",
    "BOOL",
    "BYTE",
    "CHAR",
    "COUNTER",
    "DATE",
    "DATE_AND_TIME",
    "DI",
    "DINT",
    "DT",
    "DWORD",
    "INT",
    "POINTER",
    "REAL",
    "S5TIME",
    "STRING",
    "STRUCT",
    "TIME",
    "TIME_OF_DAY",
    "TIMER",
    "TOD",
    "UDT",
    "VOID",
    "WORD",
];

/// A header value as an SCL/STL source spells it: bare only while it is an identifier STEP 7
/// reads without quotes (an ASCII letter or `_`, then ASCII letters, digits or `_`, not ending
/// in `_` and holding no `__`); anything else, a `-` or `.` or space or non-ASCII letter
/// included, or a leading digit, goes in single quotes with `$` as `$$` and `'` as `$'` (the
/// SCL string escapes STEP 7 reads back, compiled to the record's own value: an oracle probe
/// kept a hyphenated and a non-ASCII value quoted; bare they fail the source compile). A
/// type's name is quoted too: `NAME : Timer` is a "Syntax error at Timer" (import of a
/// rebuilt upload), and so is `NAME : GETDATA_` or a name holding `__` or ending in `_`. The
/// same escapes `Header::scl_lines` writes for code blocks.
pub(in crate::project) fn header_value(value: &str) -> String {
    let mut chars = value.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    let rest = chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    let bare = first
        && rest
        && !value.ends_with('_')
        && !value.contains("__")
        && !TYPE_WORDS
            .iter()
            .any(|word| word.eq_ignore_ascii_case(value));
    match bare {
        true => value.to_string(),
        false => format!("'{}'", value.replace('$', "$$").replace('\'', "$'")),
    }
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
            .filter(|text| !text.trim().is_empty())
            .or_else(|| sclbench_mc7::db_struct_declaration(ssbpart))
            .map(|text| renamed_declaration(stored_lines(&text), roots))
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

/// Why a DB source cannot be written: its declaration was not decoded, or
/// it is empty (`STEP 7` rejects both `BEGIN` straight after the header and
/// an empty `STRUCT`). `None` for a valid declaration or one after an edit;
/// instance DBs and UDT-typed DBs name the FB/UDT instead of declaring their
/// own fields, so only global DBs are checked here.
pub(in crate::project) fn declaration_error(b: &Block, code: &Subblock) -> Option<String> {
    let ssbpart = &code.interface;
    match sclbench_mc7::db_origin(ssbpart) {
        None if ssbpart.is_empty() => Some("the DB has no declaration to write".into()),
        None => Some("the DB declaration record did not decode".into()),
        Some(DbOrigin::Global) => {
            if declaration_text(b).is_some_and(|text| !text.trim().is_empty())
                || sclbench_mc7::db_struct_declaration(ssbpart).is_some()
            {
                None
            } else if declaration_text(b).is_some() || sclbench_mc7::db_struct_is_empty(ssbpart) {
                Some("the DB declaration is empty (STEP 7 rejects an empty STRUCT)".into())
            } else {
                Some("the DB declaration did not decode to a STRUCT".into())
            }
        }
        Some(_) => None,
    }
}

/// The STRUCT lines of a global DB laid out by its declaration list under
/// the layer's names (`roots`): what a UDT rebuilt from the DB declares.
pub(in crate::project) fn layout_lines(ssbpart: &[u8], roots: &[RootName]) -> Option<Vec<String>> {
    let text = sclbench_mc7::db_struct_declaration(ssbpart)?;
    Some(renamed_declaration(stored_lines(&text), roots))
}

/// Stored text without its leading line breaks, CRLF read as LF, in the
/// spelling "Generate source" prints: an element type on the line of its
/// `ARRAY … OF`, REAL exponents with two digits (the stored text keeps what
/// was typed, `2.764800e+004`; the generated one has `2.764800e+04`, only
/// its comments keep three digits).
pub(in crate::project) fn stored_lines(text: &str) -> Vec<String> {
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
    fn a_struct_after_an_array_of_comment_is_renamed_under_its_array() {
        let root = |declared: &str, name: &str| super::RootName {
            positional: String::new(),
            declared: declared.into(),
            name: name.into(),
        };
        let roots = [root("cfg", "recipe"), root("cfg.arr.speed", "rpm")];
        let text = "  STRUCT \n   cfg : STRUCT\t// cfg\n    arr : ARRAY  [1 .. 4 ] OF // the zones\n    STRUCT \n     speed : INT  := 1;\t// speed\n    END_STRUCT ;\n   END_STRUCT ;\n  END_STRUCT ;";
        let want = "  STRUCT \n   recipe : STRUCT\t// cfg\n    arr : ARRAY  [1 .. 4 ] OF // the zones\n    STRUCT \n     rpm : INT  := 1;\t// speed\n    END_STRUCT ;\n   END_STRUCT ;\n  END_STRUCT ;";
        let lines = text.lines().map(str::to_owned).collect();
        assert_eq!(super::renamed_declaration(lines, &roots).join("\n"), want);
    }

    /// A global DB's stored declaration renames the STRUCT that follows an
    /// `ARRAY … OF // comment` line, so the source and its values agree.
    #[test]
    fn a_stored_db_declaration_renames_the_struct_after_an_array_of_comment() {
        let ssb = [
            0x05, 0x7b, 0x03, 0x0d, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 1, 0x11, 4, 1, 1, 4, 5, 4,
        ];
        let (mut b, code) = block_with(50, &ssb, &[0; 4]);
        let text = "  STRUCT \n   cfg : STRUCT \n    arr : ARRAY  [1 .. 4 ] OF // the zones\n    STRUCT \n     speed : INT  := 1;\t// speed\n    END_STRUCT ;\n   END_STRUCT ;\n  END_STRUCT ;";
        b.subblocks.push(Subblock {
            attributes: 0,

            password: 0,
            kind: SubblockKind::DbText,
            instance_access: None,
            language: Language::Db,
            lengths: [text.len(), 0, 0],
            local_data_length: 0,
            code: text.as_bytes().to_vec(),
            interface: Vec::new(),
            extra: Vec::new(),
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        });
        let root = |positional: &str, declared: &str, name: &str| super::RootName {
            positional: positional.into(),
            declared: declared.into(),
            name: name.into(),
        };
        let roots = [
            root("STAT0", "cfg", "recipe"),
            root("STAT0.STAT1", "cfg.arr", "zones"),
            root("STAT0.STAT1.STAT2", "cfg.arr.speed", "rpm"),
        ];
        let body = super::body_lines(&b, &code.interface, &roots).join("\n");
        assert!(body.contains("recipe : STRUCT"), "{body}");
        assert!(body.contains("rpm : INT"), "{body}");
        assert!(!body.contains("speed : INT"), "{body}");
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

    /// Header fields that are not identifiers need single quotes (`-`, `.`, space,
    /// non-ASCII letters and leading digits fail bare in STEP 7); `$` and `'` keep their
    /// SCL escapes, and plain identifiers stay bare.
    #[test]
    fn header_values_are_quoted_where_step7_needs_them() {
        let cases: &[(&str, &str)] = &[
            ("Plain", "Plain"),
            ("A_B", "A_B"),
            ("ABC123", "ABC123"),
            ("_ABC", "_ABC"),
            ("GETDATA_", "'GETDATA_'"),
            ("A_", "'A_'"),
            ("A__B", "'A__B'"),
            ("_", "'_'"),
            ("A___B", "'A___B'"),
            ("Timer", "'Timer'"),
            ("Timer1", "Timer1"),
            ("DI", "'DI'"),
            ("UDT", "'UDT'"),
            ("E-DEMO", "'E-DEMO'"),
            ("A.B", "'A.B'"),
            ("A B", "'A B'"),
            ("123ABC", "'123ABC'"),
            ("-ABC", "'-ABC'"),
            ("A+B", "'A+B'"),
            ("A/B", "'A/B'"),
            ("A:B", "'A:B'"),
            ("A,B", "'A,B'"),
            ("A(B)", "'A(B)'"),
            ("A&B", "'A&B'"),
            ("A@B", "'A@B'"),
            ("A#B", "'A#B'"),
            ("A$B", "'A$$B'"),
            ("A'B", "'A$'B'"),
            ("\u{c4}BC", "'\u{c4}BC'"),
            ("A\u{d6}B", "'A\u{d6}B'"),
        ];
        for (value, want) in cases {
            assert_eq!(&super::header_value(value), want, "{value}");
        }
        let (mut b, _) = block_with(50, &[], &[]);
        b.author = b"A$B".to_vec();
        b.family = b"E-DEMO".to_vec();
        b.name = b"Plain".to_vec();
        b.version = b"0".to_vec();
        assert_eq!(
            super::header_fields(&b),
            [
                "AUTHOR : 'A$$B'",
                "FAMILY : 'E-DEMO'",
                "NAME : Plain",
                "VERSION : 0.0"
            ]
        );
    }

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
    #[test]
    fn without_initial_values_drops_the_value_and_keeps_type_and_comment() {
        let lines = vec![
            "  STRUCT \t".to_string(),
            "   a : INT := 5;\t// first".to_string(),
            "   s : STRING := 'a:=b;'; // literal".to_string(),
            "   b : ARRAY [1 .. 2 ] OF INT := 1,\t".to_string(),
            "    2;\t".to_string(),
            "   c : BOOL ;\t".to_string(),
            "  END_STRUCT ;".to_string(),
        ];
        assert_eq!(
            super::without_initial_values(lines),
            vec![
                "  STRUCT \t".to_string(),
                "   a : INT ;\t// first".to_string(),
                "   s : STRING ; // literal".to_string(),
                "   b : ARRAY [1 .. 2 ] OF INT ;".to_string(),
                "   c : BOOL ;\t".to_string(),
                "  END_STRUCT ;".to_string(),
            ]
        );
    }

    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
    use std::collections::BTreeMap;

    fn block_with(number: u32, ssb: &[u8], image: &[u8]) -> (Block, Subblock) {
        let code = Subblock {
            attributes: 0,

            password: 0,
            kind: SubblockKind::from_code(10),
            instance_access: None,
            language: Language::Db,
            lengths: [image.len(), ssb.len(), 0],
            local_data_length: 0,
            code: image.to_vec(),
            interface: ssb.to_vec(),
            extra: Vec::new(),
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        };
        let b = Block {
            problems: Vec::new(),
            id: String::new(),
            kind: BlockType::Db,
            number,
            language: Language::Db,
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![code.clone()],
        };
        (b, code)
    }

    /// An instance DB's values take their paths from the FB declaration the
    /// target project holds, not from the DB's own (absent) text.
    #[test]
    fn an_instance_dbs_values_are_named_as_its_fbs_declaration() {
        let ssb = [0x0a, 1, 0, 4, 0, 0, 0, 0x05, 0x01, 0x01, 0x04];
        let (b, code) = block_with(1, &ssb, &[0, 1, 1, 0]);
        let texts = BTreeMap::from([(
            "FB1".to_owned(),
            "VAR_INPUT\n  setpoint : INT;\nEND_VAR\nVAR\n  running : BOOL;\nEND_VAR".to_owned(),
        )]);
        let out = super::render(
            &b,
            &code,
            &texts,
            &crate::project::core::naming::InstanceNames::default(),
            true,
        );
        assert!(out.contains("setpoint := 1;"), "{out}");
        assert!(out.contains("running := TRUE;"), "{out}");
        assert!(!out.contains("IN0") && !out.contains("STAT1"), "{out}");
        assert!(
            super::render_checked(
                &b,
                &code,
                &texts,
                &crate::project::core::naming::InstanceNames::default(),
                true
            )
            .is_ok()
        );
    }

    /// The layer names a variable of the FB of a multi-instance: the DB's
    /// value takes that name below the instance, and the check of the paths
    /// has to know it there too, or it refuses a good source.
    #[test]
    fn the_check_knows_the_layers_names_inside_a_multi_instance() {
        let ssb = [
            0x0a, 1, 0, 14, 0, 0, 0, 0x15, 7, 0, 0x11, 4, 3, 1, 4, 2, 4, 5, 4, 5, 4,
        ];
        let (b, code) = block_with(1, &ssb, &[1, 0x2a, 0x12, 0x34, 0x56, 0x78]);
        let texts = BTreeMap::from([
            (
                "FB1".to_owned(),
                "VAR\n  drive : FB 7;\n  count : INT;\nEND_VAR".to_owned(),
            ),
            (
                "FB7".to_owned(),
                "VAR\n  a : BOOL;\n  b : BYTE;\n  c : INT;\nEND_VAR".to_owned(),
            ),
        ]);
        let instances = crate::project::core::naming::InstanceNames {
            fbs: BTreeMap::from([(
                7,
                vec![super::RootName {
                    positional: "STAT0".to_owned(),
                    declared: "a".to_owned(),
                    name: "run".to_owned(),
                }],
            )]),
            ..Default::default()
        };
        let source = super::render_checked(&b, &code, &texts, &instances, true).unwrap();
        assert!(source.contains("drive.run := TRUE;"), "{source}");
        assert!(source.contains("drive.c := 4660;"), "{source}");
        // the old name is gone from the FB the build writes
        let old = source.replace("drive.run", "drive.a");
        assert_eq!(
            super::source_missing_paths(&old, &b, &code, &texts, &instances),
            vec!["drive.a".to_owned()]
        );
    }

    /// A UDT-typed DB's values use the target UDT's declared names, also
    /// when the UDT text is the full `TYPE UDT` source the build writes.
    #[test]
    fn a_udt_dbs_values_are_named_as_the_target_udt_declares_them() {
        let ssb = [
            0x0c, 41, 0, 13, 0, 0, 0, 0x11, 4, 5, 7, 4, 8, 4, 8, 4, 8, 4, 8, 4,
        ];
        let image = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let (b, code) = block_with(40, &ssb, &image);
        let udt = "TYPE UDT 41\nVERSION : 0.0\n\n  STRUCT \t\n   first : DINT ;\t\n   second : REAL ;\t\n   third : REAL ;\t\n   fourth : REAL ;\t\n   fifth : REAL ;\t\n  END_STRUCT ;\nEND_TYPE\n";
        let texts = BTreeMap::from([("UDT41".to_owned(), udt.to_owned())]);
        let out = super::render(
            &b,
            &code,
            &texts,
            &crate::project::core::naming::InstanceNames::default(),
            true,
        );
        assert!(out.contains(" UDT 41"), "{out}");
        assert!(out.contains("first := "), "{out}");
        assert!(!out.contains("STAT0"), "{out}");
        assert!(
            super::render_checked(
                &b,
                &code,
                &texts,
                &crate::project::core::naming::InstanceNames::default(),
                true
            )
            .is_ok()
        );
    }

    /// A value path missing from the declaration fails the check before a
    /// build writes the source, and the missing path is named.
    #[test]
    fn a_value_path_missing_from_the_declaration_fails_the_check() {
        let ssb = [0x0a, 1, 0, 4, 0, 0, 0, 0x05, 0x01, 0x01, 0x04];
        let (b, code) = block_with(1, &ssb, &[0, 1, 1, 0]);
        let texts = BTreeMap::from([(
            "FB1".to_owned(),
            "VAR_INPUT\n  setpoint : INT;\nEND_VAR".to_owned(),
        )]);
        let missing = super::render_checked(
            &b,
            &code,
            &texts,
            &crate::project::core::naming::InstanceNames::default(),
            true,
        )
        .unwrap_err();
        assert!(
            missing.iter().any(|p| p == "IN0" || p == "STAT1"),
            "{missing:?}"
        );
    }

    /// A DB without a declaration cannot be written as a source: STEP 7
    /// rejects `BEGIN` directly and an empty STRUCT; an undecoded record is
    /// refused with its own reason. Both stay copies.
    #[test]
    fn an_empty_db_and_an_undecoded_one_are_both_refused() {
        let texts = BTreeMap::new();
        let instances = crate::project::core::naming::InstanceNames::default();
        let (b, code) = block_with(641, &[], &[]);
        let text = super::render(&b, &code, &texts, &instances, false);
        assert!(!text.contains("STRUCT"), "{text}");
        assert!(super::declaration_error(&b, &code).is_some());
        let (b, code) = block_with(642, &[9, 0, 0], &[]);
        assert!(
            super::declaration_error(&b, &code)
                .unwrap()
                .contains("did not decode")
        );
    }

    /// The source check sees the whole declaration even when it expands to
    /// more names than the DB has value lines; the tail path is present.
    #[test]
    fn a_declaration_longer_than_the_values_is_checked_to_its_end() {
        let (b, code) = block_with(1, &[5], &[]);
        let source = "DATA_BLOCK DB 1\nVERSION : 0.1\n  STRUCT \n   first : INT ;\n   second : INT ;\n   third : INT ;\n   fourth : INT ;\n   fifth : INT ;\n  END_STRUCT ;\nBEGIN\n   first := 1;\n   second := 2;\n   fifth := 3;\nEND_DATA_BLOCK";
        let texts = BTreeMap::new();
        let instances = crate::project::core::naming::InstanceNames::default();
        assert_eq!(
            super::source_missing_paths(source, &b, &code, &texts, &instances),
            Vec::<String>::new()
        );
        let bad = source.replace("fifth := 3;", "sixth := 3;");
        assert_eq!(
            super::source_missing_paths(&bad, &b, &code, &texts, &instances),
            vec!["sixth".to_owned()]
        );
    }
}
