//! One index and one choice for the offline blocks that can name an upload
//! block: `names-from` uses it to find donors, and `verify --reconcile`
//! uses the same interface comparison and code uniqueness for its
//! renumbering hints. The upload and donor folders are always complete
//! folders: filters (`--block`) and skipping texts happen after the choice.

use super::super::core::subblocks::{code_subblock, holds_code};
use super::interface_diff::same_interface;
use sclbench_mc7::{InterfaceDiff, interface_note};
use sclbench_s7p::{Block, BlockType};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the interfaces of two renumbered candidate blocks match (same
/// types and layout; names and the block's own number bytes ignored).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InterfaceMatch {
    Same,
    Differs,
    NotRead,
}

impl InterfaceMatch {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Same => "same interface",
            Self::Differs => "interface differs",
            Self::NotRead => "interface not read",
        }
    }
}

/// How two blocks under different numbers compare their interfaces. The
/// block's own number bytes are cleared on each side first (only where they
/// hold that side's own number), then the existing `interface_note` rules
/// decide types, layout and padding. References inside the interface are
/// not cleared. An interface record missing on either side is not read.
pub(crate) fn interface_match(offline: &Block, upload: &Block) -> InterfaceMatch {
    let (Some(off_sub), Some(upl_sub)) = (code_subblock(offline), code_subblock(upload)) else {
        return InterfaceMatch::NotRead;
    };
    if off_sub.interface.is_empty() || upl_sub.interface.is_empty() {
        return InterfaceMatch::NotRead;
    }
    let clear_own_number = |interface: &[u8], number: u32| {
        let mut bytes = interface.to_vec();
        if let Ok(own) = u16::try_from(number) {
            let [lo, hi] = own.to_le_bytes();
            if bytes.len() >= 3 && bytes[1] == lo && bytes[2] == hi {
                bytes[1] = 0;
                bytes[2] = 0;
            }
        }
        bytes
    };
    let off_interface = clear_own_number(&off_sub.interface, offline.number);
    let upl_interface = clear_own_number(&upl_sub.interface, upload.number);
    match interface_note(0, &off_interface, &upl_interface) {
        InterfaceDiff::Differs => InterfaceMatch::Differs,
        InterfaceDiff::None | InterfaceDiff::Excused(_) => InterfaceMatch::Same,
    }
}

/// How many code blocks of each kind and exact MC7 code a side holds;
/// empty code is no key and data blocks are not code.
pub(crate) fn code_counts(blocks: &[Block]) -> BTreeMap<(BlockType, Vec<u8>), usize> {
    let mut counts = BTreeMap::new();
    for block in blocks {
        if !holds_code(block) {
            continue;
        }
        let Some(sub) = code_subblock(block) else {
            continue;
        };
        if sub.code.is_empty() {
            continue;
        }
        *counts.entry((block.kind, sub.code.clone())).or_insert(0) += 1;
    }
    counts
}

/// What ties an upload block to its donor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchKind {
    Exact,
    Moved,
    InterfaceOnly,
}

impl MatchKind {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Moved => "moved",
            Self::InterfaceOnly => "interface_only",
        }
    }

    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::Exact | Self::Moved => "code and interface equal",
            Self::InterfaceOnly => "interface equal, code differs",
        }
    }
}

/// The donor index and the way it was chosen for one upload block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) donor: usize,
    pub(crate) kind: MatchKind,
}

/// The chosen donor of every upload block that has one, keyed by kind and
/// upload block number. It stores donor indices into the folder given to
/// [`Selection::new`], never references into the upload folder.
#[derive(Debug, Default)]
pub(crate) struct Selection {
    choices: BTreeMap<(BlockType, u32), Choice>,
}

/// A single BE instruction is a stub, not evidence of a moved block.
fn is_single_be(code: &[u8]) -> bool {
    code == [0x65, 0x00]
}

impl Selection {
    /// Chooses donors from complete upload and donor folders. Exact (same
    /// kind and number, nonempty equal interface and same nonempty code)
    /// wins, even with twins. Then a moved FC/FB pair: another number,
    /// exactly one occurrence of the kind and code key on each side
    /// (including blocks paired already), equal local data length, same
    /// interface after own-number clearing, and not a single BE. Then the
    /// old interface-only match by number (including DB) if its donor is
    /// not taken by another pair. All direct pairs are fixed at once; no
    /// transitive search is made.
    pub(crate) fn new(upload: &[Block], donors: &[Block]) -> Self {
        let mut choices = BTreeMap::new();
        let mut used_donors = BTreeSet::new();

        // Exact first.
        for u in upload {
            let Some(ucode) = code_subblock(u) else {
                continue;
            };
            let Some((di, _)) = donors.iter().enumerate().find(|(_, d)| {
                if d.kind != u.kind || d.number != u.number {
                    return false;
                }
                let Some(dcode) = code_subblock(d) else {
                    return false;
                };
                !ucode.interface.is_empty()
                    && !dcode.interface.is_empty()
                    && same_interface(u.kind == BlockType::Db, u.number, ucode, dcode)
                    && !ucode.code.is_empty()
                    && !dcode.code.is_empty()
                    && ucode.code == dcode.code
            }) else {
                continue;
            };
            choices.insert(
                (u.kind, u.number),
                Choice {
                    donor: di,
                    kind: MatchKind::Exact,
                },
            );
            used_donors.insert(di);
        }

        // Moved FC/FB pairs.
        let upload_counts = code_counts(upload);
        let donor_counts = code_counts(donors);
        for u in upload {
            if choices.contains_key(&(u.kind, u.number)) {
                continue;
            }
            if !matches!(u.kind, BlockType::Fc | BlockType::Fb) {
                continue;
            }
            let Some(ucode) = code_subblock(u) else {
                continue;
            };
            if ucode.code.is_empty() || is_single_be(&ucode.code) {
                continue;
            }
            let key = (u.kind, ucode.code.clone());
            if upload_counts.get(&key) != Some(&1) || donor_counts.get(&key) != Some(&1) {
                continue;
            }
            let Some((di, d)) = donors.iter().enumerate().find(|(_, d)| {
                d.kind == u.kind && code_subblock(d).is_some_and(|dcode| dcode.code == ucode.code)
            }) else {
                continue;
            };
            if d.number == u.number || used_donors.contains(&di) {
                continue;
            }
            let Some(dcode) = code_subblock(d) else {
                continue;
            };
            if ucode.local_data_length != dcode.local_data_length {
                continue;
            }
            if interface_match(d, u) != InterfaceMatch::Same {
                continue;
            }
            choices.insert(
                (u.kind, u.number),
                Choice {
                    donor: di,
                    kind: MatchKind::Moved,
                },
            );
            used_donors.insert(di);
        }

        // Then the old interface-only match by number.
        for u in upload {
            if choices.contains_key(&(u.kind, u.number)) {
                continue;
            }
            let Some(ucode) = code_subblock(u) else {
                continue;
            };
            let is_db = u.kind == BlockType::Db;
            let Some((di, _)) = donors.iter().enumerate().find(|(di, d)| {
                !used_donors.contains(di)
                    && d.kind == u.kind
                    && d.number == u.number
                    && code_subblock(d)
                        .is_some_and(|dcode| same_interface(is_db, u.number, ucode, dcode))
            }) else {
                continue;
            };
            choices.insert(
                (u.kind, u.number),
                Choice {
                    donor: di,
                    kind: MatchKind::InterfaceOnly,
                },
            );
            used_donors.insert(di);
        }

        Self { choices }
    }

    pub(crate) fn choice(&self, kind: BlockType, number: u32) -> Option<Choice> {
        self.choices.get(&(kind, number)).copied()
    }

    /// The block keys (`FB54`) of both ends of every moved pair: their
    /// block symbols designate a role in the project and are not carried
    /// over or left at an old address.
    pub(crate) fn moved_block_names(&self, donors: &[Block]) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for (&(kind, number), choice) in &self.choices {
            if choice.kind != MatchKind::Moved {
                continue;
            }
            names.insert(format!("{kind}{number}"));
            if let Some(donor) = donors.get(choice.donor) {
                names.insert(format!("{}{}", donor.kind, donor.number));
            }
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::{InterfaceMatch, MatchKind, Selection, interface_match};
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};

    fn subblock(kind: u32, interface: &[u8], code: &[u8]) -> Subblock {
        Subblock {
            attributes: 0,
            password: 0,
            kind: SubblockKind::from_code(kind),
            instance_access: None,
            language: Language::Other(0),
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: Vec::new(),
            lengths: [code.len(), interface.len(), 0],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    fn block(kind: BlockType, number: u32, interface: &[u8], code: &[u8]) -> Block {
        let sub_kind = match kind {
            BlockType::Fb => 14,
            BlockType::Db => 10,
            _ => 12,
        };
        Block {
            problems: Vec::new(),
            id: String::new(),
            kind,
            number,
            language: Language::Other(0),
            family: Vec::new(),
            name: Vec::new(),
            author: Vec::new(),
            version: Vec::new(),
            subblocks: vec![subblock(sub_kind, interface, code)],
        }
    }

    /// An interface whose own number is stored in bytes 1..2 after the kind byte.
    fn iface(kind: u8, number: u16, tail: &[u8]) -> Vec<u8> {
        let mut bytes = vec![kind];
        bytes.extend_from_slice(&number.to_le_bytes());
        bytes.extend_from_slice(tail);
        bytes
    }

    /// A donor under another number: interface same after own-number clearing.
    fn fb(number: u32, code: &[u8], iface_tail: &[u8]) -> Block {
        block(
            BlockType::Fb,
            number,
            &iface(1, number as u16, iface_tail),
            code,
        )
    }

    #[test]
    fn an_exchange_names_each_upload_from_the_other_donor() {
        let upload = vec![fb(54, &[1, 2, 3], &[4, 0]), fb(57, &[4, 5, 6], &[4, 0])];
        let donors = vec![fb(54, &[4, 5, 6], &[4, 0]), fb(57, &[1, 2, 3], &[4, 0])];
        let selection = Selection::new(&upload, &donors);
        let u54 = selection.choice(BlockType::Fb, 54).unwrap();
        assert_eq!((u54.donor, u54.kind), (1, MatchKind::Moved));
        let u57 = selection.choice(BlockType::Fb, 57).unwrap();
        assert_eq!((u57.donor, u57.kind), (0, MatchKind::Moved));
    }

    #[test]
    fn exact_wins_even_with_a_twin_code_block() {
        // FB10 is exact under its own number; FB11 repeats its code, so
        // FB11 forms no moved pair with the donor duplicate.
        let upload = vec![fb(10, &[1, 2, 3], &[4, 0]), fb(11, &[1, 2, 3], &[4, 0])];
        let donors = vec![fb(10, &[1, 2, 3], &[4, 0])];
        let selection = Selection::new(&upload, &donors);
        let u10 = selection.choice(BlockType::Fb, 10).unwrap();
        assert_eq!((u10.donor, u10.kind), (0, MatchKind::Exact));
        assert!(selection.choice(BlockType::Fb, 11).is_none());
    }

    #[test]
    fn twins_on_both_sides_forbid_a_moved_pair() {
        let upload = vec![fb(10, &[1, 2, 3], &[4, 0]), fb(20, &[1, 2, 3], &[4, 0])];
        let donors = vec![fb(30, &[1, 2, 3], &[4, 0]), fb(40, &[1, 2, 3], &[4, 0])];
        let selection = Selection::new(&upload, &donors);
        assert!(selection.choice(BlockType::Fb, 10).is_none());
        assert!(selection.choice(BlockType::Fb, 20).is_none());
        // a twin with another interface still blocks the moved pair
        let donors = vec![fb(30, &[1, 2, 3], &[4, 0]), fb(40, &[1, 2, 3], &[5, 0])];
        assert!(
            Selection::new(&upload, &donors)
                .choice(BlockType::Fb, 10)
                .is_none()
        );
    }

    #[test]
    fn a_chain_pairs_directly_without_transitive_search() {
        // Upload U2 has D1's code, upload U3 has D2's code.
        let upload = vec![fb(2, &[1, 0, 1], &[4, 0]), fb(3, &[2, 0, 2], &[4, 0])];
        let donors = vec![fb(1, &[1, 0, 1], &[4, 0]), fb(2, &[2, 0, 2], &[4, 0])];
        let selection = Selection::new(&upload, &donors);
        let u2 = selection.choice(BlockType::Fb, 2).unwrap();
        assert_eq!((u2.donor, u2.kind), (0, MatchKind::Moved));
        let u3 = selection.choice(BlockType::Fb, 3).unwrap();
        assert_eq!((u3.donor, u3.kind), (1, MatchKind::Moved));
    }

    #[test]
    fn empty_code_and_a_single_be_form_no_moved_pair() {
        let upload = vec![fb(2, &[], &[4, 0]), fb(3, &[0x65, 0x00], &[4, 0])];
        let donors = vec![fb(1, &[], &[4, 0]), fb(4, &[0x65, 0x00], &[4, 0])];
        let selection = Selection::new(&upload, &donors);
        assert!(selection.choice(BlockType::Fb, 2).is_none());
        assert!(selection.choice(BlockType::Fb, 3).is_none());
    }

    #[test]
    fn different_local_data_or_interface_types_refuse_moved() {
        let mut udonor = fb(1, &[7, 8, 9], &[4, 0]);
        udonor.subblocks[0].local_data_length = 4;
        let upload = vec![fb(2, &[7, 8, 9], &[4, 0])];
        let donors = vec![udonor];
        assert!(
            Selection::new(&upload, &donors)
                .choice(BlockType::Fb, 2)
                .is_none()
        );
        // changed type byte in the interface tail
        let donors = vec![fb(1, &[7, 8, 9], &[5, 0])];
        assert!(
            Selection::new(&upload, &donors)
                .choice(BlockType::Fb, 2)
                .is_none()
        );
    }

    #[test]
    fn own_number_and_pad_are_excused_but_a_reference_is_not() {
        // odd-length payload with one trailing pad byte: pad differs only
        let record = |number: u16, pad: u8| {
            let mut bytes = vec![1];
            bytes.extend_from_slice(&number.to_le_bytes());
            bytes.extend_from_slice(&[2, 0, 0, 0, 5, 1, pad]);
            bytes
        };
        let upload = [block(BlockType::Fc, 54, &record(54, 0), &[1, 2, 3])];
        let donors = [block(BlockType::Fc, 57, &record(57, 9), &[1, 2, 3])];
        assert_eq!(
            interface_match(&donors[0], &upload[0]),
            InterfaceMatch::Same
        );
        // bytes 1..2 differ only because of each side's own number
        let upload = vec![fb(54, &[1, 2, 3], &[4, 0])];
        let donors = vec![fb(57, &[1, 2, 3], &[4, 0])];
        assert_eq!(
            interface_match(&donors[0], &upload[0]),
            InterfaceMatch::Same
        );
        assert!(
            Selection::new(&upload, &donors)
                .choice(BlockType::Fb, 54)
                .is_some()
        );
        // a reference inside the interface is not cleared
        let mut changed = iface(1, 57, &[4, 0]);
        changed[3] = 9;
        let donors = [block(BlockType::Fb, 57, &changed, &[1, 2, 3])];
        assert_eq!(
            interface_match(&donors[0], &upload[0]),
            InterfaceMatch::Differs
        );
    }

    #[test]
    fn only_fc_and_fb_blocks_form_moved_pairs() {
        for kind in [BlockType::Ob, BlockType::Db] {
            let upload = [block(kind, 2, &iface(1, 2, &[4, 0]), &[1, 2, 3])];
            let donors = [block(kind, 3, &iface(1, 3, &[4, 0]), &[1, 2, 3])];
            assert!(
                Selection::new(&upload, &donors).choice(kind, 2).is_none(),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn a_taken_donor_names_no_one_else_by_number() {
        // D57 moves to U54; U57 cannot also borrow D57 by interface-only,
        // even when its interface matches D57, and no donor is left at 57.
        let upload = vec![fb(54, &[1, 2, 3], &[4, 0]), fb(57, &[9, 9, 9], &[4, 0])];
        let donors = vec![fb(57, &[1, 2, 3], &[4, 0])];
        let selection = Selection::new(&upload, &donors);
        let u54 = selection.choice(BlockType::Fb, 54).unwrap();
        assert_eq!((u54.donor, u54.kind), (0, MatchKind::Moved));
        assert!(selection.choice(BlockType::Fb, 57).is_none());
        assert_eq!(
            selection.moved_block_names(&donors),
            ["FB54".to_string(), "FB57".to_string()].into()
        );
    }
}
