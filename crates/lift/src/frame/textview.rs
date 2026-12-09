//! AT views the block declares over its STRINGs to read their header and
//! characters as bytes, `inStrLen AT inStr : STRUCT mx : BYTE; cur : BYTE;
//! END_STRUCT` and `inStrLen.cur` for `L B [AR1,P#1.0]` of the STRING
//! formal's actual (oracle lacc1204 FC7108, FB7109; mega11 FC201). The
//! interface keeps no trace of the view, and a byte access at constant
//! index compiles as the member does, so the view is an ARRAY of BYTE the
//! length of the STRING and the access `inStr_bytes[1]`. A block is lifted
//! with them only after it was refused for a byte of a STRING used outside
//! a copy: they are declared when the body names them.

use super::{Frame, Owner, Var, view::WidthKey};
use crate::machine::TextPart;
use sclbench_mc7::{DataType, Section, Width};

/// A view over STRING `base` of `capacity` characters.
#[derive(Debug, Clone, Copy)]
pub(super) struct TextView {
    pub(super) var: usize,
    pub(super) base: usize,
    pub(super) capacity: u8,
    /// The element: a byte or a word (oracle lat1204b, `ARRAY OF WORD`).
    pub(super) width: Width,
}

impl Frame<'_> {
    /// Gives each declared STRING a view of its bytes.
    pub(crate) fn add_text_views(&mut self) {
        let strings = (0..self.vars.len())
            .filter(|&var| {
                self.vars[var].owner == Owner::Block
                    && self.vars[var].ty == DataType::String
                    && self.vars[var].section != Section::Return
            })
            .filter_map(|var| Some((var, self.text_capacity(var)?)))
            .collect::<Vec<_>>();
        for (base, capacity) in strings {
            for (width, key) in [(Width::Byte, WidthKey::Byte), (Width::Word, WidthKey::Word)] {
                let var = self.vars.len();
                self.vars.push(Var {
                    name: self.view_name(base, key),
                    ty: DataType::Array,
                    section: self.vars[base].section,
                    owner: Owner::View { base },
                });
                self.text_views.push(TextView {
                    var,
                    base,
                    capacity,
                    width,
                });
            }
        }
    }

    /// The view of STRING `base` of elements `width`.
    pub(crate) fn text_view(&self, base: usize, width: Width) -> Option<usize> {
        self.text_views
            .iter()
            .find(|view| view.base == base && view.width == width)
            .map(|view| view.var)
    }

    /// Whether STRING `base` has views.
    pub(crate) fn has_text_views(&self, base: usize) -> bool {
        self.text_views.iter().any(|view| view.base == base)
    }

    /// The views over STRING `base`.
    pub(super) fn text_views_of(&self, base: usize) -> impl Iterator<Item = usize> + '_ {
        self.text_views
            .iter()
            .filter(move |view| view.base == base)
            .map(|view| view.var)
    }

    /// The STRING text view `view` is over.
    pub(crate) fn text_view_base(&self, view: usize) -> Option<usize> {
        self.text_views
            .iter()
            .find(|held| held.var == view)
            .map(|held| held.base)
    }

    /// The type of text view `view`: its bytes, `ARRAY[0..13] OF BYTE`.
    pub(crate) fn text_view_type(&self, view: usize) -> Option<String> {
        let held = self.text_views.iter().find(|held| held.var == view)?;
        let bytes = u16::from(held.capacity) + 2;
        Some(match held.width {
            Width::Word => format!("ARRAY[0..{}] OF WORD", bytes.div_ceil(2) - 1),
            _ => format!("ARRAY[0..{}] OF BYTE", bytes - 1),
        })
    }

    /// The element width and index of the view for a part of a STRING:
    /// its byte offset over the width. A word at an odd offset is no element.
    pub(crate) fn text_view_index(part: TextPart) -> Option<(Width, u16)> {
        let (offset, width) = match part {
            TextPart::Header => (0, Width::Word),
            TextPart::Max => (0, Width::Byte),
            TextPart::Len => (1, Width::Byte),
            TextPart::Payload { width } => (1, width),
            TextPart::Chars { first, width } => (u16::from(first) + 1, width),
            TextPart::Head => return None,
        };
        match width {
            Width::Byte => Some((width, offset)),
            Width::Word if offset % 2 == 0 => Some((width, offset / 2)),
            _ => None,
        }
    }
}
