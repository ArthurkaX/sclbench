//! Word logic over a spilled left operand and a spilled BOOL_TO_BYTE (SPILL).

use crate::tests::Case;

pub(in crate::tests) const SPILL: &[Case] = &[
    // The source writes `rw := (w AND v) OR (INT_TO_WORD(n) AND W#16#0F0F);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2240,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 41 00 fb c2 00 0e 70 02 7e 66 00 0c 70 02 30 07 0f 0f 41 00 7e 62 00 0c 49 00 fb c6 00 14 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2240 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := w AND v OR INT_TO_WORD(n) AND W#16#F0F;
END_FUNCTION
"#,
    },
    Case {
        number: 2241,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 49 00 30 03 00 02 70 02 7e 66 00 0c 70 02 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff 7e 62 00 0c 41 00 fb c6 00 14 68 1c 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2241 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := (w OR v) AND SHL(IN := w, N := 2);
END_FUNCTION
"#,
    },
    // The source writes `rw := (w XOR v) XOR (v AND w);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2242,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 51 00 fb c2 00 04 70 02 7e 66 00 0c 70 02 fb c2 00 02 41 00 7e 62 00 0c 51 00 fb c6 00 14 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2242 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := w XOR v XOR v AND w;
END_FUNCTION
"#,
    },
    // The source writes `rb := (b AND c) OR (c XOR b);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2243,
        code: "68 1d 68 2c 41 61 00 0a fb c1 00 06 fb c1 00 08 41 00 fb c1 00 08 70 02 7e 65 00 0b 70 02 fb c1 00 06 51 00 7e 61 00 0b 49 00 fb c5 00 16 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2243 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rb := b AND c OR c XOR b;
END_FUNCTION
"#,
    },
    // The source writes `rd := (d AND e) OR (d XOR DW#16#FF00FF00);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2244,
        code: "68 1d 68 2c 41 61 00 0a fb c3 00 0a fb c3 00 0c 68 37 fb c3 00 0a 70 02 7e 67 00 0c 70 02 38 07 ff 00 ff 00 68 57 7e 63 00 0c 68 47 fb c7 00 18 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2244 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rd := d AND e OR d XOR DW#16#FF00FF00;
END_FUNCTION
"#,
    },
    // The source writes `rw := w OR (v AND INT_TO_WORD(n));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2245,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 0e fb c2 00 04 41 00 fb c2 00 02 49 00 fb c6 00 14 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2245 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := INT_TO_WORD(n) AND v OR w;
END_FUNCTION
"#,
    },
    // The source writes `rw := (w AND v) OR (w AND W#16#00FF) OR (v XOR W#16#F000);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2246,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 41 00 fb c2 00 02 70 02 7e 66 00 0c 70 02 30 07 00 ff 41 00 7e 62 00 0c 49 00 fb c2 00 04 70 02 7e 66 00 0c 70 02 30 07 f0 00 51 00 7e 62 00 0c 49 00 fb c6 00 14 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2246 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := w AND v OR w AND W#16#FF OR v XOR W#16#F000;
END_FUNCTION
"#,
    },
    // The source writes `rd := SHL(IN := d, N := 3) OR (d AND e);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2247,
        code: "68 1d 68 2c 41 61 00 0a fb c3 00 0a 29 03 fb c3 00 0a 70 02 7e 67 00 0c 70 02 fb c3 00 0c 68 37 7e 63 00 0c 68 47 fb c7 00 18 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2247 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rd := SHL(IN := d, N := 3) OR d AND e;
END_FUNCTION
"#,
    },
    // The source writes `rw := ((w AND v) OR (v XOR w)) AND (w OR INT_TO_WORD(n));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2248,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 41 00 fb c2 00 04 70 02 7e 66 00 0c 70 02 fb c2 00 02 51 00 7e 62 00 0c 49 00 fb c2 00 0e 70 02 7e 66 00 0c 70 02 fb c2 00 02 49 00 7e 62 00 0c 41 00 fb c6 00 14 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2248 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := (w AND v OR v XOR w) AND (INT_TO_WORD(n) OR w);
END_FUNCTION
"#,
    },
    // The source writes `rb := BOOL_TO_BYTE(a) OR (b AND c);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2249,
        code: "68 1d 68 2c 41 61 00 0a fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c1 00 06 70 02 7e 65 00 0b 70 02 fb c1 00 08 41 00 7e 61 00 0b 49 00 fb c5 00 16 68 1c 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2249 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rb := BOOL_TO_BYTE(a) OR b AND c;
END_FUNCTION
"#,
    },
    // The source writes `rw := (w AND v) OR SHR(IN := v, N := n);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2250,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 41 00 fb c2 00 0e 70 02 7e 66 00 0c 70 02 fb c2 00 04 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 7e 62 00 0c 49 00 fb c6 00 14 68 1c 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 26 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 05 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
  c : BYTE ;	
  d : DWORD ;	
  e : DWORD ;	
  n : INT ;	
  dn : DINT ;	
  a : BOOL ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
  rb : BYTE ;	
  rd : DWORD ;	
  ri : INT ;	
  rdi : DINT ;	
  x : BOOL ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  td : DWORD ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2250 : VOID
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
  c : BYTE;
  d : DWORD;
  e : DWORD;
  n : INT;
  dn : DINT;
  a : BOOL;
END_VAR
VAR_OUTPUT
  rw : WORD;
  rb : BYTE;
  rd : DWORD;
  ri : INT;
  rdi : DINT;
  x : BOOL;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  td : DWORD;
  i : INT;
END_VAR
BEGIN
  rw := w AND v OR SHR(IN := v, N := n);
END_FUNCTION
"#,
    },
];
