use crate::{
    instr::{Area, BlockKind, Instr, InstrKind, Operand},
    network::NetworkTable,
};
use std::ops::Range;

/// How an `OPN DB n` is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenPlan {
    /// One line with the direct access right after it: `L DB7.DBW 4`.
    Fuse,
    /// A statement of its own: the accesses after it stay unqualified, as
    /// written. The info subblock records such an `OPN` (oracle cat_opnlbl2
    /// FC 1212, cat_opnlbl3 FC 1213-1215); one that cannot fuse is printed
    /// so without a record too (uploads and SCL-compiled blocks print the
    /// access after it bare, regression gate).
    Written,
}

/// Qualifies direct DB accesses with the block an `OPN DB n` opened. Runs
/// after the label pass and the composite-access collapse: the labels say
/// which instructions a jump lands on, and by then every instruction is one
/// printed line, so the info subblock's statement numbers can be counted.
pub(crate) fn fuse_open_db(
    instructions: Vec<Instr>,
    network_table: Option<&NetworkTable>,
) -> Vec<Instr> {
    let plans = open_plans(&instructions, network_table);
    apply_plans(instructions, &plans)
}

/// The plan of every `OPN DB n`, by instruction index: the info subblock's
/// for each network it lines up with, the rule without it elsewhere.
fn open_plans(
    instructions: &[Instr],
    network_table: Option<&NetworkTable>,
) -> Vec<Option<OpenPlan>> {
    let networks = network_ranges(instructions, network_table);
    let mut plans = (0..instructions.len())
        .map(|index| {
            is_open_db(&instructions[index]).then(|| {
                if fusible(instructions, &networks, index) {
                    OpenPlan::Fuse
                } else {
                    OpenPlan::Written
                }
            })
        })
        .collect::<Vec<_>>();
    let separate = network_table.and_then(|table| table.separate_opens.as_ref());
    for (range, listed) in networks.iter().zip(separate.into_iter().flatten()) {
        if let Some(written) = written_plans(instructions, &networks, range.clone(), listed) {
            plans[range.clone()].copy_from_slice(&written);
        }
    }
    plans
}

/// The instruction index range of each network of the table; without a
/// table the whole code is one network.
fn network_ranges(
    instructions: &[Instr],
    network_table: Option<&NetworkTable>,
) -> Vec<Range<usize>> {
    let Some(table) = network_table.filter(|table| !table.code_lengths.is_empty()) else {
        return std::iter::once(0..instructions.len()).collect();
    };
    let first_at =
        |offset: usize| instructions.partition_point(|instruction| instruction.offset < offset);
    table
        .starts()
        .into_iter()
        .zip(&table.code_lengths)
        .map(|(start, length)| first_at(start)..first_at(start.saturating_add(*length)))
        .collect()
}

/// An `OPN DB n` prints as one line with the access right after it unless
/// a jump lands on the access (a label cannot point into a line, FC 1211
/// `M2`) or the access starts the next network (a statement does not span
/// two, FC 1212 networks 1-2).
fn fusible(instructions: &[Instr], networks: &[Range<usize>], index: usize) -> bool {
    let next = index + 1;
    instructions
        .get(next)
        .is_some_and(|access| is_direct_db_access(access) && access.label.is_none())
        && network_of(networks, index) == network_of(networks, next)
}

/// The network an instruction belongs to; `None` past the table's end.
fn network_of(networks: &[Range<usize>], index: usize) -> Option<usize> {
    networks.iter().position(|range| range.contains(&index))
}

/// The info subblock's plans for one network: the `OPN DB n` at a listed
/// statement number is `Written`, any other one fuses with its access. A
/// fused pair is one statement. `None` when the list does not line up with
/// the code (a listed statement that is no `OPN DB n`, an unlisted one that
/// cannot fuse, a number past the network), so the network keeps the rule
/// without info rather than half of each.
fn written_plans(
    instructions: &[Instr],
    networks: &[Range<usize>],
    range: Range<usize>,
    listed: &[usize],
) -> Option<Vec<Option<OpenPlan>>> {
    let mut plans = vec![None; range.len()];
    let mut listed = listed.iter().copied().peekable();
    let mut statement = 0usize;
    let mut index = range.start;
    while index < range.end {
        let separate = listed.peek() == Some(&(statement + 1));
        if separate {
            listed.next();
        }
        match (is_open_db(&instructions[index]), separate) {
            (true, true) => {
                plans[index - range.start] = Some(OpenPlan::Written);
                statement += 1;
            }
            (true, false) if fusible(instructions, networks, index) => {
                plans[index - range.start] = Some(OpenPlan::Fuse);
                statement += 1;
                index += 1;
            }
            (false, false) => {
                statement += instructions[index].text().split('\n').count();
            }
            _ => return None,
        }
        index += 1;
    }
    listed.peek().is_none().then_some(plans)
}

/// Rewrites the instructions by their plans: a fused access takes the
/// `OPN`'s offset, bytes and label, so network headers and jump labels
/// that target the `OPN` land on the printed line (FC 1211 `M1`, `M3`).
fn apply_plans(instructions: Vec<Instr>, plans: &[Option<OpenPlan>]) -> Vec<Instr> {
    let mut output = Vec::with_capacity(instructions.len());
    let mut iter = instructions.into_iter().zip(plans.iter().copied());
    while let Some((instruction, plan)) = iter.next() {
        if plan == Some(OpenPlan::Fuse)
            && let Some((BlockKind::Db, number)) = open_block(&instruction)
            && let Some((access, _)) = iter.next()
        {
            output.push(fused(instruction, access, number));
            continue;
        }
        output.push(instruction);
    }
    output
}

fn fused(open: Instr, mut access: Instr, db: u16) -> Instr {
    qualify_operand(&mut access, db);
    let mut bytes = open.bytes;
    bytes.append(&mut access.bytes);
    access.bytes = bytes;
    access.offset = open.offset;
    access.label = open.label;
    access
}

fn is_open_db(instruction: &Instr) -> bool {
    matches!(open_block(instruction), Some((BlockKind::Db, _)))
}
fn open_block(instruction: &Instr) -> Option<(BlockKind, u16)> {
    match (instruction.mnemonic(), instruction.operand()?) {
        (Some(mn!("OPN")), Operand::Block { kind, number }) => Some((*kind, *number)),
        _ => None,
    }
}
fn is_direct_db_access(instruction: &Instr) -> bool {
    matches!(
        instruction.operand(),
        Some(Operand::Cell { area: Area::Db, .. } | Operand::Bit { area: Area::Db, .. })
    )
}
fn qualify_operand(instruction: &mut Instr, number: u16) {
    if let InstrKind::Op {
        operand:
            Some(
                operand @ (Operand::Cell { area: Area::Db, .. }
                | Operand::Bit { area: Area::Db, .. }),
            ),
        ..
    } = &mut instruction.kind
    {
        let inner = Box::new(operand.clone());
        *operand = Operand::Qualified { db: number, inner };
    }
}

#[cfg(test)]
mod tests {
    use super::fuse_open_db;
    use crate::{
        Area, BlockKind, Blocks, Instr, Interface, NetworkTable, Operand, decode,
        decode::tests::{line, lines},
        stl_with_network_table,
    };

    #[test]
    fn typed_open_db_fusions_match_byte_cases() {
        let cases: &[(&[u8], &str, &str)] = &[
            (&[0x20, 7, 0x7e, 0x42, 0, 4], "L", "DB7.DBW 4"),
            (&[0x20, 7, 0x7e, 0x43, 0, 8], "L", "DB7.DBD 8"),
            (&[0x20, 7, 0x7e, 0x46, 0, 4], "T", "DB7.DBW 4"),
            (&[0x20, 7, 0x7e, 0x47, 0, 8], "T", "DB7.DBD 8"),
            (&[0x20, 7, 0, 0x40, 0, 1], "A", "DB7.DBX 1.0"),
            (&[0x20, 7, 0, 0xc1, 0, 1], "AN", "DB7.DBX 1.1"),
            (&[0x20, 7, 1, 0x42, 0, 1], "O", "DB7.DBX 1.2"),
            (&[0x20, 7, 1, 0xc3, 0, 1], "ON", "DB7.DBX 1.3"),
            (&[0x20, 7, 5, 0x44, 0, 1], "X", "DB7.DBX 1.4"),
            (&[0x20, 7, 5, 0xc5, 0, 1], "XN", "DB7.DBX 1.5"),
            (&[0x20, 7, 9, 0x46, 0, 1], "S", "DB7.DBX 1.6"),
            (&[0x20, 7, 9, 0xc7, 0, 1], "R", "DB7.DBX 1.7"),
            (&[0x20, 7, 0x41, 0x40, 0, 1], "=", "DB7.DBX 1.0"),
            (&[0x20, 7, 0x49, 0x40, 0, 1], "FP", "DB7.DBX 1.0"),
            (&[0xfb, 0x78, 0, 7, 0x7e, 0x46, 0, 4], "T", "DB7.DBW 4"),
        ];
        for (bytes, mnemonic, operand) in cases {
            let decoded = decode(bytes, &Interface::default());
            assert_eq!(decoded.len(), 1, "{bytes:02x?}");
            assert_eq!(decoded[0].mnemonic_text(), *mnemonic, "{bytes:02x?}");
            assert_eq!(
                decoded[0].operand_text().as_deref(),
                Some(*operand),
                "{bytes:02x?}"
            );
        }
    }

    /// `(code, code ADDINFO, info body, info ADDINFO, expected lines)`.
    type InfoCase<'a> = (&'a [u8], &'a [u8], &'a [u8], &'a [u8], &'a [&'a str]);

    #[test]
    fn info_records_decide_which_opens_stand_alone() {
        let cases: &[InfoCase] = &[
            // oracle cat_opnlbl FC 1211, as STEP 7's Generate Source prints it.
            (
                &[
                    0x80, 0x01, 0xff, 0xf8, 0x00, 0x08, 0x30, 0x03, 0x00, 0x24, 0xfb, 0x78, 0x04,
                    0xba, 0x7e, 0x46, 0x00, 0x02, 0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x02,
                    0x13, 0x0a, 0x81, 0x01, 0xff, 0xf8, 0x00, 0x04, 0xfb, 0x78, 0x04, 0xba, 0x7e,
                    0x42, 0x00, 0x02, 0x13, 0x0c, 0x82, 0x01, 0xff, 0xf8, 0x00, 0x04, 0x30, 0x03,
                    0x00, 0x01, 0xfb, 0x78, 0x04, 0xba, 0x00, 0x40, 0x00, 0x00, 0x98, 0x02, 0xfb,
                    0x78, 0x04, 0xba, 0x7e, 0x43, 0x00, 0x04, 0x1b, 0x14, 0x65, 0x00,
                ],
                &[
                    0x02, 0x00, 0x40, 0x00, 0x0a, 0x00, 0x03, 0x00, 0x01, 0x00, 0x0f, 0x00, 0x17,
                    0x00,
                ],
                &[
                    0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x09, 0x00, 0xc0,
                    0x28, 0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00,
                ],
                &[
                    0x02, 0x00, 0x0e, 0x00, 0x08, 0x00, 0x03, 0x00, 0x4d, 0x31, 0x00, 0x07, 0x40,
                    0x4d, 0x32, 0x00, 0x07, 0x40, 0x4d, 0x33, 0x00, 0x07, 0x40,
                ],
                &[
                    "NETWORK",
                    "A M 1.0",
                    "JC M1",
                    "L 36",
                    "T DB1210.DBW 2",
                    "M1: L DB1210.DBW 2",
                    "T MW 10",
                    "A M 1.1",
                    "JC M2",
                    "OPN DB 1210",
                    "M2: L DBW 2",
                    "T MW 12",
                    "A M 1.2",
                    "JC M3",
                    "L 1",
                    "M3: A DB1210.DBX 0.0",
                    "= M 2.0",
                    "NETWORK",
                    "L DB1210.DBD 4",
                    "T MD 20",
                ],
            ),
            // oracle cat_opnlbl2 FC 1212, as STEP 7's Generate Source prints it.
            (
                &[
                    0x80, 0x01, 0xff, 0xf8, 0x00, 0x06, 0xfb, 0x78, 0x04, 0xba, 0x30, 0x03, 0x00,
                    0x01, 0x7e, 0x42, 0x00, 0x02, 0x13, 0x0a, 0xfb, 0x78, 0x04, 0xba, 0x30, 0x03,
                    0x00, 0x01, 0x7e, 0x42, 0x00, 0x02, 0x13, 0x0c, 0x81, 0x01, 0xff, 0xf8, 0x00,
                    0x04, 0x30, 0x03, 0x00, 0x02, 0xfb, 0x78, 0x04, 0xba, 0x30, 0x03, 0x00, 0x03,
                    0x7e, 0x42, 0x00, 0x02, 0x13, 0x0e, 0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00,
                    0x02, 0x13, 0x10, 0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x12,
                    0x82, 0x01, 0xff, 0xf8, 0x00, 0x04, 0x30, 0x03, 0x00, 0x04, 0x20, 0x07, 0x7e,
                    0x46, 0x00, 0x06, 0x65, 0x00,
                ],
                &[
                    0x03, 0x00, 0x3e, 0x00, 0x06, 0x00, 0x1a, 0x00, 0x03, 0x00, 0x01, 0x00, 0x12,
                    0x00, 0x28, 0x00,
                ],
                &[
                    0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0xc0,
                    0x28, 0x00, 0x00, 0x04, 0x00, 0xc0, 0x28, 0x00, 0x00, 0x07, 0x00, 0xc0, 0x28,
                    0x00, 0x00, 0x04, 0x00, 0xc0, 0x28, 0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00,
                    0x00, 0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
                    0xc0, 0x28, 0x00, 0x00, 0x06, 0x00, 0xc0, 0x28,
                ],
                &[
                    0x03, 0x00, 0x20, 0x00, 0x08, 0x00, 0x14, 0x00, 0x03, 0x00, 0x4d, 0x34, 0x00,
                    0x07, 0x80, 0x4d, 0x35, 0x00, 0x07, 0x80, 0x4d, 0x36, 0x00, 0x07, 0x80,
                ],
                &[
                    "NETWORK",
                    "A M 1.0",
                    "JC M4",
                    "OPN DB 1210",
                    "L 1",
                    "M4: L DBW 2",
                    "T MW 10",
                    "OPN DB 1210",
                    "L 1",
                    "L DBW 2",
                    "T MW 12",
                    "A M 1.1",
                    "JC M5",
                    "L 2",
                    "M5: OPN DB 1210",
                    "L 3",
                    "L DBW 2",
                    "T MW 14",
                    "OPN DB 1210",
                    "NETWORK",
                    "L DBW 2",
                    "T MW 16",
                    "NETWORK",
                    "OPN DB 1210",
                    "L DBW 4",
                    "T MW 18",
                    "A M 1.2",
                    "JC M6",
                    "L 4",
                    "M6: OPN DB 7",
                    "T DBW 6",
                ],
            ),
            // oracle cat_opnlbl3 FC 1213, as STEP 7's Generate Source prints it.
            (
                &[
                    0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x12, 0x65, 0x00,
                ],
                &[0x01, 0x00, 0x0a, 0x00, 0x00, 0x00],
                &[
                    0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0xc0,
                    0x28,
                ],
                &[0x01, 0x00, 0x0e, 0x00, 0x00, 0x00],
                &["NETWORK", "OPN DB 1210", "L DBW 4", "T MW 18"],
            ),
            // oracle cat_opnlbl3 FC 1214, as STEP 7's Generate Source prints it.
            (
                &[
                    0xfb, 0x78, 0x04, 0xba, 0x30, 0x03, 0x00, 0x01, 0x7e, 0x42, 0x00, 0x02, 0x13,
                    0x0a, 0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x0c, 0x65, 0x00,
                ],
                &[0x02, 0x00, 0x0e, 0x00, 0x0a, 0x00, 0x00, 0x00],
                &[
                    0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0xc0,
                    0x28, 0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00,
                ],
                &[0x02, 0x00, 0x0e, 0x00, 0x08, 0x00, 0x00, 0x00],
                &[
                    "NETWORK",
                    "OPN DB 1210",
                    "L 1",
                    "L DBW 2",
                    "T MW 10",
                    "NETWORK",
                    "L DB1210.DBW 4",
                    "T MW 12",
                ],
            ),
            // oracle cat_opnlbl3 FC 1215, as STEP 7's Generate Source prints it.
            (
                &[
                    0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x0c, 0xfb, 0x78, 0x04,
                    0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x0e, 0x65, 0x00,
                ],
                &[0x02, 0x00, 0x0a, 0x00, 0x0a, 0x00, 0x00, 0x00],
                &[
                    0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x06, 0x07, 0x00, 0x08, 0x00,
                    0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0xc0, 0x28,
                ],
                &[0x02, 0x00, 0x08, 0x00, 0x0e, 0x00, 0x00, 0x00],
                &[
                    "NETWORK",
                    "L DB1210.DBW 4",
                    "T MW 12",
                    "NETWORK",
                    "OPN DB 1210",
                    "L DBW 4",
                    "T MW 14",
                ],
            ),
            // FC 1213 with an info record that lists `T MW 18` (statement 2):
            // it does not line up, so the network keeps the rule without info.
            (
                &[
                    0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x12, 0x65, 0x00,
                ],
                &[0x01, 0x00, 0x0a, 0x00, 0x00, 0x00],
                &[
                    0x06, 0x07, 0x00, 0x08, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0xc0,
                    0x28,
                ],
                &[0x01, 0x00, 0x0e, 0x00, 0x00, 0x00],
                &["NETWORK", "L DB1210.DBW 4", "T MW 18"],
            ),
            // FC 1214 without an info body (an upload): the OPN that cannot
            // fuse stands alone and the access after it stays bare, as with
            // the record.
            (
                &[
                    0xfb, 0x78, 0x04, 0xba, 0x30, 0x03, 0x00, 0x01, 0x7e, 0x42, 0x00, 0x02, 0x13,
                    0x0a, 0xfb, 0x78, 0x04, 0xba, 0x7e, 0x42, 0x00, 0x04, 0x13, 0x0c, 0x65, 0x00,
                ],
                &[0x02, 0x00, 0x0e, 0x00, 0x0a, 0x00, 0x00, 0x00],
                &[],
                &[],
                &[
                    "NETWORK",
                    "OPN DB 1210",
                    "L 1",
                    "L DBW 2",
                    "T MW 10",
                    "NETWORK",
                    "L DB1210.DBW 4",
                    "T MW 12",
                ],
            ),
        ];
        for (code, addinfo, body, info, expected) in cases {
            let table = NetworkTable::parse(addinfo)
                .unwrap()
                .with_labels(NetworkTable::label_names(info))
                .with_statement_records(body, info);
            let text = stl_with_network_table(
                code,
                &Interface::default(),
                &Blocks::default(),
                Some(&table),
            );
            let actual = text
                .lines()
                .map(str::trim)
                .filter(|line| *line != "TITLE =")
                .collect::<Vec<_>>();
            assert_eq!(actual, *expected, "{code:02x?}");
        }
    }

    #[test]
    fn a_jump_decides_fusion_without_info() {
        // (bytes, expected lines, offset and byte count of the last
        // instruction). A jump to the OPN labels the fused line, which keeps
        // the OPN's offset and both instructions' bytes (FC 1211 `M1`); a jump
        // to the access keeps the OPN apart (FC 1211 `M2`) and the access
        // bare.
        let cases: &[(&[u8], &[&str], usize, usize)] = &[
            (
                &[0xff, 0x98, 0, 2, 0x20, 7, 0x7e, 0x46, 0, 4],
                &["JNB M001", "M001: T DB7.DBW 4"],
                4,
                6,
            ),
            (
                &[0xff, 0x98, 0, 3, 0x20, 7, 0x7e, 0x46, 0, 4],
                &["JNB M001", "OPN DB 7", "M001: T DBW 4"],
                6,
                4,
            ),
        ];
        for (bytes, expected, offset, width) in cases {
            let decoded = decode(bytes, &Interface::default());
            let actual = decoded.iter().map(line).collect::<Vec<_>>();
            assert_eq!(actual, *expected, "{bytes:02x?}");
            let last = decoded.last().unwrap();
            assert_eq!(
                (last.offset, last.bytes.len()),
                (*offset, *width),
                "{bytes:02x?}"
            );
        }
    }

    #[test]
    fn an_open_apart_leaves_the_accesses_after_it_bare() {
        let decoded = decode(
            &[
                0x20, 7, 0xfb, 0x60, 0, 5, 0x70, 0x0b, 0, 2, 0x7e, 0x46, 0, 4,
            ],
            &Interface::default(),
        );
        assert_eq!(decoded[0].operand_text().as_deref(), Some("DB 7"));
        assert_eq!(decoded[1].mnemonic_text(), "UC");
        assert_eq!(decoded[2].operand_text().as_deref(), Some("DBW 4"));
    }

    #[test]
    fn open_state_cases_by_operand_text() {
        // (bytes, operand of the last instruction, instruction count)
        let cases: &[(&[u8], &str, usize)] = &[
            (&[0xfb, 0x79, 0, 0, 0x7e, 0x56, 0, 2], "DIW 2", 2),
            (&[0xfb, 0x68, 0, 4, 0x7e, 0x42, 0, 4], "DBW 4", 2),
            (&[0x7e, 0x42, 0x7f, 0xff], "DBW32767", 1),
            (&[0xfb, 0x68, 0, 4, 0x7e, 0x42, 0x7f, 0xff], "DBW32767", 2),
            (&[0x20, 7, 0x7e, 0x42, 0, 4, 0x7e, 0x43, 0, 8], "DBD 8", 2),
        ];
        for (bytes, operand, count) in cases {
            let decoded = decode(bytes, &Interface::default());
            assert_eq!(decoded.len(), *count, "{bytes:02x?}");
            assert_eq!(
                decoded.last().and_then(|i| i.operand_text()).as_deref(),
                Some(*operand),
                "{bytes:02x?}"
            );
        }
    }

    /// A named formal open is not a literal `OPN DB n`: the access after it
    /// stays bare, as it does after `OPN DB [LW 4]`.
    #[test]
    fn a_formal_open_stays_separate_like_an_indirect_open() {
        let open = |operand| Instr::op(0, vec![0; 4], mn!("OPN"), Some(operand));
        let access = || {
            Instr::op(
                4,
                vec![0; 4],
                mn!("L"),
                Some(Operand::Cell {
                    area: Area::Db,
                    width: crate::instr::Width::Word,
                    offset: 4,
                }),
            )
        };
        for operand in [
            Operand::Symbol("dbp".into()),
            Operand::MemoryIndirect {
                target: crate::instr::IndirectTarget::Block(BlockKind::Db),
                via: Box::new(Operand::Cell {
                    area: Area::L,
                    width: crate::instr::Width::Word,
                    offset: 4,
                }),
            },
        ] {
            let merged = fuse_open_db(vec![open(operand), access()], None);
            assert_eq!(merged.len(), 2);
            assert_eq!(merged[1].text(), "L DBW 4");
        }
        let literal = fuse_open_db(
            vec![
                Instr::op(
                    0,
                    vec![0; 2],
                    mn!("OPN"),
                    Some(Operand::Block {
                        kind: BlockKind::Db,
                        number: 15,
                    }),
                ),
                access(),
            ],
            None,
        );
        assert_eq!(literal.len(), 1);
        assert_eq!(literal[0].text(), "L DB15.DBW 4");
    }

    #[test]
    fn open_db_fuses_with_the_access_that_follows() {
        let cases: &[(&[u8], &[&str])] = &[
            (
                &[
                    0x20, 0x07, 0x7e, 0x46, 0x00, 0x0c, 0xfb, 0x78, 0x0b, 0xb8, 0x41, 0x42, 0x00,
                    0x00,
                ],
                &["T DB7.DBW 12", "= DB3000.DBX 0.2"],
            ),
            (
                &[0x20, 0x07, 0x7e, 0x46, 0, 0x0c, 0x7e, 0x46, 0, 0x0e],
                &["T DB7.DBW 12", "T DBW 14"],
            ),
            (&[0x20, 0x14, 0x01, 0x40, 0, 6], &["O DB20.DBX 6.0"]),
            (
                &[0xfb, 0x68, 0, 2, 0, 0x40, 2, 0x9a],
                &["OPN DB [LW 2]", "A DBX 666.0"],
            ),
            (&[0xfb, 0x78, 0, 20, 0x01, 0x40, 0, 6], &["O DB20.DBX 6.0"]),
            (&[0xfb, 0x78, 0, 20, 0x09, 0xc3, 0, 6], &["R DB20.DBX 6.3"]),
            (
                &[0xfb, 0x79, 0, 7, 0x7e, 0x56, 0x12, 0x34],
                &["OPN DI 7", "T DIW 4660"],
            ),
        ];
        for (bytes, expected) in cases {
            assert_eq!(
                lines(bytes, &Interface::default()),
                *expected,
                "{bytes:02x?}"
            );
        }
    }
}
