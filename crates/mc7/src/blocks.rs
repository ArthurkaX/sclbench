//! What the decoder knows about the project's other blocks: the interfaces of
//! the blocks a call may target and the members of the data blocks an actual
//! parameter may name.
use crate::{
    datatype::fits_width,
    db_values::{DbContents, DbMember},
    instr::{BlockKind, DbAddress},
    interface::{Interface, Section},
    sysif::library_formals,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Blocks {
    interfaces: BTreeMap<(BlockKind, u16), Interface>,
    data_blocks: BTreeMap<u16, DbMembers>,
}

/// The members of a DB, by what names them.
#[derive(Debug, Clone)]
pub enum DbMembers {
    /// Under the paths of its declaration text, in storage order.
    Declared(Vec<DbMember>),
    /// No declaration text: the top-level members under their positional
    /// names (`STAT4`). Only a composite actual names them (upload
    /// evidence); an ANY actual or a pointer constant there keeps the
    /// address.
    Positional(Vec<DbMember>),
}

impl DbMembers {
    /// The positional members of `contents` a DB without declaration text
    /// names: the top-level ones. An array element reads as its address
    /// (upload evidence `P#DB9.DBX 6.0`, not `STAT0[1]`); a member of a
    /// top-level STRUCT has no evidence yet, so it is left out.
    pub fn positional(mut contents: DbContents) -> Self {
        contents.members.retain(DbMember::top_level);
        Self::Positional(contents.members)
    }
}

impl Blocks {
    pub fn insert_interface(&mut self, kind: BlockKind, number: u16, interface: Interface) {
        self.interfaces.insert((kind, number), interface);
    }

    pub fn insert_data_block(&mut self, number: u16, members: DbMembers) {
        self.data_blocks.insert(number, members);
    }

    pub(crate) fn interface(&self, kind: BlockKind, number: u16) -> Option<&Interface> {
        self.interfaces.get(&(kind, number))
    }

    /// The section of formal `formal` of the block a call goes to: from
    /// its interface in the project, else for an SFC or SFB from the
    /// system function reference's table, as the call frames read them
    /// (`frames::fc`, `frames::fb`). `None` for a block or formal not
    /// known.
    pub fn formal_section(&self, kind: BlockKind, number: u16, formal: &str) -> Option<Section> {
        if let Some(interface) = self.interface(kind, number) {
            return interface
                .declarations()
                .iter()
                .find(|d| d.section.is_formal() && d.name == formal)
                .map(|d| d.section);
        }
        let is_sfc = match kind {
            BlockKind::Sfc => true,
            BlockKind::Sfb => false,
            _ => return None,
        };
        library_formals(is_sfc, number)?
            .iter()
            .find(|f| f.name == formal)
            .map(|f| f.section)
    }

    /// The declared members of DB `number`; none when it has no
    /// declaration text.
    pub(crate) fn data_block(&self, number: u16) -> &[DbMember] {
        match self.data_blocks.get(&number) {
            Some(DbMembers::Declared(members)) => members,
            _ => &[],
        }
    }

    /// The path of the declared member that an access of the DB `address`
    /// names: the one member that starts there and is
    /// loaded with that width, as an instance access names its member
    /// (`names::instance_name`). A STRUCT or an ARRAY starting there is
    /// not loaded as a whole; its first element is.
    pub fn db_member_path(&self, address: DbAddress) -> Option<&str> {
        let mut found = self.data_block(address.db).iter().filter(|member| {
            member.byte == usize::from(address.byte)
                && member.bit == address.bit
                && fits_width(member.ty, address.width)
        });
        let member = found.next()?;
        found.next().is_none().then_some(member.path.as_str())
    }

    /// The members a composite actual may name: declared or positional.
    pub(crate) fn composite_members(&self, number: u16) -> &[DbMember] {
        match self.data_blocks.get(&number) {
            Some(DbMembers::Declared(members) | DbMembers::Positional(members)) => members,
            None => &[],
        }
    }
}

impl<const N: usize> From<[(BlockKind, u16, Interface); N]> for Blocks {
    fn from(interfaces: [(BlockKind, u16, Interface); N]) -> Self {
        let mut blocks = Self::default();
        for (kind, number, interface) in interfaces {
            blocks.insert_interface(kind, number, interface);
        }
        blocks
    }
}

#[cfg(test)]
mod tests {
    use super::{BlockKind, Blocks, Interface, Section};

    /// The project's interface first, then the system table for an SFC or
    /// SFB the project lacks; nothing for another block nobody knows.
    #[test]
    fn a_formal_has_the_section_its_declaration_gives() {
        let clock = Interface::system_function(1).expect("SFC 1 is in the table");
        let known = Blocks::from([(BlockKind::Fc, 7, clock)]);
        // (kind, number, formal, section)
        let cases = [
            (BlockKind::Fc, 7, "CDT", Some(Section::Out)),
            (BlockKind::Fc, 7, "PDT", None),
            (BlockKind::Sfc, 0, "PDT", Some(Section::In)),
            (BlockKind::Sfc, 0, "RET_VAL", Some(Section::Out)),
            (BlockKind::Sfc, 0, "CDT", None),
            (BlockKind::Fc, 8, "IN0", None),
        ];
        for (kind, number, formal, want) in cases {
            let got = known.formal_section(kind, number, formal);
            assert_eq!(got, want, "{kind:?} {number} {formal}");
        }
    }
}
