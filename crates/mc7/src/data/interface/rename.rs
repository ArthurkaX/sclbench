//! Names given after the record and its texts: a declaration renamed by
//! the user or an agent. Only the name changes; where the declaration lies
//! and what its members are called below it stay.

use super::*;
use std::collections::HashMap;

impl Interface {
    /// Gives declaration `index` a comment, one line, printed after it.
    pub fn comment_declaration(&mut self, index: usize, comment: &str) {
        if index < self.declarations.len() {
            self.comments
                .insert(index, comment.replace(['\r', '\n'], " "));
        }
    }

    /// Gives the STRUCT member at `position` below declaration `root` a
    /// comment, one line, printed after it.
    pub fn comment_member(&mut self, root: &str, position: &[usize], comment: &str) {
        if position.is_empty() {
            return;
        }
        self.member_comments.insert(
            (root.to_owned(), position.to_vec()),
            comment.replace(['\r', '\n'], " "),
        );
    }

    /// Gives declaration `index` (as [`Interface::declarations`] lists them)
    /// the name `name`: the declaration, the caches the decoder names
    /// addresses from, and the paths of its members, `old.x[1]` becoming
    /// `name.x[1]`. An index out of range changes nothing.
    pub fn rename_declaration(&mut self, index: usize, name: &str) {
        let Some(declaration) = self.declarations.get_mut(index) else {
            return;
        };
        let old = std::mem::replace(&mut declaration.name, name.to_owned());
        if old == name {
            return;
        }
        self.renamed = true;
        for slot in self.members.iter_mut().filter(|slot| slot.root == old) {
            slot.root = name.to_owned();
            if let Some(rest) = slot.path.strip_prefix(old.as_str())
                && (rest.is_empty() || rest.starts_with(['.', '[']))
            {
                slot.path = format!("{name}{rest}");
            }
        }
        self.replace_cached_declaration_names(&BTreeMap::from([(old, name.to_owned())]));
    }

    /// Gives the STRUCT member at `position` below declaration `root` (as
    /// [`Interface::struct_members`] gives positions) the name `name`: the
    /// paths of the member and of every member below it, `root.old.x`
    /// becoming `root.name.x`, an array index kept (`root.name[1].x`).
    pub fn rename_member(&mut self, root: &str, position: &[usize], name: &str) {
        self.rename_members(&[MemberRename {
            root,
            position,
            name,
        }]);
    }

    /// [`Interface::rename_member`] for each of `renames`, in one pass over
    /// the members: a name layer renames thousands of members of one DB, and
    /// a pass per name, each parsing every member's position again, was most
    /// of a build (a real upload with an agent's names: 7 of its 9 minutes).
    /// Of two renames of one member the later wins, as one after the other.
    pub fn rename_members(&mut self, renames: &[MemberRename<'_>]) {
        let mut by_root: HashMap<&str, HashMap<&[usize], &str>> = HashMap::new();
        // segment 0 is the root's: an empty position names nothing
        for r in renames.iter().filter(|r| !r.position.is_empty()) {
            by_root
                .entry(r.root)
                .or_default()
                .insert(r.position, r.name);
        }
        for slot in &mut self.members {
            let Some(names) = by_root.get(slot.root.as_str()) else {
                continue;
            };
            let Some(position) = super::members::field_position(&slot.placeholder) else {
                continue;
            };
            let mut segments: Option<Vec<String>> = None;
            for depth in 1..=position.len() {
                let Some(name) = names.get(&position[..depth]) else {
                    continue;
                };
                let segments = segments
                    .get_or_insert_with(|| slot.path.split('.').map(str::to_owned).collect());
                let Some(segment) = segments.get_mut(depth) else {
                    continue;
                };
                let index = segment.find('[').map_or("", |i| &segment[i..]).to_owned();
                *segment = format!("{name}{index}");
            }
            if let Some(segments) = segments {
                slot.path = segments.join(".");
            }
        }
    }
}

/// One STRUCT member to name, for [`Interface::rename_members`]: the member
/// at `position` below declaration `root` (as [`Interface::struct_members`]
/// gives positions) is to be called `name`.
#[derive(Debug, Clone, Copy)]
pub struct MemberRename<'a> {
    pub root: &'a str,
    pub position: &'a [usize],
    pub name: &'a str,
}

#[cfg(test)]
mod tests {
    use super::Interface;
    use crate::decode;

    /// IN0 a STRUCT of two BOOLs (IN1, IN2), OUT3 a BOOL, as
    /// `decodes_boolean_struct_member_accesses_from_ssbpart_layout` reads
    /// them: renamed, the accesses read under the new names and the
    /// members keep theirs.
    #[test]
    fn a_renamed_declaration_names_its_accesses_and_members() {
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x11, 0x01, 0x02, 0x05, 0x01, 0x01, 0x01,
            0x01, 0x02,
        ]);
        interface.instance_access = Some(super::InstanceAccess::Ar2Relative);
        interface.rename_declaration(0, "cmd");
        interface.rename_declaration(1, "done");
        interface.rename_declaration(9, "none");
        let decoded = decode(
            &[0x79, 0x58, 0x00, 0x10, 0x79, 0xda, 0x00, 0x20],
            &interface,
        );
        let operands = decoded
            .iter()
            .map(|d| d.operand_text().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(operands, ["#cmd.IN2", "#done"]);
        let names = interface
            .declarations()
            .iter()
            .map(|d| d.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["cmd", "done"]);
    }

    /// The same block: IN0's second member renamed, before and after the
    /// root is; a position no member has changes nothing.
    #[test]
    fn a_renamed_member_names_its_accesses() {
        let mut interface = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x11, 0x01, 0x02, 0x05, 0x01, 0x01, 0x01,
            0x01, 0x02,
        ]);
        interface.instance_access = Some(super::InstanceAccess::Ar2Relative);
        interface.rename_member("IN0", &[1], "ready");
        interface.rename_member("IN0", &[5], "none");
        interface.rename_member("IN0", &[], "none");
        interface.rename_declaration(0, "cmd");
        let decoded = decode(&[0x79, 0x58, 0x00, 0x10], &interface);
        assert_eq!(decoded[0].operand_text().as_deref(), Some("#cmd.ready"));
        // a member is listed once per space it is reached in
        let paths = interface
            .struct_members()
            .into_iter()
            .map(|m| (m.position, m.path))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        assert_eq!(
            paths,
            [
                (vec![0], "cmd.IN1".to_owned()),
                (vec![1], "cmd.ready".to_owned())
            ]
        );
    }

    /// A STRUCT `s` holding `x` and a STRUCT `inner` of `y` and `z` (the
    /// record of `struct_members_are_positioned_under_their_declaration`):
    /// renames of a member and of one below it, given at once, name the
    /// paths as one after the other does, and of two renames of one member
    /// the later wins.
    #[test]
    fn renames_at_once_name_as_one_after_the_other() {
        let record = "01 00 00 10 00 08 00 05 01 05 02 11 04 02 05 0c 11 04 02 05 0c 07 0c \
                      01 00 02 00 03 00 00 00 00";
        let bytes = (record.split_whitespace())
            .map(|b| u8::from_str_radix(b, 16).expect("hex fixture"))
            .collect::<Vec<_>>();
        let fresh = || Interface::from_ssbpart(&bytes);
        let root = (fresh().declarations().last())
            .expect("the record declares s")
            .name
            .clone();
        let renames: [(&[usize], &str); 4] = [
            (&[1], "inner"),
            (&[1, 0], "y"),
            (&[0], "first"),
            (&[0], "x"),
        ];
        let mut one_by_one = fresh();
        for (position, name) in renames {
            one_by_one.rename_member(&root, position, name);
        }
        let mut at_once = fresh();
        let batch = renames.map(|(position, name)| super::MemberRename {
            root: &root,
            position,
            name,
        });
        at_once.rename_members(&batch);
        let paths = |i: &Interface| {
            (i.struct_members().into_iter())
                .map(|m| m.path)
                .collect::<Vec<_>>()
        };
        assert_eq!(paths(&at_once), paths(&one_by_one));
        let last = |p: &str| p.split('.').skip(1).collect::<Vec<_>>().join(".");
        let named = paths(&at_once).iter().map(|p| last(p)).collect::<Vec<_>>();
        assert_eq!(named[..3], ["x", "inner", "inner.y"]);
    }
}
