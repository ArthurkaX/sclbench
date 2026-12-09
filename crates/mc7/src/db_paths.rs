//! A DB address as the declared member it names (`DB3.DBW 14` is
//! `s.arr[2].w`). STEP 7 shows the member only under the DB's symbol
//! (`"DB_X".s.arr[2].w`, `DB3.DBW 14` without one); the symbol is applied
//! when the instruction is rendered (`symbols::operand_text`).
use crate::{blocks::Blocks, instr::*};

/// Replaces each `DBn.DBX b.i` / `DBn.DBW b` where a declared member of the
/// DB starts with [`Operand::DbPath`].
pub(crate) fn resolve_db_paths(instructions: &mut [Instr], blocks: &Blocks) {
    let name = |operand: &mut Operand| {
        if let Some(named) = db_path(operand, blocks) {
            *operand = named;
        }
    };
    for instruction in instructions {
        match &mut instruction.kind {
            InstrKind::Op {
                operand: Some(operand),
                ..
            } => name(operand),
            InstrKind::Call(call) => {
                for argument in &mut call.args {
                    name(&mut argument.actual);
                }
            }
            InstrKind::Op { operand: None, .. }
            | InstrKind::BlockCall { .. }
            | InstrKind::Unknown => {}
        }
    }
}

fn db_path(operand: &Operand, blocks: &Blocks) -> Option<Operand> {
    let Operand::Qualified { db, inner } = operand else {
        return None;
    };
    let (width, byte, bit) = match **inner {
        Operand::Bit {
            area: Area::Db,
            byte,
            bit,
        } => (Width::Bit, byte, bit),
        Operand::Cell {
            area: Area::Db,
            width,
            offset,
        } => (width, offset, 0),
        _ => return None,
    };
    let address = DbAddress {
        db: *db,
        width,
        byte,
        bit,
    };
    let path = blocks.db_member_path(address)?;
    Some(Operand::DbPath {
        path: path.to_owned(),
        address,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        GlobalSymbols,
        blocks::DbMembers,
        db_values::fixtures::{cat_ptrpath_db1280, cat_ptrpath2_db1286},
    };

    fn at(db: u16, inner: Operand) -> Operand {
        Operand::Qualified {
            db,
            inner: Box::new(inner),
        }
    }

    fn cell(width: Width, offset: u16) -> Operand {
        Operand::Cell {
            area: Area::Db,
            width,
            offset,
        }
    }

    fn bit(byte: u16, bit: u8) -> Operand {
        Operand::Bit {
            area: Area::Db,
            byte,
            bit,
        }
    }

    /// DB 1280 and DB 1286 of oracle runs cat_ptrpath and cat_ptrpath2
    /// (layouts in their fixtures). Whether the DB has a symbol does not
    /// matter here: it only changes how the member is shown.
    #[test]
    fn a_db_address_names_the_member_loaded_there() {
        use Width::{Byte, Dword, Word};
        let mut blocks = Blocks::default();
        blocks.insert_data_block(1280, DbMembers::Declared(cat_ptrpath_db1280().members));
        blocks.insert_data_block(1286, DbMembers::Declared(cat_ptrpath2_db1286().members));
        let rows = [
            (1280, cell(Word, 0), Some("a")),
            (1280, cell(Byte, 0), None),
            (1280, cell(Byte, 3), Some("s.y")),
            (1280, cell(Word, 14), Some("s.arr[2].w")),
            (1280, cell(Byte, 9), Some("s.arr[1].c[1]")),
            // s.arr and s.arr[1] start at 4 but are not loaded whole; their
            // first member is a BYTE.
            (1280, cell(Word, 4), None),
            (1280, cell(Dword, 20), Some("d")),
            (1280, bit(0, 0), None),
            (1286, cell(Word, 0), Some("in1")),
            (1286, bit(14, 2), Some("st.arr[2].c[2]")),
            (1286, bit(14, 4), None),
            (1281, cell(Word, 0), None),
        ];
        for (db, inner, path) in rows {
            let operand = at(db, inner.clone());
            let mut instructions = [Instr::op(0, Vec::new(), mn!("L"), Some(operand.clone()))];
            resolve_db_paths(&mut instructions, &blocks);
            let (width, byte, bit) = match inner {
                Operand::Bit { byte, bit, .. } => (Width::Bit, byte, bit),
                Operand::Cell { width, offset, .. } => (width, offset, 0),
                _ => unreachable!("the rows hold DB bits and cells"),
            };
            let address = DbAddress {
                db,
                width,
                byte,
                bit,
            };
            assert_eq!(address.operand(), operand);
            let expected = path.map_or(operand.clone(), |path| Operand::DbPath {
                path: path.to_owned(),
                address,
            });
            let InstrKind::Op { operand: named, .. } = &instructions[0].kind else {
                unreachable!("an Op stays an Op");
            };
            assert_eq!(named.as_ref(), Some(&expected), "{operand}");
        }
        // An address without its DB is no member.
        let mut instructions = [Instr::op(0, Vec::new(), mn!("L"), Some(cell(Word, 0)))];
        resolve_db_paths(&mut instructions, &blocks);
        assert!(matches!(
            &instructions[0].kind,
            InstrKind::Op {
                operand: Some(Operand::Cell { .. }),
                ..
            }
        ));
    }

    #[test]
    fn a_db_path_reads_as_the_symbol_and_the_member() {
        let path = |path: &str| {
            Instr::op(
                0,
                Vec::new(),
                mn!("L"),
                Some(Operand::DbPath {
                    path: path.to_owned(),
                    address: DbAddress {
                        db: 3,
                        width: Width::Word,
                        byte: 0,
                        bit: 0,
                    },
                }),
            )
        };
        let mut symbols = GlobalSymbols::default();
        symbols.name_block(BlockKind::Db, 3, "SYM_DB".to_owned());
        assert_eq!(
            path("s.arr[2].w").text_named(&symbols),
            "L \"SYM_DB\".s.arr[2].w"
        );
        // A first component that reads as an address is escaped.
        assert_eq!(path("mw.x").text_named(&symbols), "L \"SYM_DB\".#mw.x");
        // Without the DB's symbol STEP 7 shows the address.
        assert_eq!(
            path("s.arr[2].w").text_named(&GlobalSymbols::default()),
            "L DB3.DBW 0"
        );
        assert_eq!(path("s.arr[2].w").text(), "L DB3.DBW 0");
    }
}
