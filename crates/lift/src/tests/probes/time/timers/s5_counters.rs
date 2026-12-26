//! S5 counters and S5 timers and counters on TIMER and COUNTER formals.
//! Bytes of the mega test project's upload (megaupl2 FC220, FC107; the
//! same program compiled from source is the oracle run mega11).

use crate::tests::Case;

pub(in crate::tests) const S5_COUNTERS: &[Case] = &[
    Case {
        number: 220,
        code: "68 1d 68 2c 41 61 00 04 fb 80 00 02 fb c2 00 06 34 32 fb 80 00 04 3c 32 0c 32 7e 66 00 00 02 32 fb c6 00 0c f8 32 fb 92 00 0a fb 80 00 02 fb c2 00 06 1c 33 fb 80 00 04 3c 33 0c 33 7e 66 00 00 02 33 fb c6 00 0c f8 33 fb 92 00 0a fb 80 00 02 30 0c 05 00 24 34 fb 80 00 04 3c 34 0c 34 7e 66 00 00 02 34 fb c6 00 0c f8 34 fb 92 00 0a fb 80 00 02 fb c2 00 06 2c 35 fb 80 00 04 3c 35 0c 35 7e 66 00 00 f8 35 fb 92 00 0a fb 80 00 02 fb c2 00 06 14 36 fb 80 00 04 3c 36 0c 36 7e 66 00 00 f8 36 fb 92 00 0a fb 80 00 02 6c 1e fb 80 00 04 fb c2 00 08 5c 1e fb 80 00 04 7c 1e 4c 1e 7e 66 00 02 42 1e fb c6 00 0e b8 1e fb 92 00 10 fb 80 00 02 54 1f fb 80 00 04 fb c2 00 08 5c 1f fb 80 00 04 7c 1f 4c 1f 7e 66 00 02 42 1f fb c6 00 0e b8 1f fb 92 00 10 fb 80 00 02 6c 20 fb 80 00 04 54 20 fb 80 00 04 fb c2 00 08 5c 20 fb 80 00 04 7c 20 4c 20 7e 66 00 02 42 20 fb c6 00 0e b8 20 fb 92 00 10 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 01 01 01 01 0c 01 04 01 01 02 04 02 04 02 01 02 0c 05 04 05 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  rst : BOOL ;	
  tv : S5TIME ;	
  pv : WORD ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  bi : WORD ;	
  cv : WORD ;	
  qc : BOOL ;	
END_VAR
VAR_TEMP
  cur : S5TIME ;	
  cnt : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC220 : VOID
VAR_INPUT
  go : BOOL;
  rst : BOOL;
  tv : S5TIME;
  pv : WORD;
END_VAR
VAR_OUTPUT
  q : BOOL;
  bi : WORD;
  cv : WORD;
  qc : BOOL;
END_VAR
VAR_TEMP
  cur : S5TIME;
  cnt : WORD;
END_VAR
BEGIN
  cur := S_PULSE(T_NO := T50, S := go, TV := tv, R := rst, BI := bi, Q := q);
  cur := S_PEXT(T_NO := T51, S := go, TV := tv, R := rst, BI := bi, Q := q);
  cur := S_ODT(T_NO := T52, S := go, TV := T#5S, R := rst, BI := bi, Q := q);
  cur := S_ODTS(T_NO := T53, S := go, TV := tv, R := rst, Q := q);
  cur := S_OFFDT(T_NO := T54, S := go, TV := tv, R := rst, Q := q);
  cnt := S_CU(C_NO := C30, CU := go, S := rst, PV := pv, R := rst, CV := cv, Q := qc);
  cnt := S_CD(C_NO := C31, CD := go, S := rst, PV := pv, R := rst, CV := cv, Q := qc);
  cnt := S_CUD(C_NO := C32, CU := go, CD := rst, S := rst, PV := pv, R := rst, CV := cv, Q := qc);
END_FUNCTION
"#,
    },
    Case {
        number: 107,
        code: "68 1d 68 2c 41 61 00 06 fb 80 00 06 fb c2 00 0a fb ac 00 02 68 1c fb af 00 02 fb a9 00 02 7e 66 00 00 fb a6 00 02 7e 66 00 04 fb a0 00 02 fb 92 00 0c fb 80 00 08 fb bd 00 04 68 1c 30 07 00 00 fb bb 00 04 fb bf 00 04 fb b9 00 04 7e 66 00 02 fb b6 00 04 fb c6 00 0e 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 1d 01 1c 01 01 01 01 01 0c 01 01 02 04 02 0c 05 04 05 04 05 00",
        declarations: r#"
VAR_INPUT
  tmr : TIMER ;	
  cnt : COUNTER ;	
  start : BOOL ;	
  up : BOOL ;	
  preset : S5TIME ;	
END_VAR
VAR_OUTPUT
  busy : BOOL ;	
  count : WORD ;	
END_VAR
VAR_TEMP
  bcd : S5TIME ;	
  cv_bcd : WORD ;	
  bin : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC107 : VOID
VAR_INPUT
  tmr : TIMER;
  cnt : COUNTER;
  start : BOOL;
  up : BOOL;
  preset : S5TIME;
END_VAR
VAR_OUTPUT
  busy : BOOL;
  count : WORD;
END_VAR
VAR_TEMP
  bcd : S5TIME;
  cv_bcd : WORD;
  bin : WORD;
END_VAR
BEGIN
  bcd := S_ODT(T_NO := tmr, S := start, TV := preset, R := FALSE, BI := bin, Q := busy);
  cv_bcd := S_CU(C_NO := cnt, CU := up, S := FALSE, PV := W#16#0, R := FALSE, CV := count);
END_FUNCTION
"#,
    },
];
