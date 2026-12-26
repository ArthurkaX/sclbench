//! What the decoder knows about the project's other blocks: the interfaces of
//! the blocks a call may target and the members of the data blocks an actual
//! parameter may name.
use crate::{
    datatype::{DataType, fits_width},
    db_values::{DbContents, DbMember},
    instr::{BlockKind, Call, CallTarget, DbAddress, Operand},
    interface::{Interface, Section},
    sysif::library_formals,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Blocks {
    interfaces: BTreeMap<(BlockKind, u16), Interface>,
    data_blocks: BTreeMap<u16, DbMembers>,
    /// See [`Blocks::for_sources`].
    for_sources: bool,
}

/// The members of a DB, by what names them.
#[derive(Debug, Clone)]
pub enum DbMembers {
    /// Under the paths of its declaration text, in storage order.
    Declared(Vec<DbMember>),
    /// No declaration text: the members under their positional names
    /// (`STAT4`, `STAT4.STAT5`). Only a composite actual names them (upload
    /// evidence), the top-level ones alone where the text is STEP 7's; an
    /// ANY actual or a pointer constant there keeps the address.
    Positional(Vec<DbMember>),
}

impl DbMembers {
    /// The members of `contents`, a DB without declaration text.
    pub fn positional(contents: DbContents) -> Self {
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

    /// The same blocks for a source STEP 7 is to compile. Its own generated
    /// source of an uploaded program writes the staged pointer for a
    /// composite actual below a DB's top level (`P#DB9.DBX 6.0`, not
    /// `DB9.STAT0[1]`), and that text does not compile back: "Constant
    /// format for data type POINTER does not fit the formal type
    /// DATE_AND_TIME" (import of a rebuilt upload). A source names the
    /// member at any depth.
    #[must_use]
    /// A source also writes the pointer of a POINTER formal's stored ANY
    /// constant without its type and count tail: `P#DB100.DBX 10.0 BYTE 2`
    /// does not compile for a POINTER formal, and the code keeps only the
    /// six-byte pointer. The listing keeps the stored text.
    pub fn for_sources(&self) -> Self {
        Self {
            for_sources: true,
            ..self.clone()
        }
    }

    /// Whether these are the blocks of a source a build writes
    /// ([`Blocks::for_sources`]).
    pub(crate) fn is_for_sources(&self) -> bool {
        self.for_sources
    }

    /// Names of declared DB members a staged ANY may point at exactly:
    /// `(db, byte, bit, element type code, count, name)`. A CHAR array
    /// through a UDT stages BYTE, so a CHAR pointer keeps the name as a
    /// comment instead of writing a name that would stage the wrong type.
    pub fn db_any_names(&self) -> Vec<(u16, u16, u8, u8, u16, String)> {
        let mut names = Vec::new();
        for (db, members) in &self.data_blocks {
            let DbMembers::Declared(members) = members else {
                continue;
            };
            for member in members {
                if member.udt_path != Some(true) {
                    continue;
                }
                let chars = member.ty == DataType::Array
                    && matches!(
                        member.shape.as_ref(),
                        Some(crate::interface::TypeShape::Array { element, .. })
                            if matches!(
                                element.as_ref(),
                                crate::interface::TypeShape::Scalar(DataType::Char)
                            )
                    );
                if !chars {
                    continue;
                }
                let (Ok(byte), Ok(count)) =
                    (u16::try_from(member.byte), u16::try_from(member.size))
                else {
                    continue;
                };
                if count == 0 {
                    continue;
                }
                let name = format!("DB{db}.{}", member.path);
                for ty in [DataType::Byte, DataType::Char] {
                    names.push((*db, byte, member.bit, ty.code(), count, name.clone()));
                }
            }
        }
        names
    }

    /// The members a composite actual may name: the declared ones, else the
    /// positional ones, below the top level only for a source to compile.
    pub(crate) fn composite_members(&self, number: u16) -> impl Iterator<Item = &DbMember> + Clone {
        let (members, nested) = match self.data_blocks.get(&number) {
            Some(DbMembers::Declared(members)) => (members.as_slice(), true),
            Some(DbMembers::Positional(members)) => (members.as_slice(), self.for_sources),
            None => (&[][..], true),
        };
        members
            .iter()
            .filter(move |member| nested || member.top_level())
    }

    /// The first actual of `call` that is a pointer constant for a composite
    /// formal, as `formal := actual`: no member of the DB starts there with
    /// the formal's type, and STEP 7 compiles the call from no text.
    /// `caller` holds the multi-instances a local call names.
    pub fn unnamed_composite(&self, call: &Call, caller: &Interface) -> Option<String> {
        let (kind, number) = match &call.target {
            CallTarget::Block { kind, number }
            | CallTarget::Instance { kind, number, .. }
            | CallTarget::Formal { kind, number, .. } => (*kind, *number),
            CallTarget::Local(name) => {
                let name = name.trim_start_matches('#');
                let index = caller.declarations().iter().position(|d| d.name == name)?;
                let block = caller.multi_instance_of(index)?.block;
                (block.kind, block.number)
            }
        };
        let argument = call.args.iter().find(|argument| {
            matches!(argument.actual, Operand::PointerTo(_))
                && self
                    .formal_type(kind, number, &argument.formal)
                    .is_some_and(DataType::is_composite)
        })?;
        Some(format!("{} := {}", argument.formal, argument.actual))
    }

    fn formal_type(&self, kind: BlockKind, number: u16, formal: &str) -> Option<DataType> {
        if let Some(interface) = self.interface(kind, number) {
            return interface
                .declarations()
                .iter()
                .find(|d| d.section.is_formal() && d.name == formal)
                .map(|d| d.ty);
        }
        library_formals(kind == BlockKind::Sfc, number)?
            .iter()
            .find(|f| f.name == formal)
            .map(|f| f.ty)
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
