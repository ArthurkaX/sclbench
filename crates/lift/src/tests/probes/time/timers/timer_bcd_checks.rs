//! The BCD check of a timer's TV and a counter's PV under
//! `Scl_SetOKFlag`: a timer (S_ODT with a variable and a literal TV; one
//! numbered by an INT, as FC7011) and a counter with a literal and a variable
//! PV. Taken from the oracle run ltim1204 (synthetic blocks). The text is
//! the lifter's: the source's `PV := 100` compiles to `L W#16#64`.

use crate::tests::Case;

pub(in crate::tests) const TIMER_BCD_CHECKS: &[Case] = &[
    Case {
        number: 7001,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 02 fb c2 00 06 41 62 00 00 fe 04 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 2e 38 07 00 00 00 04 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 20 38 07 00 00 00 08 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 12 38 07 00 00 00 0c fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 03 39 20 ff f8 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 05 68 1c 00 62 00 00 00 61 00 00 24 0a fb 80 00 04 3c 0a 0c 0a fb c6 00 0c 02 0a fb c6 00 0a f8 0a fb 92 00 08 fb 80 00 02 30 0c 05 00 41 62 00 00 fe 04 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 2e 38 07 00 00 00 04 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 20 38 07 00 00 00 08 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 12 38 07 00 00 00 0c fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 03 39 20 ff f8 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 05 68 1c 00 62 00 00 00 61 00 00 24 0a fb 80 00 04 3c 0a 0c 0a fb c6 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 01 01 01 01 0c 01 01 02 04 02 0c 02 0c 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  rst : BOOL ;	
  tv : S5TIME ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  bi : WORD ;	
  r1 : S5TIME ;	
  r2 : S5TIME ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC7001 : VOID
VAR_INPUT
  go : BOOL;
  rst : BOOL;
  tv : S5TIME;
END_VAR
VAR_OUTPUT
  q : BOOL;
  bi : WORD;
  r1 : S5TIME;
  r2 : S5TIME;
END_VAR
BEGIN
  r1 := S_ODT(T_NO := T10, S := go, TV := tv, R := rst, BI := bi, Q := q);
  r2 := S_ODT(T_NO := T10, S := go, TV := T#5S, R := rst);
END_FUNCTION
"#,
    },
    Case {
        number: 7121,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 02 6c 05 fb 80 00 04 30 07 00 64 41 62 00 00 fe 04 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 20 38 07 00 00 00 04 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 12 38 07 00 00 00 08 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 05 68 1c 00 62 00 00 00 61 00 00 5c 05 68 1c 7c 05 4c 05 fb c6 00 0e 42 05 fb c6 00 0c b8 05 fb 92 00 0a fb 80 00 02 fb bd 00 08 fb 80 00 04 fb c2 00 06 41 62 00 00 fe 04 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 20 38 07 00 00 00 04 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 12 38 07 00 00 00 08 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 05 68 1c 00 62 00 00 00 61 00 00 fb bb 00 08 fb 80 00 04 fb bf 00 08 fb b9 00 08 fb c6 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 01 01 01 01 04 01 1c 01 01 02 04 02 04 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  rst : BOOL ;	
  pv : WORD ;	
  cnr : COUNTER ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  cv : WORD ;	
  r1 : WORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC7121 : VOID
VAR_INPUT
  go : BOOL;
  rst : BOOL;
  pv : WORD;
  cnr : COUNTER;
END_VAR
VAR_OUTPUT
  q : BOOL;
  cv : WORD;
  r1 : WORD;
END_VAR
BEGIN
  r1 := S_CU(C_NO := C5, CU := go, S := rst, PV := W#16#64, R := FALSE, CV := cv, Q := q);
  r1 := S_CU(C_NO := cnr, CU := go, S := rst, PV := pv, R := rst);
END_FUNCTION
"#,
    },
    Case {
        number: 7011,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 7e 66 00 02 fb 80 00 02 fb c2 00 06 41 62 00 00 fe 04 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 2e 38 07 00 00 00 04 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 20 38 07 00 00 00 08 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 12 38 07 00 00 00 0c fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 03 39 20 ff f8 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 05 68 1c 00 62 00 00 00 61 00 00 bf 6c 00 02 fb 80 00 04 bf 6f 00 02 bf 69 00 02 fb c6 00 0e bf 66 00 02 fb c6 00 0c bf 60 00 02 fb 92 00 0a fb c2 00 08 7e 66 00 04 fb 80 00 02 30 0c 05 00 41 62 00 00 fe 04 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 2e 38 07 00 00 00 04 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 20 38 07 00 00 00 08 fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 09 39 20 ff f8 00 12 38 07 00 00 00 0c fe 05 68 23 68 36 00 00 00 0f 38 07 00 00 00 03 39 20 ff f8 00 04 70 0b 00 05 68 1c 41 61 00 00 fe 05 68 1c 00 62 00 00 00 61 00 00 bf 6c 00 04 fb 80 00 04 bf 6f 00 04 bf 69 00 04 fb c6 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 10 00 00 00 01 01 01 01 0c 01 05 01 01 02 04 02 0c 02 0c 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  rst : BOOL ;	
  tv : S5TIME ;	
  idx : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  bi : WORD ;	
  r1 : S5TIME ;	
  r2 : S5TIME ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC7011 : VOID
VAR_INPUT
  go : BOOL;
  rst : BOOL;
  tv : S5TIME;
  idx : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  bi : WORD;
  r1 : S5TIME;
  r2 : S5TIME;
END_VAR
BEGIN
  r1 := S_ODT(T_NO := idx, S := go, TV := tv, R := rst, BI := bi, Q := q);
  r2 := S_ODT(T_NO := idx, S := go, TV := T#5S, R := rst);
END_FUNCTION
"#,
    },
];
