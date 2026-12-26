use crate::{
    blocks::Blocks, decode::*, instr::Instr, interface::Interface, network::*,
    symbols::GlobalSymbols,
};
pub fn stl(code: &[u8], iface: &Interface) -> String {
    stl_with_calls(code, iface, &Blocks::default())
}

pub fn stl_with_calls(code: &[u8], iface: &Interface, blocks: &Blocks) -> String {
    render_stl(decode_with_calls(code, iface, blocks))
}

pub fn stl_with_network_table(
    code: &[u8],
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
) -> String {
    stl_lines(code, iface, blocks, network_table)
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// One printed line of a listing: a network header, a standalone comment
/// or blank line from the stored records, or one rendered line of an
/// instruction (a CALL may render several).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingLine {
    /// The byte offset of the instruction this rendered line belongs to;
    /// network headers, standalone comments and blank lines have none.
    pub offset: Option<usize>,
    pub text: String,
    /// The stored inline comments (`//<text>`) of this rendered line;
    /// empty for every other line.
    pub comments: Vec<String>,
    /// For an instruction line: its 0-based line within the instruction's
    /// rendered text and how many lines that text has.
    pub part: Option<ListingPart>,
}

/// Which rendered line of its instruction a [`ListingLine`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListingPart {
    pub index: usize,
    pub count: usize,
}

/// The listing line by line, each instruction with its byte offset.
pub fn stl_lines(
    code: &[u8],
    iface: &Interface,
    blocks: &Blocks,
    network_table: Option<&NetworkTable>,
) -> Vec<ListingLine> {
    let decoded = decode_code(code, iface, blocks, network_table);
    listing_with(
        decoded.instructions,
        Some(&decoded.statement_spans),
        network_table,
        None,
        false,
    )
}

/// Decoded instructions as listing lines, a network header before each
/// network's first instruction, with the global `symbols` if there are.
/// Stored network records add a line per comment and blank line and attach
/// inline comments to the statement line they belong to. Without the
/// decoder's raw spans the statement numbers count rendered instruction
/// lines, so a CALL and each of its argument lines are one statement each;
/// the decoder's listing passes the spans so a handwritten folded far
/// access accounts for every raw statement it replaces; a canonical
/// compiler expansion is one source statement.
pub fn listing(
    decoded: Vec<Instr>,
    network_table: Option<&NetworkTable>,
    symbols: Option<&GlobalSymbols>,
) -> Vec<ListingLine> {
    listing_with(decoded, None, network_table, symbols, false)
}

/// [`listing`] with the stored statement span of each instruction from the
/// decoder, so a folded instruction accounts for every raw statement.
pub fn listing_with_spans(
    decoded: Vec<Instr>,
    spans: &[usize],
    network_table: Option<&NetworkTable>,
    symbols: Option<&GlobalSymbols>,
) -> Vec<ListingLine> {
    listing_with(decoded, Some(spans), network_table, symbols, false)
}

/// [`listing`] for a source a build writes: a bare DB/DI address takes no
/// DB path name (it would compile to an `OPN`), and the name kept for the
/// reader follows the instruction as a comment when it has none of its own.
pub fn listing_for_source(
    decoded: Vec<Instr>,
    network_table: Option<&NetworkTable>,
    symbols: Option<&GlobalSymbols>,
) -> Vec<ListingLine> {
    listing_with(decoded, None, network_table, symbols, true)
}

/// [`listing_for_source`] with the decoder's stored statement spans.
pub fn listing_for_source_with_spans(
    decoded: Vec<Instr>,
    spans: &[usize],
    network_table: Option<&NetworkTable>,
    symbols: Option<&GlobalSymbols>,
) -> Vec<ListingLine> {
    listing_with(decoded, Some(spans), network_table, symbols, true)
}

fn listing_with(
    decoded: Vec<Instr>,
    spans: Option<&[usize]>,
    network_table: Option<&NetworkTable>,
    symbols: Option<&GlobalSymbols>,
    source: bool,
) -> Vec<ListingLine> {
    let source_symbols = source.then(|| symbols.map(GlobalSymbols::for_source));
    let rendered_symbols = if source {
        source_symbols.as_ref().and_then(Option::as_ref)
    } else {
        symbols
    };
    let starts = network_table.map(NetworkTable::starts).unwrap_or_default();
    let mut lines = Vec::new();
    let mut next_start = 0;
    let mut statement = 0usize;
    let mut note: Option<&NetworkText> = None;
    let mut cursor = 0usize;
    for (instruction_index, instr) in decoded.into_iter().enumerate() {
        let span = spans
            .and_then(|spans| spans.get(instruction_index))
            .copied()
            .unwrap_or(1);
        while let Some(start) = starts.get(next_start).copied() {
            if start > instr.offset {
                break;
            }
            if start == instr.offset {
                lines.push(ListingLine {
                    offset: None,
                    text: network_header(network_table, next_start),
                    comments: Vec::new(),
                    part: None,
                });
                note = network_table
                    .and_then(|table| table.network_texts.as_ref())
                    .and_then(|networks| networks.get(next_start));
                cursor = 0;
                statement = 0;
                push_after(note, &mut cursor, 0, &mut lines);
            }
            next_start += 1;
        }
        let suppressed = if source {
            symbols
                .map(|symbols| suppressed_names(&instr, symbols))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let text = match (source, rendered_symbols) {
            (true, Some(symbols)) => instr.source_text_named(symbols),
            (true, None) => instr.source_text(),
            (false, Some(symbols)) => instr.text_named(symbols),
            (false, None) => instr.text(),
        };
        let rendered = text.split('\n').collect::<Vec<_>>();
        let count = rendered.len();
        if span > 1 && count == 1 {
            let first = statement + 1;
            statement += span;
            let mut inline = Vec::new();
            let mut after = Vec::new();
            if let Some(note) = note {
                while cursor < note.entries.len() && note.entries[cursor].statement < first {
                    cursor += 1;
                }
                while cursor < note.entries.len() && note.entries[cursor].statement <= statement {
                    match &note.entries[cursor].kind {
                        NetworkEntryKind::Inline(comment) => inline.push(comment.clone()),
                        NetworkEntryKind::SeparateOpen(comment) if !comment.is_empty() => {
                            inline.push(comment.clone());
                        }
                        NetworkEntryKind::SeparateOpen(_) => {}
                        NetworkEntryKind::Comment(comment) => {
                            after.push(format!("//{comment}"));
                        }
                        NetworkEntryKind::Blank => after.push(String::new()),
                    }
                    cursor += 1;
                }
            }
            if inline.is_empty() {
                for (at, name) in &suppressed {
                    if *at == 0 {
                        inline.push(format!(" {name}"));
                    }
                }
            }
            lines.push(ListingLine {
                offset: Some(instr.offset),
                text: format!("      {}", rendered[0]),
                comments: inline,
                part: Some(ListingPart { index: 0, count }),
            });
            for text in after {
                lines.push(ListingLine {
                    offset: None,
                    text,
                    comments: Vec::new(),
                    part: None,
                });
            }
            continue;
        }
        for (index, rendered_line) in rendered.into_iter().enumerate() {
            statement += 1;
            let mut inline = Vec::new();
            let mut after = Vec::new();
            if let Some(note) = note {
                while cursor < note.entries.len() && note.entries[cursor].statement < statement {
                    cursor += 1;
                }
                while cursor < note.entries.len() && note.entries[cursor].statement == statement {
                    match &note.entries[cursor].kind {
                        NetworkEntryKind::Inline(comment) => inline.push(comment.clone()),
                        NetworkEntryKind::SeparateOpen(comment) if !comment.is_empty() => {
                            inline.push(comment.clone());
                        }
                        NetworkEntryKind::SeparateOpen(_) => {}
                        NetworkEntryKind::Comment(comment) => {
                            after.push(format!("//{comment}"));
                        }
                        NetworkEntryKind::Blank => after.push(String::new()),
                    }
                    cursor += 1;
                }
            }
            if inline.is_empty() {
                for (at, name) in &suppressed {
                    if *at == index {
                        inline.push(format!(" {name}"));
                    }
                }
            }
            lines.push(ListingLine {
                offset: Some(instr.offset),
                text: if index == 0 {
                    format!("      {rendered_line}")
                } else {
                    rendered_line.to_owned()
                },
                comments: inline,
                part: Some(ListingPart { index, count }),
            });
            for text in after {
                lines.push(ListingLine {
                    offset: None,
                    text,
                    comments: Vec::new(),
                    part: None,
                });
            }
        }
    }
    lines
}

/// Names `symbols` gives bare DB/DI operands that a source leaves out,
/// with the rendered line of the instruction each belongs to.
fn suppressed_names(instr: &Instr, symbols: &GlobalSymbols) -> Vec<(usize, String)> {
    use crate::instr::{CallForm, InstrKind};
    match &instr.kind {
        InstrKind::Op {
            operand: Some(operand),
            ..
        } => symbols
            .db_path_name(operand)
            .map(|name| vec![(0, name.to_owned())])
            .unwrap_or_default(),
        InstrKind::Call(call) if matches!(call.form, CallForm::Parameters) => call
            .args
            .iter()
            .enumerate()
            .filter_map(|(index, argument)| {
                symbols
                    .db_path_name(&argument.actual)
                    .map(|name| (index + 1, name.to_owned()))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Append the standalone comment and blank lines stored at `statement`
/// (0: before the network's first line), advancing the entry cursor.
fn push_after(
    note: Option<&NetworkText>,
    cursor: &mut usize,
    statement: usize,
    lines: &mut Vec<ListingLine>,
) {
    let Some(note) = note else {
        return;
    };
    while *cursor < note.entries.len() && note.entries[*cursor].statement < statement {
        *cursor += 1;
    }
    while *cursor < note.entries.len() && note.entries[*cursor].statement == statement {
        match &note.entries[*cursor].kind {
            NetworkEntryKind::Comment(comment) => lines.push(ListingLine {
                offset: None,
                text: format!("//{comment}"),
                comments: Vec::new(),
                part: None,
            }),
            NetworkEntryKind::Blank => lines.push(ListingLine {
                offset: None,
                text: String::new(),
                comments: Vec::new(),
                part: None,
            }),
            _ => {}
        }
        *cursor += 1;
    }
}

/// A network's header as STEP 7 generated source spells it: `NETWORK`,
/// `TITLE =<title>` and one `//<comment line>` per stored comment line.
fn network_header(network_table: Option<&NetworkTable>, index: usize) -> String {
    let mut text = "NETWORK\nTITLE =".to_owned();
    let Some(note) = network_table
        .and_then(|table| table.network_texts.as_ref())
        .and_then(|networks| networks.get(index))
    else {
        return text;
    };
    text.push_str(&note.title);
    if !note.comment.is_empty() {
        for line in note.comment.split('\n') {
            text.push_str("\n//");
            text.push_str(line);
        }
    }
    text
}

pub(crate) fn render_stl(instructions: Vec<Instr>) -> String {
    instructions
        .into_iter()
        .map(render_instr)
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn render_instr(i: Instr) -> String {
    format!("      {}", i.text())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_headers_come_from_the_observed_boundaries() {
        let table = NetworkTable::parse(&[0x02, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, 0x00]).unwrap();
        let rendered = stl_with_network_table(
            &[0x68, 0x1d, 0x68, 0x1c, 0x65, 0x00],
            &Interface::default(),
            &Blocks::default(),
            Some(&table),
        );
        assert_eq!(
            rendered,
            "NETWORK\nTITLE =\n      SET\nNETWORK\nTITLE =\n      CLR"
        );
    }

    #[test]
    fn network_headers_and_statements_carry_their_stored_texts() {
        use crate::network::{NetworkEntry, NetworkEntryKind, NetworkTable, NetworkText};
        let table = NetworkTable {
            code_lengths: vec![2, 2],
            network_texts: Some(vec![
                NetworkText {
                    title: "First".to_owned(),
                    comment: " Comment one\nComment two".to_owned(),
                    entries: vec![NetworkEntry {
                        statement: 1,
                        kind: NetworkEntryKind::Inline(" first note".to_owned()),
                    }],
                },
                NetworkText {
                    title: String::new(),
                    comment: String::new(),
                    entries: vec![NetworkEntry {
                        statement: 1,
                        kind: NetworkEntryKind::Inline(String::new()),
                    }],
                },
            ]),
            ..NetworkTable::default()
        };
        let lines = stl_lines(
            &[0x68, 0x1d, 0x68, 0x1c],
            &Interface::default(),
            &Blocks::default(),
            Some(&table),
        );
        assert_eq!(
            lines[0].text,
            "NETWORK\nTITLE =First\n// Comment one\n//Comment two"
        );
        assert_eq!(lines[1].text, "      SET");
        assert_eq!(lines[1].comments, [" first note"]);
        assert_eq!(lines[2].text, "NETWORK\nTITLE =");
        assert_eq!(lines[2].comments, Vec::<String>::new());
        assert_eq!(lines[3].text, "      CLR");
        assert_eq!(lines[3].comments, [""]);
    }

    #[test]
    fn a_multiline_call_counts_each_rendered_line_for_stored_entries() {
        use crate::instr::{Argument, Call, CallForm, CallTarget};
        use crate::network::{NetworkEntry, NetworkEntryKind, NetworkText};
        use crate::{Area, BlockKind, Mnemonic, NetworkTable, Operand, Width};
        let table = NetworkTable {
            code_lengths: vec![6],
            network_texts: Some(vec![NetworkText {
                title: "Call".to_owned(),
                comment: String::new(),
                entries: vec![
                    NetworkEntry {
                        statement: 0,
                        kind: NetworkEntryKind::Comment("Notes".to_owned()),
                    },
                    NetworkEntry {
                        statement: 0,
                        kind: NetworkEntryKind::Blank,
                    },
                    NetworkEntry {
                        statement: 1,
                        kind: NetworkEntryKind::Inline(" on set".to_owned()),
                    },
                    NetworkEntry {
                        statement: 1,
                        kind: NetworkEntryKind::Comment("after set".to_owned()),
                    },
                    NetworkEntry {
                        statement: 2,
                        kind: NetworkEntryKind::Blank,
                    },
                    NetworkEntry {
                        statement: 3,
                        kind: NetworkEntryKind::Inline(" arg a".to_owned()),
                    },
                    NetworkEntry {
                        statement: 4,
                        kind: NetworkEntryKind::Inline(" arg b".to_owned()),
                    },
                    NetworkEntry {
                        statement: 4,
                        kind: NetworkEntryKind::Blank,
                    },
                ],
            }]),
            ..NetworkTable::default()
        };
        let call = Call {
            target: CallTarget::Block {
                kind: BlockKind::Fc,
                number: 21,
            },
            args: vec![
                Argument {
                    formal: "a".to_owned(),
                    actual: Operand::Cell {
                        area: Area::M,
                        width: Width::Word,
                        offset: 10,
                    },
                },
                Argument {
                    formal: "b".to_owned(),
                    actual: Operand::Cell {
                        area: Area::M,
                        width: Width::Word,
                        offset: 12,
                    },
                },
            ],
            form: CallForm::Parameters,
        };
        let decoded = vec![
            Instr::op(0, Vec::new(), Mnemonic::Set, None),
            Instr::call(2, Vec::new(), call),
        ];
        let lines = listing(decoded, Some(&table), None);
        let texts = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            [
                "NETWORK\nTITLE =Call",
                "//Notes",
                "",
                "      SET",
                "//after set",
                "      CALL FC 21 (",
                "",
                "a := MW 10,",
                "b := MW 12)",
                "",
            ]
        );
        assert_eq!(lines[3].comments, [" on set"]);
        assert_eq!(lines[5].part, Some(ListingPart { index: 0, count: 3 }));
        assert_eq!(lines[7].comments, [" arg a"]);
        assert_eq!(lines[8].part, Some(ListingPart { index: 2, count: 3 }));
        assert_eq!(lines[8].comments, [" arg b"]);
        assert_eq!(lines[5].offset, Some(2));
        assert_eq!(lines[8].offset, Some(2));
    }

    #[test]
    fn a_source_leaves_db_paths_on_bare_addresses_to_comments() {
        use crate::instr::{Argument, Call, CallForm, CallTarget};
        use crate::network::{NetworkEntry, NetworkEntryKind, NetworkTable, NetworkText};
        use crate::{Area, BlockKind, GlobalAddress, GlobalSymbols, Mnemonic, Operand, Width};
        let mut symbols = GlobalSymbols::default();
        symbols.name_address(
            GlobalAddress::Cell {
                area: Area::Db,
                width: Width::Word,
                offset: 2,
            },
            "\"DB_X\".Member".to_owned(),
        );
        symbols.name_address(
            GlobalAddress::Bit {
                area: Area::Di,
                byte: 5,
                bit: 1,
            },
            "\"DB_Y\".flag".to_owned(),
        );
        symbols.name_address(
            GlobalAddress::Cell {
                area: Area::M,
                width: Width::Word,
                offset: 10,
            },
            "mw_sym".to_owned(),
        );
        let decoded = vec![
            Instr::op(
                0,
                Vec::new(),
                Mnemonic::L,
                Some(Operand::Cell {
                    area: Area::Db,
                    width: Width::Word,
                    offset: 2,
                }),
            ),
            Instr::op(
                2,
                Vec::new(),
                Mnemonic::T,
                Some(Operand::Bit {
                    area: Area::Di,
                    byte: 5,
                    bit: 1,
                }),
            ),
            Instr::op(
                4,
                Vec::new(),
                Mnemonic::L,
                Some(Operand::Cell {
                    area: Area::M,
                    width: Width::Word,
                    offset: 10,
                }),
            ),
            Instr::call(
                6,
                Vec::new(),
                Call {
                    target: CallTarget::Block {
                        kind: BlockKind::Fc,
                        number: 21,
                    },
                    args: vec![
                        Argument {
                            formal: "a".to_owned(),
                            actual: Operand::Cell {
                                area: Area::Db,
                                width: Width::Word,
                                offset: 2,
                            },
                        },
                        Argument {
                            formal: "b".to_owned(),
                            actual: Operand::Cell {
                                area: Area::M,
                                width: Width::Word,
                                offset: 10,
                            },
                        },
                    ],
                    form: CallForm::Parameters,
                },
            ),
        ];
        let table = NetworkTable {
            code_lengths: vec![8],
            network_texts: Some(vec![NetworkText {
                title: String::new(),
                comment: String::new(),
                entries: vec![
                    NetworkEntry {
                        statement: 2,
                        kind: NetworkEntryKind::Inline(" own".to_owned()),
                    },
                    NetworkEntry {
                        statement: 6,
                        kind: NetworkEntryKind::Inline(" arg".to_owned()),
                    },
                ],
            }]),
            ..NetworkTable::default()
        };
        let listing = listing(decoded.clone(), Some(&table), Some(&symbols));
        assert_eq!(listing[1].text, "      L \"DB_X\".Member");
        assert_eq!(listing[2].text, "      T \"DB_Y\".flag");
        assert_eq!(listing[3].text, "      L \"mw_sym\"");
        assert_eq!(listing[5].text, "a := \"DB_X\".Member,");
        let source = listing_for_source(decoded, Some(&table), Some(&symbols));
        assert_eq!(source[1].text, "      L DBW 2");
        assert_eq!(source[1].comments, [" \"DB_X\".Member"]);
        // An own comment stays, without the name behind it.
        assert_eq!(source[2].text, "      T DIX 5.1");
        assert_eq!(source[2].comments, [" own"]);
        // A name that is not a DB path stays on a bare address.
        assert_eq!(source[3].text, "      L \"mw_sym\"");
        assert!(source[3].comments.is_empty());
        assert_eq!(source[5].text, "a := DBW 2,");
        assert_eq!(source[5].comments, [" \"DB_X\".Member"]);
        assert_eq!(source[6].text, "b := \"mw_sym\")");
        assert_eq!(source[6].comments, [" arg"]);
    }

    #[test]
    fn source_reals_use_an_exact_literal_only_in_source_text() {
        use crate::instr::{Argument, Call, CallForm, CallTarget};
        use crate::{BlockKind, Blocks, Interface, Operand};
        let decoded = decode_code(
            &[0x38, 0x01, 0x40, 0x13, 0x5d, 0x8e],
            &Interface::default(),
            &Blocks::default(),
            None,
        );
        let listing_text = listing(decoded.instructions.clone(), None, None);
        let source = listing_for_source(decoded.instructions, None, None);
        assert_eq!(listing_text[0].text, "      L 2.302585e+00");
        assert_eq!(source[0].text, "      L 2.3025851e+00");
        let call = Instr::call(
            0,
            Vec::new(),
            Call {
                target: CallTarget::Block {
                    kind: BlockKind::Fc,
                    number: 21,
                },
                args: vec![Argument {
                    formal: "r".to_owned(),
                    actual: Operand::Const(crate::Constant::Real(0x4013_5d8e)),
                }],
                form: CallForm::Parameters,
            },
        );
        assert_eq!(call.text(), "CALL FC 21 (\nr := 2.302585e+00)");
        assert_eq!(call.source_text(), "CALL FC 21 (\nr := 2.3025851e+00)");
    }

    #[test]
    fn lines_carry_the_byte_offset_of_each_instruction() {
        let table = NetworkTable::parse(&[0x02, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, 0x00]).unwrap();
        let lines = stl_lines(
            &[0x68, 0x1d, 0x68, 0x1c, 0x65, 0x00],
            &Interface::default(),
            &Blocks::default(),
            Some(&table),
        );
        let offsets = lines.iter().map(|line| line.offset).collect::<Vec<_>>();
        assert_eq!(offsets, [None, Some(0), None, Some(2)]);
    }
}
