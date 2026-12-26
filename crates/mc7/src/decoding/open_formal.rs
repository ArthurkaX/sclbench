//! The near expansion of `OPN DB #formal` (Q24 §1, the BLOCK_DB variable
//! statement): STEP 7 saves ACCU1 and ACCU2 in two local double words, reads
//! the caller's BLOCK_DB formal word into a local word and opens that word:
//!
//! ```text
//! T LD t1; TAK; T LD t2; L DIW [AR2,P#off]; T LW t3;
//! L LD t2; L LD t1; OPN DB [LW t3]                 ->  OPN #formal
//! ```
//!
//! The cells are the compiler's scratch layout: `t1 = base`, `t2 = base + 4`
//! and `t3 = base + 8`. Only a caller FB with AR2 access has the instance
//! word to read, and `off` must name a declared `BLOCK_DB` formal there.
//! Far forms, other opens and indirect calls stay raw.

use crate::{
    Mnemonic,
    frames::{
        Landings,
        fb::{caller_block_db_formal, instruction_local_reads, instruction_local_write},
    },
    instr::*,
    interface::{InstanceAccess, Interface},
};

/// Fold the exact near `OPN #formal` expansions of the listing.
pub(crate) fn fold_formal_opens(
    instructions: Vec<Instr>,
    iface: &Interface,
    network_starts: &[usize],
) -> Vec<Instr> {
    if iface.instance_access != Some(InstanceAccess::Ar2Relative) {
        return instructions;
    }
    let landings = Landings::of(&instructions);
    let residual = residual_frames(&instructions);
    let mut out = Vec::with_capacity(instructions.len());
    let mut index = 0;
    while index < instructions.len() {
        match formal_open(&instructions[index..], iface, &landings, network_starts) {
            Some((folded, len)) if !residual[index..index + len].iter().any(|inside| *inside) => {
                out.push(folded);
                index += len;
            }
            _ => {
                out.push(instructions[index].clone());
                index += 1;
            }
        }
    }
    out
}

/// Instructions inside an unfolded call frame stay raw, as far accesses do.
fn residual_frames(instructions: &[Instr]) -> Vec<bool> {
    let mut inside = vec![false; instructions.len()];
    let mut depth = 0usize;
    for (index, instruction) in instructions.iter().enumerate() {
        match crate::frames::bld(instruction) {
            Some(1 | 3 | 7 | 9 | 14 | 16) => {
                depth += 1;
                inside[index] = true;
            }
            Some(2 | 4 | 8 | 10 | 15 | 17) if depth > 0 => {
                inside[index] = true;
                depth -= 1;
            }
            _ if depth > 0 => inside[index] = true,
            _ => {}
        }
    }
    inside
}

fn formal_open(
    rest: &[Instr],
    iface: &Interface,
    landings: &Landings,
    network_starts: &[usize],
) -> Option<(Instr, usize)> {
    let spanned = rest.get(..8)?;
    if spanned[1..]
        .iter()
        .any(|instruction| instruction.label.is_some())
        || landings.inside(spanned)
    {
        return None;
    }
    let start = spanned[0].offset;
    let end = spanned[7].offset.checked_add(spanned[7].bytes.len())?;
    if network_starts.iter().any(|&at| at > start && at < end) {
        return None;
    }
    let (base, off) = sequence(spanned)?;
    let name = caller_block_db_formal(iface, u32::from(off) * 8)?;
    scratch_unread(rest.get(8..)?, base)?;
    let bytes = spanned
        .iter()
        .flat_map(|instruction| instruction.bytes.iter().copied())
        .collect();
    let mut folded = Instr::op(start, bytes, mn!("OPN"), Some(Operand::Symbol(name)));
    folded.label = spanned[0].label.clone();
    Some((folded, 8))
}

/// The eight instructions and their first scratch byte and formal offset.
fn sequence(span: &[Instr]) -> Option<(u16, u16)> {
    let base = local_store(span.first()?, mn!("T"), Width::Dword)?;
    let base4 = base.checked_add(4)?;
    let base8 = base.checked_add(8)?;
    is_tak(span.get(1)?)?;
    if local_store(span.get(2)?, mn!("T"), Width::Dword)? != base4 {
        return None;
    }
    let off = formal_word_load(span.get(3)?)?;
    if local_store(span.get(4)?, mn!("T"), Width::Word)? != base8 {
        return None;
    }
    if local_load(span.get(5)?, Width::Dword)? != base4
        || local_load(span.get(6)?, Width::Dword)? != base
        || open_db_word(span.get(7)?)? != base8
    {
        return None;
    }
    Some((base, off))
}

fn is_tak(instruction: &Instr) -> Option<()> {
    matches!(
        instruction.kind,
        InstrKind::Op {
            mnemonic: mn!("TAK"),
            operand: None,
        }
    )
    .then_some(())
}

fn local_cell(operand: &Operand, width: Width) -> Option<u16> {
    match *operand {
        Operand::Local {
            width: found,
            offset,
        }
        | Operand::Cell {
            area: Area::L,
            width: found,
            offset,
        } if found == width => Some(offset),
        _ => None,
    }
}

fn local_store(instruction: &Instr, mnemonic: Mnemonic, width: Width) -> Option<u16> {
    let InstrKind::Op {
        mnemonic: found,
        operand: Some(operand),
    } = &instruction.kind
    else {
        return None;
    };
    (*found == mnemonic).then(|| local_cell(operand, width))?
}

fn local_load(instruction: &Instr, width: Width) -> Option<u16> {
    local_store(instruction, mn!("L"), width)
}

/// `L DIW [AR2,P#off]`: the caller's instance word at the BLOCK_DB formal.
fn formal_word_load(instruction: &Instr) -> Option<u16> {
    match instruction.kind {
        InstrKind::Op {
            mnemonic: mn!("L"),
            operand:
                Some(Operand::RegisterIndirect {
                    area: Some(Area::Di),
                    width: Width::Word,
                    register: AddressRegister::Ar2,
                    byte,
                    bit: 0,
                }),
        } => Some(byte),
        _ => None,
    }
}

/// `OPN DB [LW t3]`: the word cell holding the open number.
fn open_db_word(instruction: &Instr) -> Option<u16> {
    match &instruction.kind {
        InstrKind::Op {
            mnemonic: mn!("OPN"),
            operand:
                Some(Operand::MemoryIndirect {
                    target: IndirectTarget::Block(BlockKind::Db),
                    via,
                }),
        } => local_cell(via, Width::Word),
        _ => None,
    }
}

/// The folded cells are compiler scratch only if no later code reads one of
/// them before a new store covers it.
fn scratch_unread(rest: &[Instr], base: u16) -> Option<()> {
    let base4 = base.checked_add(4)?;
    let base8 = base.checked_add(8)?;
    let end = base8.checked_add(2)?;
    let cells = [
        (u32::from(base) * 8, u32::from(base4) * 8),
        (u32::from(base4) * 8, u32::from(base8) * 8),
        (u32::from(base8) * 8, u32::from(end) * 8),
    ];
    let mut live = [true; 3];
    for instruction in rest {
        if !live.iter().any(|cell| *cell) {
            break;
        }
        let mut reads = Vec::new();
        instruction_local_reads(instruction, &mut reads);
        for (cell, (low, high)) in cells.iter().enumerate() {
            if !live[cell] {
                continue;
            }
            if reads.iter().any(|&(from, to)| from < *high && *low < to) {
                return None;
            }
            if instruction_local_write(instruction)
                .is_some_and(|(from, to)| from <= *low && *high <= to)
            {
                live[cell] = false;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Blocks,
        decode::decode_code,
        decode_machine_raw,
        interface::{DataType, Declaration, LocalRange, Section},
    };

    const NEAR: &str = "7E 67 00 42 70 02 7E 67 00 46 BE 5A 00 20 \
        7E 66 00 4A 7E 63 00 46 7E 63 00 42 FB 68 00 4A";

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn caller_with(rows: &[(&str, Section, DataType, u16)]) -> Interface {
        Interface {
            instance_access: Some(InstanceAccess::Ar2Relative),
            declarations: rows
                .iter()
                .map(|&(name, section, ty, _)| Declaration {
                    name: name.into(),
                    section,
                    ty,
                    shape: None,
                })
                .collect(),
            fb_formals: rows
                .iter()
                .map(|&(name, _, _, byte)| (byte * 8, name.into()))
                .collect(),
            fb_formal_ranges: rows
                .iter()
                .filter(|&&(_, section, _, _)| section.is_formal())
                .map(|&(name, _, ty, byte)| LocalRange {
                    bit: None,
                    start: byte,
                    end: byte + 2,
                    name: name.into(),
                    ty,
                    array: None,
                })
                .collect(),
            ..Interface::default()
        }
    }

    fn raw(code: &str, caller: &Interface) -> Vec<Instr> {
        decode_machine_raw(&hex(code), caller, None).instructions
    }

    fn folded_text(code: &str, caller: &Interface) -> String {
        decode_code(&hex(code), caller, &Blocks::default(), None)
            .instructions
            .iter()
            .map(Instr::text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn folds(code: &str, caller: &Interface) -> bool {
        folded_text(code, caller).contains("OPN #dbp")
    }

    #[test]
    fn a_near_formal_open_folds_to_the_declared_formal() {
        let caller = caller_with(&[("dbp", Section::In, DataType::BlockDb, 4)]);
        let decoded = decode_code(&hex(NEAR), &caller, &Blocks::default(), None);
        assert_eq!(decoded.instructions.len(), 1);
        assert_eq!(decoded.instructions[0].text(), "OPN #dbp");
        assert_eq!(decoded.instructions[0].offset, 0);
        assert_eq!(
            decoded.instructions[0].bytes,
            decode_machine_raw(&hex(NEAR), &caller, None)
                .instructions
                .iter()
                .flat_map(|i| i.bytes.clone())
                .collect::<Vec<_>>()
        );
        assert!(decoded.labels.is_empty());
    }

    #[test]
    fn the_first_instruction_label_moves_to_the_opening_and_inner_labels_refuse() {
        let caller = caller_with(&[("dbp", Section::In, DataType::BlockDb, 4)]);
        let mut instructions = raw(NEAR, &caller);
        instructions[0].label = Some("M001".into());
        let folded = fold_formal_opens(instructions, &caller, &[]);
        assert_eq!(folded.len(), 1);
        assert!(folded[0].text().ends_with("OPN #dbp"));
        assert_eq!(folded[0].label, Some("M001".into()));
        for at in 1..8 {
            let mut instructions = raw(NEAR, &caller);
            instructions[at].label = Some("M002".into());
            let folded = fold_formal_opens(instructions, &caller, &[]);
            assert_eq!(folded.len(), 8, "label at {at}");
            assert!(folded.iter().all(|i| !i.text().contains("OPN #dbp")));
        }
    }

    #[test]
    fn only_an_ar2_fb_with_a_declared_block_db_formal_folds() {
        let good = caller_with(&[("dbp", Section::In, DataType::BlockDb, 4)]);
        assert!(folds(NEAR, &good));
        let mut fc = good.clone();
        fc.instance_access = None;
        assert!(!folds(NEAR, &fc));
        let mut absolute = good.clone();
        absolute.instance_access = Some(InstanceAccess::Absolute);
        assert!(!folds(NEAR, &absolute));
        let off_undeclared = caller_with(&[("dbp", Section::In, DataType::BlockDb, 6)]);
        assert!(!folds(NEAR, &off_undeclared));
        let other_type = caller_with(&[("word", Section::In, DataType::Word, 4)]);
        assert!(!folds(NEAR, &other_type));
        let int_type = caller_with(&[("i", Section::In, DataType::Int, 4)]);
        assert!(!folds(NEAR, &int_type));
        let stat = caller_with(&[("stat", Section::Stat, DataType::BlockDb, 4)]);
        assert!(!folds(NEAR, &stat));
        let empty = caller_with(&[]);
        assert!(!folds(NEAR, &empty));
    }

    #[test]
    fn the_sequence_needs_all_eight_instructions_and_the_cell_layout() {
        let caller = caller_with(&[("dbp", Section::In, DataType::BlockDb, 4)]);
        assert!(folds(NEAR, &caller));
        // each of the eight roles is exact
        let variants = vec![
            (
                "first store",
                "7E 67 00 42 70 02 7E 67 00 46 BE 5A 00 20 7E 66 00 4A 7E 63 00 46 7E 63 00 42 FB 68 00 4A"
                    .replace("7E 67 00 42 70", "7E 66 00 42 70"),
            ),
            ("tak", NEAR.replace("70 02", "70 06")),
            (
                "second store",
                NEAR.replace("70 02 7E 67 00 46", "70 02 7E 67 00 4A"),
            ),
            (
                "load offset width",
                NEAR.replace("BE 5A 00 20", "BE 5B 00 20"),
            ),
            (
                "load offset area",
                NEAR.replace("BE 5A 00 20", "BE 4A 00 20"),
            ),
            (
                "load offset bit",
                NEAR.replace("BE 5A 00 20", "BE 5A 00 21"),
            ),
            ("word store", NEAR.replace("7E 66 00 4A", "7E 66 00 4C")),
            ("restore t2", NEAR.replace("7E 63 00 46", "7E 63 00 4A")),
            ("restore t1", NEAR.replace("7E 63 00 42", "7E 63 00 46")),
            ("open word", NEAR.replace("FB 68 00 4A", "FB 68 00 4C")),
        ];
        for (name, bytes) in variants {
            let instructions = raw(&bytes, &caller);
            if instructions.len() != 8 {
                // a mutated instruction may decode differently; refuse it
                assert!(
                    !instructions
                        .iter()
                        .map(Instr::text)
                        .collect::<Vec<_>>()
                        .join("\n")
                        .contains("OPN #dbp"),
                    "{name}"
                );
                continue;
            }
            let folded = fold_formal_opens(instructions.clone(), &caller, &[]);
            assert!(
                folded.iter().all(|i| !i.text().contains("OPN #dbp")),
                "{name}: {instructions:?}"
            );
        }
        // a shortened or extended span is not the expansion
        let short = raw(NEAR, &caller);
        let no_fold = fold_formal_opens(short[..7].to_vec(), &caller, &[]);
        assert!(no_fold.iter().all(|i| !i.text().contains("OPN #dbp")));
        let mut extended = raw(NEAR, &caller);
        extended.push(Instr::op(30, vec![0, 0], mn!("NOP 0"), None));
        let folded = fold_formal_opens(extended, &caller, &[]);
        assert_eq!(folded.len(), 2);
        assert!(folded[0].text().ends_with("OPN #dbp"));
    }

    #[test]
    fn other_opens_calls_timers_and_the_far_form_stay_raw() {
        let caller = caller_with(&[("dbp", Section::In, DataType::BlockDb, 4)]);
        for last in [
            "FB 69 00 4A", // OPN DI [LW 74]
            "FB 62 00 4A", // UC FB [LW 74]
            "FB 63 00 4A", // CC FB [LW 74]
            "FB 60 00 4A", // UC FC [LW 74]
            "FB 61 00 4A", // CC FC [LW 74]
            "BF 60 00 4A", // timer parameter access
        ] {
            let code = NEAR.replace("FB 68 00 4A", last);
            assert!(
                !folds(&code, &caller),
                "{last}: {}",
                folded_text(&code, &caller)
            );
        }
        let far = "7E 67 00 42 70 02 7E 67 00 46 FE 6F 00 4E FE 0A 7F D0 \
            BE 5A 00 20 7E 66 00 4A 7E 63 00 46 7E 63 00 42 FE 6B 00 4E FB 68 00 4A";
        let text = folded_text(far, &caller);
        assert!(!text.contains("OPN #dbp"), "{text}");
        assert!(text.contains("TAR2 LD 78"), "half folded: {text}");
        assert!(text.contains("OPN DB [LW 74]"), "half folded: {text}");
    }

    /// A folded `OPN #formal` is one stored statement: comments on later
    /// statements stay on their own lines, and a blank record after a later
    /// statement stays after it.
    #[test]
    fn folded_comments_are_neither_lost_nor_doubled() {
        use crate::{NetworkEntry, NetworkEntryKind, NetworkTable, NetworkText, stl_lines};
        let mut caller = caller_with(&[("x", Section::In, DataType::BlockDb, 4)]);
        caller.local_ranges.push(LocalRange {
            bit: None,
            start: 0,
            end: 2,
            name: "y".into(),
            ty: DataType::Word,
            array: None,
        });
        caller.temp_layout_known = true;
        let code = hex(&format!("{NEAR} FB 4C 7E 66 00 00 {NEAR} FB 4C"));
        let table = NetworkTable {
            code_lengths: vec![code.len()],
            network_texts: Some(vec![NetworkText {
                title: String::new(),
                comment: String::new(),
                entries: vec![
                    NetworkEntry {
                        statement: 1,
                        kind: NetworkEntryKind::Inline("first".into()),
                    },
                    NetworkEntry {
                        statement: 3,
                        kind: NetworkEntryKind::Inline("third".into()),
                    },
                    NetworkEntry {
                        statement: 3,
                        kind: NetworkEntryKind::Blank,
                    },
                    NetworkEntry {
                        statement: 4,
                        kind: NetworkEntryKind::Inline("fourth".into()),
                    },
                ],
            }]),
            ..NetworkTable::default()
        };
        let lines = stl_lines(&code, &caller, &Blocks::default(), Some(&table));
        let code_lines: Vec<_> = lines.iter().filter(|line| line.offset.is_some()).collect();
        assert_eq!(code_lines.len(), 5);
        let texts: Vec<_> = code_lines.iter().map(|line| line.text.trim()).collect();
        assert_eq!(texts, ["OPN #x", "L DBNO", "T #y", "OPN #x", "L DBNO"]);
        assert_eq!(code_lines[0].comments, ["first"]);
        assert!(code_lines[1].comments.is_empty());
        assert_eq!(code_lines[2].comments, ["third"]);
        assert_eq!(code_lines[3].comments, ["fourth"]);
        assert!(code_lines[4].comments.is_empty());
        let third = lines
            .iter()
            .position(|line| line.text.trim() == "T #y")
            .expect("third statement");
        assert_eq!(lines[third + 1].offset, None);
        assert_eq!(lines[third + 1].text, "");
    }

    #[test]
    fn later_reads_of_the_three_cells_refuse_until_a_new_store_covers_them() {
        let caller = caller_with(&[("dbp", Section::In, DataType::BlockDb, 4)]);
        for read in ["7E 63 00 42", "7E 63 00 46", "7E 62 00 4A"] {
            let code = format!("{NEAR} {read}");
            assert!(
                !folds(&code, &caller),
                "{read}: {}",
                folded_text(&code, &caller)
            );
        }
        for (store, read) in [
            ("7E 67 00 42", "7E 63 00 42"),
            ("7E 67 00 46", "7E 63 00 46"),
            ("7E 66 00 4A", "7E 62 00 4A"),
        ] {
            let code = format!("{NEAR} {store} {read}");
            let text = folded_text(&code, &caller);
            assert!(text.starts_with("OPN #dbp"), "{store} {read}: {text}");
        }
    }
}
