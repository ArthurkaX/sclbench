use super::initial::{Unread, ValueReader};
use super::*;
use crate::BlockKind;

/// The record's entries, its nested multi-instances counted as in an
/// instance DB ([`InstanceCount`]): the body of a multi-instance counts a
/// nested one twice in an FB's own record too (oracle cat_minest FB 1552,
/// `mid : FB 1551` with three declarations has `11 04 04`), and the
/// direct count is the fallback when that reading does not end exactly.
fn ssb_entries(bytes: &[u8]) -> Option<(usize, Vec<SsbEntry>)> {
    if bytes.len() < 7 || !matches!(bytes[0], 1 | 5) {
        return None;
    }
    let list_len = u16::from_le_bytes([bytes[3], bytes[4]]) as usize;
    let end = 7usize.saturating_add(list_len).min(bytes.len());
    let parse = |count| {
        let mut entries = Vec::new();
        let mut cursor = 7;
        parse_ssb_list(bytes, &mut cursor, end, count, &mut entries)
            .then_some((cursor == end, entries))
    };
    let entries = match parse(InstanceCount::NestedTwice) {
        Some((true, entries)) => entries,
        _ => parse(InstanceCount::Direct)?.1,
    };
    Some((end, entries))
}

impl Interface {
    /// The interface of a system function or function block. A project folder
    /// usually holds only a stub for it: the code is `65 00` (or `00 65`) and
    /// the binary interface record may be absent, so the formal names and
    /// types come from a built-in table written from the published S7 system
    /// function reference instead.
    ///
    /// `calls` is the number of four-byte parameter descriptors in the CALL
    /// frame; it is authoritative, so a short table entry cannot shift the
    /// arguments.
    pub fn system_signature(is_sfc: bool, number: u16, calls: usize) -> Option<Self> {
        let formals = system_formals(is_sfc, number)?;
        let mut interface =
            Self::from_formals(formals.iter().take(calls).map(|formal| FormalSpec {
                name: formal.name.clone(),
                section: formal.section,
                ty: formal.ty,
            }));
        interface.names_declared = true;
        interface.system_table = true;
        Some(interface)
    }

    /// The interface of system function `number` from the built-in table as
    /// the block's own record has it: the reference lists RET_VAL among the
    /// outputs, the record holds it as the function's result, as an FC's
    /// (oracle lift122: SFC 24 copied from the Standard Library, called
    /// `UC SFC 24 {P#L 4.0, P#L 0.0, ..}` with the result second).
    pub fn system_function(number: u16) -> Option<Self> {
        let formals = system_formals(true, number)?;
        let mut interface = Self::from_formals(formals.iter().map(|formal| FormalSpec {
            name: formal.name.clone(),
            section: match formal.name.as_str() {
                "RET_VAL" => Section::Return,
                _ => formal.section,
            },
            ty: formal.ty,
        }));
        interface.names_declared = true;
        interface.system_table = true;
        Some(interface)
    }

    /// Build an interface from (name, area, type) triples in declaration
    /// order, laying the parameter area out the way STEP 7 does: BOOLs share
    /// a byte bit by bit, every other type starts on its own alignment. A
    /// CALL frame addresses a formal by its parameter-area offset, so the
    /// offsets must match the instance record exactly.
    pub(crate) fn from_formals(formals: impl Iterator<Item = FormalSpec>) -> Self {
        let mut interface = Self::default();
        let mut cursor = super::layout::Cursor::default();
        let mut area = Section::Other(0);
        for formal in formals {
            let (name, section, ty) = (formal.name, formal.section, formal.ty);
            if section != area {
                cursor.close_word();
                area = section;
            }
            let offset_bits = if ty == DataType::Bool {
                let (byte, bit) = cursor.place_bool();
                interface.fb_formal_ranges.push(LocalRange {
                    start: byte,
                    end: byte,
                    bit: Some(bit),
                    name: name.clone(),
                    ty,
                    array: None,
                });
                byte.saturating_mul(8).saturating_add(u16::from(bit))
            } else {
                let layout = system_formal_layout(ty);
                let byte = cursor.place(layout);
                interface.fb_formal_ranges.push(LocalRange {
                    start: byte,
                    end: byte.saturating_add(layout.size),
                    bit: None,
                    name: name.clone(),
                    ty,
                    array: None,
                });
                byte.saturating_mul(8)
            };
            interface.declarations.push(Declaration {
                name: name.clone(),
                section,
                ty,
                shape: TypeShape::of_system(ty),
            });
            if let Some(shape) = interface.declarations.last().and_then(|d| d.shape.as_ref()) {
                interface
                    .type_trees
                    .insert(name.clone(), TypeTree::from_shape(shape));
            }
            interface
                .type_names
                .insert(name.clone(), ty.declaration_name().to_owned());
            interface.fb_formals.insert(offset_bits, name.clone());
        }
        interface
    }

    /// Decode positional SSBPART records, including nested STRUCT members;
    /// `None` when the header or list is not one this decoder reads.
    pub fn try_from_ssbpart(bytes: &[u8]) -> Option<Self> {
        let mut result = Self::default();
        let (end, mut entries) = ssb_entries(bytes)?;
        for entry in &entries {
            collect_instance_blocks(entry, &mut result.instance_blocks);
        }
        result.temp_layout_known = true;
        let values_len = u16::from_le_bytes([bytes[5], bytes[6]]);
        let mut values = ValueReader::new(bytes, end, values_len);
        result.initial_values_unread = values_len != 0 && values.is_none();
        let mut areas = SsbAreaLayout::default();
        let mut next_ordinal = 0;
        for entry in entries.drain(..) {
            let initial = result.read_initial(values.as_mut(), values_len, &entry);
            let section = entry.declared_section();
            // Only an exact 06 is an FC's return value: FB records carry
            // other codes that mask to 6 (0E in multi-instance FBs of an
            // uploaded project), and those take no parameter slot.
            if section == Section::Return && entry.section != Section::Return {
                result.initial_values_unread |= initial.is_some();
                continue;
            }
            // STEP 7 numbers the names after RET_VAL as if it were not
            // declared (an uploaded INT function: IN0, IN1, IO2, IO3, TEMP4).
            // Every entry of the record takes a number, the members of a
            // STRUCT too, so the next declaration is numbered past them.
            let ordinal = next_ordinal;
            if section != Section::Return {
                next_ordinal += entry.ordinal_weight();
            }
            let Some(name) = section.positional_name(ordinal) else {
                result.initial_values_unread |= initial.is_some();
                continue;
            };
            if let Some(tree) = TypeTree::of_entry(&entry) {
                result.type_trees.insert(name.clone(), tree);
            }
            if result.lay_out_entry(&entry, &name, section, ordinal, &mut areas) {
                result.initial_values_unread |= initial.is_some();
                continue;
            }
            if let Some(initial) = initial {
                result
                    .initial_values
                    .insert(result.declarations.len(), initial);
            }
            if let Some(block) = entry.instance_block {
                let multi = MultiInstance::of_entry(block, &entry, values.as_mut(), values_len);
                result.initial_values_unread |= multi.is_none();
                if let Some(multi) = multi {
                    result
                        .multi_instances
                        .insert(result.declarations.len(), multi);
                }
            }
            result.declarations.push(Declaration {
                name,
                section,
                ty: entry.ty,
                shape: TypeShape::of_entry(&entry),
            });
        }
        result.initial_values_unread |= values.is_some_and(|values| !values.done());
        Some(result)
    }

    /// Decode positional SSBPART records, including nested STRUCT members.
    pub fn from_ssbpart(bytes: &[u8]) -> Self {
        Self::try_from_ssbpart(bytes).unwrap_or_default()
    }

    /// The initial value of an entry, read from the values after the list.
    /// Without values the bit means nothing known: an uploaded
    /// multi-instance FB's record has `0e` entries and no values.
    fn read_initial(
        &mut self,
        values: Option<&mut ValueReader<'_>>,
        values_len: u16,
        entry: &SsbEntry,
    ) -> Option<InitialValue> {
        let values = values.filter(|_| values_len != 0)?;
        values.of_entry(entry).unwrap_or_else(|Unread| {
            self.initial_values_unread = true;
            None
        })
    }

    /// Lays out entry `name`, numbered `ordinal`, in its area; true when
    /// that declared it already (a BOOL temporary).
    fn lay_out_entry(
        &mut self,
        entry: &SsbEntry,
        name: &str,
        section: Section,
        ordinal: usize,
        areas: &mut SsbAreaLayout,
    ) -> bool {
        self.type_names.insert(name.to_owned(), entry.label.clone());
        areas.numbering = Numbering {
            prefix: section.positional_prefix().unwrap_or_default(),
            next: ordinal + 1,
        };
        if section == Section::Temp && !entry.has_known_layout() {
            self.temp_layout_known = false;
        }
        let layout = ssb_layout(entry);
        if section.is_formal() {
            self.add_formal_layout(entry, name, section, layout, areas);
        } else if section == Section::Stat {
            self.add_static_layout(entry, name, layout, areas);
        } else if section == Section::Temp {
            return self.add_local_layout(entry, name, layout, areas);
        }
        false
    }
}

/// Every multi-instance block of an entry and its members, in record order.
fn collect_instance_blocks(entry: &SsbEntry, out: &mut Vec<InstanceBlock>) {
    if let Some(block) = entry.instance_block {
        out.push(block);
    }
    for member in &entry.members {
        collect_instance_blocks(member, out);
    }
    if let Some(element) = &entry.element {
        collect_instance_blocks(element, out);
    }
}

impl MultiInstance {
    /// The multi-instance `entry` embeds, reading the values of its marked
    /// members in record order; `None` when one cannot be read.
    fn of_entry(
        block: InstanceBlock,
        entry: &SsbEntry,
        mut values: Option<&mut ValueReader<'_>>,
        values_len: u16,
    ) -> Option<Self> {
        let mut multi = Self {
            block,
            members: entry
                .members
                .iter()
                .map(|member| EmbeddedEntry {
                    section: member.declared_section(),
                    shape: TypeShape::of_entry(member),
                })
                .collect(),
            nested: BTreeMap::new(),
            initial_values: BTreeMap::new(),
        };
        for (index, member) in entry.members.iter().enumerate() {
            if let Some(nested) = member.instance_block {
                let nested = Self::of_entry(nested, member, values.as_deref_mut(), values_len)?;
                multi.nested.insert(index, nested);
            } else if values_len != 0
                && let Some(value) = values.as_deref_mut()?.of_entry(member).ok()?
            {
                multi.initial_values.insert(index, value);
            }
        }
        Some(multi)
    }
}

impl SsbEntry {
    fn has_known_layout(&self) -> bool {
        match self.ty {
            DataType::FbInstance if self.instance_block.is_some() => {
                self.members.iter().all(Self::has_known_layout)
            }
            DataType::Other(_)
            | DataType::InOutPointer
            | DataType::Marker
            | DataType::FbInstance => false,
            DataType::Array => {
                self.array_len.is_some()
                    && self.element.as_deref().is_some_and(Self::has_known_layout)
            }
            DataType::Struct => {
                !self.members.is_empty() && self.members.iter().all(Self::has_known_layout)
            }
            DataType::String => self.capacity.is_some(),
            _ => self.members.iter().all(Self::has_known_layout),
        }
    }
}

fn parse_ssb_list(
    bytes: &[u8],
    cursor: &mut usize,
    end: usize,
    count: InstanceCount,
    out: &mut Vec<SsbEntry>,
) -> bool {
    while *cursor < end {
        let Some(entry) = parse_ssb_entry(bytes, cursor, end, count) else {
            return false;
        };
        out.push(entry);
    }
    true
}

fn parse_ssb_entry(
    bytes: &[u8],
    cursor: &mut usize,
    end: usize,
    count: InstanceCount,
) -> Option<SsbEntry> {
    if cursor.saturating_add(2) > end {
        return None;
    }
    let ty = DataType::from_code(bytes[*cursor]);
    let section = Section::from_code(bytes[*cursor + 1]);
    *cursor += 2;
    let mut entry = SsbEntry {
        ty,
        section,
        label: String::new(),
        array_len: None,
        capacity: None,
        element_type: None,
        array_bounds: Vec::new(),
        element: None,
        members: Vec::new(),
        instance_block: None,
    };
    if let Some(entry) = parse_instance_entry(bytes, cursor, end, count, ty, section) {
        return Some(entry);
    }
    entry.label = match ty {
        DataType::Array => parse_array_entry(bytes, cursor, end, count, &mut entry)?,
        DataType::Struct => {
            let members = struct_member_count(bytes, cursor)?;
            entry.label = "STRUCT".to_string();
            let mut left = members;
            while left > 0 {
                let member = parse_ssb_entry(bytes, cursor, end, count)?;
                left = left.saturating_sub(count.weight(&member));
                entry.members.push(member);
            }
            return Some(entry);
        }
        // `13 ss nn`: the capacity follows the section, as in a DB record
        // (oracle run cat_call2, `in_str : STRING [254]` = `13 01 FE`).
        DataType::String => {
            let &capacity = bytes.get(*cursor)?;
            *cursor += 1;
            entry.capacity = Some(capacity);
            format!("STRING [{capacity}]")
        }
        _ => ty.declaration_name().to_string(),
    };
    if entry.label.is_empty() {
        entry.label = "BYTE".to_string();
    }
    Some(entry)
}

fn parse_instance_entry(
    bytes: &[u8],
    cursor: &mut usize,
    end: usize,
    count: InstanceCount,
    ty: DataType,
    section: Section,
) -> Option<SsbEntry> {
    let kind = match ty {
        DataType::PointerStruct => BlockKind::Fb,
        DataType::FbInstance => BlockKind::Sfb,
        _ => return None,
    };
    let (Some(&instance_number_high), Some(&0x11)) =
        (bytes.get(*cursor), bytes.get(cursor.saturating_add(1)))
    else {
        return None;
    };
    let mut nested_cursor = cursor.saturating_add(1);
    let nested = parse_ssb_entry(bytes, &mut nested_cursor, end, count)?;
    if nested.ty != DataType::Struct {
        return None;
    }
    let number = u16::from_le_bytes([section.code(), instance_number_high]);
    *cursor = nested_cursor;
    Some(SsbEntry {
        ty,
        section: Section::Stat,
        label: format!("{kind} {number}"),
        array_len: None,
        capacity: None,
        element_type: None,
        array_bounds: Vec::new(),
        element: None,
        members: nested.members,
        instance_block: Some(InstanceBlock { kind, number }),
    })
}

fn parse_array_entry(
    bytes: &[u8],
    cursor: &mut usize,
    end: usize,
    count: InstanceCount,
    entry: &mut SsbEntry,
) -> Option<String> {
    let &dims = bytes.get(*cursor)?;
    *cursor += 1;
    let mut bounds = Vec::new();
    for _ in 0..dims {
        if cursor.saturating_add(4) > end {
            return None;
        }
        let lo = i16::from_le_bytes([bytes[*cursor], bytes[*cursor + 1]]);
        let hi = i16::from_le_bytes([bytes[*cursor + 2], bytes[*cursor + 3]]);
        bounds.push(format!("{lo}..{hi}"));
        entry.array_bounds.push(Bounds {
            lower: lo,
            upper: hi,
        });
        *cursor += 4;
    }
    let element = parse_ssb_entry(bytes, cursor, end, count)?;
    let elem_ty = element.ty;
    let elem = element.label.clone();
    let stride = (elem_ty != DataType::Bool).then(|| element_stride(&element));
    array_bytes(&entry.array_bounds, stride)?;
    entry.array_len = Some(element_count(&entry.array_bounds)?);
    entry.element_type = Some(elem_ty);
    entry.element = Some(Box::new(element));
    Some(format!("ARRAY [{}] OF {elem}", bounds.join(", ")))
}

/// A STRUCT's member count: one byte, 0xFF escaping to a little-endian word
/// for 255 members and more, as a DB record counts them (`db_ssb`; a
/// global DB's record read for its initial values has a root STRUCT of 565
/// INT members, `11 04 ff 35 02`).
fn struct_member_count(bytes: &[u8], cursor: &mut usize) -> Option<usize> {
    let &count = bytes.get(*cursor)?;
    *cursor += 1;
    if count != 0xff {
        return Some(count.into());
    }
    let word = u16::from_le_bytes([*bytes.get(*cursor)?, *bytes.get(*cursor + 1)?]);
    *cursor += 2;
    Some(word.into())
}

#[derive(Default)]
pub(crate) struct SsbAreaLayout {
    pub(crate) locals: Cursor,
    pub(crate) statics: Cursor,
    pub(crate) formals: Cursor,
    pub(crate) formal_section: Option<Section>,
    /// The numbers the members of the entry being laid out take.
    pub(crate) numbering: Numbering,
}

impl Interface {
    /// FB formals in the instance: BOOLs packed bit by bit, each section
    /// starting on a word (oracle run cat_call2, FB621: `in_y` at DIB 1,
    /// `io_s5` at DIW 674; an SCL FB's lone `OUT0 : BOOL` puts `IO1` at 2.0).
    fn add_formal_layout(
        &mut self,
        entry: &SsbEntry,
        name: &str,
        section: Section,
        layout: SizeAlignment,
        state: &mut SsbAreaLayout,
    ) {
        if state.formal_section != Some(section) {
            state.formals.close_word();
            state.formal_section = Some(section);
        }
        if entry.ty == DataType::Bool {
            let (byte, bit) = state.formals.place_bool();
            self.fb_formals
                .insert(byte.saturating_mul(8) + u16::from(bit), name.to_owned());
            self.fb_formal_ranges.push(LocalRange {
                start: byte,
                end: byte,
                bit: Some(bit),
                name: name.to_owned(),
                ty: DataType::Bool,
                array: None,
            });
            return;
        }
        // An IN_OUT ARRAY, STRUCT, STRING, DATE_AND_TIME or UDT takes the
        // 6 bytes of its POINTER, whatever the size of what it points to
        // (oracle cat_call_io2, FB 1110: `s` at DIW 6, `a` at 12, `i_dt` at 18).
        let layout = if section == Section::InOut && entry.ty.is_composite() {
            POINTER
        } else {
            layout
        };
        let numbering = state.numbering;
        let offset = state.formals.place(layout);
        self.add_pointee_members(entry, name, numbering);
        self.fb_formals
            .insert(offset.saturating_mul(8), name.to_owned());
        // An IN_OUT ARRAY, STRUCT, STRING or DATE_AND_TIME is passed by a
        // pointer the instance keeps, not by its value: no member and no
        // element there, only the declaration's start (`LAR1 P##x`, oracle
        // composite10 FB 1012, 1015, 1018).
        if section == Section::InOut && entry.ty.is_composite() {
            self.fb_formal_ranges.push(LocalRange {
                start: offset,
                end: offset.saturating_add(layout.size),
                bit: None,
                name: name.to_owned(),
                ty: entry.ty,
                array: None,
            });
        } else {
            self.fb_formal_ranges
                .push(LocalRange::of_entry(entry, name, offset, layout.size));
            self.add_members(MemberSpace::Instance, entry, name, offset, numbering);
        }
    }

    fn add_static_layout(
        &mut self,
        entry: &SsbEntry,
        name: &str,
        layout: SizeAlignment,
        state: &mut SsbAreaLayout,
    ) {
        state.formals.close_word();
        let static_base = state.formals.byte.saturating_mul(8);
        self.fb_static_base = Some(static_base);
        if entry.ty == DataType::Bool {
            let (byte, bit) = state.statics.place_bool();
            self.fb_static_ranges.push(LocalRange {
                start: byte,
                end: byte,
                bit: Some(bit),
                name: name.to_owned(),
                ty: DataType::Bool,
                array: None,
            });
            return;
        }
        let start = state.statics.place(layout);
        self.fb_static_names.insert(start, name.to_owned());
        self.fb_static_ranges
            .push(LocalRange::of_entry(entry, name, start, layout.size));
        self.add_members(
            MemberSpace::Instance,
            entry,
            name,
            static_base / 8 + start,
            state.numbering,
        );
    }

    fn add_local_layout(
        &mut self,
        entry: &SsbEntry,
        name: &str,
        layout: SizeAlignment,
        state: &mut SsbAreaLayout,
    ) -> bool {
        if entry.ty == DataType::Bool {
            let (byte, bit) = state.locals.place_bool();
            self.local_ranges.push(LocalRange {
                start: byte,
                end: byte,
                bit: Some(bit),
                name: name.to_owned(),
                ty: DataType::Bool,
                array: None,
            });
            self.declarations.push(Declaration {
                name: name.to_owned(),
                section: Section::Temp,
                ty: entry.ty,
                shape: TypeShape::of_entry(entry),
            });
            return true;
        }
        let start = state.locals.place(layout);
        self.local_names.insert(start, name.to_owned());
        self.local_ranges
            .push(LocalRange::of_entry(entry, name, start, layout.size));
        self.add_members(MemberSpace::Local, entry, name, start, state.numbering);
        false
    }
}

impl LocalRange {
    fn of_entry(entry: &SsbEntry, name: &str, start: u16, size: u16) -> Self {
        LocalRange {
            start,
            end: start.saturating_add(size),
            bit: None,
            name: name.to_owned(),
            ty: entry.ty,
            array: array_shape(entry),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode;

    /// Bounds STEP 7 does not write: a record whose array runs backwards
    /// or passes an area's 64 KiB is unreadable, not laid out with
    /// wrapped arithmetic (`ARRAY [-32768..0] OF STRUCT` once panicked).
    #[test]
    fn impossible_arrays_make_the_record_unreadable() {
        // `10 04 01 lo hi`: ARRAY in VAR_TEMP, one dimension, then the
        // element; `11 04 01 05 04`: a STRUCT of one INT.
        for (bounds, readable) in [
            ("00 80 00 00", false),
            ("05 00 01 00", false),
            ("00 00 ff 7f", false),
            ("00 00 fe 7f", true),
            ("01 00 03 00", true),
        ] {
            let mut bytes = vec![0x01, 0x00, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x10, 0x04, 0x01];
            bytes.extend(
                bounds
                    .split(' ')
                    .map(|b| u8::from_str_radix(b, 16).unwrap()),
            );
            bytes.extend([0x11, 0x04, 0x01, 0x05, 0x04]);
            let interface = Interface::from_ssbpart(&bytes);
            assert_eq!(!interface.declarations().is_empty(), readable, "{bounds}");
        }
    }

    /// The same for arrays of two dimensions: their product is counted in
    /// full, not in 16 bits nor saturated, and checked against the area
    /// (audit 11-04, finding 1); BOOL rows start on a byte. A readable
    /// record lays out every element.
    #[test]
    fn a_product_of_dimensions_past_an_area_makes_the_record_unreadable() {
        const INT: &[u8] = &[0x05, 0x04];
        const BOOL: &[u8] = &[0x01, 0x04];
        const EMPTY_STRUCT: &[u8] = &[0x11, 0x04, 0x00];
        // (first, second dimension, element, elements laid out or None)
        type Row = ((i16, i16), (i16, i16), &'static [u8], Option<usize>);
        let rows: [Row; 8] = [
            ((0, 255), (0, 127), INT, None),
            ((0, 255), (0, 126), INT, Some(256 * 127)),
            ((-32768, 32767), (-32768, 32767), BOOL, None),
            ((-32768, 32767), (0, 6), BOOL, None),
            ((0, 32766), (0, 8), BOOL, Some(32767 * 9)),
            ((0, 32767), (0, 8), BOOL, None),
            ((0, 255), (0, 255), EMPTY_STRUCT, None),
            ((0, 254), (0, 255), EMPTY_STRUCT, Some(255 * 256)),
        ];
        for (first, second, element, laid_out) in rows {
            let mut list = vec![0x10, 0x04, 0x02];
            for (lower, upper) in [first, second] {
                list.extend(lower.to_le_bytes());
                list.extend(upper.to_le_bytes());
            }
            list.extend(element);
            let mut bytes = vec![0x01, 0x00, 0x00];
            bytes.extend(u16::try_from(list.len()).unwrap().to_le_bytes());
            bytes.extend([0x00, 0x00]);
            bytes.extend(list);
            let interface = Interface::from_ssbpart(&bytes);
            let elements = match interface.declarations().first() {
                Some(Declaration {
                    shape: Some(TypeShape::Array { bounds, .. }),
                    ..
                }) => element_count(bounds),
                _ => None,
            };
            assert_eq!(
                elements.map(|n| n as usize),
                laid_out,
                "{first:?} {second:?} {element:?}"
            );
        }
    }

    /// Oracle cat_minest: FB 1550 (two IN, one OUT, a STRUCT and an INT
    /// static), FB 1551 (`i_in`, `inner : FB 1550`, `s_b`) and FB 1552
    /// (`s_w`, `mid : FB 1551`, `s_c`). The body of `mid` counts four
    /// entries for its three declarations: the nested `inner` counts twice.
    #[test]
    fn a_nested_multi_instance_counts_twice_in_the_body_that_holds_it() {
        use DataType::{Bool, Int, PointerStruct, Struct};
        let rows: [(&str, &[DataType]); 3] = [
            (
                "01 00 00 0f 00 00 00 01 01 05 01 05 02 11 04 02 01 04 05 04 05 04",
                &[Bool, Int, Int, Struct, Int],
            ),
            (
                "01 00 00 19 00 00 00 05 04 15 0e 06 11 04 05 01 01 05 01 05 02 11 04 02
                01 04 05 04 05 04 01 04",
                &[Int, PointerStruct, Bool],
            ),
            (
                "01 00 00 23 00 00 00 05 04 15 0f 06 11 04 04 05 04 15 0e 06 11 04 05 01
                01 05 01 05 02 11 04 02 01 04 05 04 05 04 01 04 01 04",
                &[Int, PointerStruct, Bool],
            ),
        ];
        for (ssb, types) in rows {
            let bytes: Vec<u8> = ssb
                .split_whitespace()
                .map(|byte| u8::from_str_radix(byte, 16).unwrap())
                .collect();
            let interface = Interface::from_ssbpart(&bytes);
            let declared: Vec<_> = interface.declarations.iter().map(|d| d.ty).collect();
            assert_eq!(declared, types, "{ssb}");
        }
    }

    /// A STRUCT of 255 members and more counts them in a word after `ff`,
    /// as a DB record does; read as one byte, the members after the 255th
    /// became declarations of their own.
    #[test]
    fn a_struct_of_255_members_and_more_counts_them_in_a_word() {
        for count in [254u16, 255, 300] {
            let escaped = count >= 255;
            let list = 3 + usize::from(escaped) * 2 + usize::from(count) * 2;
            let [lo, hi] = u16::try_from(list).unwrap().to_le_bytes();
            let mut bytes = vec![0x01, 0x00, 0x00, lo, hi, 0x00, 0x00, 0x11, 0x04];
            match escaped {
                true => bytes.extend([0xff, count.to_le_bytes()[0], count.to_le_bytes()[1]]),
                false => bytes.push(u8::try_from(count).unwrap()),
            }
            bytes.extend([0x05, 0x04].repeat(usize::from(count)));
            let interface = Interface::from_ssbpart(&bytes);
            let [declaration] = interface.declarations() else {
                panic!("{count}: {:?}", interface.declarations().len());
            };
            let Some(TypeShape::Struct(members)) = &declaration.shape else {
                panic!("{count}: {:?}", declaration.shape);
            };
            assert_eq!(members.len(), usize::from(count));
        }
    }

    #[test]
    fn the_return_value_takes_a_slot_but_no_positional_number() {
        let interface = Interface::from_ssbpart(&[1, 0, 0, 8, 0, 0, 0, 5, 1, 5, 6, 5, 3, 5, 5, 5]);
        let names = interface
            .call_formals()
            .into_iter()
            .map(|formal| formal.name)
            .collect::<Vec<_>>();
        assert_eq!(names, ["IN0", "RET_VAL", "IO1"]);
        assert!(interface.var_sections().contains("TEMP2 : INT"));
    }

    #[test]
    fn a_string_carries_its_capacity_byte() {
        // `13 ss nn` (oracle run cat_call2: `STRING [254]` = `13 01 FE`): the
        // capacity is not a further entry, and the next temporary sits after
        // the two length bytes and the characters.
        let interface = Interface::from_ssbpart(&[
            1, 0, 0, 10, 0, 0, 0, // kind, number, list length, initial length
            0x13, 1, 0xfe, // IN0 STRING [254]
            5, 1, // IN1 INT
            0x13, 5, 10, // TEMP2 STRING [10]
            5, 5, // TEMP3 INT
        ]);
        let declarations = interface
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), d.ty))
            .collect::<Vec<_>>();
        assert_eq!(
            declarations,
            [
                ("IN0", DataType::String),
                ("IN1", DataType::Int),
                ("TEMP2", DataType::String),
                ("TEMP3", DataType::Int),
            ]
        );
        assert_eq!(interface.local_name(0), Some("TEMP2"));
        assert_eq!(interface.local_name(12), Some("TEMP3"));
    }

    #[test]
    fn positional_interface_maps_parameters_and_scalar_temporaries() {
        let interface =
            Interface::from_ssbpart(&[0x7f, 0, 0, 0, 0, 0, 0, 4, 1, 8, 3, 7, 5, 5, 5, 20]);
        let v = decode(
            &[0xfb, 0xc2, 0, 2, 0xfb, 0xc7, 0, 4, 0x7e, 0x66, 0, 0],
            &interface,
        );
        assert_eq!(v[0].operand_text().as_deref(), Some("#IN0"));
        assert_eq!(v[1].operand_text().as_deref(), Some("#IO1"));
        assert_eq!(v[2].operand_text().as_deref(), Some("LW 0"));
    }

    #[test]
    fn a_struct_and_its_members_take_numbers_before_the_next_formal() {
        // IN INT, IN_OUT STRUCT of three INTs, IN_OUT INT, as an upload of an
        // FC records them: the STRUCT is IO1, its members IO2..IO4 (an upload
        // prints `IO2 := ..`, and the next formal is numbered at +4).
        let interface = Interface::from_ssbpart(&[
            1, 0, 0, 13, 0, 0, 0, 5, 1, 0x11, 3, 3, 5, 3, 5, 3, 5, 3, 5, 3,
        ]);
        let names = interface
            .call_formals()
            .into_iter()
            .map(|formal| formal.name)
            .collect::<Vec<_>>();
        assert_eq!(names, ["IN0", "IO1", "IO5"]);
    }

    #[test]
    fn walks_nested_ssbpart_structs_and_arrays() {
        // Synthetic FB interface: one root STRUCT with an INT and an array.
        let mut iface = Interface::from_ssbpart(&[
            1, 0, 0, 14, 0, 0, 0, // kind, number, list length, initial length
            0x11, 4, 2, // root STRUCT, STAT, two children
            5, 4, // STAT1 INT
            0x10, 4, 1, 1, 0, 6, 0, 2, 4, // STAT2 ARRAY [1..6] OF BYTE
        ]);
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
        assert_eq!(
            iface.var_sections(),
            "VAR\n   STAT0 : STRUCT\n    STAT1 : INT;\n    STAT2 : ARRAY [1..6] OF BYTE;\n   END_STRUCT;\nEND_VAR"
        );

        let mut struct_formal =
            Interface::from_ssbpart(&[1, 0, 0, 9, 0, 0, 0, 0x11, 1, 2, 5, 1, 1, 1, 5, 2]);
        struct_formal.instance_access = Some(InstanceAccess::Ar2Relative);
        assert_eq!(
            struct_formal.var_sections(),
            "VAR_INPUT\n   IN0 : STRUCT\n    IN1 : INT;\n    IN2 : BOOL;\n   END_STRUCT;\nEND_VAR\nVAR_OUTPUT\n   OUT3 : INT;\nEND_VAR"
        );
        let decoded = decode(
            &[0xbe, 0x5a, 0x00, 0x00, 0xbe, 0x5e, 0x00, 0x20],
            &struct_formal,
        );
        // A word at the start of a STRUCT is its first member, not the
        // STRUCT (oracle cat_ptrloc3, FB 1223); an upload names it by its
        // number (`#IO2.IO6` for a STRUCT at IO1), the STRUCT's own being IN0.
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#IN0.IN1"));
        assert_eq!(decoded[1].operand_text().as_deref(), Some("#OUT3"));
    }

    #[test]
    fn decodes_boolean_struct_member_accesses_from_ssbpart_layout() {
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x11, 0x01, 0x02, 0x05, 0x01, 0x01, 0x01,
            0x01, 0x02,
        ]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[0x79, 0x58, 0x00, 0x10, 0x79, 0xda, 0x00, 0x20],
            &interface,
        );
        assert_eq!(decoded[0].mnemonic_text(), "A");
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#IN0.IN2"));
        assert_eq!(decoded[1].mnemonic_text(), "=");
        assert_eq!(decoded[1].operand_text().as_deref(), Some("#OUT3"));

        let mut packed =
            Interface::from_ssbpart(&[1, 0, 0, 9, 0, 0, 0, 17, 1, 2, 1, 1, 1, 1, 1, 2]);
        packed.instance_access = Some(InstanceAccess::Ar2Relative);
        let or = decode(
            &[0x79, 0x58, 0, 0, 0x79, 0x5a, 0, 1, 0x79, 0xda, 0, 0x10],
            &packed,
        );
        assert_eq!(or[0].mnemonic_text(), "A");
        assert_eq!(or[0].operand_text().as_deref(), Some("#IN0.IN1"));
        assert_eq!(or[1].mnemonic_text(), "O");
        assert_eq!(or[1].operand_text().as_deref(), Some("#IN0.IN2"));
        let xor = decode(&[0x79, 0x58, 0, 0, 0x79, 0x5c, 0, 1], &packed);
        assert_eq!(xor[1].mnemonic_text(), "X");
        assert_eq!(xor[1].operand_text().as_deref(), Some("#IN0.IN2"));
    }

    #[test]
    fn decodes_scl_boolean_static_accesses() {
        let mut interface = Interface::from_ssbpart(&[1, 0, 0, 6, 0, 0, 0, 1, 1, 1, 2, 1, 4, 0]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        assert_eq!(
            interface
                .member_at(MemberSpace::Instance, 4, 0, |member| member.ty
                    == DataType::Bool)
                .as_deref(),
            Some("STAT2")
        );
        let decoded = decode(&[0x79, 0xda, 0, 0x20], &interface);
        assert_eq!(decoded[0].mnemonic_text(), "=");
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#STAT2"));
        let output = decode(&[0x79, 0xda, 0, 0x10], &interface);
        assert_eq!(output[0].mnemonic_text(), "=");
        assert_eq!(output[0].operand_text().as_deref(), Some("#OUT1"));

        let mut static_struct =
            Interface::from_ssbpart(&[1, 0, 0, 9, 0, 0, 0, 1, 2, 0x11, 4, 2, 5, 4, 1, 4]);
        static_struct.instance_access = Some(InstanceAccess::Ar2Relative);
        let nested_bool = decode(&[0x79, 0x58, 0, 0x20], &static_struct);
        assert_eq!(nested_bool[0].mnemonic_text(), "A");
        assert_eq!(
            nested_bool[0].operand_text().as_deref(),
            Some("#STAT1.STAT3")
        );

        let mut static_bool_array =
            Interface::from_ssbpart(&[1, 0, 0, 11, 0, 0, 0, 1, 2, 0x10, 4, 1, 0, 0, 3, 0, 1, 4]);
        static_bool_array.instance_access = Some(InstanceAccess::Ar2Relative);
        let array_bool = decode(&[0x79, 0x58, 0, 0x12], &static_bool_array);
        assert_eq!(array_bool[0].mnemonic_text(), "A");
        assert_eq!(array_bool[0].operand_text().as_deref(), Some("#STAT1[2]"));

        let mut nested_bool_array = Interface::from_ssbpart(&[
            1, 0, 0, 14, 0, 0, 0, 1, 2, 0x11, 4, 1, 0x10, 4, 1, 0, 0, 3, 0, 1, 4,
        ]);
        nested_bool_array.instance_access = Some(InstanceAccess::Ar2Relative);
        let nested_array_element = decode(&[0x79, 0x58, 0, 0x12], &nested_bool_array);
        assert_eq!(nested_array_element[0].mnemonic_text(), "A");
        assert_eq!(
            nested_array_element[0].operand_text().as_deref(),
            Some("#STAT1.STAT2[2]")
        );
    }

    #[test]
    fn decodes_scl_inout_boolean_formal_offsets() {
        let mut interface = Interface::from_ssbpart(&[1, 0, 0, 4, 0, 0, 0, 1, 2, 1, 3, 0]);
        interface.instance_access = Some(InstanceAccess::Ar2Relative);
        let decoded = decode(
            &[0x79, 0x58, 0, 0x10, 0x79, 0xda, 0, 0, 0x79, 0xda, 0, 0x10],
            &interface,
        );
        assert_eq!(decoded[0].mnemonic_text(), "A");
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#IO1"));
        assert_eq!(decoded[1].mnemonic_text(), "=");
        assert_eq!(decoded[1].operand_text().as_deref(), Some("#OUT0"));
        assert_eq!(decoded[2].mnemonic_text(), "=");
        assert_eq!(decoded[2].operand_text().as_deref(), Some("#IO1"));
    }

    fn record(hex: &str) -> Interface {
        let bytes: Vec<u8> = hex
            .split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect();
        Interface::from_ssbpart(&bytes)
    }

    #[test]
    fn checked_ssbpart_names_every_multi_instance_block() {
        let empty = [1, 0, 0, 0, 0, 0, 0];
        let interface = Interface::try_from_ssbpart(&empty).expect("empty interface");
        assert!(interface.instance_blocks().is_empty());
        assert!(Interface::try_from_ssbpart(&[1, 0, 0, 5, 0, 0, 0, 5]).is_none());
        assert!(
            Interface::from_ssbpart(&[1, 0, 0, 5, 0, 0, 0, 5])
                .declarations()
                .is_empty()
        );

        let ssb = "01 00 00 1c 00 00 00 05 01 05 02 15 15 07 11 04 04 05 01 05 02 15 12 07
            11 04 04 05 01 05 01 05 02 05 04 00";
        let bytes: Vec<u8> = ssb
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        let interface = Interface::try_from_ssbpart(&bytes).expect("nested instances");
        assert_eq!(
            interface.instance_blocks(),
            [
                InstanceBlock {
                    kind: BlockKind::Fb,
                    number: 1813
                },
                InstanceBlock {
                    kind: BlockKind::Fb,
                    number: 1810
                },
            ]
        );
    }

    #[test]
    fn a_multi_instance_carries_its_members_nested_instances_and_values() {
        let fb = |number| InstanceBlock {
            kind: BlockKind::Fb,
            number,
        };
        let int = |section| EmbeddedEntry {
            section,
            shape: Some(TypeShape::Scalar(DataType::Int)),
        };
        let (input, output, stat) = (Section::In, Section::Out, Section::Stat);
        // lift18 FB 1792: `u1 : FB 1790` embeds IN a, OUT q, VAR st.
        let interface =
            record("01 00 00 10 00 00 00 05 01 05 02 15 fe 06 11 04 03 05 01 05 02 05 04 00");
        let multi = interface.multi_instance_of(2).expect("u1");
        assert_eq!(multi.block, fb(1790));
        assert_eq!(multi.members, [int(input), int(output), int(stat)]);
        assert!(multi.nested.is_empty() && multi.initial_values.is_empty());

        // lift19h FB 1818: `w : FB 1812` whose `cnt : INT := 5` is marked
        // `05 0c`; its value `05 00` is the record's only one.
        let ssb = "01 00 00 18 00 02 00 08 01 07 01 08 02 07 02 15 14 07 11 04 05 08 01 07
            01 08 02 07 02 05 0c 05 00 00";
        let interface = record(ssb);
        let multi = interface.multi_instance_of(4).expect("w");
        assert_eq!(multi.block, fb(1812));
        assert_eq!(
            multi.initial_values,
            BTreeMap::from([(4, InitialValue::Scalar(Datum::Int(5)))])
        );
        assert_eq!(interface.initial_values().map(BTreeMap::len), Some(0));
        // A record that says it holds a third byte of values.
        let interface = record(&ssb.replacen("00 02 00", "00 03 00", 1));
        assert!(interface.initial_values().is_none());

        // lift19h FB 1819: `n1 : FB 1813` embeds IN p, OUT res and `w1 : FB
        // 1810`, which counts twice in `11 04 04`.
        let interface = record(
            "01 00 00 1c 00 00 00 05 01 05 02 15 15 07 11 04 04 05 01 05 02 15 12 07
            11 04 04 05 01 05 01 05 02 05 04 00",
        );
        let multi = interface.multi_instance_of(2).expect("n1");
        assert_eq!(multi.block, fb(1813));
        let w1 = EmbeddedEntry {
            section: stat,
            shape: None,
        };
        assert_eq!(multi.members, [int(input), int(output), w1]);
        let nested = &multi.nested[&2];
        assert_eq!(nested.block, fb(1810));
        assert_eq!(
            nested.members,
            [int(input), int(input), int(output), int(stat)]
        );
    }
}
