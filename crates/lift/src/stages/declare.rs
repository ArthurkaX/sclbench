//! The lifted block's interface as SCL declarations.

use crate::{
    ast::{Block, DeclType, Head, Options, Stmt, VarDecl},
    error::{Reason, Unsupported},
    frame::{
        BlockType, Frame, MemberView, StructView, ViewLayout, ViewShape, array_head, declare,
        padded,
    },
};
use sclbench_mc7::{Bounds, DataType, Section};
use std::collections::BTreeSet;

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

/// What a padded view declares: the variable it overlays (`AT`) and the
/// byte of it where the view's `value` starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaddedView<'a> {
    pub base: &'a str,
    pub offset: u16,
}

/// The view [`padded`] declares, read back: for the tools that name
/// what a lifted actual such as `s_overlay.value` is in `s`.
pub fn padded_view(var: &VarDecl) -> Option<PaddedView<'_>> {
    let base = var.at.as_deref()?;
    let DeclType::Struct {
        array: None,
        members,
    } = &var.ty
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

#[cfg(test)]
mod tests {
    use super::{DeclType, PaddedView, VarDecl, padded_view};
    use crate::frame::{canonical_s5time_millis, member, padded};

    #[test]
    fn a_padded_view_reads_back_its_base_and_offset() {
        // (padding, offset read back)
        for (padding, offset) in [(0, 0), (1, 1), (40, 40)] {
            let mut view = member("s_overlay", padded(padding, DeclType::Named("INT".into())));
            view.at = Some("s".into());
            assert_eq!(padded_view(&view), Some(PaddedView { base: "s", offset }));
        }
        let mut plain: VarDecl = member("s_view", DeclType::Named("INT".into()));
        plain.at = Some("s".into());
        assert_eq!(padded_view(&plain), None);
        let unplaced = member("s_overlay", padded(4, DeclType::Named("INT".into())));
        assert_eq!(padded_view(&unplaced), None);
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
