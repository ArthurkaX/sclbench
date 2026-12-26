use super::*;

impl Interface {
    pub fn var_sections(&self) -> String {
        self.sections(false, false)
    }

    /// [`Self::var_sections`] with the initial values the record holds
    /// written as an AWL source writes them (`STAT5 : INT := 7;`, a STRUCT
    /// member `STAT207 : BOOL := TRUE;`, `ARRAY [1..4] OF INT := 4(7);`).
    /// A multi-instance declaration takes none (its values are the nested
    /// FB's own). The record's values that did not decode are not written:
    /// [`Self::initial_values`] says so.
    pub fn var_sections_with_initial_values(&self) -> String {
        self.sections(true, false)
    }

    /// The declaration text of the interface with initial values and an
    /// FC's return value first under `VAR_OUTPUT`, as STEP 7 stores it in
    /// a block's declaration text.
    pub fn declaration_text_with_initial_values(&self) -> String {
        self.sections(true, true)
    }

    /// Make the rendered declaration text use the member paths the
    /// interface carries, not the positional numbering: a names overlay
    /// renamed members of an interface record without declaration text.
    pub fn use_declared_members(&mut self) {
        self.names_declared = true;
    }

    fn sections(&self, with_values: bool, with_return: bool) -> String {
        let mut out = Vec::new();
        let output = if with_return {
            vec![Section::Return, Section::Out]
        } else {
            vec![Section::Out]
        };
        let groups = [
            ("VAR_INPUT", vec![Section::In]),
            ("VAR_OUTPUT", output),
            ("VAR_IN_OUT", vec![Section::InOut]),
            ("VAR", vec![Section::Stat]),
            ("VAR_TEMP", vec![Section::Temp]),
        ];
        for (heading, sections) in groups {
            let decls = self
                .declarations
                .iter()
                .enumerate()
                .filter(|(_, d)| sections.contains(&d.section))
                .collect::<Vec<_>>();
            if decls.is_empty() {
                continue;
            }
            out.push(heading.to_string());
            for (index, declaration) in decls {
                let (name, ty) = (&declaration.name, declaration.ty);
                let t = self
                    .type_names
                    .get(name)
                    .map(String::as_str)
                    .unwrap_or(ty.declaration_name());
                let comment = self
                    .comments
                    .get(&index)
                    .map(|comment| format!(" // {comment}"))
                    .unwrap_or_default();
                let value = with_values
                    .then(|| self.initial_values.get(&index))
                    .flatten()
                    .filter(|_| !self.multi_instances.contains_key(&index));
                match self.positional_members(declaration, value) {
                    Some((head, members)) => {
                        out.push(format!("   {name} : {head}{comment}"));
                        out.extend(members);
                    }
                    None => match self.declared_members(name, declaration.section, value) {
                        Some((head, members)) => {
                            out.push(format!("   {name} : {head}{comment}"));
                            out.extend(members);
                        }
                        None => out.push(format!("   {name} : {t}{};{comment}", assign(value))),
                    },
                }
            }
            out.push("END_VAR".to_string());
        }
        out.join("\n")
    }
}
impl Interface {
    /// A STRUCT (or ARRAY OF STRUCT) of a record without declaration text,
    /// with its members: the type's head and the member lines down to
    /// `END_STRUCT;`. Each member takes the next number after the
    /// declaration's own, those of a STRUCT member after it (an upload's FC:
    /// `TEMP7 : STRUCT` holds TEMP8 to TEMP16, the next declaration is
    /// TEMP17), as the code names them (`#TEMP7.TEMP14`).
    fn positional_members(
        &self,
        declaration: &Declaration,
        value: Option<&InitialValue>,
    ) -> Option<(String, Vec<String>)> {
        let prefix = declaration.section.positional_prefix()?;
        let shape = declaration.shape.as_ref()?;
        if self.names_declared || !shape.holds_struct() {
            return None;
        }
        let number = declaration
            .name
            .strip_prefix(prefix)?
            .parse::<usize>()
            .ok()?;
        let mut next = number + 1;
        let mut lines = Vec::new();
        let head = member_lines(shape, value, prefix, &mut next, 1, &mut lines);
        Some((head, lines))
    }
}

impl Interface {
    /// A STRUCT or ARRAY OF STRUCT of a record that *has* declaration text
    /// (an upload's): the type's head and the member lines down to
    /// `END_STRUCT;`, read from the named member paths the record's own
    /// record lists (`STAT13[1].STAT14`, the element index being the array's
    /// and not a name).
    ///
    /// The positional arm cannot print these: an upload's names are STEP 7's
    /// own, not `STAT13`+number, and a record with names never lets
    /// [`Self::positional_members`] run. It also cannot print a positional
    /// record whose declaration a name layer renamed: its old prefix is
    /// gone, though the shape and members remain. Without this the members
    /// exist in `vars` but the source shows a bare `X : STRUCT;` or
    /// `X : ARRAY [1..6] OF STRUCT;`.
    fn declared_members(
        &self,
        name: &str,
        section: Section,
        value: Option<&InitialValue>,
    ) -> Option<(String, Vec<String>)> {
        let shape = self
            .declarations
            .iter()
            .find(|d| d.name == name && d.section == section)
            .and_then(|d| d.shape.as_ref())?;
        if !shape.holds_struct() {
            return None;
        }
        let names = self.declared_member_names(name);
        if names.is_empty() {
            return None;
        }
        let comments: BTreeMap<Vec<usize>, String> = self
            .member_comments
            .iter()
            .filter(|((root, _), _)| root == name)
            .map(|((_, position), comment)| (position.clone(), comment.clone()))
            .collect();
        let mut inner = Vec::new();
        declared_lines(shape, value, &names, &comments, &[], 1, &mut inner);
        let mut lines = inner;
        lines.push("   END_STRUCT;".to_owned());
        Some((declared_head(shape), lines))
    }
}

impl Interface {
    /// The member names of the declaration `root` by their position in it:
    /// the first element's, since every element of an ARRAY OF STRUCT holds
    /// the same members. A nested member's position extends its parent's
    /// (`STAT0[1].STAT1.STAT2` is `[0, 0]`), so one map names every level.
    ///
    /// The positional key separates a member from an element: a member is
    /// `[1].FIELD0` (a field, so it names `STAT2`), the element `[1]` (no
    /// field, so it names nothing of its own).
    fn declared_member_names(&self, root: &str) -> BTreeMap<Vec<usize>, String> {
        let mut names = BTreeMap::new();
        for slot in &self.members {
            if slot.root != root {
                continue;
            }
            let Some(position) = members::field_position(&slot.placeholder) else {
                continue;
            };
            if names.contains_key(&position) {
                continue;
            }
            let name = slot.path.rsplit('.').next().unwrap_or_default();
            let name = name.split_once('[').map_or(name, |(head, _)| head);
            if !name.is_empty() {
                names.insert(position, name.to_owned());
            }
        }
        names
    }
}

/// The member lines of a STRUCT declaration: each member's name from
/// `names` (the record's own member paths, by index into this level), its
/// type and bounds from `shape` — the only place an ARRAY's bounds survive —
/// and a nested STRUCT's own members indented one level deeper.
fn declared_lines(
    shape: &TypeShape,
    value: Option<&InitialValue>,
    names: &BTreeMap<Vec<usize>, String>,
    comments: &BTreeMap<Vec<usize>, String>,
    position: &[usize],
    depth: usize,
    lines: &mut Vec<String>,
) {
    let TypeShape::Struct(members) = element_struct(shape) else {
        return;
    };
    let indent = " ".repeat(3 + depth);
    let close = format!("{}END_STRUCT;", " ".repeat(3 + depth));
    for (index, member) in members.iter().enumerate() {
        let at = [position, &[index]].concat();
        let Some(name) = names.get(&at) else { break };
        let value = member_value(value, index);
        let comment = comments
            .get(&at)
            .map(|comment| format!(" // {comment}"))
            .unwrap_or_default();
        if member.holds_struct() {
            lines.push(format!(
                "{indent}{name} : {}{comment}",
                declared_head(member)
            ));
            declared_lines(member, value, names, comments, &at, depth + 1, lines);
            lines.push(close.clone());
        } else {
            let leaf = declared_leaf(member);
            lines.push(format!(
                "{indent}{name} : {}{comment}",
                with_value(leaf, value)
            ));
        }
    }
}

/// The STRUCT a declaration's member lines describe: itself, or the element
/// of an ARRAY OF STRUCT.
fn element_struct(shape: &TypeShape) -> &TypeShape {
    match shape {
        TypeShape::Array { element, .. } if element.holds_struct() => element_struct(element),
        _ => shape,
    }
}

/// A member without members of its own: `INT;`, `STRING [9];`,
/// `ARRAY [1..3] OF BOOL;`.
fn declared_leaf(shape: &TypeShape) -> String {
    match shape {
        TypeShape::Scalar(ty) => format!("{};", ty.declaration_name()),
        TypeShape::String { capacity } => format!("STRING [{capacity}];"),
        TypeShape::Array { bounds, element } => {
            let bounds = bounds
                .iter()
                .map(|b| format!("{}..{}", b.lower, b.upper))
                .collect::<Vec<_>>()
                .join(", ");
            format!("ARRAY [{bounds}] OF {}", declared_leaf(element))
        }
        TypeShape::Struct(members) => format!("STRUCT; /* {} */", members.len()),
    }
}

/// The type text of `shape` with its members left out: a STRUCT becomes a
/// bare `STRUCT` (its members are the lines), an ARRAY keeps its bounds and
/// element type.
fn declared_head(shape: &TypeShape) -> String {
    match shape {
        TypeShape::Scalar(ty) => ty.declaration_name().to_owned(),
        TypeShape::String { capacity } => format!("STRING [{capacity}]"),
        TypeShape::Array { bounds, element } => {
            let bounds = bounds
                .iter()
                .map(|b| format!("{}..{}", b.lower, b.upper))
                .collect::<Vec<_>>()
                .join(", ");
            format!("ARRAY [{bounds}] OF {}", declared_head(element))
        }
        TypeShape::Struct(_) => "STRUCT".to_owned(),
    }
}

/// ` := 7` for a declaration's value, nothing for a STRUCT's (its members
/// carry theirs) or none.
fn assign(value: Option<&InitialValue>) -> String {
    value
        .and_then(InitialValue::awl_text)
        .map(|text| format!(" := {text}"))
        .unwrap_or_default()
}

/// A member's type text (ending in `;`) with its value before the `;`.
fn with_value(ty: String, value: Option<&InitialValue>) -> String {
    match ty.strip_suffix(';') {
        Some(head) => format!("{head}{};", assign(value)),
        None => ty,
    }
}

/// The value of member `index` of a STRUCT's value; the elements of an
/// ARRAY OF STRUCT share the element type's ([`InitialValue::Element`]).
fn member_value(value: Option<&InitialValue>, index: usize) -> Option<&InitialValue> {
    match value? {
        InitialValue::Struct(members) => members.get(&index),
        InitialValue::Element(inner) => member_value(Some(inner), index),
        _ => None,
    }
}

/// The type text of `shape`; a STRUCT's members go into `lines`, numbered
/// from `next`, then its `END_STRUCT;`.
fn member_lines(
    shape: &TypeShape,
    value: Option<&InitialValue>,
    prefix: &str,
    next: &mut usize,
    depth: usize,
    lines: &mut Vec<String>,
) -> String {
    match shape {
        TypeShape::Scalar(ty) => with_value(format!("{};", ty.declaration_name()), value),
        TypeShape::String { capacity } => with_value(format!("STRING [{capacity}];"), value),
        TypeShape::Array { bounds, element } => {
            let bounds = bounds
                .iter()
                .map(|b| format!("{}..{}", b.lower, b.upper))
                .collect::<Vec<_>>()
                .join(", ");
            let element = member_lines(element, value, prefix, next, depth, lines);
            format!("ARRAY [{bounds}] OF {element}")
        }
        TypeShape::Struct(members) => {
            let indent = " ".repeat(3 + depth);
            for (index, member) in members.iter().enumerate() {
                let name = format!("{prefix}{next}");
                *next += 1;
                let mut nested = Vec::new();
                let value = member_value(value, index);
                let ty = member_lines(member, value, prefix, next, depth + 1, &mut nested);
                lines.push(format!("{indent}{name} : {ty}"));
                lines.extend(nested);
            }
            lines.push(format!("{}END_STRUCT;", " ".repeat(2 + depth)));
            "STRUCT".to_owned()
        }
    }
}

impl Interface {
    /// The declared name at a parameter position, without the `#` sigil.
    pub(crate) fn positional_symbol(&self, index: usize, fallback_section: &str) -> String {
        self.declarations
            .get(index)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| format!("{fallback_section}{index}"))
    }

    pub fn call_formals(&self) -> Vec<CallFormal> {
        self.declarations
            .iter()
            .filter(|entry| entry.section.is_formal())
            .map(|entry| CallFormal {
                name: entry.name.clone(),
                section: entry.section,
                ty: entry.ty,
                shape: entry.shape.clone(),
            })
            .collect()
    }

    /// The full declared type of a call formal, including nested block
    /// numbers; `None` when the declaration does not match or the record
    /// did not give it.
    pub(crate) fn formal_type_tree(&self, formal: &CallFormal) -> Option<TypeTree> {
        let declaration = self.declarations.iter().find(|declaration| {
            declaration.name == formal.name
                && declaration.section == formal.section
                && declaration.ty == formal.ty
                && declaration.shape == formal.shape
        });
        if let Some(declaration) = declaration {
            return self
                .type_trees
                .get(&declaration.name)
                .cloned()
                .or_else(|| formal.shape.as_ref().map(TypeTree::from_shape))
                .or_else(|| TypeTree::scalar(formal.ty));
        }
        if formal.ty.is_composite() {
            return None;
        }
        TypeTree::scalar(formal.ty)
    }
}

impl Interface {
    /// The type of declaration `index` as its declaration reads (`INT`,
    /// `"MOTOR"`, `ARRAY [1..4] OF REAL` when a text gave it), the record's
    /// type name otherwise.
    pub fn declared_type(&self, index: usize) -> Option<String> {
        let declaration = self.declarations.get(index)?;
        Some(
            self.type_names
                .get(&declaration.name)
                .cloned()
                .unwrap_or_else(|| declaration.ty.declaration_name().to_owned()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssbpart_without_names_lists_positional_input_and_temp_variables() {
        let interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x05, 0x05, 0x05,
            0x05, 0x4e,
        ]);
        assert_eq!(
            interface.var_sections(),
            "VAR_INPUT\n   IN0 : INT;\n   IN1 : INT;\nEND_VAR\nVAR_TEMP\n   TEMP2 : INT;\n   TEMP3 : INT;\nEND_VAR"
        );
    }

    /// A record that *has* declaration text prints its STRUCT members too.
    /// They live in the member slots, not in a positional number the named
    /// arm could invent, so a named `ARRAY OF STRUCT` used to print as a bare
    /// `X : ARRAY [..] OF STRUCT;` while `vars` listed every member (an
    /// upload's static, recompiled and compared against its original).
    #[test]
    fn declared_names_keep_the_members_of_an_array_of_struct() {
        // STAT0 : ARRAY [1..3] OF STRUCT, an INT and a BOOL in each element:
        // `0x10` array, one dimension, bounds 1..3, element STRUCT of two.
        let mut interface = Interface::from_ssbpart(&[
            1, 0, 0, 18, 0, 0, 0, // kind, number, list length, initial length
            0x10, 4, 1, 1, 0, 3, 0, 0x11, 4, 2, 5, 4, 1, 4,
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        interface.apply_declaration_text(
            "VAR\n  STAT0 : ARRAY[1..3] OF STRUCT\n    STAT1 : INT;\n    STAT2 : BOOL;\n  \
             END_STRUCT;\nEND_VAR\n",
        );
        assert_eq!(
            interface.var_sections(),
            "VAR\n   STAT0 : ARRAY [1..3] OF STRUCT\n    STAT1 : INT;\n    STAT2 : BOOL;\n   \
             END_STRUCT;\nEND_VAR"
        );
    }

    /// A STRUCT declaration renamed by a name layer, its member renamed too:
    /// the declaration no longer has its positional prefix, so the members
    /// must be rendered from the shape and member paths, as for a record
    /// with declaration text.
    #[test]
    fn renamed_positional_struct_keeps_its_members() {
        let record = "01 00 00 11 00 03 00 05 01 05 02 11 04 05 05 04 05 0c 05 04 01 04 01 0c \
                      02 00 01 00";
        let bytes: Vec<u8> = record
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        let mut interface = Interface::from_ssbpart(&bytes);
        interface.rename_member("STAT2", &[1], "level");
        interface.rename_declaration(2, "State");
        assert_eq!(
            interface.var_sections_with_initial_values(),
            "VAR_INPUT\n   IN0 : INT;\nEND_VAR\nVAR_OUTPUT\n   OUT1 : INT;\nEND_VAR\nVAR\n   State : STRUCT\n    STAT3 : INT;\n    level : INT := 2;\n    STAT5 : INT;\n    STAT6 : BOOL;\n    STAT7 : BOOL := TRUE;\n   END_STRUCT;\nEND_VAR"
        );
    }

    /// The values of a record as an AWL source writes them, nested STRUCT
    /// members, an ARRAY member and an ARRAY OF STRUCT included (bytes of
    /// oracle lift33 FB 2268 to 2270, the section codes with bit 0x08 set).
    #[test]
    fn initial_values_are_written_after_the_types() {
        let rows = [
            (
                // FB 2268: a STRUCT whose ARRAY[0..7] OF INT member is
                // `3(7), 2(0), 1, 2`.
                "01 00 00 10 00 14 00 05 01 05 02 11 04 01 10 0c 01 00 00 07 00 05 04 \
                 04 00 00 04 03 00 07 00 02 00 00 00 01 00 01 00 01 00 02 00 00",
                "VAR_INPUT\n   IN0 : INT;\nEND_VAR\nVAR_OUTPUT\n   OUT1 : INT;\nEND_VAR\nVAR\n   STAT2 : STRUCT\n    STAT3 : ARRAY [0..7] OF INT := 3(7), 2(0), 1, 2;\n   END_STRUCT;\nEND_VAR",
            ),
            (
                // FB 2269: b INT := 2, g BOOL := TRUE among five members.
                "01 00 00 11 00 03 00 05 01 05 02 11 04 05 05 04 05 0c 05 04 01 04 01 0c \
                 02 00 01 00",
                "VAR_INPUT\n   IN0 : INT;\nEND_VAR\nVAR_OUTPUT\n   OUT1 : INT;\nEND_VAR\nVAR\n   STAT2 : STRUCT\n    STAT3 : INT;\n    STAT4 : INT := 2;\n    STAT5 : INT;\n    STAT6 : BOOL;\n    STAT7 : BOOL := TRUE;\n   END_STRUCT;\nEND_VAR",
            ),
            (
                // FB 2270: ARRAY[1..2] OF STRUCT, a INT := 3 and b BOOL.
                "01 00 00 12 00 02 00 05 01 05 02 10 04 01 01 00 02 00 11 04 02 05 0c 01 04 \
                 03 00 00",
                "VAR_INPUT\n   IN0 : INT;\nEND_VAR\nVAR_OUTPUT\n   OUT1 : INT;\nEND_VAR\nVAR\n   STAT2 : ARRAY [1..2] OF STRUCT\n    STAT3 : INT := 3;\n    STAT4 : BOOL;\n   END_STRUCT;\nEND_VAR",
            ),
        ];
        for (record, expected) in rows {
            let bytes: Vec<u8> = record
                .split_whitespace()
                .map(|b| u8::from_str_radix(b, 16).unwrap())
                .collect();
            let interface = Interface::from_ssbpart(&bytes);
            assert_eq!(interface.var_sections_with_initial_values(), expected);
            // The plain rendering never shows a value.
            assert!(!interface.var_sections().contains(":="));
        }
    }
}
