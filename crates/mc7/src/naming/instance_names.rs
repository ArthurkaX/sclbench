//! The members of a block's multi-instance statics named after the blocks
//! they instantiate.

use crate::{
    blocks::Blocks,
    instr::BlockKind,
    interface::{InstanceBlock, Interface, MemberSlot, MemberSpace, join_member_path},
    sfb::sfb_member_names,
};

/// Names the members of the multi-instance statics after the block they
/// instantiate: its declared names or those a name layer gave it, as the
/// parameters of a CALL take them, or the system function reference for an SFB the project has no block for. A block that cannot name every
/// member leaves the positional names (`#STAT3.STAT8` in an upload); an
/// instance whose block record does not have as many entries as the
/// instance is not named at all.
pub fn name_instances(interface: &mut Interface, callees: &Blocks) {
    let mut renamed = Vec::<RenamedMember>::new();
    for index in 0..interface.members.len() {
        let slot = &interface.members[index];
        let Some(member) = slot.of_instance.filter(|_| !slot.recorded) else {
            continue;
        };
        // A member of a multi-instance nested in this one hangs below
        // the nested instance's own path (`mid.inner.q_w`, oracle
        // cat_minest FB 1552); one left unnamed leaves it positional.
        let prefix = match enclosing_instance(&interface.members[..index], slot) {
            None => slot.root.clone(),
            Some(parent) if renamed.iter().any(|named| named.is(parent)) => parent.path.clone(),
            Some(_) => continue,
        };
        let names = instance_member_names(callees, member.block);
        let Some(name) = names
            .filter(|names| names.len() == member.count)
            .and_then(|names| names.into_iter().nth(member.index))
        else {
            continue;
        };
        let slot = &mut interface.members[index];
        slot.path = join_member_path(&prefix, &name);
        slot.named = true;
        renamed.push(RenamedMember {
            root: slot.root.clone(),
            placeholder: slot.placeholder.clone(),
            prefix,
            block: member.block,
            callee_name: name,
        });
    }
    // What lies below a renamed member takes the path the callee's own
    // slot has below that declaration (`inst.u_out.w`, oracle cat_udtrec2
    // FB 1532); with no such slot it kept a positional path that starts
    // with the old name. The deepest renamed member is the one whose
    // callee declares it.
    for slot in interface
        .members
        .iter_mut()
        .filter(|slot| slot.of_instance.is_none() && !slot.recorded)
    {
        let Some(parent) = renamed
            .iter()
            .filter(|parent| {
                parent.root == slot.root && is_below(&slot.placeholder, &parent.placeholder)
            })
            .max_by_key(|parent| parent.placeholder.len())
        else {
            continue;
        };
        match parent.callee_path(callees, &slot.placeholder) {
            Some(path) => {
                slot.path = join_member_path(&parent.prefix, &path);
                slot.named = true;
            }
            None => slot.named = false,
        }
    }
}

/// A member of a multi-instance static that took the name of the callee's
/// declaration it stands for.
struct RenamedMember {
    root: String,
    placeholder: String,
    /// What the callee's name was joined to: the declaration or the path
    /// of the nested multi-instance that holds the member.
    prefix: String,
    block: InstanceBlock,
    callee_name: String,
}

impl RenamedMember {
    fn is(&self, slot: &MemberSlot) -> bool {
        self.root == slot.root && self.placeholder == slot.placeholder
    }

    /// The named path of the callee's slot that lies where the instance's
    /// slot at `placeholder` (below this member) does, as the callee itself
    /// names it.
    fn callee_path(&self, callees: &Blocks, placeholder: &str) -> Option<String> {
        let rest = placeholder
            .strip_prefix(&self.placeholder)?
            .trim_start_matches('.');
        callees
            .interface(self.block.kind, self.block.number)?
            .members
            .iter()
            .find(|slot| {
                slot.space == MemberSpace::Instance
                    && slot.root == self.callee_name
                    && slot.placeholder == rest
            })
            .filter(|slot| slot.named)
            .map(|slot| slot.path.clone())
    }
}

fn instance_member_names(callees: &Blocks, block: InstanceBlock) -> Option<Vec<String>> {
    match (callees.interface(block.kind, block.number), block.kind) {
        (Some(callee), _) => (callee.names_declared || callee.renamed).then(|| {
            callee
                .instance_declarations()
                .map(|d| d.name.clone())
                .collect()
        }),
        (None, BlockKind::Sfb) => sfb_member_names(block.number)
            .map(|names| names.iter().map(|name| (*name).to_owned()).collect()),
        (None, _) => None,
    }
}

/// The multi-instance member among `before` that holds `slot`: only the
/// members of an instance carry `of_instance`, so one below another is a
/// member of a nested multi-instance.
fn enclosing_instance<'a>(before: &'a [MemberSlot], slot: &MemberSlot) -> Option<&'a MemberSlot> {
    before.iter().rev().find(|parent| {
        parent.of_instance.is_some()
            && parent.root == slot.root
            && is_below(&slot.placeholder, &parent.placeholder)
    })
}

/// Whether the declaration-tree key `key` lies inside the member `parent`.
fn is_below(key: &str, parent: &str) -> bool {
    key.strip_prefix(parent)
        .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['))
}
