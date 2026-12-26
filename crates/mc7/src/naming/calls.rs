use crate::datatype::{DataType, Section};

/// Formal parameters of the S7 system functions and function blocks that the
/// corpus calls, in declaration order as (name, area, type): area 1 input,
/// 2 output, 3 in/out. Written from the published "System Software for
/// S7-300/400 — System and Standard Functions" reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SystemFormal {
    pub name: String,
    pub section: Section,
    pub ty: DataType,
}

pub(crate) fn system_formals(is_sfc: bool, number: u16) -> Option<Vec<SystemFormal>> {
    let formals = match is_sfc {
        true => sfc_formals(number)?,
        false => sfb_formals(number)?,
    };
    Some(
        formals
            .iter()
            .map(|(name, section, ty)| SystemFormal {
                name: (*name).to_owned(),
                section: Section::from_code(*section),
                ty: DataType::from_code(*ty),
            })
            .collect(),
    )
}

fn sfc_formals(number: u16) -> Option<&'static [(&'static str, u8, u8)]> {
    let formals: &'static [(&'static str, u8, u8)] = match number {
        0 => &[("PDT", 1, 14), ("RET_VAL", 2, 5)],
        1 => &[("RET_VAL", 2, 5), ("CDT", 2, 14)],
        13 => &[
            ("REQ", 1, 1),
            ("LADDR", 1, 4),
            ("RET_VAL", 2, 5),
            ("RECORD", 2, 0x16),
            ("BUSY", 2, 1),
        ],
        14 => &[("LADDR", 1, 4), ("RET_VAL", 2, 5), ("RECORD", 3, 0x16)],
        15 => &[("LADDR", 1, 4), ("RECORD", 3, 0x16), ("RET_VAL", 2, 5)],
        20 => &[("SRCBLK", 1, 0x16), ("RET_VAL", 2, 5), ("DSTBLK", 2, 0x16)],
        // SFC 21/22's library declaration omits the implicit result the
        // record has between the inputs and the last output; STEP 7 prints
        // it in a call (`CALL "FILL" ( BVAL := .., RET_VAL := .., BLK := ..)`).
        21 => &[("BVAL", 1, 0x16), ("RET_VAL", 6, 5), ("BLK", 2, 0x16)],
        22 => &[
            ("LOW_LIMIT", 1, 4),
            ("UP_LIMIT", 1, 4),
            ("COUNT", 1, 4),
            ("RET_VAL", 6, 5),
            ("DB_NUMBER", 2, 4),
        ],
        24 => &[
            ("DB_NUMBER", 1, 4),
            ("RET_VAL", 2, 5),
            ("DB_LENGTH", 2, 4),
            ("WRITE_PROT", 2, 1),
        ],
        26 => &[("PART", 1, 2), ("RET_VAL", 2, 5), ("FLADDR", 2, 4)],
        // The library text has no declaration for these result-only SFCs:
        // the record carries only the result (`05 06` INT, `0b 06` TIME).
        41 | 42 => &[("RET_VAL", 6, 5)],
        46 => &[],
        51 => &[
            ("REQ", 1, 1),
            ("SZL_ID", 1, 4),
            ("INDEX", 1, 4),
            ("RET_VAL", 2, 5),
            ("BUSY", 2, 1),
            ("SZL_HEADER", 2, 0x11),
            ("DR", 2, 0x16),
        ],
        64 => &[("RET_VAL", 6, 11)],
        58 => &[
            ("REQ", 1, 1),
            ("IOID", 1, 2),
            ("LADDR", 1, 4),
            ("RECNUM", 1, 2),
            ("RECORD", 1, 0x16),
            ("RET_VAL", 2, 5),
            ("BUSY", 2, 1),
        ],
        59 => &[
            ("REQ", 1, 1),
            ("IOID", 1, 2),
            ("LADDR", 1, 4),
            ("RECNUM", 1, 2),
            ("RET_VAL", 2, 5),
            ("BUSY", 2, 1),
            ("RECORD", 2, 0x16),
        ],
        _ => return None,
    };
    Some(formals)
}

fn sfb_formals(number: u16) -> Option<&'static [(&'static str, u8, u8)]> {
    let formals: &'static [(&'static str, u8, u8)] = match number {
        // TP, TON and TOF share one interface (system function reference).
        3..=5 => &[
            ("IN", 1, 1),
            ("PT", 1, 11),
            ("Q", 2, 1),
            ("ET", 2, 11),
            ("STATE", 4, 2),
            ("STIME", 4, 11),
            ("ATIME", 4, 11),
        ],
        12 => &[
            ("REQ", 1, 1),
            ("R", 1, 1),
            ("ID", 1, 4),
            ("R_ID", 1, 6),
            ("DONE", 2, 1),
            ("ERROR", 2, 1),
            ("STATUS", 2, 4),
            ("SD_1", 3, 0x16),
            ("LEN", 3, 4),
            ("INDEX", 4, 4),
        ],
        13 => &[
            ("EN_R", 1, 1),
            ("ID", 1, 4),
            ("R_ID", 1, 6),
            ("NDR", 2, 1),
            ("ERROR", 2, 1),
            ("STATUS", 2, 4),
            ("RD_1", 3, 0x16),
            ("LEN", 3, 4),
            ("INDEX", 4, 4),
        ],
        14 => &[
            ("REQ", 1, 1),
            ("ID", 1, 4),
            ("NDR", 2, 1),
            ("ERROR", 2, 1),
            ("STATUS", 2, 4),
            ("ADDR_1", 3, 0x16),
            ("ADDR_2", 3, 0x16),
            ("ADDR_3", 3, 0x16),
            ("ADDR_4", 3, 0x16),
            ("RD_1", 3, 0x16),
            ("RD_2", 3, 0x16),
            ("RD_3", 3, 0x16),
            ("RD_4", 3, 0x16),
            ("INDEX", 4, 4),
        ],
        15 => &[
            ("REQ", 1, 1),
            ("ID", 1, 4),
            ("DONE", 2, 1),
            ("ERROR", 2, 1),
            ("STATUS", 2, 4),
            ("ADDR_1", 3, 0x16),
            ("ADDR_2", 3, 0x16),
            ("ADDR_3", 3, 0x16),
            ("ADDR_4", 3, 0x16),
            ("SD_1", 3, 0x16),
            ("SD_2", 3, 0x16),
            ("SD_3", 3, 0x16),
            ("SD_4", 3, 0x16),
        ],
        // RD_REC and WR_REC: the instance DB is opened through a BLOCK_DB
        // formal when the caller's SFB is called that way (Q25).
        52 => &[
            ("REQ", 1, 1),
            ("ID", 1, 6),
            ("INDEX", 1, 5),
            ("MLEN", 1, 5),
            ("VALID", 2, 1),
            ("BUSY", 2, 1),
            ("ERROR", 2, 1),
            ("STATUS", 2, 6),
            ("LEN", 2, 5),
            ("RECORD", 3, 0x16),
        ],
        53 => &[
            ("REQ", 1, 1),
            ("ID", 1, 6),
            ("INDEX", 1, 5),
            ("LEN", 1, 5),
            ("DONE", 2, 1),
            ("BUSY", 2, 1),
            ("ERROR", 2, 1),
            ("STATUS", 2, 6),
            ("RECORD", 3, 0x16),
        ],
        _ => return None,
    };
    Some(formals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Interface, blocks::Blocks, decode, instr::*};

    #[test]
    fn folds_zero_argument_fc_and_sfc_frames() {
        let short = decode(
            &[
                0x10, 0x01, 0x41, 0x60, 0x01, 0x23, 0x3d, 0x21, 0x70, 0x0b, 0x00, 0x02, 0x10, 0x02,
            ],
            &Interface::default(),
        );
        assert_eq!(short.len(), 1);
        assert_eq!(short[0].mnemonic_text(), "CALL");
        assert_eq!(short[0].operand_text().as_deref(), Some("FC 33"));

        let long = decode(
            &[
                0x10, 0x01, 0x41, 0x60, 0x00, 0x16, 0xfb, 0x70, 0x04, 0x57, 0x70, 0x0b, 0x00, 0x02,
                0x10, 0x02,
            ],
            &Interface::default(),
        );
        assert_eq!(long[0].operand_text().as_deref(), Some("FC 1111"));

        let sfc = decode(
            &[
                0x10, 0x07, 0x41, 0x60, 0x00, 0x14, 0xfb, 0x74, 0x00, 0x2e, 0x70, 0x0b, 0x00, 0x02,
                0x10, 0x08,
            ],
            &Interface::default(),
        );
        assert_eq!(sfc.len(), 1);
        assert_eq!(sfc[0].operand_text().as_deref(), Some("SFC 46 ;"));
    }

    #[test]
    fn reconstructs_bool_literal_actuals_in_fc_call_frames() {
        let callee = Interface::from_ssbpart(&[1, 0, 0, 4, 0, 0, 0, 1, 1, 1, 1, 1, 0]);
        let mut callees = Blocks::default();
        callees.insert_interface(BlockKind::Fc, 990, callee);
        let code = [
            0x10, 0x01, 0x41, 0x60, 0, 0, 0x68, 0x1c, 0x41, 0x61, 0, 0, 0x68, 0x1d, 0x41, 0x62, 0,
            0, 0xfb, 0x70, 3, 0xde, 0x70, 0x0b, 0, 6, 0x87, 0, 0, 1, 0x87, 0, 0, 2, 0x10, 2, 0x65,
            0,
        ];
        let decoded =
            crate::test_support::decode_every_prefix(&code, &Interface::default(), &callees);
        assert_eq!(decoded.len(), 1);
        assert_eq!(
            decoded[0].operand_text().as_deref(),
            Some("FC 990 (\nIN0 := FALSE,\nIN1 := TRUE)")
        );
    }

    #[test]
    fn reconstructs_db_bool_and_word_actuals_staged_through_locals() {
        let mut callee = Interface::from_ssbpart(&[
            0x01, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x01, 0x01, 0x04, 0x01, 0x00,
        ]);
        callee.apply_declaration_text("VAR_INPUT\nflag : BOOL;\nvalue : WORD;\nEND_VAR");
        let mut callees = Blocks::default();
        callees.insert_interface(BlockKind::Fc, 970, callee);
        let code = [
            0x10, 0x01, 0x41, 0x60, 0x00, 0x00, 0x20, 0x14, 0x00, 0x40, 0x00, 0x00, 0x41, 0x61,
            0x00, 0x00, 0x20, 0x14, 0x7e, 0x42, 0x00, 0x02, 0x7e, 0x66, 0x00, 0x01, 0xfb, 0x70,
            0x03, 0xca, 0x70, 0x0b, 0x00, 0x06, 0x87, 0x00, 0x00, 0x01, 0x87, 0x00, 0x00, 0x08,
            0x10, 0x02, 0x65, 0x00,
        ];
        let decoded =
            crate::test_support::decode_every_prefix(&code, &Interface::default(), &callees);
        assert_eq!(decoded.len(), 1);
        assert_eq!(
            decoded[0].operand_text().as_deref(),
            Some("FC 970 (\nflag := DB20.DBX 0.0,\nvalue := DB20.DBW 2)")
        );
    }

    #[test]
    fn folds_zero_argument_fb_instance_frame() {
        let decoded = decode(
            &[
                0x10, 0x03, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 0x03, 0xa2, 0xfe, 0x6f, 0, 0,
                0xfe, 0x0b, 0x84, 0, 0, 0, 0xfb, 0x72, 0x03, 0xa3, 0xfe, 0x6b, 0, 0, 0xfb, 0x7c,
                0x10, 0x04, 0x65, 0,
            ],
            &Interface::default(),
        );
        assert_eq!(decoded[0].mnemonic_text(), "CALL");
        assert_eq!(
            decoded[0].operand_text().as_deref(),
            Some("FB 931 , DB 930")
        );
        assert_eq!(decoded.len(), 1);
    }

    #[test]
    fn reconstructs_parameterized_fb_instance_calls_and_actuals() {
        let fb = Interface::from_ssbpart(&[
            1, 0, 0, 4, 0, 0, 0, // SSBPART header
            5, 1, // IN1 INT
            5, 2, // OUT1 INT
        ]);
        let mut callees = Blocks::default();
        callees.insert_interface(BlockKind::Fb, 990, fb);
        let samples: [(&[u8], &str); 2] = [
            (
                &[
                    0x10, 0x03, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 3, 0xde, 0xfe, 0x6f, 0,
                    0, 0x30, 3, 0, 7, 0x7e, 0x56, 0, 0, 0xfe, 0x0b, 0x84, 0, 0, 0, 0xfb, 0x72, 3,
                    0xde, 0xfe, 0x6b, 0, 0, 0x7e, 0x52, 0, 2, 0x13, 0x14, 0xfb, 0x7c, 0x10, 4,
                    0x65, 0,
                ],
                "FB 990 , DB 990 (\nIN0 := 7,\nOUT1 := MW 20)",
            ),
            (
                &[
                    0x10, 0x03, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 3, 0xde, 0xfe, 0x6f, 0,
                    0, 0x12, 0x1e, 0x7e, 0x56, 0, 0, 0xfe, 0x0b, 0x84, 0, 0, 0, 0xfb, 0x72, 3,
                    0xde, 0xfe, 0x6b, 0, 0, 0x7e, 0x52, 0, 2, 0x13, 0x28, 0xfb, 0x7c, 0x10, 4,
                    0x65, 0,
                ],
                "FB 990 , DB 990 (\nIN0 := MW 30,\nOUT1 := MW 40)",
            ),
        ];
        for (code, expected) in samples {
            let decoded =
                crate::test_support::decode_every_prefix(code, &Interface::default(), &callees);
            assert_eq!(decoded[0].mnemonic_text(), "CALL");
            assert_eq!(decoded[0].operand_text().as_deref(), Some(expected));
        }
    }

    #[test]
    fn reconstructs_real_actuals_in_fb_instance_call_frames() {
        let callee =
            Interface::from_ssbpart(&[1, 0, 0, 10, 0, 0, 0, 1, 1, 5, 1, 8, 1, 4, 2, 5, 3, 0]);
        let mut callees = Blocks::default();
        callees.insert_interface(BlockKind::Fb, 980, callee);
        let code = [
            0x10, 0x03, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 3, 0xd4, 0xfe, 0x6f, 0, 0, 0x80,
            0, 0x41, 0x50, 0, 0, 0x12, 0x0a, 0x7e, 0x56, 0, 2, 0x1a, 0x0c, 0x7e, 0x57, 0, 4, 0x12,
            0x16, 0x7e, 0x56, 0, 0x0a, 0xfe, 0x0b, 0x84, 0, 0, 0, 0xfb, 0x72, 3, 0xd4, 0xfe, 0x6b,
            0, 0, 0x7e, 0x52, 0, 8, 0x13, 0x14, 0x7e, 0x52, 0, 0x0a, 0x13, 0x16, 0xfb, 0x7c, 0x10,
            4, 0x65, 0,
        ];
        let decoded =
            crate::test_support::decode_every_prefix(&code, &Interface::default(), &callees);
        assert_eq!(decoded.len(), 1);
        assert_eq!(
            decoded[0].operand_text().as_deref(),
            Some(
                "FB 980 , DB 980 (\nIN0 := M 0.0,\nIN1 := MW 10,\nIN2 := MD 12,\nOUT3 := MW 20,\nIO4 := MW 22)"
            )
        );
    }

    #[test]
    fn reconstructs_sfb_timer_call_frames() {
        let calls: [(&[u8], &str); 3] = [
            (
                &[
                    0x10, 0x09, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 0, 3, 0xfe, 0x6f, 0, 0,
                    0x68, 0x1d, 0x41, 0x50, 0, 0, 0x38, 3, 0, 0, 3, 0xe8, 0x7e, 0x57, 0, 2, 0xfe,
                    0x0b, 0x84, 0, 0, 0, 0xfb, 0x76, 0, 3, 0xfe, 0x6b, 0, 0, 0, 0x50, 0, 6, 0x98,
                    0, 0x7e, 0x53, 0, 8, 0x1b, 0, 0xfb, 0x7c, 0x10, 0x0a,
                ],
                "SFB 3 , DB 3 (\nIN := TRUE,\nPT := T#1S,\nQ := M 0.0,\nET := MD 0)",
            ),
            (
                &[
                    0x10, 0x09, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 0, 4, 0xfe, 0x6f, 0, 0,
                    0x81, 0, 0x41, 0x50, 0, 0, 0x38, 3, 0, 0, 7, 0xd0, 0x7e, 0x57, 0, 2, 0xfe,
                    0x0b, 0x84, 0, 0, 0, 0xfb, 0x76, 0, 4, 0xfe, 0x6b, 0, 0, 0, 0x50, 0, 6, 0x9a,
                    0, 0x7e, 0x53, 0, 8, 0x1b, 4, 0xfb, 0x7c, 0x10, 0x0a,
                ],
                "SFB 4 , DB 4 (\nIN := M 0.1,\nPT := T#2S,\nQ := M 0.2,\nET := MD 4)",
            ),
            (
                &[
                    0x10, 0x09, 0x41, 0x60, 0, 4, 0xfb, 0x7c, 0xfb, 0x79, 0, 5, 0xfe, 0x6f, 0, 0,
                    0x68, 0x1c, 0x41, 0x50, 0, 0, 0x38, 3, 0, 0, 0x0b, 0xb8, 0x7e, 0x57, 0, 2,
                    0xfe, 0x0b, 0x84, 0, 0, 0, 0xfb, 0x76, 0, 5, 0xfe, 0x6b, 0, 0, 0, 0x50, 0, 6,
                    0x9b, 0, 0x7e, 0x53, 0, 8, 0x1b, 8, 0xfb, 0x7c, 0x10, 0x0a,
                ],
                "SFB 5 , DB 5 (\nIN := FALSE,\nPT := T#3S,\nQ := M 0.3,\nET := MD 8)",
            ),
        ];
        for (code, expected) in calls {
            let decoded = decode(code, &Interface::default());
            assert_eq!(decoded.len(), 1);
            assert_eq!(decoded[0].mnemonic_text(), "CALL");
            assert_eq!(decoded[0].operand_text().as_deref(), Some(expected));
        }
    }

    #[test]
    fn lays_out_system_function_formals_as_a_parameter_area() {
        // Two BOOLs share the first byte, then WORDs start on their own
        // boundary, so the third formal is at bit 16 and the fourth at bit 32.
        let interface = Interface::system_signature(true, 51, usize::MAX).unwrap();
        assert_eq!(
            interface
                .call_formals()
                .iter()
                .map(|formal| (formal.name.as_str(), formal.ty))
                .collect::<Vec<_>>(),
            [
                ("REQ", DataType::Bool),
                ("SZL_ID", DataType::Word),
                ("INDEX", DataType::Word),
                ("RET_VAL", DataType::Int),
                ("BUSY", DataType::Bool),
                ("SZL_HEADER", DataType::Struct),
                ("DR", DataType::Any),
            ]
        );
        assert_eq!(interface.fb_formals.get(&0), Some(&"REQ".to_owned()));
        assert_eq!(interface.fb_formals.get(&16), Some(&"SZL_ID".to_owned()));
        assert_eq!(interface.fb_formals.get(&32), Some(&"INDEX".to_owned()));
        assert_eq!(interface.fb_formals.get(&48), Some(&"RET_VAL".to_owned()));
        assert_eq!(interface.fb_formals.get(&64), Some(&"BUSY".to_owned()));
        assert_eq!(
            interface.fb_formals.get(&80),
            Some(&"SZL_HEADER".to_owned())
        );
        assert_eq!(interface.fb_formals.get(&112), Some(&"DR".to_owned()));
        assert!(Interface::system_signature(true, 4242, 3).is_none());
    }

    #[test]
    fn system_function_has_its_result_where_the_record_has_it() {
        // The record of SFC 24 as the Standard Library holds it (oracle
        // lift122): DB_NUMBER, the result, then the two outputs.
        let record = [
            0x01, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x04, 0x01, 0x05, 0x06, 0x04, 0x02, 0x01,
            0x02, 0x44,
        ];
        let shape = |interface: &Interface| {
            interface
                .declarations()
                .iter()
                .map(|declaration| (declaration.section, declaration.ty))
                .collect::<Vec<_>>()
        };
        let table = Interface::system_function(24).unwrap();
        assert_eq!(shape(&table), shape(&Interface::from_ssbpart(&record)));
        assert_eq!(
            shape(&table),
            [
                (Section::In, DataType::Word),
                (Section::Return, DataType::Int),
                (Section::Out, DataType::Word),
                (Section::Out, DataType::Bool),
            ]
        );
        assert_eq!(table.declarations()[1].name, "RET_VAL");
        assert!(Interface::system_function(4242).is_none());
        assert_eq!(
            shape(&Interface::system_function(13).unwrap()),
            [
                (Section::In, DataType::Bool),
                (Section::In, DataType::Word),
                (Section::Return, DataType::Int),
                (Section::Out, DataType::Any),
                (Section::Out, DataType::Bool),
            ]
        );
    }

    #[test]
    fn reconstructs_forwarded_formal_actuals_in_fc_call_frames() {
        let interface = Interface::from_ssbpart(&[
            1, 0, 0, 8, 0, 0, 0, // SSBPART header
            1, 1, 5, 1, 4, 1, 5, 2, 0,
        ]);
        let mut callees = Blocks::default();
        callees.insert_interface(BlockKind::Fc, 990, interface.clone());
        let code = [
            0x10, 0x01, 0x41, 0x60, 0, 0, 0xfb, 0x80, 0, 2, 0x41, 0x61, 0, 0, 0xfb, 0xc2, 0, 4,
            0x7e, 0x66, 0, 1, 0xfb, 0xc2, 0, 6, 0x7e, 0x66, 0, 3, 0xfb, 0x70, 3, 0xde, 0x70, 0x0b,
            0, 0x0a, 0x87, 0, 0, 1, 0x87, 0, 0, 8, 0x87, 0, 0, 0x18, 0x87, 0, 0, 0x28, 0x7e, 0x62,
            0, 5, 0xfb, 0xc6, 0, 8, 0x10, 2, 0x65, 0,
        ];
        let decoded = crate::test_support::decode_every_prefix(&code, &interface, &callees);
        let call = decoded
            .iter()
            .find(|instruction| instruction.mnemonic_text() == "CALL")
            .unwrap();
        let operand = call.operand_text().unwrap();
        assert!(operand.contains("IN0 := #IN0"));
        assert!(operand.contains("IN1 := #IN1"));
        assert!(operand.contains("IN2 := #IN2"));
        assert!(operand.contains("OUT3 := #OUT3"));
        assert_eq!(decoded.len(), 1, "call copyback is part of the call frame");
    }

    #[test]
    fn system_sfcs_have_the_complete_result_in_descriptor_order() {
        let forms = |number| {
            Interface::system_function(number)
                .expect("the hand-written system table")
                .call_formals()
                .into_iter()
                .map(|f| (f.name, f.section, f.ty))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            forms(21),
            [
                ("BVAL".into(), Section::In, DataType::Any),
                ("RET_VAL".into(), Section::Return, DataType::Int),
                ("BLK".into(), Section::Out, DataType::Any),
            ]
        );
        assert_eq!(
            forms(22),
            [
                ("LOW_LIMIT".into(), Section::In, DataType::Word),
                ("UP_LIMIT".into(), Section::In, DataType::Word),
                ("COUNT".into(), Section::In, DataType::Word),
                ("RET_VAL".into(), Section::Return, DataType::Int),
                ("DB_NUMBER".into(), Section::Out, DataType::Word),
            ]
        );
        for number in [41, 42] {
            assert_eq!(
                forms(number),
                [("RET_VAL".into(), Section::Return, DataType::Int)]
            );
        }
        assert_eq!(
            forms(64),
            [("RET_VAL".into(), Section::Return, DataType::Time)]
        );
        assert!(Interface::library_function(41).is_some());
        assert!(Interface::library_function(64).is_some());
    }

    #[test]
    fn folds_parameterized_fc_and_sfc_frames() {
        let callee = Interface::from_ssbpart(&[1, 0, 0, 4, 0, 0, 0, 5, 1, 5, 1]);
        let callees = Blocks::from([(BlockKind::Fc, 1234, callee)]);
        let fc = crate::test_support::decode_every_prefix(
            &[
                0x10, 0x01, 0x41, 0x60, 0, 0x14, 0x30, 0x03, 0, 3, 0x7e, 0x66, 0, 0x15, 0x30, 0x03,
                0, 16, 0x7e, 0x66, 0, 0x17, 0xfb, 0x70, 0x04, 0xd2, 0x70, 0x0b, 0, 6, 0x87, 0, 0,
                0xa8, 0x87, 0, 0, 0xb8, 0x10, 0x02,
            ],
            &Interface::default(),
            &callees,
        );
        assert_eq!(fc.len(), 1);
        assert_eq!(
            fc[0].operand_text().as_deref(),
            Some("FC 1234 (\nIN0 := 3,\nIN1 := 16)")
        );

        let caller = Interface::from_ssbpart(&[
            1, 0, 0, 12, 0, 0, 0, 5, 1, 5, 1, 14, 5, 4, 5, 6, 5, 5, 5, 0,
        ]);
        let sfc = crate::test_support::decode_every_prefix(
            &[
                0x10, 0x07, 0x41, 0x60, 0, 0x10, 0x30, 0x03, 0, 0, 0x7e, 0x66, 0, 0x11, 0x38, 0x04,
                0x87, 0, 0, 0, 0x7e, 0x67, 0, 0x13, 0xfb, 0x74, 0, 1, 0x70, 0x0b, 0, 6, 0x87, 0, 0,
                0x70, 0x87, 0, 0, 0x88, 0x10, 0x08,
            ],
            &caller,
            &Blocks::default(),
        );
        assert_eq!(sfc.len(), 1);
        assert_eq!(
            sfc[0].operand_text().as_deref(),
            Some("SFC    1 (\nRET_VAL := #TEMP5,\nCDT := #TEMP2)")
        );
    }

    #[test]
    fn reconstructs_composite_formals_forwarded_from_fb_to_fc() {
        let cases: [(u16, &[u8]); 3] = [
            (
                1206,
                [1, 0, 0, 9, 0, 0, 0, 0x10, 1, 1, 1, 0, 2, 0, 5, 1].as_slice(),
            ),
            (
                1208,
                [1, 0, 0, 7, 0, 0, 0, 0x11, 1, 2, 5, 1, 7, 1].as_slice(),
            ),
            (1210, [1, 0, 0, 2, 0, 0, 0, 0x0e, 1, 0].as_slice()),
        ];
        for (number, ssbpart) in cases {
            let mut caller = Interface::from_ssbpart(ssbpart);
            caller.instance_access = Some(crate::InstanceAccess::Ar2Relative);
            let callee = Interface::from_ssbpart(ssbpart);
            let callees = Blocks::from([(BlockKind::Fc, number, callee)]);
            let mut code = vec![
                0x10, 0x01, 0x41, 0x60, 0, 4, 0xfe, 0x6f, 0, 0, 0xfb, 0x4d, 0x7e, 0x66, 0, 5, 0xfe,
                0x0a, 0, 0, 0xfe, 0x0d, 0xfe, 0x6b, 0, 0, 0x7e, 0x67, 0, 7, 0xfb, 0x70,
            ];
            code.extend_from_slice(&number.to_be_bytes());
            code.extend_from_slice(&[
                0x70, 0x0b, 0, 4, 0x87, 0, 0, 0x28, 0xfe, 0x6b, 0, 0, 0x10, 0x02,
            ]);
            let decoded = crate::test_support::decode_every_prefix(&code, &caller, &callees);
            let call = decoded
                .iter()
                .find(|instruction| instruction.mnemonic_text() == "CALL")
                .expect("the composite FC call should decode");
            assert_eq!(
                call.operand_text().as_deref(),
                Some(&format!("FC {number} (\nIN0 := #IN0)")[..])
            );
            assert!(
                decoded
                    .iter()
                    .all(|instruction| instruction.mnemonic_text() != "Unknown")
            );
        }
    }
}
