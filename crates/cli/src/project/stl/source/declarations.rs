//! The declaration checks of an STL source.

use super::*;

/// An OB's VAR_TEMP has to be exactly the layout its record holds,
/// including the first 20 bytes of the start information. The source is
/// written from the record's declarations (never from the start-info
/// annotation), then laid out the way the STL compiler does and compared.
pub(super) fn check_ob_declarations(
    interface: &Interface,
    lines: &[String],
    udts: &BTreeMap<u16, String>,
) -> Result<(), String> {
    if interface
        .declarations()
        .iter()
        .any(|declaration| declaration.section != Section::Temp)
    {
        return Err("the OB record declares variables outside VAR_TEMP".into());
    }
    let slots = interface
        .locals()
        .ok_or_else(|| "the OB record's VAR_TEMP layout did not decode".to_owned())?;
    if slots.is_empty() {
        return Err("the OB record's VAR_TEMP declaration layout is empty".into());
    }
    let covered = slots
        .iter()
        .map(|slot| {
            if slot.bit.is_some() {
                u32::from(slot.byte) + 1
            } else {
                u32::from(slot.end)
            }
        })
        .max()
        .unwrap_or(0);
    if covered < 20 {
        return Err(format!(
            "the OB record's VAR_TEMP declaration layout covers {covered} bytes, fewer than the 20 bytes of start information"
        ));
    }
    let start = lines
        .iter()
        .position(|line| line.trim().eq_ignore_ascii_case("VAR_TEMP"))
        .ok_or_else(|| "the OB source has no VAR_TEMP section".to_owned())?;
    let end = lines[start + 1..]
        .iter()
        .position(|line| line.trim().eq_ignore_ascii_case("END_VAR"))
        .ok_or_else(|| "the OB source's VAR_TEMP section is not closed".to_owned())?
        + start
        + 1;
    let mut text = String::from("STRUCT\n");
    for line in &lines[start + 1..end] {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("END_STRUCT\n");
    let parsed = parse_declarations_text(&text)
        .map_err(|error| format!("the OB VAR_TEMP declarations do not lay out: {error}"))?;
    if !parsed.errors.is_empty() {
        return Err(format!(
            "the OB VAR_TEMP declarations do not lay out: {}",
            parsed.errors.join("; ")
        ));
    }
    if let Some(why) = incomparable_tree(&parsed.roots) {
        return Err(format!(
            "the written VAR_TEMP declarations cannot be compared with the OB record: {why}"
        ));
    }
    let fields = layout_text(&text, udts)
        .map_err(|error| format!("the OB VAR_TEMP declarations do not lay out: {error}"))?;
    let declarations = interface.declarations();
    let matches = fields.len() == slots.len()
        && fields.len() == declarations.len()
        && fields
            .iter()
            .zip(&slots)
            .zip(declarations)
            .all(|((field, slot), declaration)| {
                let size = match slot.bit {
                    Some(_) => 0,
                    None => usize::from(slot.end.saturating_sub(slot.byte)),
                };
                let Some(record) = &declaration.shape else {
                    return false;
                };
                field.name == slot.name
                    && field.byte == usize::from(slot.byte)
                    && field.bit == slot.bit.unwrap_or(0)
                    && field.ty == slot.ty
                    && field.size == size
                    && field_shape(field) == record_shape(record)
            });
    if !matches {
        return Err(
            "the written VAR_TEMP declarations do not have the layout the OB record holds".into(),
        );
    }
    Ok(())
}

/// A type shape for comparing a written declaration tree with the record: members, array
/// bounds, element types and scalar types, recursively.
#[derive(Debug, PartialEq, Eq)]
enum ObShape {
    Scalar(DataType),
    String(u8),
    Struct(Vec<ObShape>),
    Array {
        bounds: Vec<(i32, i32)>,
        element: Box<ObShape>,
    },
}

fn field_shape(field: &Field) -> ObShape {
    shape_from_field(&field.shape, &field.children)
}

fn shape_from_field(shape: &Shape, children: &[Field]) -> ObShape {
    match shape {
        Shape::Scalar(ty) => ObShape::Scalar(*ty),
        Shape::String(capacity) => ObShape::String(*capacity),
        Shape::Struct => ObShape::Struct(children.iter().map(field_shape).collect()),
        Shape::Array { bounds, element } => ObShape::Array {
            bounds: bounds.clone(),
            element: Box::new(shape_from_field(element, children)),
        },
    }
}

fn record_shape(shape: &TypeShape) -> ObShape {
    match shape {
        TypeShape::Scalar(ty) => ObShape::Scalar(*ty),
        TypeShape::String { capacity } => ObShape::String(*capacity),
        TypeShape::Struct(members) => ObShape::Struct(members.iter().map(record_shape).collect()),
        TypeShape::Array { bounds, element } => ObShape::Array {
            bounds: bounds
                .iter()
                .map(|bound| (i32::from(bound.lower), i32::from(bound.upper)))
                .collect(),
            element: Box::new(record_shape(element)),
        },
    }
}

/// A UDT or FB number a written type names, or a quoted symbol, is not in the OB's record
/// (it holds the expanded type only); such a text cannot be compared and stays a copy.
fn incomparable_type(ty: &DeclaredType) -> Option<String> {
    match ty {
        DeclaredType::Udt(number) => Some(format!(
            "the text names UDT {number}, which the record does not hold (it expands the UDT)"
        )),
        DeclaredType::Fb(number) => Some(format!(
            "the text names FB {number}, which the record does not hold as a type"
        )),
        DeclaredType::Sfb(number) => Some(format!(
            "the text names SFB {number}, which the record does not hold as a type"
        )),
        DeclaredType::Symbol(symbol) => Some(format!(
            "the text names the quoted type \"{symbol}\", which the record does not name"
        )),
        DeclaredType::Array { element, .. } => element.as_deref().and_then(incomparable_type),
        _ => None,
    }
}

fn incomparable_tree(nodes: &[Node]) -> Option<String> {
    for node in nodes {
        if let Some(why) = incomparable_type(&node.ty) {
            return Some(format!("{}: {why}", node.path));
        }
        if let Some(why) = incomparable_tree(&node.children) {
            return Some(why);
        }
    }
    None
}

/// Check that the stored declaration text has every declaration of the
/// interface record: source with declarations missing would compile to a
/// different block.
pub(super) fn check_declarations(interface: &Interface, raw: &str) -> Result<(), String> {
    let declarations = interface.declarations();
    if let Some(other) = declarations.iter().find(|d| {
        !matches!(
            d.section,
            Section::In
                | Section::Out
                | Section::InOut
                | Section::Stat
                | Section::Temp
                | Section::Return
        )
    }) {
        return Err(format!(
            "unsupported declaration section code {}",
            other.section.code()
        ));
    }
    let expected = declarations
        .iter()
        .filter(|declaration| declaration.section != Section::Return)
        .count();
    let rows = declaration_rows(raw);
    let mut raw_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut raw_total = 0usize;
    for row in &rows {
        if row.depth == 0 && row.kind == RowKind::Section {
            current = Some(row.name.clone());
        } else if row.depth == 1 {
            raw_total += 1;
            if let Some(section) = &current {
                *raw_counts.entry(section.clone()).or_default() += 1;
            }
        }
    }
    if raw_total < expected {
        return Err(format!(
            "the declaration text is missing {} declaration(s) of the interface record",
            expected - raw_total
        ));
    }
    if raw_total > expected {
        return Err(format!(
            "the declaration text has {} declaration(s) not in the interface record",
            raw_total - expected
        ));
    }
    let expected_in = declarations
        .iter()
        .filter(|d| d.section == Section::In)
        .count();
    let expected_out = declarations
        .iter()
        .filter(|d| d.section == Section::Out)
        .count();
    let expected_in_out = declarations
        .iter()
        .filter(|d| d.section == Section::InOut)
        .count();
    let expected_stat = declarations
        .iter()
        .filter(|d| d.section == Section::Stat)
        .count();
    let expected_temp = declarations
        .iter()
        .filter(|d| d.section == Section::Temp)
        .count();
    let count = |name: &str| raw_counts.get(name).copied().unwrap_or(0);
    let checks = [
        ("VAR_INPUT", expected_in, count("VAR_INPUT")),
        ("VAR_OUTPUT", expected_out, count("VAR_OUTPUT")),
        ("VAR_IN_OUT", expected_in_out, count("VAR_IN_OUT")),
        ("VAR", expected_stat, count("VAR") + count("VAR CONSTANT")),
        ("VAR_TEMP", expected_temp, count("VAR_TEMP")),
    ];
    for (name, expected, raw) in checks {
        if raw < expected {
            return Err(format!(
                "the declaration text is missing {} declaration(s) of {name}",
                expected - raw
            ));
        }
        if raw > expected {
            return Err(format!(
                "the declaration text has {} declaration(s) not in {name}",
                raw - expected
            ));
        }
    }
    Ok(())
}
