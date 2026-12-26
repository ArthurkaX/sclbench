use super::*;
use crate::BlockKind;

impl Interface {
    /// Whether declaration text puts a top-level declaration on a path
    /// through a UDT.
    pub(crate) fn range_udt_path(&self, name: &str) -> Option<bool> {
        self.text_udts
            .get(name)
            .and_then(|paths| paths.get(""))
            .copied()
    }

    /// Whether declaration text puts a member slot on a path through a UDT.
    pub(crate) fn slot_udt_path(&self, root: &str, placeholder: &str) -> Option<bool> {
        self.text_udts
            .get(root)
            .and_then(|paths| paths.get(placeholder))
            .copied()
    }

    /// The temporary that starts at a local bit address: a BOOL at its bit,
    /// any other type at bit 0 of its first byte.
    pub(crate) fn temp_at(&self, byte: u16, bit: u8) -> Option<Temp<'_>> {
        let range = self
            .local_ranges
            .iter()
            .find(|range| range.start == byte && range.bit.unwrap_or(0) == bit)?;
        Some(Temp {
            name: &range.name,
            ty: range.ty,
            size: range.end - range.start,
            element: range.element(),
            udt_path: self.range_udt_path(&range.name),
        })
    }

    pub(crate) fn local_name(&self, offset: u16) -> Option<&str> {
        self.local_names.get(&offset).map(String::as_str)
    }

    /// The FB formal held by value or the static that starts at `byte.bit`
    /// of the instance, like [`Interface::temp_at`] for the locals.
    pub(crate) fn instance_at(&self, byte: u16, bit: u8) -> Option<Temp<'_>> {
        self.instance_ranges()
            .find(|(start, range)| *start == byte && range.bit.unwrap_or(0) == bit)
            .map(|(_, range)| Temp {
                name: &range.name,
                ty: range.ty,
                size: range.end - range.start,
                element: range.element(),
                udt_path: self.range_udt_path(&range.name),
            })
    }

    /// The formals and statics of the instance with the byte each starts at.
    pub(crate) fn instance_ranges(&self) -> impl Iterator<Item = (u16, &LocalRange)> {
        self.instance_ranges_by_target()
            .map(|(start, _, range)| (start, range))
    }

    /// [`Self::instance_ranges`] with the table entry each range is.
    pub(crate) fn instance_ranges_by_target(
        &self,
    ) -> impl Iterator<Item = (u16, MemberTarget, &LocalRange)> {
        let statics = self.fb_static_base.map_or(0, |base| base / 8);
        let formals = self
            .fb_formal_ranges
            .iter()
            .enumerate()
            .map(|(index, range)| (range.start, MemberTarget::Formal(index), range));
        let statics = self
            .fb_static_ranges
            .iter()
            .enumerate()
            .map(move |(index, range)| (statics + range.start, MemberTarget::Static(index), range));
        formals.chain(statics)
    }

    /// The multi-instance of the FB or SFB `number` declared at byte `byte`
    /// of the instance (`inst : FB 400`, `t : SFB 4`).
    pub(crate) fn multi_instance(&self, byte: u16, kind: BlockKind, number: u16) -> Option<&str> {
        let base = self.fb_static_base? / 8;
        let range = self
            .fb_static_ranges
            .iter()
            .find(|range| base.checked_add(range.start) == Some(byte))?;
        let declared = match (DeclaredType::parse(self.type_names.get(&range.name)?), kind) {
            (DeclaredType::Fb(declared), BlockKind::Fb)
            | (DeclaredType::Sfb(declared), BlockKind::Sfb) => declared,
            _ => return None,
        };
        (declared == number).then_some(range.name.as_str())
    }

    /// Resolve a positional local name back to its byte/bit address for
    /// comparison with absolute operands from generated STL.
    pub fn local_address_for_name(&self, name: &str) -> Option<LocalAddress> {
        self.local_ranges
            .iter()
            .find(|range| range.name == name)
            .map(|range| LocalAddress {
                offset: range.start,
                bit: range.bit,
            })
    }
}
