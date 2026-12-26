//! With the OK flag S5TIME_TO_TIME and TIME_TO_S5TIME call FC 33 and FC 40
//! and copy the flag after the result's store as a conversion without code
//! does: `UC FC 33 {..}; LAR2 LD 4; L LD 8; T #as_time; A L 0.1; SAVE` (mega
//! upload FB92, a synthetic project), where the FC called by its name copies
//! nothing. Without the flag the two compile alike, `UC FC 40 {..}; L LW 6;
//! T #oS5` (FC291), and the call stays as the code names it. The callees are
//! the interfaces of the library's S5TI_TIM and TIM_S5TI only.

use crate::tests::Case;

pub(in crate::tests) const CONVERSION_CALLEES: &[Case] = &[
    Case {
        number: 33,
        code: "",
        ssb: "01 00 00 06 00 00 00 0c 01 0b 06 04 05 20",
        declarations: r#"
VAR_INPUT
  IN0 : S5TIME ;	
END_VAR
VAR_OUTPUT
  RET_VAL : TIME ;	
END_VAR
VAR_TEMP
  TEMP1 : WORD ;	
END_VAR
"#,
        source: "",
    },
    Case {
        number: 40,
        code: "",
        ssb: "01 00 00 08 00 00 00 0b 01 0c 06 02 05 06 05 49",
        declarations: r#"
VAR_INPUT
  IN0 : TIME ;	
END_VAR
VAR_OUTPUT
  RET_VAL : S5TIME ;	
END_VAR
VAR_TEMP
  TEMP1 : BYTE ;	
  TEMP2 : DWORD ;	
END_VAR
"#,
        source: "",
    },
];

pub(in crate::tests) const CONVERSION_CALLS: &[Case] = &[Case {
    number: 92,
    code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 7e 66 00 02 fe 6f 00 04 3d 21 70 0b 00 06 87 00 00 10 87 00 00 40 fe 6b 00 04 7e 63 00 08 be 5f 00 30 00 61 00 00 68 2c be 5b 00 10 7e 67 00 08 fe 6f 00 04 3d 28 70 0b 00 06 87 00 00 40 87 00 00 10 fe 6b 00 04 7e 62 00 02 be 5e 00 50 00 61 00 00 68 2c 68 2c 65 00",
    ssb: "01 00 00 08 00 00 00 0c 01 0b 01 0b 02 0c 02 00",
    declarations: r#"
VAR_INPUT
  s5 : S5TIME ;	
  tm : TIME ;	
END_VAR
VAR_OUTPUT
  as_time : TIME ;	
  as_s5 : S5TIME ;	
END_VAR
"#,
    source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB92
VAR_INPUT
  s5 : S5TIME;
  tm : TIME;
END_VAR
VAR_OUTPUT
  as_time : TIME;
  as_s5 : S5TIME;
END_VAR
BEGIN
  as_time := S5TIME_TO_TIME(s5);
  as_s5 := TIME_TO_S5TIME(tm);
END_FUNCTION_BLOCK
"#,
}];

pub(in crate::tests) const UNFLAGGED_CONVERSION_CALLS: &[Case] = &[Case {
    number: 291,
    code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 7e 67 00 02 3d 28 70 0b 00 06 87 00 00 10 87 00 00 30 7e 62 00 06 fb c6 00 06 fb c2 00 04 7e 66 00 02 3d 21 70 0b 00 06 87 00 00 10 87 00 00 20 7e 63 00 04 fb c7 00 08 00 61 00 00 68 2c 65 00",
    ssb: "01 00 00 08 00 00 00 0b 01 0c 01 0c 02 0b 02 00",
    declarations: r#"
VAR_INPUT
  t : TIME ;	
  s5 : S5TIME ;	
END_VAR
VAR_OUTPUT
  oS5 : S5TIME ;	
  oT : TIME ;	
END_VAR
"#,
    source: r#"FUNCTION FC291 : VOID
VAR_INPUT
  t : TIME;
  s5 : S5TIME;
END_VAR
VAR_OUTPUT
  oS5 : S5TIME;
  oT : TIME;
END_VAR
BEGIN
  oS5 := FC40(IN0 := t);
  oT := FC33(IN0 := s5);
END_FUNCTION
"#,
}];
