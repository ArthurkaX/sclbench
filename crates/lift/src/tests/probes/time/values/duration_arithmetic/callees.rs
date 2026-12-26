//! Call helpers and static data used beside the duration arithmetic cases:
//! FC20004, FB20002 and DB20000/DB20003 (FC/FB 20001-20004).

use crate::tests::{Case, DbCase};

pub(in crate::tests) const DURATION_ARITH_CALLEES: &[Case] = &[
    Case {
        number: 20001,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e fb c3 00 04 68 5f 60 0d fb c7 00 08 fb c2 00 0a fb c2 00 02 79 00 fb c6 00 0a fb c2 00 02 30 03 00 02 60 04 fb c6 00 06 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 08 01 05 06 07 02 05 03 00",
        declarations: r#"
VAR_INPUT
  a : INT ;	
  b : REAL ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  o : DINT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC20001 : INT
VAR_INPUT
  a : INT;
  b : REAL;
END_VAR
VAR_OUTPUT
  o : DINT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
BEGIN
  o := INT_TO_DINT(a) + TRUNC(b);
  io := io + a;
  FC20001 := a * 2;
END_FUNCTION
"#,
    },
    // The source writes `FC20004 := a + DINT#7;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20004,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 03 00 00 00 07 60 0d fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 07 01 07 06 00",
        declarations: r#"
VAR_INPUT
  a : DINT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC20004 : DINT
VAR_INPUT
  a : DINT;
END_VAR
BEGIN
  FC20004 := a + 7;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const DURATION_ARITH_FB_CALLEES: &[Case] = &[Case {
    number: 20002,
    code: "68 1d 68 2c 41 61 00 00 be 5a 00 20 be 5a 00 00 79 00 be 5e 00 20 be 5e 00 10 68 2c 65 00",
    ssb: "01 00 00 06 00 00 00 05 01 05 02 05 04 00",
    declarations: r#"
VAR_INPUT
  a : INT ;	
END_VAR
VAR_OUTPUT
  o : INT ;	
END_VAR
VAR
  total : INT ;	
END_VAR
"#,
    source: r#"FUNCTION_BLOCK FB20002
VAR_INPUT
  a : INT;
END_VAR
VAR_OUTPUT
  o : INT;
END_VAR
VAR
  total : INT;
END_VAR
BEGIN
  total := total + a;
  o := total;
END_FUNCTION_BLOCK
"#,
}];

pub(in crate::tests) const DURATION_ARITH_DBS: &[DbCase] = &[
    DbCase {
        number: 20000,
        ssb: "05 20 4e 1e 00 00 00 11 04 0a 01 04 05 04 07 04 08 04 04 04 06 04 02 04 03 04 0b 04 10 04 01 01 00 04 00 05 04 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 20 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[
            "gbool", "gint", "gdint", "greal", "gword", "gdword", "gbyte", "gchar", "gtime",
            "garr[1]", "garr[2]", "garr[3]", "garr[4]",
        ],
    },
    DbCase {
        number: 20003,
        ssb: "0a 22 4e 06 00 00 00 05 01 05 02 05 04 00",
        image: "00 00 00 00 00 00",
        names: &["a", "o", "total"],
    },
];
