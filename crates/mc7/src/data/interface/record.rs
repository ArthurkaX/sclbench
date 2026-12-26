//! The member paths of the STL editor record ([`crate::EditorMember`]) as
//! one more source of names for the member slots, after the declaration
//! text and the UDT texts: the record is what STEP 7 prints itself, so it
//! wins where they differ. It carries the paths of a UDT's members where the
//! block's folder holds no UDT text (oracle runs cat_udtrec, cat_udtrec2).
use super::*;
use crate::EditorMember;
use crate::MemberPlace;
use crate::datatype::fits_width;

/// Where a record entry looks for its slot.
struct Target {
    space: MemberSpace,
    /// The formal a pointee slot belongs to.
    root: Option<String>,
    byte: u16,
    bit: u8,
}

impl Interface {
    /// Names the slot each entry points at: the one of that space (and
    /// formal) at that byte and bit whose type fits the entry's width. An
    /// entry no slot, or more than one, fits names nothing.
    pub fn apply_editor_members(&mut self, members: &[EditorMember]) {
        for member in members {
            let mut found = Vec::new();
            for target in self.record_targets(member.place) {
                found.extend(self.slots_at(&target, member));
            }
            if let [index] = found[..] {
                let slot = &mut self.members[index];
                slot.path.clone_from(&member.name);
                slot.named = true;
                slot.recorded = true;
            }
        }
    }

    fn slots_at(&self, target: &Target, member: &EditorMember) -> Vec<usize> {
        self.members
            .iter()
            .enumerate()
            .filter(|(_, slot)| {
                slot.space == target.space
                    && target
                        .root
                        .as_ref()
                        .is_none_or(|root| slot.root.eq_ignore_ascii_case(root))
                    && slot.byte == target.byte
                    && slot.bit.unwrap_or(0) == target.bit
                    && fits_width(slot.ty, member.width)
            })
            .map(|(index, _)| index)
            .collect()
    }

    fn record_targets(&self, place: MemberPlace) -> Vec<Target> {
        let pointee = |root: Option<String>, pointee_bit: u16| {
            root.map(|root| Target {
                space: MemberSpace::Pointee,
                root: Some(root),
                byte: pointee_bit / 8,
                bit: (pointee_bit % 8) as u8,
            })
        };
        match place {
            MemberPlace::Local { byte, bit } => vec![Target {
                space: MemberSpace::Local,
                root: None,
                byte,
                bit,
            }],
            MemberPlace::Instance { byte, bit } => {
                let own = Target {
                    space: MemberSpace::Instance,
                    root: None,
                    byte,
                    bit,
                };
                // The first member behind an IN_OUT pointer has no offset.
                let behind_pointer = (bit == 0)
                    .then(|| pointee(self.instance_formal(byte), 0))
                    .flatten();
                std::iter::once(own).chain(behind_pointer).collect()
            }
            MemberPlace::InstancePointee { byte, pointee_bit } => {
                pointee(self.instance_formal(byte), pointee_bit)
                    .into_iter()
                    .collect()
            }
            MemberPlace::FormalPointee {
                formal,
                pointee_bit,
            } => pointee(self.fc_formal(formal), pointee_bit)
                .into_iter()
                .collect(),
        }
    }

    /// The IN_OUT formal whose pointer lies at `byte` of the instance.
    fn instance_formal(&self, byte: u16) -> Option<String> {
        let name = self.fb_formals.get(&byte.checked_mul(8)?)?;
        self.declarations
            .iter()
            .any(|declaration| declaration.section == Section::InOut && declaration.name == *name)
            .then(|| name.clone())
    }

    /// The formal at the 1-based position `index` among an FC's formals.
    fn fc_formal(&self, index: u16) -> Option<String> {
        let at = usize::from(index).checked_sub(1)?;
        self.call_formals().into_iter().nth(at).map(|f| f.name)
    }
}
