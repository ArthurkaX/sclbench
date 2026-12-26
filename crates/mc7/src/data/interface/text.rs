use super::*;
use std::collections::BTreeSet;

/// The top-level names of each section of a declaration text, in text
/// order, keyed by section code.
fn declaration_text_headers(parsed: &ParsedInterfaceText) -> BTreeMap<u8, Vec<(String, usize)>> {
    let mut found = BTreeMap::<u8, Vec<(String, usize)>>::new();
    for (section, index) in &parsed.roots {
        let code = match section.as_str() {
            "VAR_INPUT" => 1,
            "VAR_OUTPUT" => 2,
            "VAR_IN_OUT" => 3,
            "VAR" => 4,
            "VAR_TEMP" => 5,
            _ => continue,
        };
        found
            .entry(code)
            .or_default()
            .push((parsed.nodes[*index].name.clone(), *index));
    }
    found
}

/// The declaration tree of every composite declaration in `text`, keyed by
/// the declaration's name and by positional placeholder: STRUCTs, ARRAYs of
/// STRUCT, and `UDT n` (alone, as an array element or as a member) replaced
/// by UDT n's own member tree from `udts`. A UDT whose text is missing has
/// no subtree.
#[cfg(test)]
fn composite_declaration_names(
    parsed: &ParsedInterfaceText,
    udts: &BTreeMap<u16, String>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    composite_declaration_paths(parsed, udts).0
}

/// Like [`composite_declaration_names`], with whether each named path
/// crosses a UDT boundary. Every root gets an empty-placeholder entry too,
/// including an elementary or ARRAY OF CHAR declaration that has no member
/// tree, so a direct array is known not to cross one.
type CompositeNames = BTreeMap<String, BTreeMap<String, String>>;
type CompositeUdts = BTreeMap<String, BTreeMap<String, bool>>;

fn composite_declaration_paths(
    parsed: &ParsedInterfaceText,
    udts: &BTreeMap<u16, String>,
) -> (CompositeNames, CompositeUdts) {
    let mut names = BTreeMap::new();
    let mut paths = BTreeMap::new();
    for &(_, index) in &parsed.roots {
        let root = &parsed.nodes[index];
        let declared = DeclaredType::parse(&root.ty);
        let root_udt = declared.udt().is_some();
        paths
            .entry(root.name.clone())
            .or_insert_with(BTreeMap::new)
            .insert(String::new(), root_udt);
        if declared.opens_struct() || root_udt {
            let mut active = Vec::new();
            let mut flatten = Flatten::new(parsed, udts, &mut active, FLATTEN_ENTRIES);
            flatten.root(index, &root.name);
            for (placeholder, crossed) in flatten.udts {
                paths
                    .entry(root.name.clone())
                    .or_insert_with(BTreeMap::new)
                    .insert(placeholder, crossed);
            }
            names.insert(root.name.clone(), flatten.output);
        }
    }
    (names, paths)
}

fn overlay_declaration(
    tree: &mut TypeTree,
    parsed: &ParsedInterfaceText,
    index: usize,
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) {
    let node = &parsed.nodes[index];
    match TypeAttrs::parse(&node.attributes) {
        Some(attrs) => tree.set_attrs(attrs),
        None => {
            *tree = TypeTree::Unavailable;
            return;
        }
    }
    let declared = DeclaredType::parse(&node.ty);
    overlay_under(tree, &declared, &node.children, parsed, udts, open);
}

fn overlay_under(
    tree: &mut TypeTree,
    declared: &DeclaredType,
    children: &[usize],
    parsed: &ParsedInterfaceText,
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) {
    match (tree.unattred_mut(), declared) {
        (TypeTree::Struct(members), DeclaredType::Struct) => {
            overlay_list(members, parsed, children, udts, open);
        }
        (TypeTree::Struct(members), DeclaredType::Udt(number)) if children.is_empty() => {
            overlay_udt(members, *number, udts, open);
        }
        (TypeTree::Struct(members), DeclaredType::Udt(_)) => {
            overlay_list(members, parsed, children, udts, open);
        }
        (
            TypeTree::Array { element, .. },
            DeclaredType::Array {
                element: Some(inner),
                ..
            },
        ) => {
            overlay_under(element, inner, children, parsed, udts, open);
        }
        _ => {}
    }
}

fn overlay_udt(
    members: &mut [TypeTree],
    number: u16,
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) {
    let Some(text) = udts.get(&number) else {
        return;
    };
    if !open.insert(number) {
        return;
    }
    let parsed = parse_interface_text(text);
    let indices: Vec<usize> = parsed.roots.iter().map(|(_, index)| *index).collect();
    overlay_list(members, &parsed, &indices, udts, open);
    open.remove(&number);
}

fn overlay_list(
    members: &mut [TypeTree],
    parsed: &ParsedInterfaceText,
    children: &[usize],
    udts: &BTreeMap<u16, String>,
    open: &mut BTreeSet<u16>,
) {
    if members.len() != children.len() {
        return;
    }
    for (member, &child) in members.iter_mut().zip(children) {
        overlay_declaration(member, parsed, child, udts, open);
    }
}

impl Interface {
    /// Replace positional interface names with names from STEP 7's declaration
    /// text. Only top-level declarations are paired; layout remains defined by
    /// SSBPART, so text cannot alter decoding offsets or types.
    pub fn apply_declaration_text(&mut self, text: &str) {
        self.apply_declaration_text_with_udts(text, &BTreeMap::new());
    }

    /// [`Self::apply_declaration_text`] where a `UDT n` in the text, at any
    /// level, takes the member names of `udts[n]` (oracle runs cat_udtrec,
    /// cat_udtrec2: TEMP, IN/OUT/STAT by value, ARRAY OF UDT and a UDT inside
    /// a STRUCT print `#decl.member`).
    pub fn apply_declaration_text_with_udts(&mut self, text: &str, udts: &BTreeMap<u16, String>) {
        let parsed = parse_interface_text(text);
        let found = declaration_text_headers(&parsed);
        self.names_declared |= !found.is_empty();
        let (tree_names, tree_udts) = composite_declaration_paths(&parsed, udts);
        let (replacements, paired) = self.pair_declaration_names(&found);
        self.name_members(&replacements, &tree_names);
        self.text_udts = tree_udts;
        self.replace_cached_declaration_names(&replacements);
        for (declaration, node) in self.declarations.iter().zip(paired) {
            if let Some(index) = node
                && let Some(tree) = self.type_trees.get_mut(&declaration.name)
            {
                let mut open = BTreeSet::new();
                overlay_declaration(tree, &parsed, index, udts, &mut open);
            }
        }
    }

    fn pair_declaration_names(
        &mut self,
        found: &BTreeMap<u8, Vec<(String, usize)>>,
    ) -> (BTreeMap<String, String>, Vec<Option<usize>>) {
        let mut cursors = BTreeMap::<u8, usize>::new();
        let mut replacements = BTreeMap::<String, String>::new();
        let mut paired = Vec::with_capacity(self.declarations.len());
        for declaration in &mut self.declarations {
            // The declaration text lists an FC's RET_VAL first among the
            // outputs (oracle run cat_call_b16, FC 300 : BOOL).
            let section = match declaration.section {
                Section::Return => Section::Out,
                section => section,
            }
            .code();
            let names = found.get(&section);
            let cursor = cursors.entry(section).or_default();
            let entry = names.and_then(|names| names.get(*cursor));
            if let Some((name, node)) = entry {
                replacements.insert(declaration.name.clone(), name.clone());
                declaration.name.clone_from(name);
                paired.push(Some(*node));
            } else {
                paired.push(None);
            }
            *cursor += 1;
        }
        (replacements, paired)
    }

    pub(super) fn replace_cached_declaration_names(
        &mut self,
        replacements: &BTreeMap<String, String>,
    ) {
        for name in self
            .local_names
            .values_mut()
            .chain(self.fb_formals.values_mut())
            .chain(self.fb_static_names.values_mut())
            .chain(
                self.fb_static_ranges
                    .iter_mut()
                    .chain(self.fb_formal_ranges.iter_mut())
                    .chain(self.local_ranges.iter_mut())
                    .map(|range| &mut range.name),
            )
        {
            if let Some(replacement) = replacements.get(name) {
                name.clone_from(replacement);
            }
        }
        self.type_names = self
            .type_names
            .iter()
            .map(|(name, ty)| {
                (
                    replacements
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| name.clone()),
                    ty.clone(),
                )
            })
            .collect();
        self.type_trees = self
            .type_trees
            .iter()
            .map(|(name, tree)| {
                (
                    replacements
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| name.clone()),
                    tree.clone(),
                )
            })
            .collect();
    }
}

/// The most entries one flattened declaration gets: one per bit of an
/// area, as every member and element a declaration names takes at least
/// one. A text naming more (`ARRAY [-32768..32767, -32768..32767] OF
/// BOOL`) is no interface STEP 7 compiles, and is cut there instead of
/// being expanded whole.
const FLATTEN_ENTRIES: usize = AREA_BYTES as usize * 8;

/// UDT `text`'s placeholders and paths, at most `room` of them.
fn udt_placeholder_paths(
    text: &str,
    definitions: &BTreeMap<u16, String>,
    active: &mut Vec<u16>,
    room: usize,
) -> BTreeMap<String, String> {
    let parsed = parse_interface_text(text);
    let mut flatten = Flatten::new(&parsed, definitions, active, room);
    flatten.members(None, "", "", false);
    flatten.output
}

/// Walks a UDT's member tree, mapping each leaf's positional placeholder
/// (`FIELD0.FIELD1[2]`) to its declared path (`a.b[2]`); nested UDTs are
/// expanded once per chain (`active` guards against recursion).
struct Flatten<'a> {
    parsed: &'a ParsedInterfaceText,
    definitions: &'a BTreeMap<u16, String>,
    active: &'a mut Vec<u16>,
    output: BTreeMap<String, String>,
    /// Whether each output path crosses a UDT boundary.
    udts: BTreeMap<String, bool>,
    /// Entries `output` may still take.
    room: usize,
}

impl<'a> Flatten<'a> {
    fn new(
        parsed: &'a ParsedInterfaceText,
        definitions: &'a BTreeMap<u16, String>,
        active: &'a mut Vec<u16>,
        room: usize,
    ) -> Self {
        Self {
            parsed,
            definitions,
            active,
            output: BTreeMap::new(),
            udts: BTreeMap::new(),
            room,
        }
    }

    fn insert(&mut self, placeholder: String, path: String, crossed_udt: bool) {
        if self.room > 0 {
            self.room -= 1;
            self.udts.insert(placeholder.clone(), crossed_udt);
            self.output.insert(placeholder, path);
        }
    }

    /// A top-level declaration `name` (node `index`): its members, or for
    /// an ARRAY each element's.
    fn root(&mut self, index: usize, name: &str) {
        let ty = self.parsed.nodes[index].ty.clone();
        match parse_text_array_bounds(&ty) {
            Some(bounds) => {
                let crossed = DeclaredType::parse(&ty).udt().is_some();
                for indices in array_indices(&bounds) {
                    if self.room == 0 {
                        break;
                    }
                    let suffix = format_indices(&indices);
                    let placeholder = join_member_path("", &suffix);
                    let path = join_member_path("", &format!("{name}{suffix}"));
                    self.member(index, &placeholder, &path, crossed);
                }
                self.insert(String::new(), name.to_owned(), crossed);
            }
            None => self.contents(index, "", name, false),
        }
    }

    /// What lies inside node `index` at `placeholder`/`path`: its STRUCT
    /// members, or the member tree of the UDT it names.
    fn contents(&mut self, index: usize, placeholder: &str, path: &str, crossed: bool) {
        if !self.parsed.nodes[index].children.is_empty() {
            self.members(Some(index), placeholder, path, crossed);
        } else if let Some(number) = DeclaredType::parse(&self.parsed.nodes[index].ty).udt()
            && !self.active.contains(&number)
            && let Some(nested_text) = self.definitions.get(&number)
        {
            self.active.push(number);
            let nested =
                udt_placeholder_paths(nested_text, self.definitions, self.active, self.room);
            self.active.pop();
            for (key, value) in nested {
                self.insert(
                    join_member_path(placeholder, &key),
                    join_member_path(path, &value),
                    true,
                );
            }
        }
    }

    /// The members of node `parent`, or the top-level declarations.
    fn members(&mut self, parent: Option<usize>, placeholder: &str, path: &str, crossed: bool) {
        let children = match parent {
            Some(parent) => self.parsed.nodes[parent].children.clone(),
            None => self.parsed.roots.iter().map(|(_, index)| *index).collect(),
        };
        for (ordinal, index) in children.into_iter().enumerate() {
            let field = join_member_path(placeholder, &format!("FIELD{ordinal}"));
            let node = &self.parsed.nodes[index];
            let crossed = crossed || DeclaredType::parse(&node.ty).udt().is_some();
            match parse_text_array_bounds(&node.ty) {
                Some(bounds) => {
                    self.insert(field.clone(), join_member_path(path, &node.name), crossed);
                    for indices in array_indices(&bounds) {
                        if self.room == 0 {
                            break;
                        }
                        let suffix = format_indices(&indices);
                        let element_path =
                            join_member_path(path, &format!("{}{suffix}", node.name));
                        self.member(index, &format!("{field}{suffix}"), &element_path, crossed);
                    }
                }
                None => self.member(index, &field, &join_member_path(path, &node.name), crossed),
            }
        }
    }

    /// One member (or one array element of it) at `placeholder`/`path`.
    fn member(&mut self, index: usize, placeholder: &str, path: &str, crossed: bool) {
        self.insert(placeholder.to_owned(), path.to_owned(), crossed);
        self.contents(index, placeholder, path, crossed);
    }
}

pub(crate) fn parse_text_array_bounds(ty: &str) -> Option<Vec<(i16, i16)>> {
    let upper = ty.to_ascii_uppercase();
    let bounds = upper.split_once('[')?.1.split(']').next()?;
    bounds
        .split(',')
        .map(|dimension| {
            let (lower, upper) = dimension.split_once("..")?;
            Some((lower.trim().parse().ok()?, upper.trim().parse().ok()?))
        })
        .collect()
}

/// The indices of an array declared with `bounds`, one at a time.
fn array_indices(bounds: &[(i16, i16)]) -> crate::interface::ArrayIndices {
    let wide: Vec<(i32, i32)> = bounds
        .iter()
        .map(|&(lower, upper)| (i32::from(lower), i32::from(upper)))
        .collect();
    crate::interface::array_indices(&wide)
}

fn format_indices(indices: &[i32]) -> String {
    format!(
        "[{}]",
        indices
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// A declaration text's S7 attributes, by top-level declaration name, for
/// putting on a DB member's type tree.
pub(crate) struct DeclarationAttributes {
    parsed: ParsedInterfaceText,
    roots: BTreeMap<String, usize>,
    udts: BTreeMap<u16, String>,
}

impl DeclarationAttributes {
    pub(crate) fn new(text: &str, interfaces: &BTreeMap<String, String>) -> Self {
        let parsed = parse_interface_text(text);
        let roots = parsed
            .roots
            .iter()
            .map(|(_, index)| (parsed.nodes[*index].name.to_ascii_uppercase(), *index))
            .collect();
        let udts = interfaces
            .iter()
            .filter_map(|(name, text)| {
                let number = name.strip_prefix("UDT")?.parse().ok()?;
                Some((number, text.clone()))
            })
            .collect();
        Self {
            parsed,
            roots,
            udts,
        }
    }

    /// Put the attributes of the declaration named `root` on `tree`.
    pub(crate) fn apply(&self, tree: &mut TypeTree, root: &str) {
        let Some(&index) = self.roots.get(&root.to_ascii_uppercase()) else {
            return;
        };
        let mut open = BTreeSet::new();
        overlay_declaration(tree, &self.parsed, index, &self.udts, &mut open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode;
    use crate::{BlockKind, Blocks};
    use crate::{EditorMember, MemberPlace, Width};
    use DataType::{Bool, Int, Real, Word};
    use MemberPlace::{FormalPointee, Instance, InstancePointee, Local};

    #[test]
    fn structural_text_map_names_array_elements_and_nested_members() {
        let source = "VAR\n s_s : STRUCT\n   a : INT;\n   arr : ARRAY [1..3] OF STRUCT\n     c : CHAR;\n     d : DWORD;\n   END_STRUCT;\n END_STRUCT;\n s_a : ARRAY [0..2] OF STRUCT\n   x : INT;\n   y : DWORD;\n END_STRUCT;\n s_n : STRUCT\n   q : ARRAY [0..1] OF STRUCT\n     tm : DATE_AND_TIME;\n     v : ARRAY [1..2] OF STRUCT\n       c : CHAR;\n       w : DWORD;\n     END_STRUCT;\n   END_STRUCT;\n END_STRUCT;\nEND_VAR";
        let maps = composite_declaration_names(&parse_interface_text(source), &BTreeMap::new());
        assert_eq!(maps["s_s"]["FIELD0"], "s_s.a");
        assert_eq!(maps["s_s"]["FIELD1"], "s_s.arr");
        assert_eq!(maps["s_s"]["FIELD1[2]"], "s_s.arr[2]");
        assert_eq!(maps["s_s"]["FIELD1[2].FIELD1"], "s_s.arr[2].d");
        assert_eq!(maps["s_a"]["[1].FIELD0"], "s_a[1].x");
        assert_eq!(maps["s_n"]["FIELD0[1].FIELD1[2].FIELD1"], "s_n.q[1].v[2].w");
    }

    #[test]
    fn text_records_which_char_array_paths_cross_a_udt() {
        let udts = BTreeMap::from([(
            7,
            "STRUCT\n a : ARRAY [1..3] OF CHAR;\n s : STRUCT\n  b : ARRAY [1..2] OF CHAR;\n END_STRUCT;\nEND_STRUCT;"
                .to_owned(),
        )]);
        let parsed = parse_interface_text(
            "VAR\n direct : ARRAY [1..4] OF CHAR;\n inl : STRUCT\n  a : ARRAY [1..4] OF CHAR;\n END_STRUCT;\n u : UDT 7;\n arr : ARRAY [1..2] OF UDT 7;\nEND_VAR",
        );
        let (names, paths) = composite_declaration_paths(&parsed, &udts);
        assert!(!names.contains_key("direct"));
        assert!(!paths["direct"][""]);
        assert!(!paths["inl"][""]);
        let inline = names["inl"]
            .iter()
            .find(|(_, path)| *path == "inl.a")
            .unwrap()
            .0;
        assert!(!paths["inl"][inline]);
        assert!(paths["u"][""]);
        let udt_member = names["u"]
            .iter()
            .find(|(_, path)| *path == "u.a")
            .unwrap()
            .0;
        assert!(paths["u"][udt_member]);
        let nested = names["u"]
            .iter()
            .find(|(_, path)| *path == "u.s.b")
            .unwrap()
            .0;
        assert!(paths["u"][nested]);
        assert!(paths["arr"][""]);
        assert!(
            paths["arr"]
                .iter()
                .filter(|(key, _)| !key.is_empty())
                .all(|(_, crossed)| *crossed)
        );
    }

    #[test]
    fn structural_text_map_names_multidimensional_array_elements() {
        let parsed = parse_interface_text(
            "VAR\n a : ARRAY [1..2, 3..4] OF STRUCT\n   value : BOOL;\n END_STRUCT;\nEND_VAR",
        );
        let names = composite_declaration_names(&parsed, &BTreeMap::new());
        let fields = &names["a"];
        assert_eq!(fields["[1, 3].FIELD0"], "a[1, 3].value");
        assert_eq!(fields["[1, 4].FIELD0"], "a[1, 4].value");
        assert_eq!(fields["[2, 3].FIELD0"], "a[2, 3].value");
        assert_eq!(fields["[2, 4].FIELD0"], "a[2, 4].value");
    }

    /// A text naming more members and elements than an area has bits is
    /// cut at that many entries, through nested UDTs too, and not expanded
    /// first: the first elements keep their names.
    #[test]
    fn structural_text_map_stops_at_the_bits_of_an_area() {
        let udts = BTreeMap::from([(
            7,
            "STRUCT\n row : ARRAY [-32768..32767] OF BOOL;\nEND_STRUCT;".to_owned(),
        )]);
        let cases = [
            "VAR\n a : ARRAY [-32768..32767, -32768..32767] OF STRUCT\n   b : BOOL;\n END_STRUCT;\nEND_VAR",
            "VAR\n a : ARRAY [-32768..32767, -32768..32767] OF UDT 7;\nEND_VAR",
        ];
        for text in cases {
            let names = composite_declaration_names(&parse_interface_text(text), &udts);
            assert_eq!(names["a"].len(), FLATTEN_ENTRIES, "{text}");
        }
        let small = "VAR\n a : ARRAY [1..2] OF UDT 7;\nEND_VAR";
        let names = composite_declaration_names(&parse_interface_text(small), &udts);
        assert_eq!(names["a"]["[2].FIELD0[32767]"], "a[2].row[32767]");
        assert_eq!(names["a"].len(), 2 * (2 + 65536) + 1);
    }

    #[test]
    fn declaration_text_overlays_synthetic_formal_names() {
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x05, 0x01, 0x05, 0x01, 0x05, 0x05, 0x05,
            0x05, 0x4e,
        ]);
        interface.apply_declaration_text(
            "VAR_INPUT\r\n speed : INT;\r\n limit : INT;\r\nEND_VAR\r\nVAR_TEMP\r\n scratch : INT;\r\n result : INT;\r\nEND_VAR",
        );
        let decoded = decode(&[0xfb, 0xc2, 0, 2, 0xfb, 0xc2, 0, 4], &interface);
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#speed"));
        assert_eq!(decoded[1].operand_text().as_deref(), Some("#limit"));
        assert_eq!(
            interface.var_sections(),
            "VAR_INPUT\n   speed : INT;\n   limit : INT;\nEND_VAR\nVAR_TEMP\n   scratch : INT;\n   result : INT;\nEND_VAR"
        );
    }

    /// An FC returning BOOL (oracle run cat_call_b16, FC 300): the text
    /// names RET_VAL first under VAR_OUTPUT, so the output after it keeps
    /// its own name.
    #[test]
    fn declaration_text_lists_ret_val_among_the_outputs() {
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x0a, 0x00, 0x00, 0x00, 0x01, 0x01, 0x05, 0x01, 0x01, 0x06, 0x01,
            0x02, 0x05, 0x03, 0x00,
        ]);
        interface.apply_declaration_text(
            "VAR_INPUT\r\n  a : BOOL ;\r\n  b : INT ;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  RET_VAL : BOOL ;\r\n  c : BOOL ;\r\nEND_VAR\r\nVAR_IN_OUT\r\n  d : INT ;\r\nEND_VAR\r\n",
        );
        let names: Vec<_> = interface
            .call_formals()
            .into_iter()
            .map(|formal| formal.name)
            .collect();
        assert_eq!(names, ["a", "b", "RET_VAL", "c", "d"]);
    }

    #[test]
    fn applies_udt_member_names_to_composite_parameter_macros() {
        let mut interface = Interface::from_ssbpart(&[
            1, 0, 0, 17, 0, 0, 0, 0x11, 3, 2, 0x11, 3, 3, 1, 3, 1, 3, 4, 3, 0x11, 3, 1, 4, 3,
        ]);
        interface.apply_declaration_text_with_udts(
            "VAR_IN_OUT\n iq_x : UDT 3;\nEND_VAR",
            &BTreeMap::from([
                (
                    2,
                    "STRUCT\n b0 : BOOL;\n b1 : BOOL;\n w : WORD;\nEND_STRUCT;".to_owned(),
                ),
                (3, "STRUCT\n state : UDT 2;\nEND_STRUCT;".to_owned()),
            ]),
        );
        assert_eq!(
            interface.pointee_member_at("IQ_X", 0, 0, |m| m.ty == DataType::Bool),
            Some("iq_x.state.b0".to_owned())
        );
    }

    /// UDT 1500 of the oracle runs cat_udtrec and cat_udtrec2 (10 bytes).
    const UDT_1500: &str = "STRUCT\n st : STRUCT\n  a : BOOL;\n  b : BOOL;\n END_STRUCT;\n w : WORD;\n sub : STRUCT\n  i : INT;\n  r : REAL;\n END_STRUCT;\nEND_STRUCT;";

    fn udt_texts() -> BTreeMap<u16, String> {
        BTreeMap::from([(1500, UDT_1500.to_owned())])
    }

    /// Interface, declaration text and the code of one oracle block.
    fn udt_interface(ssbpart: &[u8], text: &str) -> Interface {
        let mut interface = Interface::from_ssbpart(ssbpart);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        interface.apply_declaration_text_with_udts(text, &udt_texts());
        interface
    }

    fn trimmed(stl: &str) -> Vec<&str> {
        stl.lines()
            .map(str::trim_start)
            .filter(|line| !line.is_empty())
            .collect()
    }

    const FB1531_SSB: [u8; 96] = [
        0x01, 0x00, 0x00, 0x58, 0x00, 0x00, 0x00, 0x11, 0x02, 0x03, 0x11, 0x02, 0x02, 0x01, 0x02,
        0x01, 0x02, 0x04, 0x02, 0x11, 0x02, 0x02, 0x05, 0x02, 0x08, 0x02, 0x10, 0x04, 0x01, 0x01,
        0x00, 0x02, 0x00, 0x11, 0x04, 0x03, 0x11, 0x04, 0x02, 0x01, 0x04, 0x01, 0x04, 0x04, 0x04,
        0x11, 0x04, 0x02, 0x05, 0x04, 0x08, 0x04, 0x11, 0x04, 0x02, 0x05, 0x04, 0x11, 0x04, 0x03,
        0x11, 0x04, 0x02, 0x01, 0x04, 0x01, 0x04, 0x04, 0x04, 0x11, 0x04, 0x02, 0x05, 0x04, 0x08,
        0x04, 0x11, 0x05, 0x03, 0x11, 0x05, 0x02, 0x01, 0x05, 0x01, 0x05, 0x04, 0x05, 0x11, 0x05,
        0x02, 0x05, 0x05, 0x08, 0x05, 0x00,
    ];
    const FB1531_TEXT: &str = "VAR_OUTPUT\n  u_out : UDT 1500;\nEND_VAR\nVAR\n  s_arr : ARRAY  [1 .. 2] OF UDT 1500;\n  s_s : STRUCT \n   k : INT ;\n   u : UDT 1500;\n  END_STRUCT ;\nEND_VAR\nVAR_TEMP\n  t_u : UDT 1500;\nEND_VAR\n";
    /// Oracle cat_udtrec2 FB 1531 (its subblock 14).
    const FB1531_CODE: [u8; 50] = [
        0x00, 0x61, 0x00, 0x00, 0x79, 0xda, 0x00, 0x00, 0xbe, 0x5a, 0x00, 0xb0, 0xbe, 0x5e, 0x00,
        0x10, 0xbe, 0x5b, 0x01, 0x30, 0xbe, 0x5f, 0x00, 0x80, 0xbe, 0x5a, 0x00, 0xf0, 0x7e, 0x66,
        0x00, 0x04, 0x79, 0x58, 0x00, 0x51, 0x79, 0xda, 0x01, 0x00, 0x7e, 0x62, 0x00, 0x02, 0xbe,
        0x5e, 0x01, 0x10, 0x65, 0x00,
    ];

    /// Oracle cat_udtrec2 FC 1530, cat_udtrec FB 1520 and cat_udtrec2 FB 1532:
    /// their interface records and code.
    const FC1530_SSB: [u8; 70] = [
        0x01, 0x00, 0x00, 0x3e, 0x00, 0x00, 0x00, 0x11, 0x02, 0x03, 0x11, 0x02, 0x02, 0x01, 0x02,
        0x01, 0x02, 0x04, 0x02, 0x11, 0x02, 0x02, 0x05, 0x02, 0x08, 0x02, 0x11, 0x05, 0x03, 0x11,
        0x05, 0x02, 0x01, 0x05, 0x01, 0x05, 0x04, 0x05, 0x11, 0x05, 0x02, 0x05, 0x05, 0x08, 0x05,
        0x11, 0x05, 0x02, 0x05, 0x05, 0x11, 0x05, 0x03, 0x11, 0x05, 0x02, 0x01, 0x05, 0x01, 0x05,
        0x04, 0x05, 0x11, 0x05, 0x02, 0x05, 0x05, 0x08, 0x05, 0x00,
    ];
    const FC1530_CODE: [u8; 130] = [
        0x00, 0x61, 0x00, 0x00, 0x41, 0x60, 0x00, 0x00, 0x7e, 0x62, 0x00, 0x02, 0x7e, 0x66, 0x00,
        0x0e, 0x7e, 0x63, 0x00, 0x12, 0x7e, 0x67, 0x00, 0x06, 0x7e, 0x62, 0x00, 0x0a, 0x10, 0x05,
        0x7e, 0x67, 0x00, 0x18, 0x70, 0x02, 0x7e, 0x67, 0x00, 0x1c, 0xfb, 0xcb, 0x00, 0x02, 0xfe,
        0x04, 0xfb, 0x02, 0x00, 0x00, 0x7e, 0x66, 0x00, 0x16, 0xfb, 0x68, 0x00, 0x16, 0xfb, 0x03,
        0x00, 0x10, 0xfe, 0x04, 0x7e, 0x63, 0x00, 0x1c, 0x7e, 0x63, 0x00, 0x18, 0xfb, 0x06, 0x00,
        0x20, 0x00, 0x60, 0x00, 0x0c, 0x10, 0x05, 0x7e, 0x67, 0x00, 0x18, 0x70, 0x02, 0x7e, 0x67,
        0x00, 0x1c, 0xfb, 0xcb, 0x00, 0x02, 0xfe, 0x04, 0xfb, 0x02, 0x00, 0x00, 0x7e, 0x66, 0x00,
        0x16, 0xfb, 0x68, 0x00, 0x16, 0xfb, 0x03, 0x00, 0x10, 0xfe, 0x04, 0x7e, 0x63, 0x00, 0x1c,
        0x7e, 0x63, 0x00, 0x18, 0xfb, 0x22, 0x00, 0x01, 0x65, 0x00,
    ];
    const FB1520_SSB: [u8; 64] = [
        0x01, 0x00, 0x00, 0x39, 0x00, 0x00, 0x00, 0x11, 0x01, 0x03, 0x11, 0x01, 0x02, 0x01, 0x01,
        0x01, 0x01, 0x04, 0x01, 0x11, 0x01, 0x02, 0x05, 0x01, 0x08, 0x01, 0x11, 0x03, 0x03, 0x11,
        0x03, 0x02, 0x01, 0x03, 0x01, 0x03, 0x04, 0x03, 0x11, 0x03, 0x02, 0x05, 0x03, 0x08, 0x03,
        0x11, 0x04, 0x03, 0x11, 0x04, 0x02, 0x01, 0x04, 0x01, 0x04, 0x04, 0x04, 0x11, 0x04, 0x02,
        0x05, 0x04, 0x08, 0x04,
    ];
    const FB1520_CODE: [u8; 110] = [
        0x10, 0x12, 0x7e, 0x67, 0x00, 0x00, 0x70, 0x02, 0x7e, 0x67, 0x00, 0x04, 0xbe, 0x5a, 0x00,
        0x50, 0x7e, 0x66, 0x00, 0x08, 0xfb, 0x68, 0x00, 0x08, 0xbe, 0x5b, 0x00, 0x60, 0xfe, 0x04,
        0x7e, 0x63, 0x00, 0x04, 0x7e, 0x63, 0x00, 0x00, 0xfb, 0x10, 0x00, 0x01, 0x79, 0xda, 0x00,
        0x80, 0x79, 0x58, 0x00, 0x00, 0x79, 0xda, 0x00, 0x81, 0xbe, 0x5b, 0x00, 0xb0, 0x10, 0x12,
        0x7e, 0x67, 0x00, 0x00, 0x70, 0x02, 0x7e, 0x67, 0x00, 0x04, 0xbe, 0x5a, 0x00, 0x50, 0x7e,
        0x66, 0x00, 0x08, 0xfb, 0x68, 0x00, 0x08, 0xbe, 0x5b, 0x00, 0x60, 0xfe, 0x04, 0x7e, 0x63,
        0x00, 0x04, 0x7e, 0x63, 0x00, 0x00, 0xfb, 0x07, 0x00, 0x30, 0xbe, 0x5a, 0x00, 0x10, 0xbe,
        0x5e, 0x00, 0x90, 0x65, 0x00,
    ];
    const FB1532_SSB: [u8; 102] = [
        0x01, 0x00, 0x00, 0x5e, 0x00, 0x00, 0x00, 0x15, 0xfb, 0x05, 0x11, 0x04, 0x03, 0x11, 0x02,
        0x03, 0x11, 0x02, 0x02, 0x01, 0x02, 0x01, 0x02, 0x04, 0x02, 0x11, 0x02, 0x02, 0x05, 0x02,
        0x08, 0x02, 0x10, 0x04, 0x01, 0x01, 0x00, 0x02, 0x00, 0x11, 0x04, 0x03, 0x11, 0x04, 0x02,
        0x01, 0x04, 0x01, 0x04, 0x04, 0x04, 0x11, 0x04, 0x02, 0x05, 0x04, 0x08, 0x04, 0x11, 0x04,
        0x02, 0x05, 0x04, 0x11, 0x04, 0x03, 0x11, 0x04, 0x02, 0x01, 0x04, 0x01, 0x04, 0x04, 0x04,
        0x11, 0x04, 0x02, 0x05, 0x04, 0x08, 0x04, 0x11, 0x04, 0x03, 0x11, 0x04, 0x02, 0x01, 0x04,
        0x01, 0x04, 0x04, 0x04, 0x11, 0x04, 0x02, 0x05, 0x04, 0x08, 0x04, 0x00,
    ];
    const FB1532_CODE: [u8; 56] = [
        0x10, 0x0e, 0x41, 0x60, 0x00, 0x06, 0xfb, 0x4d, 0x7e, 0x66, 0x00, 0x04, 0xfb, 0x7c, 0xfb,
        0x69, 0x00, 0x04, 0xfe, 0x6f, 0x00, 0x00, 0xfe, 0x0a, 0x00, 0x00, 0xfb, 0x72, 0x05, 0xfb,
        0xfe, 0x6b, 0x00, 0x00, 0xfb, 0x7c, 0x10, 0x0f, 0xbe, 0x5a, 0x00, 0x10, 0xbe, 0x5e, 0x01,
        0x60, 0x79, 0x58, 0x00, 0x00, 0x79, 0xda, 0x01, 0x51, 0x65, 0x00,
    ];

    /// A UDT in every space (oracle cat_udtrec2 FB 1531): OUT by value in the
    /// instance, ARRAY OF UDT and a UDT inside a STRUCT as statics, TEMP.
    #[test]
    fn a_udt_names_its_members_in_every_space_of_an_fb() {
        let interface = udt_interface(&FB1531_SSB, FB1531_TEXT);
        assert_eq!(
            trimmed(&crate::stl(&FB1531_CODE, &interface)),
            [
                "A #t_u.st.b",
                "= #u_out.st.a",
                "L #s_arr[2].w",
                "T #u_out.w",
                "L #s_s.u.sub.r",
                "T #s_arr[1].sub.r",
                "L #s_s.k",
                "T #t_u.sub.i",
                "A #s_arr[1].st.b",
                "= #s_s.u.st.a",
                "L #t_u.w",
                "T #s_s.u.w",
            ]
        );
    }

    /// TEMP UDT and a UDT member of a TEMP STRUCT (oracle cat_udtrec2 FC 1530).
    #[test]
    fn a_udt_names_its_members_in_the_temporaries_of_an_fc() {
        let text = "VAR_OUTPUT\n  u_out : UDT 1500;\nEND_VAR\nVAR_TEMP\n  t_u : UDT 1500;\n  t_s : STRUCT \n   k : INT ;\n   u : UDT 1500;\n  END_STRUCT ;\nEND_VAR\n";
        let mut interface = udt_interface(&FC1530_SSB, text);
        interface.instance_access = None;
        let stl = crate::stl(&FC1530_CODE, &interface);
        assert_eq!(
            trimmed(&stl),
            [
                "A #t_u.st.b",
                "= #t_u.st.a",
                "L #t_u.w",
                "T #t_s.u.w",
                "L #t_s.u.sub.r",
                "T #t_u.sub.r",
                "L #t_s.k",
                "T #u_out.sub.i",
                "A #t_s.u.st.a",
                "= #u_out.st.b",
            ]
        );
    }

    /// IN by value in the instance, IN_OUT through its pointer and a UDT
    /// static (oracle cat_udtrec FB 1520).
    #[test]
    fn a_udt_names_its_members_in_the_instance_of_an_fb() {
        let text = "VAR_INPUT\n  u_in : UDT 1500;\nEND_VAR\nVAR_IN_OUT\n  u_io : UDT 1500;\nEND_VAR\nVAR\n  s_u : UDT 1500;\nEND_VAR\n";
        let interface = udt_interface(&FB1520_SSB, text);
        assert_eq!(
            trimmed(&crate::stl(&FB1520_CODE, &interface)),
            [
                "A #u_io.st.b",
                "= #s_u.st.a",
                "A #u_in.st.a",
                "= #s_u.st.b",
                "L #s_u.sub.r",
                "T #u_io.sub.r",
                "L #u_in.w",
                "T #s_u.w",
            ]
        );
    }

    /// The members of a multi-instance of FB 1531 reached below its OUT
    /// `u_out : UDT 1500` (oracle cat_udtrec2 FB 1532).
    #[test]
    fn a_multi_instance_names_what_lies_inside_its_callee_declarations() {
        let text = "VAR\n  inst : FB 1531;\n  s_u : UDT 1500;\nEND_VAR\n";
        let mut caller = udt_interface(&FB1532_SSB, text);
        let callee = udt_interface(&FB1531_SSB, FB1531_TEXT);
        let callees = Blocks::from([(BlockKind::Fb, 1531, callee)]);
        crate::name_instances(&mut caller, &callees);
        let stl = crate::stl_with_calls(&FB1532_CODE, &caller, &callees);
        assert_eq!(
            trimmed(&stl),
            [
                "CALL #inst",
                "L #inst.u_out.w",
                "T #s_u.w",
                "A #inst.u_out.st.a",
                "= #s_u.st.b",
            ]
        );
    }

    /// The member entries of the editor record of oracle blocks, as
    /// `(place, width, type, name)`; the names are STEP 7's own.
    type Entry = (MemberPlace, Width, DataType, &'static str);

    fn recorded(entries: &[Entry]) -> Vec<EditorMember> {
        entries
            .iter()
            .map(|&(place, width, ty, name)| EditorMember {
                place,
                width,
                ty,
                name: name.to_owned(),
            })
            .collect()
    }

    /// An interface whose text names the declarations and no UDT text is at
    /// hand, so the record is the only source of the member names.
    fn record_interface(ssbpart: &[u8], text: &str, entries: &[Entry]) -> Interface {
        let mut interface = Interface::from_ssbpart(ssbpart);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        interface.apply_declaration_text(text);
        interface.apply_editor_members(&recorded(entries));
        interface
    }

    /// cat_udtrec FB 1520: IN by value, IN_OUT through its pointer at
    /// instance byte 10 (a bit offset `0x30` is byte 6) and a static.
    #[test]
    fn the_record_names_the_members_of_an_fb_without_udt_texts() {
        let entries = [
            (
                InstancePointee {
                    byte: 10,
                    pointee_bit: 1,
                },
                Width::Bit,
                Bool,
                "u_io.st.b",
            ),
            (Instance { byte: 16, bit: 0 }, Width::Bit, Bool, "s_u.st.a"),
            (Instance { byte: 0, bit: 0 }, Width::Bit, Bool, "u_in.st.a"),
            (Instance { byte: 16, bit: 1 }, Width::Bit, Bool, "s_u.st.b"),
            (
                Instance { byte: 22, bit: 0 },
                Width::Dword,
                Real,
                "s_u.sub.r",
            ),
            (
                InstancePointee {
                    byte: 10,
                    pointee_bit: 48,
                },
                Width::Dword,
                Real,
                "u_io.sub.r",
            ),
            (Instance { byte: 2, bit: 0 }, Width::Word, Word, "u_in.w"),
            (Instance { byte: 18, bit: 0 }, Width::Word, Word, "s_u.w"),
        ];
        let text = "VAR_INPUT\n  u_in : UDT 1500;\nEND_VAR\nVAR_IN_OUT\n  u_io : UDT 1500;\nEND_VAR\nVAR\n  s_u : UDT 1500;\nEND_VAR\n";
        let interface = record_interface(&FB1520_SSB, text, &entries);
        assert_eq!(
            trimmed(&crate::stl(&FB1520_CODE, &interface)),
            [
                "A #u_io.st.b",
                "= #s_u.st.a",
                "A #u_in.st.a",
                "= #s_u.st.b",
                "L #s_u.sub.r",
                "T #u_io.sub.r",
                "L #u_in.w",
                "T #s_u.w",
            ]
        );
    }

    /// cat_udtrec2 FC 1530: TEMP UDT, a UDT in a TEMP STRUCT and the OUT
    /// formal reached through its pointer (formal 1, bit offset 32).
    #[test]
    fn the_record_names_the_members_of_an_fc_without_udt_texts() {
        let entries = [
            (Local { byte: 0, bit: 1 }, Width::Bit, Bool, "t_u.st.b"),
            (Local { byte: 0, bit: 0 }, Width::Bit, Bool, "t_u.st.a"),
            (Local { byte: 2, bit: 0 }, Width::Word, Word, "t_u.w"),
            (Local { byte: 14, bit: 0 }, Width::Word, Word, "t_s.u.w"),
            (
                Local { byte: 18, bit: 0 },
                Width::Dword,
                Real,
                "t_s.u.sub.r",
            ),
            (Local { byte: 6, bit: 0 }, Width::Dword, Real, "t_u.sub.r"),
            (
                FormalPointee {
                    formal: 1,
                    pointee_bit: 32,
                },
                Width::Word,
                Int,
                "u_out.sub.i",
            ),
            (Local { byte: 12, bit: 0 }, Width::Bit, Bool, "t_s.u.st.a"),
            (
                FormalPointee {
                    formal: 1,
                    pointee_bit: 1,
                },
                Width::Bit,
                Bool,
                "u_out.st.b",
            ),
        ];
        let text = "VAR_OUTPUT\n  u_out : UDT 1500;\nEND_VAR\nVAR_TEMP\n  t_u : UDT 1500;\n  t_s : STRUCT \n   k : INT ;\n   u : UDT 1500;\n  END_STRUCT ;\nEND_VAR\n";
        let mut interface = record_interface(&FC1530_SSB, text, &entries);
        interface.instance_access = None;
        assert_eq!(
            trimmed(&crate::stl(&FC1530_CODE, &interface)),
            [
                "A #t_u.st.b",
                "= #t_u.st.a",
                "L #t_u.w",
                "T #t_s.u.w",
                "L #t_s.u.sub.r",
                "T #t_u.sub.r",
                "L #t_s.k",
                "T #u_out.sub.i",
                "A #t_s.u.st.a",
                "= #u_out.st.b",
            ]
        );
    }

    /// cat_udtrec2 FB 1532: the members inside a multi-instance's callee
    /// declaration. The record also wins over the names the callee gives.
    #[test]
    fn the_record_names_what_lies_inside_a_multi_instance() {
        let entries = [
            (
                Instance { byte: 2, bit: 0 },
                Width::Word,
                Word,
                "inst.u_out.w",
            ),
            (Instance { byte: 44, bit: 0 }, Width::Word, Word, "s_u.w"),
            (
                Instance { byte: 0, bit: 0 },
                Width::Bit,
                Bool,
                "inst.u_out.st.a",
            ),
            (Instance { byte: 42, bit: 1 }, Width::Bit, Bool, "s_u.st.b"),
        ];
        let text = "VAR\n  inst : FB 1531;\n  s_u : UDT 1500;\nEND_VAR\n";
        let expected = [
            "CALL #inst",
            "L #inst.u_out.w",
            "T #s_u.w",
            "A #inst.u_out.st.a",
            "= #s_u.st.b",
        ];
        let mut caller = record_interface(&FB1532_SSB, text, &entries);
        let bare = udt_interface(&FB1531_SSB, "");
        let callees = Blocks::from([(BlockKind::Fb, 1531, bare)]);
        crate::name_instances(&mut caller, &callees);
        assert_eq!(
            trimmed(&crate::stl_with_calls(&FB1532_CODE, &caller, &callees)),
            expected
        );
        // A callee with names of its own and a record that says otherwise.
        let named = udt_interface(&FB1531_SSB, FB1531_TEXT);
        let callees = Blocks::from([(BlockKind::Fb, 1531, named)]);
        let mut renamed = entries;
        renamed[0].3 = "inst.rec.w";
        let mut caller = record_interface(&FB1532_SSB, text, &renamed);
        crate::name_instances(&mut caller, &callees);
        let stl = crate::stl_with_calls(&FB1532_CODE, &caller, &callees);
        assert_eq!(trimmed(&stl)[1], "L #inst.rec.w");
    }

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    const FB1550_SSB: &str = "01 00 00 0f 00 00 00 01 01 05 01 05 02 11 04 02 01 04 05 04 05 04";
    const FB1551_SSB: &str = "01 00 00 19 00 00 00 05 04 15 0e 06 11 04 05 01 01 05 01 05 02
        11 04 02 01 04 05 04 05 04 01 04";
    const FB1552_SSB: &str = "01 00 00 23 00 00 00 05 04 15 0f 06 11 04 04 05 04 15 0e 06 11
        04 05 01 01 05 01 05 02 11 04 02 01 04 05 04 05 04 01 04 01 04";
    const FB1552_CODE: &str = "10 0e 41 60 00 06 fb 4d 7e 66 00 04 fb 7c fb 69 00 04 fe 6f
        00 00 fe 0a 00 10 fb 72 06 0f fe 6b 00 00 fb 7c 10 0f be 5a 00 40 be 5e 00 00 be 5a
        00 60 be 5e 00 00 79 58 00 50 79 da 00 90 be 5a 00 10 be 5e 00 00 79 58 00 20 79 da
        00 90 65 00";
    const FB1552_TEXT: &str = "VAR\n  s_w : INT;\n  mid : FB 1551;\n  s_c : BOOL;\nEND_VAR\n";

    /// Oracle cat_minest FB 1552 reads the members of `inner : FB 1550`
    /// inside `mid : FB 1551`. Its record names them; without the record the
    /// callees do, each level below the path of the instance that holds it.
    #[test]
    fn the_members_of_a_nested_multi_instance_hang_below_both_instances() {
        let entries = [
            (
                Instance { byte: 8, bit: 0 },
                Width::Word,
                Int,
                "mid.inner.q_w",
            ),
            (
                Instance { byte: 12, bit: 0 },
                Width::Word,
                Int,
                "mid.inner.s_s.w",
            ),
            (
                Instance { byte: 10, bit: 0 },
                Width::Bit,
                Bool,
                "mid.inner.s_s.a",
            ),
            (Instance { byte: 2, bit: 0 }, Width::Word, Int, "mid.i_in"),
            (
                Instance { byte: 4, bit: 0 },
                Width::Bit,
                Bool,
                "mid.inner.i_x",
            ),
        ];
        let expected = [
            "CALL #mid",
            "L #mid.inner.q_w",
            "T #s_w",
            "L #mid.inner.s_s.w",
            "T #s_w",
            "A #mid.inner.s_s.a",
            "= #s_c",
            "L #mid.i_in",
            "T #s_w",
            "A #mid.inner.i_x",
            "= #s_c",
        ];
        let code = hex(FB1552_CODE);
        let bare = |ssb| udt_interface(&hex(ssb), "");
        let callees = Blocks::from([
            (BlockKind::Fb, 1550, bare(FB1550_SSB)),
            (BlockKind::Fb, 1551, bare(FB1551_SSB)),
        ]);
        let mut caller = record_interface(&hex(FB1552_SSB), FB1552_TEXT, &entries);
        crate::name_instances(&mut caller, &callees);
        let stl = crate::stl_with_calls(&code, &caller, &callees);
        assert_eq!(trimmed(&stl), expected);
        assert!(caller.var_sections().contains("s_c : BOOL"));
        // The callees' own names, and no record.
        let fb1550 = "VAR_INPUT\n  i_x : BOOL;\n  i_w : INT;\nEND_VAR\n\
            VAR_OUTPUT\n  q_w : INT;\nEND_VAR\n\
            VAR\n  s_s : STRUCT\n   a : BOOL;\n   w : INT;\n  END_STRUCT;\n  s_k : INT;\nEND_VAR\n";
        let fb1551 = "VAR\n  i_in : INT;\n  inner : FB 1550;\n  s_b : BOOL;\nEND_VAR\n";
        let callees = Blocks::from([
            (BlockKind::Fb, 1550, udt_interface(&hex(FB1550_SSB), fb1550)),
            (BlockKind::Fb, 1551, udt_interface(&hex(FB1551_SSB), fb1551)),
        ]);
        let mut caller = udt_interface(&hex(FB1552_SSB), FB1552_TEXT);
        crate::name_instances(&mut caller, &callees);
        let stl = crate::stl_with_calls(&code, &caller, &callees);
        assert_eq!(trimmed(&stl), expected);
    }

    /// An entry names a slot of its width only: a double word at the byte of
    /// a WORD member names nothing.
    #[test]
    fn a_record_entry_of_another_width_names_nothing() {
        let entries = [(Instance { byte: 2, bit: 0 }, Width::Dword, Real, "u_in.w")];
        let text = "VAR_INPUT\n  u_in : UDT 1500;\nEND_VAR\n";
        let interface = record_interface(&FB1520_SSB, text, &entries);
        assert!(interface.members.iter().all(|slot| !slot.recorded));
    }

    /// The names a declaration tree gives each placeholder, per declaration
    /// shape (oracle cat_udtrec2 declarations).
    #[test]
    fn a_udt_reference_is_replaced_by_the_udt_tree_wherever_it_stands() {
        let cases = [
            ("u : UDT 1500;", "u", "FIELD0.FIELD0", "u.st.a"),
            ("u : UDT 1500;", "u", "FIELD2.FIELD1", "u.sub.r"),
            ("a : ARRAY [1..2] OF UDT 1500;", "a", "[2].FIELD1", "a[2].w"),
            (
                "s : STRUCT\n k : INT;\n u : UDT 1500;\nEND_STRUCT;",
                "s",
                "FIELD1.FIELD2.FIELD0",
                "s.u.sub.i",
            ),
        ];
        let names_in = |text: &str, udts: &BTreeMap<u16, String>| {
            composite_declaration_names(
                &parse_interface_text(&format!("VAR\n{text}\nEND_VAR")),
                udts,
            )
        };
        for (text, root, placeholder, expected) in cases {
            let names = names_in(text, &udt_texts());
            assert_eq!(names[root][placeholder], expected, "{text}");
        }
        // A UDT without a text has no subtree; a UDT that contains itself
        // is expanded once.
        let names = names_in("u : UDT 9;", &BTreeMap::new());
        assert!(names["u"].is_empty());
        let looping = BTreeMap::from([(9, "STRUCT\n again : UDT 9;\nEND_STRUCT;".to_owned())]);
        let names = names_in("u : UDT 9;", &looping);
        assert_eq!(names["u"]["FIELD0"], "u.again");
    }

    /// STEP 7 breaks a long ARRAY declaration after `OF` and continues the
    /// element type, initial value and comment on the next line. That line
    /// declares nothing: the members after it keep their own names.
    #[test]
    fn an_array_type_continued_on_the_next_line_declares_one_member() {
        let text = "VAR_INPUT\r\n  i : ARRAY  [1 .. 2 ] OF //first\r\n  BOOL  := FALSE;\t//init\r\n  j : INT ;\r\nEND_VAR\r\nVAR\r\n  p : STRUCT \r\n   a : ARRAY  [1 .. 4 ] OF //bits\r\n   BOOL  := FALSE;\t//init\r\n   b : INT ;\r\n   c : ARRAY  [1 .. 2 ] OF \r\n   STRUCT \r\n    x : INT ;\r\n   END_STRUCT ;\t\r\n  END_STRUCT ;\t\r\nEND_VAR\r\n";
        let parsed = parse_interface_text(text);
        let headers = declaration_text_headers(&parsed);
        assert_eq!(
            headers[&1]
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["i", "j"]
        );
        assert_eq!(
            headers[&4]
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["p"]
        );
        let names = composite_declaration_names(&parsed, &BTreeMap::new());
        let cases = [
            ("FIELD0", "p.a"),
            ("FIELD0[4]", "p.a[4]"),
            ("FIELD1", "p.b"),
            ("FIELD2[2].FIELD0", "p.c[2].x"),
        ];
        for (placeholder, expected) in cases {
            assert_eq!(names["p"][placeholder], expected, "{placeholder}");
        }
        assert_eq!(names["p"].len(), 11);
    }

    #[test]
    fn ignores_step7_attribute_annotations_between_name_and_type() {
        // `ID { S7_co := 'pbk' }: WORD ;` declares ID, so the following names
        // must not shift by one.
        let mut interface = Interface::from_ssbpart(&[
            1, 0, 0, 10, 0, 0, 0, // header
            1, 1, // IN0 BOOL
            4, 1, // IN1 WORD
            2, 2, // OUT2 BYTE
        ]);
        interface.apply_declaration_text(
            "VAR_INPUT\r\n  ENABLE : BOOL ;\r\n  HANDLE { S7_co := 'abc' }: WORD ;\r\nEND_VAR\r\nVAR_OUTPUT\r\n  COUNT : BYTE ;\r\nEND_VAR\r\n",
        );
        assert_eq!(
            interface
                .call_formals()
                .iter()
                .map(|formal| (formal.name.as_str(), formal.ty))
                .collect::<Vec<_>>(),
            [
                ("ENABLE", DataType::Bool),
                ("HANDLE", DataType::Word),
                ("COUNT", DataType::Byte),
            ]
        );
    }
    /// Declaration attributes reach the type trees, nested members too;
    /// `S7_server = connection` is not compared, and an unreadable block
    /// makes the type unavailable.
    #[test]
    fn declaration_attributes_are_kept_on_the_type_tree() {
        let plain = TypeTree::Struct(vec![
            TypeTree::Scalar(DataType::Int),
            TypeTree::Scalar(DataType::Real),
        ]);
        let mut interface = Interface {
            declarations: vec![Declaration {
                name: "s".into(),
                section: Section::In,
                ty: DataType::Struct,
                shape: Some(TypeShape::Struct(vec![
                    TypeShape::Scalar(DataType::Int),
                    TypeShape::Scalar(DataType::Real),
                ])),
            }],
            type_trees: [("s".into(), plain.clone())].into(),
            ..Interface::default()
        };
        let text = "VAR_INPUT\n s {S7_m_c := 'true'; S7_server := 'connection'} : STRUCT\n a {S7_visible := 'false'} : INT;\n b : REAL;\n END_STRUCT;\nEND_VAR";
        interface.apply_declaration_text(text);
        let attrs = |raw: &[u8]| TypeAttrs::parse(&[raw.to_vec()]);
        let mut expected = plain.clone();
        expected.set_attrs(attrs(b"{S7_m_c := 'true'}").unwrap());
        let TypeTree::Attrs { inner, .. } = &mut expected else {
            unreachable!()
        };
        let TypeTree::Struct(members) = inner.as_mut() else {
            unreachable!()
        };
        members[0].set_attrs(attrs(b"{S7_visible := 'false'}").unwrap());
        assert_eq!(interface.type_trees.get("s"), Some(&expected));

        let mut invalid = Interface {
            declarations: vec![Declaration {
                name: "s".into(),
                section: Section::In,
                ty: DataType::Struct,
                shape: Some(TypeShape::Struct(vec![TypeShape::Scalar(DataType::Int)])),
            }],
            type_trees: [(
                "s".into(),
                TypeTree::Struct(vec![TypeTree::Scalar(DataType::Int)]),
            )]
            .into(),
            ..Interface::default()
        };
        invalid.apply_declaration_text(
            "VAR_INPUT\n s {S7_m_c 'true'} : STRUCT\n a : INT;\n END_STRUCT;\nEND_VAR",
        );
        assert_eq!(invalid.type_trees.get("s"), Some(&TypeTree::Unavailable));
    }

    /// A DB declaration text puts its attributes on the DB member's tree.
    #[test]
    fn db_declaration_attributes_are_kept_on_the_member_tree() {
        let mut contents = crate::db_values::fixtures::cat_call2_db3();
        contents.apply_declaration_attributes(
            "STRUCT\n s {S7_m_c := 'true'; S7_server := 'connection'} : STRUCT\n a {S7_visible := 'false'} : INT;\n b : REAL;\n END_STRUCT;\nEND_STRUCT\n",
            &BTreeMap::new(),
        );
        let member = contents
            .members
            .iter()
            .find(|member| member.path == "s")
            .expect("top-level s");
        let mut expected = TypeTree::Struct(vec![
            TypeTree::Scalar(DataType::Int),
            TypeTree::Scalar(DataType::Real),
        ]);
        expected.set_attrs(TypeAttrs::parse(&[b"{S7_m_c := 'true'}".to_vec()]).unwrap());
        let TypeTree::Attrs { inner, .. } = &mut expected else {
            unreachable!()
        };
        let TypeTree::Struct(members) = inner.as_mut() else {
            unreachable!()
        };
        members[0].set_attrs(TypeAttrs::parse(&[b"{S7_visible := 'false'}".to_vec()]).unwrap());
        assert_eq!(member.tree.as_ref(), Some(&expected));
    }
}
