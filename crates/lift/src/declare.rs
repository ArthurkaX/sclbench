//! The lifted block's interface as SCL declarations.

use crate::{
    ast::{Block, DeclType, Expr, Head, Init, Options, Repeat, Stmt, VarDecl},
    date_time::DateAndTime,
    error::{Reason, Unsupported},
    frame::{BlockType, Frame, MemberView, StructView, ViewLayout, ViewShape},
    machine::{Bits, Kind},
    shape::{array_of, datetime_array, string_array, struct_fields},
};
use sclbench_mc7::{
    Bounds, DataType, Datum, Declaration, InitialValue, InstanceBlock, Section, StructMember,
    TypeShape,
};
use std::collections::{BTreeMap, BTreeSet};

impl Frame<'_> {
    /// The block with its interface in declaration order: a function's
    /// result, an FB's statics.
    pub(crate) fn block(
        &self,
        name: String,
        body: Vec<Stmt>,
        struct_views: &[StructView],
    ) -> Result<Block, Unsupported> {
        let mut block = Block {
            name,
            head: match self.block {
                BlockType::Fc => Head::Function { result: None },
                BlockType::Fb => Head::FunctionBlock,
            },
            inputs: Vec::new(),
            outputs: Vec::new(),
            in_outs: Vec::new(),
            statics: Vec::new(),
            temps: Vec::new(),
            labels: Vec::new(),
            body,
            options: Options::default(),
            debug_signs: Vec::new(),
        };
        let mut named = BTreeSet::new();
        crate::ast::named_vars(&block.body, &mut named);
        for (var, declaration) in self.declarations.iter().enumerate() {
            let initial = self.initial(var);
            if initial.is_some()
                && !matches!(
                    declaration.section,
                    Section::In | Section::Out | Section::Stat
                )
            {
                return Err(Unsupported::block(Reason::InitialValues));
            }
            let decl = declare(
                declaration,
                self.instance_block(var),
                self.block,
                &self.members,
                initial,
            )?;
            match (declaration.section, &mut block.head, decl) {
                (Section::In, _, decl) => block.inputs.push(decl),
                (Section::Out, _, decl) => block.outputs.push(decl),
                (Section::InOut, _, decl) => block.in_outs.push(decl),
                (Section::Temp, _, decl) => block.temps.push(decl),
                (Section::Stat, Head::FunctionBlock, decl) => block.statics.push(decl),
                (
                    Section::Return,
                    Head::Function { result },
                    VarDecl {
                        ty: DeclType::Named(ty),
                        ..
                    },
                ) => *result = Some(ty),
                _ => {
                    return Err(Unsupported::block(Reason::DeclarationType {
                        name: declaration.name.clone(),
                    }));
                }
            }
            // An overlay the lowering made for a double word a whole copy
            // then moved is not named in the body (oracle lift404 FB9983).
            let views = self
                .views_of(var)
                .filter(|&view| {
                    (self.overlay_shape(view).is_none() && self.text_view_type(view).is_none())
                        || named
                            .iter()
                            .any(|name| name.eq_ignore_ascii_case(self.name(view)))
                })
                .map(|view| Ok(self.view_decl(view, var)))
                .chain(
                    struct_views
                        .iter()
                        .filter(|view| view.base == var)
                        .map(|view| self.struct_view_decl(view)),
                )
                .collect::<Result<Vec<_>, Unsupported>>()?;
            match declaration.section {
                Section::In => block.inputs.extend(views),
                Section::Out => block.outputs.extend(views),
                // Only an FC declares one there, reached through the
                // formal's pointer (oracle lift419 FC9990).
                Section::InOut => block.in_outs.extend(views),
                Section::Stat => block.statics.extend(views),
                Section::Temp => block.temps.extend(views),
                _ => {}
            }
        }
        Ok(block)
    }

    /// `vw AT t : ARRAY[0..1] OF STRUCT .. END_STRUCT`, or
    /// `vw AT t : STRUCT padding : ARRAY[0..5] OF BYTE; value : .. END_STRUCT`.
    fn struct_view_decl(&self, view: &StructView) -> Result<VarDecl, Unsupported> {
        let refused = || {
            Unsupported::block(Reason::DeclarationType {
                name: view.name.clone(),
            })
        };
        let ty = match view.layout {
            ViewLayout::Elements { count, .. } => {
                let upper = i16::try_from(count).unwrap_or(i16::MAX) - 1;
                // A view of one element is a STRUCT: as ARRAY[0..0] the
                // compiler's scratch cell of a copy from a variable subscript
                // moves 4 bytes up, as a STRUCT it stays where a copy into the
                // variable itself puts it (oracle stv1 FC952-FC954; mega
                // upload FC150, FB306)
                DeclType::Struct {
                    array: (count > 1).then(|| array_head(&[Bounds { lower: 0, upper }])),
                    members: match &view.shape {
                        ViewShape::Whole(shape) => shape.members(),
                        ViewShape::Declared(_) => None,
                    }
                    .ok_or_else(refused)?,
                }
            }
            ViewLayout::Padded { padding } => {
                let value = match &view.shape {
                    ViewShape::Whole(shape) => shape.decl_type().ok_or_else(refused)?,
                    ViewShape::Declared(ty) => ty.clone(),
                };
                padded(padding, value)
            }
            ViewLayout::Indexed {
                padding,
                lower,
                count,
            } => {
                let upper = i16::try_from(count)
                    .ok()
                    .and_then(|count| lower.checked_add(count - 1))
                    .ok_or_else(refused)?;
                let elements = DeclType::Struct {
                    array: Some(array_head(&[Bounds { lower, upper }])),
                    members: match &view.shape {
                        ViewShape::Whole(shape) => shape.members(),
                        ViewShape::Declared(_) => None,
                    }
                    .ok_or_else(refused)?,
                };
                match padding {
                    0 => elements,
                    padding => padded(padding, elements),
                }
            }
        };
        Ok(VarDecl {
            name: view.name.clone(),
            ty,
            init: None,
            at: Some(self.name(view.base).to_owned()),
            comment: None,
        })
    }

    /// `tb AT t : ARRAY[0..15] OF BOOL`.
    fn view_decl(&self, view: usize, base: usize) -> VarDecl {
        if let Some(ty) = self.text_view_type(view) {
            return VarDecl {
                name: self.name(view).to_owned(),
                ty: DeclType::Named(ty),
                init: None,
                at: Some(self.name(base).to_owned()),
                comment: None,
            };
        }
        if let Some((offset, value)) = self.overlay_shape(view) {
            let mut members = Vec::new();
            if offset > 0 {
                members.push(VarDecl {
                    name: "padding".to_owned(),
                    ty: DeclType::Named(format!("ARRAY[0..{}] OF BYTE", offset - 1)),
                    init: None,
                    at: None,
                    comment: None,
                });
            }
            let ty = match value {
                DataType::Bool => "BOOL",
                DataType::Byte => "BYTE",
                DataType::Word => "WORD",
                DataType::Int => "INT",
                DataType::DInt => "DINT",
                _ => "DWORD",
            };
            members.push(VarDecl {
                name: "value".to_owned(),
                ty: DeclType::Named(ty.to_owned()),
                init: None,
                at: None,
                comment: None,
            });
            return VarDecl {
                name: self.name(view).to_owned(),
                ty: DeclType::Struct {
                    array: None,
                    members,
                },
                init: None,
                at: Some(self.name(base).to_owned()),
                comment: None,
            };
        }
        if let Some(MemberView { dims, members }) = self.view_members(view) {
            return VarDecl {
                name: self.name(view).to_owned(),
                ty: DeclType::Struct {
                    array: Some(array_head(dims)),
                    members: members
                        .into_iter()
                        .map(|(name, kind)| VarDecl {
                            name: name.to_owned(),
                            ty: DeclType::Named(kind.to_owned()),
                            init: None,
                            at: None,
                            comment: None,
                        })
                        .collect(),
                },
                init: None,
                at: Some(self.name(base).to_owned()),
                comment: None,
            };
        }
        let ty = self.array(view).map_or_else(String::new, |layout| {
            format!("{} OF {}", array_head(&layout.dims), layout.element.name())
        });
        VarDecl {
            name: self.name(view).to_owned(),
            ty: DeclType::Named(ty),
            init: None,
            at: Some(self.name(base).to_owned()),
            comment: None,
        }
    }
}

/// The declaration of a variable of a block of type `block`, with its
/// initial value: `instance` is the FB a multi-instance static instantiates,
/// `members` the STRUCT members the interface names.
pub(crate) fn declare(
    declaration: &Declaration,
    instance: Option<InstanceBlock>,
    block: BlockType,
    members: &[StructMember],
    initial: Option<&InitialValue>,
) -> Result<VarDecl, Unsupported> {
    let refused = || {
        Unsupported::block(Reason::DeclarationType {
            name: declaration.name.clone(),
        })
    };
    let Some((array, fields)) = declaration.shape.as_ref().and_then(struct_fields) else {
        return Ok(VarDecl {
            name: declaration.name.clone(),
            ty: DeclType::Named(type_name(declaration, instance, block)?),
            init: initial.map(init).transpose()?,
            at: None,
            comment: None,
        });
    };
    // An FB holds its IN and OUT in the instance (oracle lift33 FB 2264,
    // 2265); an FC's STRUCT formal is passed by a pointer to its actual
    // (lift39 FC 2380, 2381, 2387), an FB's IN_OUT too (lift128 FB 3433),
    // and so is an ARRAY OF STRUCT (lift152 FC 3606, 3607, FB 3608).
    if declaration.section == Section::Return || instance.is_some() {
        return Err(refused());
    }
    let tree = Tree {
        root: &declaration.name,
        members,
    };
    let members = tree.fields(
        fields,
        &mut Vec::new(),
        member_values(initial, array.is_some())?,
    )?;
    Ok(VarDecl {
        name: declaration.name.clone(),
        ty: DeclType::Struct {
            array: array.as_deref().map(array_head),
            members,
        },
        init: None,
        at: None,
        comment: None,
    })
}

/// The values of a STRUCT's members by index: an ARRAY OF STRUCT holds the
/// element type's once (lift33 FB 2270).
fn member_values(
    value: Option<&InitialValue>,
    array: bool,
) -> Result<Option<&BTreeMap<usize, InitialValue>>, Unsupported> {
    match (value, array) {
        (None, _) => Ok(None),
        (Some(InitialValue::Struct(values)), false) => Ok(Some(values)),
        (Some(InitialValue::Element(element)), true) => member_values(Some(element), false),
        _ => Err(Unsupported::block(Reason::InitialValues)),
    }
}

/// The members of one STRUCT declaration as the interface names them.
struct Tree<'m> {
    root: &'m str,
    members: &'m [StructMember],
}

impl Tree<'_> {
    /// A member without a name or of a type not lifted.
    fn refused(&self) -> Unsupported {
        Unsupported::block(Reason::DeclarationType {
            name: self.root.to_owned(),
        })
    }

    /// The declarations of the members under `position`.
    fn fields(
        &self,
        fields: &[TypeShape],
        position: &mut Vec<usize>,
        values: Option<&BTreeMap<usize, InitialValue>>,
    ) -> Result<Vec<VarDecl>, Unsupported> {
        fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                position.push(index);
                let decl = self.field(
                    field,
                    position,
                    values.and_then(|values| values.get(&index)),
                );
                position.pop();
                decl
            })
            .collect()
    }

    fn field(
        &self,
        field: &TypeShape,
        position: &mut Vec<usize>,
        value: Option<&InitialValue>,
    ) -> Result<VarDecl, Unsupported> {
        let name = self
            .members
            .iter()
            .find(|member| member.root == self.root && member.named && member.position == *position)
            .and_then(|member| member.path.rsplit('.').next())
            .ok_or_else(|| self.refused())?
            .to_owned();
        let ty = match (field, struct_fields(field)) {
            (_, Some((array, fields))) => {
                let values = member_values(value, array.is_some())?;
                return Ok(VarDecl {
                    name,
                    ty: DeclType::Struct {
                        array: array.as_deref().map(array_head),
                        members: self.fields(fields, position, values)?,
                    },
                    init: None,
                    at: None,
                    comment: None,
                });
            }
            // A member DATE_AND_TIME (oracle lift159 FB 3642).
            (TypeShape::Scalar(DataType::DateAndTime), None) => Some(DATE_AND_TIME.to_owned()),
            // STRING is a leaf in the MC7 STRUCT shape, even though it has
            // a capacity rather than a scalar DataType (oracle lift362 FC8402).
            (TypeShape::String { capacity }, None) => Some(format!("STRING[{capacity}]")),
            (TypeShape::Scalar(ty), None) => Kind::of(*ty).map(|kind| kind.name().to_owned()),
            (array, None) => array_type(array),
        };
        Ok(VarDecl {
            name,
            ty: DeclType::Named(ty.ok_or_else(|| self.refused())?),
            init: value.map(init).transpose()?,
            at: None,
            comment: None,
        })
    }
}

/// The declared type as SCL in a block of type `block`: a scalar the
/// lifter lifts, an ARRAY of one held in L or the instance, or a static
/// instance of FB `instance` (`u1 : FB 1790;`, oracle lift18).
fn type_name(
    declaration: &Declaration,
    instance: Option<InstanceBlock>,
    block: BlockType,
) -> Result<String, Unsupported> {
    let refused = || {
        Unsupported::block(Reason::DeclarationType {
            name: declaration.name.clone(),
        })
    };
    if let Some(InstanceBlock { kind, number }) = instance {
        return match declaration.section {
            Section::Stat => Ok(format!("{kind}{number}")),
            _ => Err(refused()),
        };
    }
    // An ANY is an FC's or FB's formal (lift131 FC 3461, FB 3466) or a
    // temporary (lift133 FC 3477).
    if declaration.ty == DataType::Any {
        return match declaration.section {
            Section::In | Section::InOut | Section::Temp => Ok("ANY".to_owned()),
            _ => Err(refused()),
        };
    }
    // The parameter types that name an object, not a value: a TIMER, a
    // COUNTER or a block as a formal only. The upload names each by its
    // type code (mega upload FC217 `IN2 : TIMER`, FC279 `IN0 : BLOCK_FC`);
    // what the body does with the formal is the lowering's to refuse.
    if let Some(name) = parameter_object(declaration.ty) {
        return match declaration.section {
            Section::In => Ok(name.to_owned()),
            _ => Err(refused()),
        };
    }
    // POINTER formals keep the compiler's six-byte address representation
    // (oracle lift329 FC5901, lift330 FC5907 and FC5911).
    if declaration.ty == DataType::Pointer {
        return match declaration.section {
            Section::In | Section::InOut => Ok("POINTER".to_owned()),
            _ => Err(refused()),
        };
    }
    // A DATE_AND_TIME result too, written through its pointer like an
    // output (oracle lift808 FC25223, two constants by IF).
    // A DATE_AND_TIME lies where a STRUCT does: by value in L or the
    // instance, by a pointer as an FC's formal or an FB's IN_OUT (oracle
    // lift157 FC 3628, FB 3630, FC 3631; lift159 FB 3637).
    if declaration.ty == DataType::DateAndTime {
        return Ok(DATE_AND_TIME.to_owned());
    }
    // A STRING lies where a STRUCT does, its capacity in the declaration
    // (oracle lift189 FB 3750, FC 3751; `STRING` alone is `STRING[254]`,
    // lift191 FC 3756).
    // A STRING result too, written through its pointer like an output
    // (oracle lift207 FC 3811, FC 3816).
    if let Some(TypeShape::String { capacity }) = declaration.shape {
        return Ok(format!("STRING[{capacity}]"));
    }
    if declaration.ty != DataType::Array {
        return Kind::of(declaration.ty)
            .map(|kind| kind.name().to_owned())
            .ok_or_else(refused);
    }
    // An FB's static ARRAY lies in the instance (lift14 FB 1710, 1711),
    // and so do its IN and OUT (lift51c FB 2521); an FC's ARRAY formal is
    // passed by a pointer to its DB and address (lift12 FC 1983, 1984,
    // lift128 FC 3430), an FB's IN_OUT too (FB 3433).
    let held = matches!(
        (declaration.section, block),
        (Section::Temp | Section::Stat, _)
            | (Section::In | Section::Out, BlockType::Fb)
            | (Section::In | Section::Out | Section::InOut, BlockType::Fc)
            | (Section::InOut, BlockType::Fb)
    );
    if !held {
        return Err(refused());
    }
    declaration
        .shape
        .as_ref()
        .and_then(array_type)
        .ok_or_else(refused)
}

/// An ARRAY of a lifted scalar, of STRINGs or of DATE_AND_TIMEs as SCL
/// writes its type, wherever it is declared (oracle lift378 FC9324,
/// lift389 FC9834).
fn array_type(shape: &TypeShape) -> Option<String> {
    if let Some((dims, capacity)) = string_array(shape) {
        return Some(format!("{} OF STRING[{capacity}]", array_head(&dims)));
    }
    if let Some(dims) = datetime_array(shape) {
        return Some(format!("{} OF {DATE_AND_TIME}", array_head(&dims)));
    }
    let (element, dims) = array_of(shape)?;
    Some(format!("{} OF {}", array_head(dims), element.name()))
}

const DATE_AND_TIME: &str = "DATE_AND_TIME";

/// `ARRAY[1..2, 0..3]`.
pub(crate) fn array_head(dims: &[Bounds]) -> String {
    let dims = dims
        .iter()
        .map(|dim| format!("{}..{}", dim.lower, dim.upper))
        .collect::<Vec<_>>()
        .join(", ");
    format!("ARRAY[{dims}]")
}

/// An initial value as SCL. A REAL's text is the shortest that reads back
/// as the same single; one that is not a number has no SCL literal.
fn init(value: &InitialValue) -> Result<Init, Unsupported> {
    Ok(match value {
        InitialValue::Scalar(datum) => Init::Value(literal(*datum)?),
        InitialValue::Text(bytes) => Init::Value(Expr::Text(bytes.clone())),
        InitialValue::Struct(_) | InitialValue::Element(_) => {
            return Err(Unsupported::block(Reason::InitialValues));
        }
        InitialValue::Array(runs) => Init::Runs(
            runs.iter()
                .map(|run| {
                    Ok(Repeat {
                        count: run.repeat,
                        value: literal(run.value)?,
                    })
                })
                .collect::<Result<_, Unsupported>>()?,
        ),
    })
}

fn literal(datum: Datum) -> Result<Expr, Unsupported> {
    Ok(match datum {
        Datum::Bool(value) => Expr::Bool(value),
        Datum::Int(value) => Expr::Int(i32::from(value)),
        Datum::DInt(value) => Expr::Int(value),
        Datum::Real(value) if value.is_finite() => Expr::Real(value.to_bits()),
        Datum::Real(_) => return Err(Unsupported::block(Reason::InitialValues)),
        Datum::Byte(value) => Expr::BitString {
            bits: Bits::Byte,
            value: value.into(),
        },
        Datum::Word(value) => Expr::BitString {
            bits: Bits::Word,
            value: value.into(),
        },
        Datum::DWord(value) => Expr::BitString {
            bits: Bits::DWord,
            value,
        },
        Datum::Time(millis) => Expr::Time(millis),
        Datum::TimeOfDay(millis) => Expr::TimeOfDay(millis),
        Datum::Date(days) => Expr::Date(days),
        Datum::Char(byte) => Expr::Char(byte),
        Datum::S5Time(word) => Expr::Time(canonical_s5time_millis(word)?),
        Datum::DateAndTime(raw) => Expr::DateAndTime(
            DateAndTime::of(raw).ok_or(Unsupported::block(Reason::InitialValues))?,
        ),
    })
}

/// The milliseconds an S5TIME initial value was written as (`T#2S` for an
/// S5TIME declaration; mega upload FB200: `00 02` is 2 s, `00 19` is 90 s).
/// The compiler stores the smallest time base whose three digits hold the
/// value (2 s as 200 x 10 ms, 90 s as 900 x 100 ms), so a word that is
/// not that encoding of its own time was written by something else and is
/// refused.
fn canonical_s5time_millis(word: u16) -> Result<i32, Unsupported> {
    let millis = crate::machine::s5time_millis(word);
    let canonical = (0u16..4).find_map(|base| {
        let unit = 10 * 10i32.pow(u32::from(base));
        let digits = millis / unit;
        (millis % unit == 0 && digits <= 999).then(|| {
            let bcd = (digits / 100) << 8 | ((digits / 10) % 10) << 4 | (digits % 10);
            base << 12 | bcd as u16
        })
    });
    if canonical == Some(word) {
        Ok(millis)
    } else {
        Err(Unsupported::block(Reason::InitialValues))
    }
}

fn member(name: &str, ty: DeclType) -> VarDecl {
    VarDecl {
        name: name.to_owned(),
        ty,
        init: None,
        at: None,
        comment: None,
    }
}

/// `STRUCT padding : ARRAY[0..padding - 1] OF BYTE; value : .. END_STRUCT`,
/// without the padding at 0.
fn padded(padding: u16, value: DeclType) -> DeclType {
    let mut members = Vec::new();
    if padding > 0 {
        members.push(member("padding", DeclType::Named(padding_type(padding))));
    }
    members.push(member("value", value));
    DeclType::Struct {
        array: None,
        members,
    }
}

fn padding_type(bytes: u16) -> String {
    format!("ARRAY[0..{}] OF BYTE", bytes - 1)
}

/// What a padded view declares: the variable it overlays (`AT`) and the
/// byte of it where the view's `value` starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaddedView<'a> {
    pub base: &'a str,
    pub offset: u16,
}

impl VarDecl {
    /// The view [`padded`] declares, read back: for the tools that name
    /// what a lifted actual such as `s_overlay.value` is in `s`.
    pub fn padded_view(&self) -> Option<PaddedView<'_>> {
        let base = self.at.as_deref()?;
        let DeclType::Struct {
            array: None,
            members,
        } = &self.ty
        else {
            return None;
        };
        let offset = match members.as_slice() {
            [value] if value.name == "value" => 0,
            [padding, value] if padding.name == "padding" && value.name == "value" => {
                let DeclType::Named(ty) = &padding.ty else {
                    return None;
                };
                let last = ty.strip_prefix("ARRAY[0..")?.strip_suffix("] OF BYTE")?;
                last.parse::<u16>().ok()?.checked_add(1)?
            }
            _ => return None,
        };
        Some(PaddedView { base, offset })
    }
}

/// The SCL name of a parameter type that stands for a timer, a counter or a
/// block.
fn parameter_object(ty: DataType) -> Option<&'static str> {
    match ty {
        DataType::Timer => Some("TIMER"),
        DataType::Counter => Some("COUNTER"),
        DataType::BlockFc => Some("BLOCK_FC"),
        DataType::BlockFb => Some("BLOCK_FB"),
        DataType::BlockSdb => Some("BLOCK_SDB"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DeclType, PaddedView, VarDecl, canonical_s5time_millis, member, padded};

    #[test]
    fn a_padded_view_reads_back_its_base_and_offset() {
        // (padding, offset read back)
        for (padding, offset) in [(0, 0), (1, 1), (40, 40)] {
            let mut view = member("s_overlay", padded(padding, DeclType::Named("INT".into())));
            view.at = Some("s".into());
            assert_eq!(view.padded_view(), Some(PaddedView { base: "s", offset }));
        }
        let mut plain: VarDecl = member("s_view", DeclType::Named("INT".into()));
        plain.at = Some("s".into());
        assert_eq!(plain.padded_view(), None);
        let unplaced = member("s_overlay", padded(4, DeclType::Named("INT".into())));
        assert_eq!(unplaced.padded_view(), None);
    }

    /// Words the compiler writes for `T#2S` and `T#1M_30S` (mega upload
    /// FB200) read back as their time; a word with a bigger base than its
    /// digits need is not that encoding and is refused.
    #[test]
    fn an_s5time_value_reads_back_only_in_the_compilers_encoding() {
        // (word, milliseconds or refused)
        let rows = [
            (0x0200, Some(2000)),
            (0x1900, Some(90_000)),
            (0x0000, Some(0)),
            (0x3999, Some(9_990_000)),
            (0x1090, None),
            (0x2001, None),
        ];
        for (word, millis) in rows {
            assert_eq!(canonical_s5time_millis(word).ok(), millis, "{word:04x}");
        }
    }
}
