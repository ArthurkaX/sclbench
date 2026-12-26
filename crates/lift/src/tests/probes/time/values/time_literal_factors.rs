//! A TIME beside an INT literal and beside a DINT one. `t DIV 2` and `t * 3`
//! widen the literal themselves, `L #t; L 2; ITD; /D` (SCL folds a function of
//! a constant, so `INT_TO_DINT(2)` would be `L L#2`); a DINT computed from a
//! TIME divided by 2 is `*D; L L#2; /D`, where the TIME's own product has no
//! such literal. Oracle: the upload of testproj/mega (megaupl2) FC250, FC251,
//! FB73 with its callee FC109, compiled by STEP 7 from the source in each case.

use crate::tests::Case;

pub(in crate::tests) const TIME_LITERAL_FACTORS: &[Case] = &[
    // The source writes `oT := t DIV 2;`.
    Case {
        number: 250,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 30 03 00 02 68 1e 60 0e fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 0b 01 0b 02 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;	
END_VAR
VAR_OUTPUT
  oT : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC250 : VOID
VAR_INPUT
  t : TIME;
END_VAR
VAR_OUTPUT
  oT : TIME;
END_VAR
BEGIN
  oT := t / 2;
END_FUNCTION
"#,
    },
    // The source writes `oT := t * 3;`.
    Case {
        number: 251,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 30 03 00 03 68 1e 60 0a fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 0b 01 0b 02 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;	
END_VAR
VAR_OUTPUT
  oT : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC251 : VOID
VAR_INPUT
  t : TIME;
END_VAR
VAR_OUTPUT
  oT : TIME;
END_VAR
BEGIN
  oT := t * 3;
END_FUNCTION
"#,
    },
    // The callee of the next case.
    Case {
        number: 109,
        code: "68 1d 68 2c 41 61 00 08 fb c3 00 02 7e 67 00 00 fb c3 00 04 7e 67 00 04 60 09 fb c7 00 06 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0b 01 07 06 07 05 07 05 00",
        declarations: r#"
VAR_INPUT
  a : TIME ;	
  b : TIME ;	
END_VAR
VAR_TEMP
  da : DINT ;	
  db_ms : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC109 : DINT
VAR_INPUT
  a : TIME;
  b : TIME;
END_VAR
VAR_TEMP
  da : DINT;
  db_ms : DINT;
END_VAR
BEGIN
  da := TIME_TO_DINT(a);
  db_ms := TIME_TO_DINT(b);
  FC109 := da - db_ms;
END_FUNCTION
"#,
    },
    // The source writes `tmp := (TIME_TO_DINT(a) + TIME_TO_DINT(b)) * INT_TO_DINT(scale) DIV 2;`.
    Case {
        number: 73,
        code: "68 1d 68 2c 41 61 00 04 be 5b 00 00 7e 67 00 06 be 5b 00 20 7e 67 00 0a fe 6f 00 0e 3d 6d 70 0b 00 08 87 00 00 30 87 00 00 50 87 00 00 90 fe 6b 00 0e 7e 63 00 12 be 5f 00 70 be 5b 00 00 be 5b 00 20 60 0d be 5a 00 40 68 1e 60 0a 38 03 00 00 00 02 60 0e 7e 67 00 00 be 5f 00 50 be 5b 00 70 38 03 00 00 00 00 39 20 79 da 00 90 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 0e 00 02 00 0b 01 0b 01 05 09 0b 02 07 02 01 02 07 05 02 00 00",
        declarations: r#"
VAR_INPUT
  a : TIME ;	
  b : TIME ;	
  scale : INT := 2;	
END_VAR
VAR_OUTPUT
  sum : TIME ;	
  diff_ms : DINT ;	
  longer : BOOL ;	
END_VAR
VAR_TEMP
  tmp : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB73
VAR_INPUT
  a : TIME;
  b : TIME;
  scale : INT := 2;
END_VAR
VAR_OUTPUT
  sum : TIME;
  diff_ms : DINT;
  longer : BOOL;
END_VAR
VAR_TEMP
  tmp : DINT;
END_VAR
BEGIN
  diff_ms := FC109(a := a, b := b);
  tmp := TIME_TO_DINT((a + b) * scale) / 2;
  sum := DINT_TO_TIME(tmp);
  longer := diff_ms > 0;
END_FUNCTION_BLOCK
"#,
    },
];
