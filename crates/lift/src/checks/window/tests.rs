//! Synthetic windows in the shapes of oracle lift141 FC 3531 (optimized),
//! lift143 FC 3561 (an open chain saved before the check), lift219 FC 3863
//! (a check after a call), lift499 FC11533 (after ABS) and lift511
//! FC11951 (unoptimized), and changes the proof must refuse.

use super::bounds_checks;
use sclbench_mc7::{Area, BlockKind, Constant, Instr, InstrKind, Jump, Mnemonic, Operand, Width};

/// STL lines as instructions two bytes apart; a jump names the index it
/// goes to, `UC FC n` calls without parameters.
fn code(lines: &[&str]) -> Vec<Instr> {
    lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let (mnemonic, operand) = line.split_once(' ').unwrap_or((line, ""));
            let kind = match operand.strip_prefix("FC ") {
                Some(number) if mnemonic == "UC" => InstrKind::BlockCall {
                    conditional: false,
                    block: Operand::Block {
                        kind: BlockKind::Fc,
                        number: number.parse().expect("a block number"),
                    },
                    parameters: None,
                },
                _ => {
                    let mnemonic = Mnemonic::parse(mnemonic).expect("an STL mnemonic");
                    let operand = (!operand.is_empty()).then(|| parse(operand, mnemonic, at));
                    InstrKind::Op { mnemonic, operand }
                }
            };
            Instr {
                offset: 2 * at,
                bytes: vec![0, 0],
                label: None,
                kind,
            }
        })
        .collect()
}

fn parse(operand: &str, mnemonic: Mnemonic, at: usize) -> Operand {
    if mnemonic.text().starts_with('J') {
        let to: i32 = operand.parse().expect("a target index");
        return Operand::Jump(Jump::Relative {
            words: to - at as i32,
        });
    }
    if let Some(value) = operand.strip_prefix("L#") {
        return Operand::Const(Constant::Dint(value.parse().expect("a DINT")));
    }
    if let Some(name) = operand.strip_prefix('#') {
        return Operand::Symbol(name.to_owned());
    }
    let (area, address) = operand.split_once(' ').expect("an area and an address");
    if let Some((byte, bit)) = address.split_once('.') {
        let area = match area {
            "L" => Area::L,
            "M" => Area::M,
            _ => panic!("a bit area"),
        };
        return Operand::Bit {
            area,
            byte: byte.parse().expect("a byte"),
            bit: bit.parse().expect("a bit"),
        };
    }
    let width = match area {
        "LB" => Width::Byte,
        "LW" => Width::Word,
        "LD" => Width::Dword,
        _ => panic!("a local cell"),
    };
    Operand::Local {
        width,
        offset: address.parse().expect("an offset"),
    }
}

const PROLOGUE: [&str; 3] = ["SET", "SAVE", "= L 0.1"];

/// The optimized check after `L #i; ITD`, instructions 5 to 14.
const OPTIMIZED: [&str; 10] = [
    "L L#1", ">=D", "A L 0.1", "= L 0.1", "TAK", "L L#10", "<=D", "A L 0.1", "= L 0.1", "TAK",
];

fn rows() -> Vec<(&'static str, Vec<&'static str>, Vec<usize>)> {
    let block = |body: &[&'static str]| PROLOGUE.iter().chain(body).copied().collect::<Vec<_>>();
    let optimized = |after: &[&'static str]| {
        let mut body = vec!["L #i", "ITD"];
        body.extend(OPTIMIZED);
        body.extend(after);
        block(&body)
    };
    vec![
        (
            "optimized",
            optimized(&["L L#1", "-D", "T #x"]),
            (5..15).collect(),
        ),
        (
            "the end saves the flag the check stored",
            optimized(&["L L#1", "-D", "T #x", "SAVE", "BE"]),
            (5..15).collect(),
        ),
        (
            "an open chain saved first stays",
            block(&[
                "A M 0.0", "L #i", "ITD", "L L#1", "= L 0.2", ">=D", "A L 0.1", "= L 0.1", "TAK",
                "L L#10", "<=D", "A L 0.1", "= L 0.1", "TAK", "L L#1", "-D", "T #x", "A L 0.2",
                "= M 0.1",
            ]),
            [6].into_iter().chain(8..17).collect(),
        ),
        (
            "after a call, which closes the chain",
            block(&[
                "A M 0.0", "UC FC 1", "L #i", "ITD", "L L#1", ">=D", "A L 0.1", "= L 0.1", "TAK",
                "L L#10", "<=D", "A L 0.1", "= L 0.1", "TAK", "L L#1", "-D", "T #x",
            ]),
            (7..17).collect(),
        ),
        (
            "a call after the check takes the flag in RLO",
            optimized(&["L L#1", "-D", "T #x", "UC FC 1"]),
            (5..15).collect(),
        ),
        (
            "after a REAL function, which leaves the chain as it is",
            block(&[
                "L #r", "ABS", "T #y", "L #i", "ITD", "L L#1", ">=D", "A L 0.1", "= L 0.1", "TAK",
                "L L#10", "<=D", "A L 0.1", "= L 0.1", "TAK", "L L#1", "-D", "T #x",
            ]),
            (8..18).collect(),
        ),
        (
            "unoptimized",
            block(&[
                "L #i", "ITD", "T LD 36", "L LD 36", "L L#1", ">=D", "= L 34.2", "A L 34.2",
                "A L 0.1", "= L 0.1", "L LD 36", "L L#4", "<=D", "= L 34.2", "A L 34.2", "A L 0.1",
                "= L 0.1", "L LD 36", "L L#1", "-D", "T #x",
            ]),
            (6..20).collect(),
        ),
        (
            "the source stores a comparison in OK",
            block(&["L LD 4", "L L#3", ">=D", "= L 0.1", "L LD 8", "T #x"]),
            vec![],
        ),
        (
            "a bound that is not a constant",
            block(&[
                "L LD 4", "L LD 8", ">=D", "A L 0.1", "= L 0.1", "L LD 8", "T #x",
            ]),
            vec![],
        ),
        (
            "RLO read after the check: only its first half goes",
            optimized(&["= M 0.1"]),
            (5..10).collect(),
        ),
        (
            "the second half leaves ACCU1 changed",
            block(&[
                "L #i", "ITD", "L L#1", ">=D", "A L 0.1", "= L 0.1", "TAK", "L L#10", "<=D",
                "A L 0.1", "= L 0.1", "L L#1", "-D", "T #x",
            ]),
            (5..10).collect(),
        ),
        (
            "a jump lands inside",
            optimized(&["L L#1", "-D", "T #x", "JU 11"]),
            (5..10).collect(),
        ),
        (
            "a spilled bit read later stays",
            block(&[
                "L #i", "ITD", "T LD 36", "L LD 36", "L L#1", ">=D", "= L 34.2", "A L 34.2",
                "A L 0.1", "= L 0.1", "L LD 36", "L L#1", "-D", "T #x", "A L 34.2", "= M 0.1",
            ]),
            vec![],
        ),
    ]
}

#[test]
fn bounds_checks_are_proven_windows() {
    let flag = Operand::Bit {
        area: Area::L,
        byte: 0,
        bit: 1,
    };
    for (name, lines, dropped) in rows() {
        let found: Vec<usize> = bounds_checks(&code(&lines), &flag).concat();
        assert_eq!(found, dropped, "{name}");
    }
}
