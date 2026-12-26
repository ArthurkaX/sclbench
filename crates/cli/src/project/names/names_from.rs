//! Names for an upload folder from an offline one. Uploaded code has lost
//! declaration and label names; the offline block is authoritative when its
//! interface and code match, while its declaration can still name a matching
//! interface when code differs (docs/DESIGN.md, "Offline against upload").

use super::super::core::{
    interfaces::udt_declaration_texts,
    subblocks::{code_subblock, declaration_text, declaration_text_subblock, info_subblock},
};
use super::interface_diff::same_interface;
use super::matching::{MatchKind, Selection};
use super::moved;
use super::offline_names::UsedPair;
use sclbench_mc7::{DbOrigin, db_origin};
use sclbench_s7p::{Block, BlockType, Subblock};
use std::collections::{BTreeMap, BTreeSet};

/// Blocks that took donor names, and the moved pairs that named them.
pub(crate) struct Borrowed {
    pub count: usize,
    #[cfg(test)]
    pub pairs: Vec<UsedPair>,
}

/// Restores names from the donor the one [`Selection`] chooses: same-number
/// exact or interface-only pairs keep the old text copy, moved FC/FB pairs
/// lay only names over the upload's own interface. Returns how many blocks
/// took names.
pub fn borrow_names(blocks: &mut [Block], donors: &[Block]) -> usize {
    borrow(blocks, donors).count
}

/// Blocks that took donor names from several donors, the moved pairs
/// with the donor index that chose each, and any donor skipped because a
/// referenced UDT differed from an earlier donor's merged UDT.
pub(crate) struct BorrowedMany {
    pub counts: Vec<usize>,
    pub pairs: Vec<(UsedPair, usize)>,
    pub notes: Vec<(String, usize, u16, usize)>,
}

/// [`borrow_names`] with the used moved pairs for the pair lines.
#[cfg(test)]
pub(crate) fn borrow_names_used(blocks: &mut [Block], donors: &[Block]) -> Borrowed {
    borrow(blocks, donors)
}

/// Restores names from several donor folders using the same per-block choice
/// rule as `sclbench names-from` (`several::choose_block_donors`): Exact beats
/// Moved beats InterfaceOnly, earlier donor wins a tie, and an instance DB
/// follows the donor chosen for its FB when that donor also matches the DB.
pub(crate) fn borrow_many_used(blocks: &mut [Block], donors: &[Vec<Block>]) -> BorrowedMany {
    if donors.is_empty() {
        return BorrowedMany {
            counts: Vec::new(),
            pairs: Vec::new(),
            notes: Vec::new(),
        };
    }
    let selections: Vec<Selection> = donors.iter().map(|d| Selection::new(blocks, d)).collect();
    let donor_udts: Vec<_> = donors.iter().map(|d| udt_declaration_texts(d)).collect();
    let own_udts = udt_declaration_texts(blocks);
    let mut merged_udts = own_udts.clone();
    let mut udt_owner: BTreeMap<u16, usize> = BTreeMap::new();
    for (di, udts) in donor_udts.iter().enumerate() {
        for (num, text) in udts {
            if !merged_udts.contains_key(num) {
                merged_udts.insert(*num, text.clone());
                udt_owner.insert(*num, di);
            }
        }
    }
    let moved_fbs: Vec<BTreeSet<u32>> = donors
        .iter()
        .zip(&selections)
        .map(|(donor_blocks, selection)| moved_fbs_of(blocks, donor_blocks, selection))
        .collect();
    let owners = super::several::instance_owners(blocks);
    let block_meta: std::collections::BTreeMap<String, usize> = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (format!("{}{}", b.kind, b.number), i))
        .collect();
    let keys: Vec<String> = blocks
        .iter()
        .map(|b| format!("{}{}", b.kind, b.number))
        .collect();
    let udt_conflicts = std::cell::RefCell::new(BTreeMap::<(String, usize), (u16, usize)>::new());
    let choices = super::several::choose_block_donors(&keys, &owners, donors.len(), |di, key| {
        let bi = *block_meta.get(key)?;
        let block = &blocks[bi];
        if declaration_text_subblock(block).is_some() {
            return None;
        }
        if is_db_of_moved_fb(block, &moved_fbs[di]) {
            return None;
        }
        let choice = selections[di].choice(block.kind, block.number)?;
        let donor = donors[di].get(choice.donor)?;
        if choice.kind != MatchKind::Moved && declaration_text_subblock(donor).is_none() {
            return None;
        }
        if choice.kind != MatchKind::Moved
            && code_subblock(block).is_none_or(|c| c.interface.is_empty())
        {
            return None;
        }
        if choice.kind == MatchKind::Moved
            && (code_subblock(block).is_none() || code_subblock(donor).is_none())
        {
            return None;
        }
        if let Some(donor_text) = declaration_text(donor)
            && let Some(conflict) = udt_conflict(
                &donor_text,
                di,
                &donor_udts,
                &own_udts,
                &merged_udts,
                &udt_owner,
            )
        {
            udt_conflicts
                .borrow_mut()
                .entry((key.to_owned(), di))
                .or_insert(conflict);
            return None;
        }
        Some(choice.kind)
    });
    let notes: Vec<(String, usize, u16, usize)> = udt_conflicts
        .into_inner()
        .into_iter()
        .map(|((block, di), (udt, owner))| (block, di, udt, owner))
        .collect();

    // An instance DB whose FB's CHOSEN donor is Moved takes no donor text from
    // anyone: it takes its names through its upload FB after the overlay.
    let moved_fb_keys: BTreeSet<String> = choices
        .iter()
        .filter(|(key, (_, kind))| key.starts_with("FB") && *kind == MatchKind::Moved)
        .map(|(key, _)| key.clone())
        .collect();

    let mut counts = vec![0usize; donors.len()];
    let mut pairs = Vec::new();
    for block in blocks.iter_mut() {
        let key = format!("{}{}", block.kind, block.number);
        if block.kind == BlockType::Db
            && let Some(&fb) = owners.get(&key)
            && moved_fb_keys.contains(&format!("FB{fb}"))
        {
            continue;
        }
        let Some(&(di, _)) = choices.get(&key) else {
            continue;
        };
        let Some(choice) = selections[di].choice(block.kind, block.number) else {
            continue;
        };
        let Some(donor) = donors[di].get(choice.donor) else {
            continue;
        };
        if choice.kind == MatchKind::Moved {
            let Some(layer) = moved::names(block, donor, &donor_udts[di]) else {
                continue;
            };
            let Some(text) = moved::text(block, &layer) else {
                continue;
            };
            let Some(sub) = moved::text_subblock(block, &text) else {
                continue;
            };
            if let Some(info) = moved::info(block, donor) {
                block.subblocks.push(info);
            }
            block.subblocks.push(sub);
            counts[di] += 1;
            pairs.push((
                UsedPair {
                    block: key,
                    donor: format!("{}{}", donor.kind, donor.number),
                    kind: choice.kind.key(),
                    detail: choice.kind.detail(),
                },
                di,
            ));
        } else if borrow_chosen(block, donor) {
            counts[di] += 1;
        }
    }
    pairs.sort_by(|(a, _), (b, _)| a.block.cmp(&b.block));
    BorrowedMany {
        counts,
        pairs,
        notes,
    }
}

/// Returns the first conflicting `(udt_number, owner_donor_index)` when
/// `donor_text` transitively references a `UDT n` whose text in the merged
/// map comes from another donor and differs from `donor_udts[di]`.
/// Target's own UDTs override everything, matching single-donor behavior.
fn udt_conflict(
    donor_text: &str,
    di: usize,
    donor_udts: &[std::collections::BTreeMap<u16, String>],
    own_udts: &std::collections::BTreeMap<u16, String>,
    merged_udts: &std::collections::BTreeMap<u16, String>,
    udt_owner: &std::collections::BTreeMap<u16, usize>,
) -> Option<(u16, usize)> {
    for num in referenced_udts(donor_text, &donor_udts[di]) {
        if own_udts.contains_key(&num) {
            continue;
        }
        let Some(&owner) = udt_owner.get(&num) else {
            continue;
        };
        if owner == di {
            continue;
        }
        if donor_udts[di].get(&num) != merged_udts.get(&num) {
            return Some((num, owner));
        }
    }
    None
}

fn referenced_udts(
    text: &str,
    donor_udts: &std::collections::BTreeMap<u16, String>,
) -> BTreeSet<u16> {
    let mut found = BTreeSet::new();
    let mut stack = vec![text];
    while let Some(cur) = stack.pop() {
        for num in direct_udt_refs(cur) {
            if found.insert(num)
                && let Some(nested) = donor_udts.get(&num)
            {
                stack.push(nested.as_str());
            }
        }
    }
    found
}

fn direct_udt_refs(text: &str) -> Vec<u16> {
    let bytes = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if (i == 0 || !is_word(bytes[i - 1]))
            && bytes[i].eq_ignore_ascii_case(&b'U')
            && bytes[i + 1].eq_ignore_ascii_case(&b'D')
            && bytes[i + 2].eq_ignore_ascii_case(&b'T')
        {
            let mut j = i + 3;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > start && (j == bytes.len() || !is_word(bytes[j])) {
                if let Ok(n) = text[start..j].parse::<u16>() {
                    out.push(n);
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn moved_fbs_of(blocks: &[Block], donors: &[Block], selection: &Selection) -> BTreeSet<u32> {
    let mut moved_fbs: BTreeSet<u32> = BTreeSet::new();
    for block in blocks.iter().filter(|b| b.kind == BlockType::Fb) {
        let Some(choice) = selection.choice(block.kind, block.number) else {
            continue;
        };
        if choice.kind == MatchKind::Moved {
            moved_fbs.insert(block.number);
        }
    }
    for (index, donor) in donors.iter().enumerate() {
        if donor.kind == BlockType::Fb
            && blocks.iter().any(|b| {
                b.kind == BlockType::Fb
                    && selection
                        .choice(b.kind, b.number)
                        .is_some_and(|c| c.kind == MatchKind::Moved && c.donor == index)
            })
        {
            moved_fbs.insert(u32::from(u16::try_from(donor.number).unwrap_or(u16::MAX)));
        }
    }
    moved_fbs
}

fn is_db_of_moved_fb(block: &Block, moved_fbs: &BTreeSet<u32>) -> bool {
    block.kind == BlockType::Db
        && code_subblock(block).is_some_and(|code| {
            matches!(
                db_origin(&code.interface),
                Some(DbOrigin::Fb(fb)) if moved_fbs.contains(&u32::from(fb))
            )
        })
}

fn borrow(blocks: &mut [Block], donors: &[Block]) -> Borrowed {
    let many = borrow_many_used(blocks, std::slice::from_ref(&donors.to_vec()));
    Borrowed {
        count: many.counts.first().copied().unwrap_or(0),
        #[cfg(test)]
        pairs: many.pairs.into_iter().map(|(pair, _)| pair).collect(),
    }
}

/// The old same-number borrow for a donor `Selection` has chosen: copy its
/// declaration text; with equal nonempty code also its info subblock, and
/// otherwise clear the editor record from the copied text.
fn borrow_chosen(block: &mut Block, donor: &Block) -> bool {
    let (Some(code), Some(donor_code)) = (code_subblock(block), code_subblock(donor)) else {
        return false;
    };
    if code.interface.is_empty() {
        return false;
    }
    let Some(mut text) = declaration_text_subblock(donor).cloned() else {
        return false;
    };
    let same_code = !code.code.is_empty() && code.code == donor_code.code;
    if same_code {
        if info_subblock(block).is_none()
            && let Some(info) = info_subblock(donor)
        {
            block.subblocks.push(info.clone());
        }
    } else {
        text.extra.clear();
        text.lengths[2] = 0;
    }
    block.subblocks.push(text);
    true
}

/// The blocks `pick` selects named as their donors are, in place of their
/// own declaration texts, where the interfaces are equal: a merge build,
/// whose merged project holds the donor's block (or one compiled against
/// it), so the SCL written for it must use the donor's names. Returns the
/// names (`FB10`) of the blocks that took them.
pub fn lend_names(
    blocks: &mut [Block],
    donors: &[Block],
    pick: impl Fn(&Block) -> bool,
) -> Vec<String> {
    let mut lent = Vec::new();
    for block in blocks.iter_mut().filter(|block| pick(block)) {
        if donor_for(block, donors).is_none() {
            continue;
        }
        if let Some(own) = declaration_text_subblock(block).map(|s| s.kind) {
            block.subblocks.retain(|s| s.kind != own);
        }
        if borrow_one(block, donors) {
            lent.push(format!("{}{}", block.kind, block.number));
        }
    }
    lent
}

/// `block` takes its donor's declaration text (and with equal code its
/// labels); false when no donor names it.
fn borrow_one(block: &mut Block, donors: &[Block]) -> bool {
    let Some(Donor {
        block: donor,
        same_code,
        mut text,
    }) = donor_for(block, donors)
    else {
        return false;
    };
    if same_code {
        if info_subblock(block).is_none()
            && let Some(info) = info_subblock(donor)
        {
            block.subblocks.push(info.clone());
        }
    } else {
        text.extra.clear();
        text.lengths[2] = 0;
    }
    block.subblocks.push(text);
    true
}

/// The offline block that may name an upload block.
struct Donor<'a> {
    block: &'a Block,
    /// The code bytes are equal too, so labels and the editor record apply.
    same_code: bool,
    /// A copy of the donor's declaration text.
    text: Subblock,
}

fn donor_for<'a>(block: &Block, donors: &'a [Block]) -> Option<Donor<'a>> {
    let code = code_subblock(block)?;
    if code.interface.is_empty() {
        return None;
    }
    let donor = donors
        .iter()
        .find(|donor| donor.kind == block.kind && donor.number == block.number)?;
    let donor_code = code_subblock(donor)?;
    let is_db = block.kind == BlockType::Db;
    if !same_interface(is_db, block.number, code, donor_code) {
        return None;
    }
    let same_code = !code.code.is_empty() && code.code == donor_code.code;
    Some(Donor {
        block: donor,
        same_code,
        text: declaration_text_subblock(donor)?.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::{borrow_names, borrow_names_used, lend_names};
    use crate::project::core::interfaces::udt_declaration_texts;
    use crate::project::core::subblocks::{
        code_subblock, declaration_text, editor_record, info_subblock,
    };
    use crate::project::names::{moved, offline_names};
    use crate::symbols::SymbolTable;
    use sclbench_mc7::{Interface, NetworkTable};
    use sclbench_s7p::{Block, BlockType, Language, Subblock, SubblockKind};
    use std::collections::BTreeMap;

    fn subblock(kind: u32, interface: &[u8], code: &[u8], extra: &[u8]) -> Subblock {
        Subblock {
            attributes: 0,
            password: 0,

            kind: SubblockKind::from_code(kind),
            instance_access: None,
            language: Language::Other(0),
            code: code.to_vec(),
            interface: interface.to_vec(),
            extra: extra.to_vec(),
            lengths: [code.len(), interface.len(), extra.len()],
            local_data_length: 0,
            timestamp1: Vec::new(),
            timestamp2: Vec::new(),
            author: Vec::new(),
            family: Vec::new(),
            name: Vec::new(),
            version: Vec::new(),
        }
    }

    fn block(kind: BlockType, number: u32, subblocks: Vec<Subblock>) -> Block {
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
            subblocks,
        }
    }

    /// A code block's SSBPART list: five simple declarations.
    const SIMPLE: &[u8] = &[5, 1, 4, 1, 1, 2, 4, 4, 5, 5];

    fn ssb(number: u32, entries: &[u8]) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend_from_slice(&(number as u16).to_le_bytes());
        bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(entries);
        bytes
    }

    fn fb_plain(number: u32, code: &[u8]) -> Block {
        block(
            BlockType::Fb,
            number,
            vec![subblock(14, &ssb(number, SIMPLE), code, &[])],
        )
    }

    fn fb_named(number: u32, code: &[u8], text: &str) -> Block {
        let mut block = fb_plain(number, code);
        block.subblocks.push(subblock(4, &[], text.as_bytes(), &[]));
        block
    }

    /// A declaration text with all five sections of [`SIMPLE`].
    fn names_a() -> &'static str {
        "VAR_INPUT\r\n  Count : INT := 7; // donor\r\n  Length : WORD;\r\nEND_VAR\r\n\
         VAR_OUTPUT\r\n  Ready : BOOL;\r\nEND_VAR\r\n\
         VAR\r\n  State : WORD;\r\nEND_VAR\r\n\
         VAR_TEMP\r\n  Scratch : INT;\r\nEND_VAR"
    }

    fn names_b() -> &'static str {
        "VAR_INPUT\r\n  Start : INT;\r\n  Stop : WORD;\r\nEND_VAR\r\n\
         VAR_OUTPUT\r\n  Done : BOOL;\r\nEND_VAR\r\n\
         VAR\r\n  Mode : WORD;\r\nEND_VAR\r\n\
         VAR_TEMP\r\n  Local : INT;\r\nEND_VAR"
    }

    fn declaration_names(block: &Block) -> Vec<String> {
        let text = declaration_text(block).expect("text");
        let code = code_subblock(block).unwrap();
        let mut interface = Interface::from_ssbpart(&code.interface);
        interface.apply_declaration_text(&text);
        interface
            .declarations()
            .iter()
            .map(|d| d.name.clone())
            .collect()
    }

    /// A moved pair lays the donor's names over the upload's own interface:
    /// no donor initial value, comment or header crosses, and the pair is
    /// reported for the pair line.
    #[test]
    fn a_moved_pair_overlays_names_on_the_upload_interface() {
        let mut upload = vec![fb_plain(54, &[1, 2, 3])];
        upload[0].name = b"UPLOAD".to_vec();
        upload[0].family = b"UF".to_vec();
        let mut donor = fb_named(57, &[1, 2, 3], names_a());
        donor.name = b"DONOR".to_vec();
        donor.family = b"DF".to_vec();
        donor.author = b"DA".to_vec();
        let used = borrow_names_used(&mut upload, &[donor]);
        assert_eq!(used.count, 1);
        assert_eq!(used.pairs.len(), 1);
        assert_eq!(
            (
                used.pairs[0].block.as_str(),
                used.pairs[0].donor.as_str(),
                used.pairs[0].kind,
                used.pairs[0].detail
            ),
            ("FB54", "FB57", "moved", "code and interface equal")
        );
        assert_eq!(
            declaration_names(&upload[0]),
            ["Count", "Length", "Ready", "State", "Scratch"]
        );
        let text = declaration_text(&upload[0]).unwrap();
        assert!(!text.contains(":="), "{text}");
        assert!(!text.contains("//"), "{text}");
        assert_eq!(upload[0].name, b"UPLOAD");
        assert_eq!(upload[0].family, b"UF");
        assert!(upload[0].author.is_empty());
        let added = upload[0]
            .subblocks
            .iter()
            .find(|s| s.kind == SubblockKind::FbText)
            .unwrap();
        assert!(added.extra.is_empty());
        assert!(added.author.is_empty());
    }

    #[test]
    fn an_exchange_names_both_upload_blocks_from_the_other_donor() {
        let mut upload = vec![fb_plain(54, &[1, 2, 3]), fb_plain(57, &[4, 5, 6])];
        let donors = vec![
            fb_named(54, &[4, 5, 6], names_b()),
            fb_named(57, &[1, 2, 3], names_a()),
        ];
        let used = borrow_names_used(&mut upload, &donors);
        assert_eq!(used.count, 2);
        let lines: Vec<_> = used
            .pairs
            .iter()
            .map(|p| (p.block.as_str(), p.donor.as_str()))
            .collect();
        assert_eq!(lines, [("FB54", "FB57"), ("FB57", "FB54")]);
        assert_eq!(
            declaration_names(&upload[0]).first().map(String::as_str),
            Some("Count")
        );
        assert_eq!(
            declaration_names(&upload[1]).first().map(String::as_str),
            Some("Start")
        );
    }

    #[test]
    fn a_direct_chain_pairs_each_upload_with_its_own_donor() {
        let mut upload = vec![fb_plain(2, &[1, 0, 1]), fb_plain(3, &[2, 0, 2])];
        let donors = vec![
            fb_named(1, &[1, 0, 1], names_a()),
            fb_named(2, &[2, 0, 2], names_b()),
        ];
        let used = borrow_names_used(&mut upload, &donors);
        assert_eq!(used.count, 2);
        let lines: Vec<_> = used
            .pairs
            .iter()
            .map(|p| (p.block.as_str(), p.donor.as_str()))
            .collect();
        assert_eq!(lines, [("FB2", "FB1"), ("FB3", "FB2")]);
    }

    #[test]
    fn moved_labels_cross_only_with_an_equal_network_and_a_matching_stamp() {
        let network = [1u8, 0, 8, 0, 1, 0, 1, 0];
        let labels = [1u8, 0, 8, 0, 1, 0, b'L', b'a', b'b', 0, 0xAA];
        let with_info = |info_stamp: [u8; 3]| {
            let mut block = block(
                BlockType::Fb,
                57,
                vec![
                    subblock(14, &ssb(57, SIMPLE), &[1, 2, 3], &network),
                    subblock(4, &[], names_a().as_bytes(), &[]),
                ],
            );
            block.subblocks[0].timestamp1 = vec![1, 2, 3];
            let mut info = subblock(18, &[], &[], &labels);
            info.timestamp1 = info_stamp.to_vec();
            block.subblocks.push(info);
            block
        };
        let mut upload = vec![fb_plain(54, &[1, 2, 3])];
        upload[0].subblocks[0].extra = network.to_vec();
        upload[0].subblocks[0].timestamp1 = vec![1, 2, 3];
        let donor = with_info([1, 2, 3]);
        assert_eq!(borrow_names(&mut upload, &[donor]), 1);
        let info = info_subblock(&upload[0]).expect("info");
        assert_eq!(NetworkTable::label_names(&info.extra), ["Lab"]);
        assert!(!info.extra.contains(&0xAA), "{:?}", info.extra);
        assert!(editor_record(&upload[0]).is_none());

        // A stale donor info stamp gives no labels; the names still cross.
        let mut stale = vec![fb_plain(54, &[1, 2, 3])];
        stale[0].subblocks[0].extra = network.to_vec();
        stale[0].subblocks[0].timestamp1 = vec![1, 2, 3];
        assert_eq!(borrow_names(&mut stale, &[with_info([9, 9, 9])]), 1);
        assert!(info_subblock(&stale[0]).is_none());
        assert!(!declaration_text(&stale[0]).unwrap().is_empty());
    }

    #[test]
    fn a_udt_names_are_expanded_in_the_donor_context_and_compared() {
        let entries = [5, 1, 0x11, 1, 2, 5, 1, 1, 1];
        let udt_text = |body: &str| {
            block(
                BlockType::Udt,
                5,
                vec![subblock(1, &[], body.as_bytes(), &[])],
            )
        };
        let text = "VAR_INPUT\r\n  value : INT;\r\n  point : UDT 5;\r\nEND_VAR";
        let upload_at = |number: u32| {
            let code = [7u8, 8, 9];
            let mut upload = vec![block(
                BlockType::Fb,
                number,
                vec![subblock(14, &ssb(number, &entries), &code, &[])],
            )];
            upload[0].subblocks[0].timestamp1 = vec![1];
            upload
        };
        let donor_at = |udt: &str| {
            let mut donor = block(
                BlockType::Fb,
                57,
                vec![
                    subblock(14, &ssb(57, &entries), &[7, 8, 9], &[]),
                    subblock(4, &[], text.as_bytes(), &[]),
                ],
            );
            donor.subblocks[0].timestamp1 = vec![1];
            vec![donor, udt_text(udt)]
        };
        let mut upload = upload_at(54);
        let donors = donor_at("STRUCT\r\n  x : INT;\r\n  y : BOOL;\r\nEND_STRUCT;");
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        let names = declaration_names(&upload[0]);
        assert_eq!(names[..2], ["value", "point"]);
        let out = declaration_text(&upload[0]).unwrap();
        assert!(
            out.contains("x : INT;") && out.contains("y : BOOL;"),
            "{out}"
        );

        // A conflicting UDT shape keeps the fields positional: the scalar
        // still takes its name, the STRUCT keeps its positional root.
        let mut conflict = upload_at(54);
        let donors = donor_at("STRUCT\r\n  x : BOOL;\r\n  y : INT;\r\nEND_STRUCT;");
        assert_eq!(borrow_names(&mut conflict, &donors), 1);
        let names = declaration_names(&conflict[0]);
        assert_eq!(names[0], "value");
        assert_eq!(names[1], "IN1");
        let out = declaration_text(&conflict[0]).unwrap();
        assert!(!out.contains("x :") && !out.contains("y :"), "{out}");
        assert!(out.contains("value : INT;"), "{out}");
    }

    #[test]
    fn an_fc_return_stays_positional_when_the_donor_text_omits_it() {
        let entries = [5, 6, 5, 1];
        let mut upload = vec![block(
            BlockType::Fc,
            2,
            vec![subblock(12, &ssb(2, &entries), &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            7,
            vec![
                subblock(12, &ssb(7, &entries), &[1, 2, 3], &[]),
                subblock(5, &[], b"VAR_INPUT\r\n  x : INT;\r\nEND_VAR", &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        let names = declaration_names(&upload[0]);
        assert_eq!(names, ["RET_VAL", "x"]);
        let out = declaration_text(&upload[0]).unwrap();
        assert!(out.contains("x : INT;"), "{out}");
        assert!(out.contains("RET_VAL : INT;"), "{out}");
    }

    #[test]
    fn a_multi_instance_root_takes_the_donor_name_and_keeps_the_upload_number() {
        let entries = [0x15, 0xBB, 0x01, 0x11, 0x04, 0x02, 0x05, 0x04, 0x05, 0x04];
        let mut upload = vec![block(
            BlockType::Fb,
            54,
            vec![subblock(14, &ssb(54, &entries), &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fb,
            57,
            vec![
                subblock(14, &ssb(57, &entries), &[1, 2, 3], &[]),
                subblock(4, &[], b"VAR\r\n  Worker : FB 443;\r\nEND_VAR", &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        let out = declaration_text(&upload[0]).unwrap();
        assert!(out.contains("Worker : FB 443;"), "{out}");
        assert!(!out.contains("STAT0"), "{out}");
    }

    #[test]
    fn an_instance_db_of_a_moved_fb_keeps_no_donor_text() {
        let db_entries = [0x11, 4, 2, 5, 4, 5, 4];
        let db = |number: u32, fb: u32, text: Option<&str>| {
            let mut interface = vec![0x0a, fb as u8, (fb >> 8) as u8];
            interface.extend_from_slice(&(db_entries.len() as u16).to_le_bytes());
            interface.extend_from_slice(&[0, 0]);
            interface.extend_from_slice(&db_entries);
            let mut subs = vec![subblock(10, &interface, &[0; 4], &[])];
            if let Some(text) = text {
                subs.push(subblock(6, &[], text.as_bytes(), &[]));
            }
            block(BlockType::Db, number, subs)
        };
        let mut upload = vec![fb_plain(2, &[1, 2, 3]), db(10, 2, None)];
        let donors = vec![
            fb_named(1, &[1, 2, 3], names_a()),
            db(10, 1, Some("VAR\r\n  wrong : INT;\r\nEND_VAR")),
        ];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert!(declaration_text(&upload[1]).is_none());
        assert_eq!(
            declaration_names(&upload[0]).first().map(String::as_str),
            Some("Count")
        );
    }

    #[test]
    fn a_moved_block_with_its_own_text_keeps_it() {
        let own = names_b();
        let mut upload = vec![fb_named(54, &[1, 2, 3], own)];
        let donors = vec![fb_named(57, &[1, 2, 3], names_a())];
        assert_eq!(borrow_names(&mut upload, &donors), 0);
        assert_eq!(declaration_text(&upload[0]).as_deref(), Some(own));
    }

    /// A global DB with one BOOL (type code 1) and one INT (5).
    const TWO: &[u8] = &[1, 0, 0, 2, 0, 0, 0, 1, 1, 5, 1];
    const TEXT: &[u8] = b"STRUCT\r\n flag : BOOL;\r\n count : INT;\r\nEND_STRUCT;";

    #[test]
    fn an_upload_block_takes_the_offline_text_only_for_an_equal_interface() {
        let mut upload = vec![
            block(BlockType::Db, 1, vec![subblock(10, TWO, &[0; 4], &[])]),
            block(
                BlockType::Db,
                2,
                vec![subblock(10, &[1, 0, 0, 1, 0, 0, 0, 1, 1], &[0; 2], &[])],
            ),
            block(BlockType::Db, 3, vec![subblock(10, TWO, &[0; 4], &[])]),
        ];
        let offline = vec![
            block(
                BlockType::Db,
                1,
                vec![
                    subblock(10, TWO, &[0; 4], &[]),
                    subblock(6, &[], TEXT, &[7; 40]),
                ],
            ),
            block(
                BlockType::Db,
                2,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
        ];
        assert_eq!(borrow_names(&mut upload, &offline), 1);
        assert_eq!(
            declaration_text(&upload[0]).as_deref(),
            Some(std::str::from_utf8(TEXT).unwrap())
        );
        assert!(editor_record(&upload[0]).is_none());
        // DB 2 changed its interface, DB 3 has no offline counterpart.
        assert_eq!(declaration_text(&upload[1]), None);
        assert_eq!(declaration_text(&upload[2]), None);
    }

    /// The pad byte after an odd-length record is filler: an upload and a
    /// compile of the same FC differ there (verify's `SSBPART-pad`).
    #[test]
    fn a_pad_byte_difference_still_matches_an_fc_interface() {
        let record = |pad: u8| [1, 0, 0, 2, 0, 0, 0, 1, 5, pad];
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, &record(0), &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, &record(9), &[1, 2, 3], &[]),
                subblock(5, &[], TEXT, &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        // A changed member is no pad.
        let mut other = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, &[1, 0, 0, 2, 0, 0, 0, 1, 6, 0], &[1], &[])],
        )];
        assert_eq!(borrow_names(&mut other, &donors), 0);
    }

    /// A DB is matched by its decoded members, not by record bytes.
    #[test]
    fn a_db_with_the_same_decoded_layout_matches() {
        // STRUCT (STRUCT (BOOL)), INT as the interface list of a DB; one
        // record has a trailing filler byte the other lacks.
        let nested = [
            5, 1, 0, 13, 0, 0, 0, 0x11, 4, 2, 0x11, 4, 1, 0x11, 4, 1, 1, 4, 5, 4,
        ];
        let mut longer = nested.to_vec();
        longer.push(0xAA);
        let mut upload = vec![block(
            BlockType::Db,
            1,
            vec![subblock(10, &longer, &[0; 4], &[])],
        )];
        let donors = vec![block(
            BlockType::Db,
            1,
            vec![
                subblock(10, &nested, &[0; 4], &[]),
                subblock(6, &[], TEXT, &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
    }

    #[test]
    fn a_lent_name_replaces_the_own_text_only_for_an_equal_interface() {
        let own = b"STRUCT\r\n a : BOOL;\r\n b : INT;\r\nEND_STRUCT;";
        let mut blocks = vec![
            block(
                BlockType::Db,
                1,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], own, &[])],
            ),
            block(BlockType::Db, 2, vec![subblock(10, TWO, &[0; 4], &[])]),
            block(
                BlockType::Db,
                3,
                vec![subblock(10, &[1, 0, 0, 1, 0, 0, 0, 1, 1], &[0; 2], &[])],
            ),
        ];
        let donors = vec![
            block(
                BlockType::Db,
                1,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
            block(
                BlockType::Db,
                2,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
            block(
                BlockType::Db,
                3,
                vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
            ),
        ];
        // DB 2 is not picked; DB 3 has another interface.
        let lent = lend_names(&mut blocks, &donors, |b| b.number != 2);
        assert_eq!(lent, ["DB1"]);
        let texts: Vec<_> = blocks.iter().map(declaration_text).collect();
        assert_eq!(
            texts[0].as_deref(),
            Some(std::str::from_utf8(TEXT).unwrap())
        );
        assert_eq!(
            blocks[0]
                .subblocks
                .iter()
                .filter(|s| s.kind == SubblockKind::DbText)
                .count(),
            1
        );
        assert_eq!(texts[1], None);
        assert_eq!(texts[2], None);
    }

    #[test]
    fn a_block_with_its_own_text_keeps_it() {
        let own = b"STRUCT\r\n a : BOOL;\r\n b : INT;\r\nEND_STRUCT;";
        let mut blocks = vec![block(
            BlockType::Db,
            1,
            vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], own, &[])],
        )];
        let donors = vec![block(
            BlockType::Db,
            1,
            vec![subblock(10, TWO, &[0; 4], &[]), subblock(6, &[], TEXT, &[])],
        )];
        assert_eq!(borrow_names(&mut blocks, &donors), 0);
        assert_eq!(
            declaration_text(&blocks[0]).as_deref(),
            Some(std::str::from_utf8(own).unwrap())
        );
    }

    #[test]
    fn equal_code_carries_info_labels_and_editor_record() {
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, TWO, &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, TWO, &[1, 2, 3], &[]),
                subblock(19, &[], &[], &[9, 8]),
                subblock(5, &[], TEXT, &[7; 40]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert_eq!(info_subblock(&upload[0]).unwrap().extra, [9, 8]);
        assert_eq!(
            upload[0]
                .subblocks
                .iter()
                .find(|s| s.kind == SubblockKind::FcText)
                .unwrap()
                .extra,
            [7; 40]
        );
    }

    #[test]
    fn different_code_keeps_only_interface_text_without_editor_record() {
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, TWO, &[1, 2, 3], &[])],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, TWO, &[1, 2, 4], &[]),
                subblock(19, &[], &[], &[9, 8]),
                subblock(5, &[], TEXT, &[7; 40]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert!(info_subblock(&upload[0]).is_none());
        assert!(editor_record(&upload[0]).is_none());
        let text = upload[0]
            .subblocks
            .iter()
            .find(|s| s.kind == SubblockKind::FcText)
            .unwrap();
        assert!(text.extra.is_empty());
        assert_eq!(text.lengths[2], 0);
    }

    /// Slice 2 names a moved pair in borrow_names, but the merge path
    /// (`lend_names`) stays strictly by number and leaves the upload's own
    /// text alone.
    #[test]
    fn a_moved_donor_names_in_borrow_but_not_in_merge() {
        let own = names_b();
        let mut upload = vec![fb_plain(2, &[1, 2, 3])];
        let donors = vec![fb_named(3, &[1, 2, 3], names_a())];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert!(declaration_text(&upload[0]).is_some());
        let mut own_blocks = vec![fb_named(2, &[1, 2, 3], own)];
        assert!(lend_names(&mut own_blocks, &donors, |_| true).is_empty());
        assert_eq!(declaration_text(&own_blocks[0]).as_deref(), Some(own));
    }

    #[test]
    fn existing_info_subblock_is_preserved() {
        let own_info = subblock(19, &[], &[], &[4, 5]);
        let mut upload = vec![block(
            BlockType::Fc,
            1,
            vec![subblock(12, TWO, &[1, 2, 3], &[]), own_info.clone()],
        )];
        let donors = vec![block(
            BlockType::Fc,
            1,
            vec![
                subblock(12, TWO, &[1, 2, 3], &[]),
                subblock(19, &[], &[], &[9, 8]),
                subblock(5, &[], TEXT, &[]),
            ],
        )];
        assert_eq!(borrow_names(&mut upload, &donors), 1);
        assert_eq!(info_subblock(&upload[0]).unwrap().extra, own_info.extra);
        assert_eq!(
            upload[0]
                .subblocks
                .iter()
                .filter(|s| s.kind == SubblockKind::FcInfo)
                .count(),
            1
        );
    }

    #[test]
    fn a_moved_name_with_umlaut_is_cp1252_and_a_label_stays_utf8() {
        let entries = [5, 1];
        let network = [1u8, 0, 8, 0, 1, 0, 1, 0];
        let cp1252_name_text = b"VAR_INPUT\r\n  Gr\xfc\xdfe : INT;\r\nEND_VAR";
        let label = [1u8, 0, 8, 0, 1, 0, b'G', 0xC3, 0xBC, 0, 0xAA];
        let mut upload = vec![block(
            BlockType::Fb,
            54,
            vec![subblock(14, &ssb(54, &entries), &[1, 2, 3], &network)],
        )];
        upload[0].subblocks[0].timestamp1 = vec![1, 2, 3];
        let mut donor = block(
            BlockType::Fb,
            57,
            vec![
                subblock(14, &ssb(57, &entries), &[1, 2, 3], &network),
                subblock(4, &[], cp1252_name_text, &[]),
            ],
        );
        donor.subblocks[0].timestamp1 = vec![1, 2, 3];
        let mut info = subblock(18, &[], &[], &label);
        info.timestamp1 = vec![1, 2, 3];
        donor.subblocks.push(info);
        assert_eq!(borrow_names(&mut upload, &[donor]), 1);
        let text = declaration_text(&upload[0]).expect("text");
        assert!(text.contains("Gr\u{fc}\u{df}e : INT;"), "{text}");
        let code = &upload[0]
            .subblocks
            .iter()
            .find(|s| s.kind == SubblockKind::FbText)
            .unwrap()
            .code;
        assert!(code.windows(2).any(|w| w == [0xfc, 0xdf]), "{code:?}");
        let info = info_subblock(&upload[0]).expect("label info");
        assert_eq!(NetworkTable::label_names(&info.extra), ["G\u{fc}"]);
        assert!(info.extra.windows(4).any(|w| w == [b'G', 0xC3, 0xBC, 0]));

        // A name windows-1252 does not hold keeps its positional name and
        // the rest of the declaration still stores and reads back.
        let struct_entries = [0x11, 4, 2, 1, 4, 5, 4];
        let bad_upload = block(
            BlockType::Fb,
            54,
            vec![subblock(14, &ssb(54, &struct_entries), &[1, 2, 3], &[])],
        );
        let bad_donor = block(
            BlockType::Fb,
            57,
            vec![
                subblock(14, &ssb(57, &struct_entries), &[1, 2, 3], &[]),
                subblock(4, &[], b"VAR\r\n  named : UDT 9;\r\nEND_VAR", &[]),
            ],
        );
        let mut udts = BTreeMap::new();
        udts.insert(
            9u16,
            "STRUCT\r\n  ok : BOOL;\r\n  \u{416} : INT;\r\nEND_STRUCT;".to_owned(),
        );
        let layer = moved::names(&bad_upload, &bad_donor, &udts).expect("layer");
        let names = layer.blocks.get("FB54").expect("FB54");
        assert_eq!(names.get("STAT0").map(String::as_str), Some("named"));
        assert_eq!(names.get("STAT0.STAT1").map(String::as_str), Some("ok"));
        assert_eq!(names.len(), 2, "{names:?}");
        let bad_text = moved::text(&bad_upload, &layer).expect("text");
        assert!(!bad_text.contains('\u{416}'), "{bad_text}");
        assert!(bad_text.contains("named : STRUCT"), "{bad_text}");
        assert!(bad_text.contains("ok : BOOL;"), "{bad_text}");
    }

    #[test]
    fn slice_one_and_slice_two_read_the_same_moved_names() {
        // IN INT, OUT BOOL, IN_OUT WORD, a STRUCT, an ARRAY OF STRUCT, a
        // UDT, a multi-instance FB, a tail WORD and a TEMP INT.
        let entries = [
            5, 1, 1, 2, 4, 3, 0x11, 4, 2, 1, 4, 5, 4, 0x10, 4, 1, 1, 0, 2, 0, 0x11, 4, 2, 4, 4, 2,
            4, 0x11, 4, 2, 1, 4, 5, 4, 0x15, 8, 0, 0x11, 4, 2, 5, 4, 5, 4, 4, 4, 5, 5,
        ];
        let donor_text = "VAR_INPUT\r\n  inCount : INT;\r\nEND_VAR\r\n\
             VAR_OUTPUT\r\n  outReady : BOOL;\r\nEND_VAR\r\n\
             VAR_IN_OUT\r\n  ioTotal : WORD;\r\nEND_VAR\r\n\
             VAR\r\n  blockStruct : STRUCT\r\n    sFlag : BOOL;\r\n    sValue : INT;\r\n  END_STRUCT;\r\n\
             arrayStruct : ARRAY [1..2] OF STRUCT\r\n    aNumber : WORD;\r\n    aCode : BYTE;\r\n  END_STRUCT;\r\n\
             udtValue : UDT 9;\r\n  multi : FB 8;\r\n  tail : WORD;\r\nEND_VAR\r\n\
             VAR_TEMP\r\n  scratch : INT;\r\nEND_VAR";
        let udt_text = "STRUCT\r\n  uFlag : BOOL;\r\n  uCount : INT;\r\nEND_STRUCT;";
        let upload = block(
            BlockType::Fb,
            54,
            vec![subblock(14, &ssb(54, &entries), &[1, 2, 3], &[])],
        );
        let donor = block(
            BlockType::Fb,
            57,
            vec![
                subblock(14, &ssb(57, &entries), &[1, 2, 3], &[]),
                subblock(4, &[], donor_text.as_bytes(), &[]),
            ],
        );
        let udt = block(
            BlockType::Udt,
            9,
            vec![subblock(1, &[], udt_text.as_bytes(), &[])],
        );
        let donors = vec![donor, udt];
        let donor_udts = udt_declaration_texts(&donors);
        assert_eq!(donor_udts.len(), 1);
        let candidates: BTreeMap<_, _> = offline_names::candidates(
            std::slice::from_ref(&upload),
            &donors,
            &donor_udts,
            &SymbolTable::default(),
        )
        .into_iter()
        .filter(|c| c.block == "FB54")
        .map(|c| (c.var, c.name))
        .collect();
        let layer = moved::names(&upload, &donors[0], &donor_udts).expect("layer");
        let overlay = layer.blocks.get("FB54").expect("FB54 names");
        assert_eq!(overlay, &candidates, "slice 1 and slice 2 names differ");
        for name in [
            "inCount", "sFlag", "sValue", "aNumber", "aCode", "uFlag", "uCount", "multi", "tail",
            "scratch",
        ] {
            assert!(
                overlay.values().any(|n| n == name),
                "{name} missing from {overlay:?}"
            );
        }
    }
}
