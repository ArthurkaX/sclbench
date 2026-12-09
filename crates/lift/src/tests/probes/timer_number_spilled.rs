//! S5 timer functions with the timer from a TIMER formal, an absolute
//! number and an INT spilled to a scratch word (`SD T [LW 6]`): oracle
//! mega11 FC 224, a synthetic block. The text is the lifter's (the source
//! writes `T#1H_2M_3S_400MS` and `W#16#0100`, which compile to the same
//! code).

use crate::tests::Case;

pub(in crate::tests) const TIMER_NUMBER_SPILLED: &[Case] = &[Case {
    number: 224,
    code: "68 1d 68 2c 41 61 00 04 fb 80 00 02 fb c2 00 06 fb ac 00 0a fb 80 00 04 fb af 00 0a fb a9 00 0a 7e 66 00 00 fb a0 00 0a fb 92 00 0e fb 80 00 02 34 37 fb 80 00 04 3c 37 0c 37 7e 66 00 00 f8 37 fb 92 00 0e fb 80 00 02 fb c2 00 06 1c 38 fb 80 00 04 3c 38 0c 38 7e 66 00 00 f8 38 fb 92 00 0e fb 80 00 02 30 0c 33 72 2c 39 fb 80 00 04 3c 39 0c 39 7e 66 00 00 fb 80 00 02 30 0c 02 00 14 3a fb 80 00 04 3c 3a 0c 3a 7e 66 00 00 f8 3a fb 92 00 0e fb c2 00 08 7e 66 00 06 fb 80 00 02 30 0c 01 00 bf 6c 00 06 fb 80 00 04 bf 6f 00 06 bf 69 00 06 7e 66 00 00 bf 60 00 06 fb 92 00 0e fb 80 00 02 fb bd 00 0c fb 80 00 04 30 07 01 00 fb bb 00 0c fb 80 00 04 fb bf 00 0c fb b9 00 0c 7e 66 00 02 fb b6 00 0c fb c6 00 12 fb b0 00 0c fb 92 00 10 fb 80 00 02 54 23 fb 80 00 04 30 07 00 05 5c 23 fb 80 00 04 7c 23 4c 23 7e 66 00 02 42 23 fb c6 00 12 b8 23 fb 92 00 10 fb 80 00 02 54 23 fb 80 00 04 30 07 00 05 5c 23 fb 80 00 04 7c 23 4c 23 7e 66 00 02 00 61 00 04 68 2c 65 00",
    ssb: "01 00 00 16 00 00 00 01 01 01 01 0c 01 05 01 1d 01 1c 01 01 02 01 02 04 02 0c 05 04 05 00",
    declarations: r#"
VAR_INPUT
  go : BOOL ;	
  rst : BOOL ;	
  tv : S5TIME ;	
  idx : INT ;	
  tmr : TIMER ;	
  cnr : COUNTER ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  qc : BOOL ;	
  cv : WORD ;	
END_VAR
VAR_TEMP
  t5v : S5TIME ;	
  cw : WORD ;	
END_VAR
"#,
    source: r#"FUNCTION FC224 : VOID
VAR_INPUT
  go : BOOL;
  rst : BOOL;
  tv : S5TIME;
  idx : INT;
  tmr : TIMER;
  cnr : COUNTER;
END_VAR
VAR_OUTPUT
  q : BOOL;
  qc : BOOL;
  cv : WORD;
END_VAR
VAR_TEMP
  t5v : S5TIME;
  cw : WORD;
END_VAR
BEGIN
  t5v := S_ODT(T_NO := tmr, S := go, TV := tv, R := rst, Q := q);
  t5v := S_PULSE(T_NO := T55, S := go, TV := t5v, R := rst, Q := q);
  t5v := S_PEXT(T_NO := T56, S := go, TV := tv, R := rst, Q := q);
  t5v := S_ODTS(T_NO := T57, S := go, TV := T#1H2M, R := rst);
  t5v := S_OFFDT(T_NO := T58, S := go, TV := T#2S, R := rst, Q := q);
  t5v := S_ODT(T_NO := idx, S := go, TV := T#1S, R := rst, Q := q);
  cw := S_CU(C_NO := cnr, CU := go, S := rst, PV := W#16#100, R := rst, CV := cv, Q := qc);
  cw := S_CD(C_NO := C35, CD := go, S := rst, PV := W#16#5, R := rst, CV := cv, Q := qc);
  cw := S_CD(C_NO := C35, CD := go, S := rst, PV := W#16#5, R := rst);
END_FUNCTION
"#,
}];
