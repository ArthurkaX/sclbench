//! Shifts and rotations, including the held-out forms with combined word logic (SHIFT, SHIFT_HELD_OUT).

use crate::tests::Case;

pub(in crate::tests) const SHIFT: &[Case] = &[
    Case {
        number: 2200,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 03 fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff fb c5 00 16 fb c2 00 0e fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff fb c5 00 16 fb c2 00 0e fb c3 00 0a 68 13 fb c7 00 18 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2200 : VOID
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
END_VAR
BEGIN
  rb := SHL(IN := b, N := 3);
  rb := SHL(IN := b, N := n);
  rd := SHL(IN := d, N := n);
END_FUNCTION
"#,
    },
    Case {
        number: 2201,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 05 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c6 00 14 fb c2 00 0e fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c5 00 16 fb c3 00 0a fe c4 fb c7 00 18 fb c2 00 0e fb c3 00 0a 68 23 fb c7 00 18 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2201 : VOID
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
END_VAR
BEGIN
  rw := SHR(IN := w, N := 5);
  rb := SHR(IN := b, N := n);
  rd := SHR(IN := d, N := 4);
  rd := SHR(IN := d, N := n);
END_FUNCTION
"#,
    },
    Case {
        number: 2202,
        code: "68 1d 68 2c 41 61 00 08 fb c3 00 0a 64 03 fb c7 00 18 fb c2 00 0e fb c3 00 0a 68 17 fb c7 00 18 fb c3 00 0a 74 07 fb c7 00 18 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2202 : VOID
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
END_VAR
BEGIN
  rd := ROL(IN := d, N := 3);
  rd := ROL(IN := d, N := n);
  rd := ROR(IN := d, N := 7);
END_FUNCTION
"#,
    },
    Case {
        number: 2203,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 04 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff fb c6 00 14 fb c2 00 0e fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff fb c6 00 14 fb c2 00 0e fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 18 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 16 fb c2 00 0e fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff fb c6 00 14 fb c2 00 0e fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 08 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 16 30 03 00 03 fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 18 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 16 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2203 : VOID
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
END_VAR
BEGIN
  rw := ROR(IN := w, N := 4);
  rw := ROR(IN := w, N := n);
  rb := ROR(IN := b, N := n);
  rw := ROL(IN := w, N := n);
  rb := ROL(IN := b, N := n);
  rb := ROR(IN := b, N := 3);
END_FUNCTION
"#,
    },
    Case {
        number: 2205,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 02 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff fb c2 00 04 49 00 fb c6 00 14 fb c2 00 02 fb c2 00 04 41 00 fb c2 00 0e 70 02 7e 66 00 0a 70 02 30 03 00 01 79 00 7e 62 00 0a fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c6 00 14 30 03 00 01 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff fb c2 00 04 21 80 ff b8 00 05 68 1d fb 92 00 1e fb c3 00 0a fb c3 00 0c 68 57 fb c2 00 0e 70 02 68 17 fb c7 00 18 30 03 00 02 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c2 00 0e 70 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff fb c6 00 14 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2205 : VOID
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
END_VAR
BEGIN
  rw := SHL(IN := w, N := 2) OR v;
  rw := SHR(IN := w AND v, N := n + 1);
  IF SHL(IN := w, N := 1) = v THEN
    x := TRUE;
  END_IF;
  rd := ROL(IN := d XOR e, N := n);
  rw := SHL(IN := SHR(IN := w, N := 2), N := n);
END_FUNCTION
"#,
    },
    Case {
        number: 2206,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 0e fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff 7e 66 00 00 fb c2 00 04 49 00 fb c6 00 14 30 03 00 02 fb c1 00 08 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 7e 65 00 02 fb c5 00 16 fb c2 00 0e fb c3 00 0c 68 27 7e 67 00 04 fb c7 00 18 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2206 : VOID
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
END_VAR
BEGIN
  tw := SHL(IN := w, N := n);
  rw := tw OR v;
  tb := SHR(IN := c, N := 2);
  rb := tb;
  td := ROR(IN := e, N := n);
  rd := td;
END_FUNCTION
"#,
    },
    // The source writes `rw := BOOL_TO_WORD(a AND (n > 0));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2207,
        code: "68 1d 68 2c 41 61 00 08 fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c7 00 18 fb c2 00 0e 30 03 00 00 21 20 fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c6 00 14 68 1c fb 80 00 12 68 2d ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c5 00 16 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2207 : VOID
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
END_VAR
BEGIN
  rd := BOOL_TO_DWORD(a);
  rw := BOOL_TO_WORD(n > 0 AND a);
  rb := BOOL_TO_BYTE(NOT a);
END_FUNCTION
"#,
    },
    // The source writes `x := a AND WORD_TO_BOOL(w);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2208,
        code: "68 1d 68 2c 41 61 00 08 fb c1 00 06 69 01 68 1c ff 60 fb 92 00 1e fb c3 00 0a 69 01 68 1c ff 60 fb 92 00 1e fb c2 00 02 fb c2 00 04 41 00 69 01 68 1c ff 60 fb 92 00 1e fb c2 00 02 69 01 68 1c ff 60 ff b8 00 06 30 03 00 01 fb c6 00 1a fb c2 00 02 69 01 68 1c ff 60 fb 80 00 12 fb 92 00 1e 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2208 : VOID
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
END_VAR
BEGIN
  x := BYTE_TO_BOOL(b);
  x := DWORD_TO_BOOL(d);
  x := WORD_TO_BOOL(w AND v);
  IF WORD_TO_BOOL(w) THEN
    ri := 1;
  END_IF;
  x := WORD_TO_BOOL(w) AND a;
END_FUNCTION
"#,
    },
    Case {
        number: 2209,
        code: "68 1d 68 2c 41 61 00 08 fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c2 00 04 49 00 fb c6 00 14 68 1c fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c6 00 1a 68 1c fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c1 00 08 41 00 fb c5 00 16 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2209 : VOID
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
END_VAR
BEGIN
  rw := BOOL_TO_WORD(a) OR v;
  ri := WORD_TO_INT(BOOL_TO_WORD(a));
  rb := BOOL_TO_BYTE(a) AND c;
END_FUNCTION
"#,
    },
    Case {
        number: 2210,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 0e fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff fb c6 00 14 30 03 00 01 fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff fb c5 00 16 30 03 00 01 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c6 00 14 fb c3 00 0a 29 01 fb c7 00 18 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 04 01 04 01 02 01 02 01 06 01 06 01 05 01 07 01 01 01 04 02 02 02 06 02 05 02 07 02 01 02 04 05 02 05 06 05 00",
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
END_VAR
"#,
        source: r#"FUNCTION FC2210 : VOID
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
END_VAR
BEGIN
  rw := SHL(IN := w, N := n);
  rb := SHL(IN := b, N := 1);
  rw := SHR(IN := w, N := 1);
  rd := SHL(IN := d, N := 1);
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const SHIFT_HELD_OUT: &[Case] = &[
    // The source writes `rw := (w AND v) OR (INT_TO_WORD(n) XOR W#16#00F0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2220,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 fb c2 00 04 41 00 fb c2 00 0e 70 02 7e 66 00 0c 70 02 30 07 00 f0 51 00 7e 62 00 0c 49 00 fb c6 00 14 68 2c 65 00",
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
        source: r#"FUNCTION FC2220 : VOID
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
  rw := w AND v OR INT_TO_WORD(n) XOR W#16#F0;
END_FUNCTION
"#,
    },
    // The source writes `IF (d AND DW#16#0000FF00) <> 0 THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2221,
        code: "68 1d 68 2c 41 61 00 0a fb c3 00 0a 38 07 00 00 ff 00 68 37 38 07 00 00 00 00 39 60 ff b8 00 09 fb c3 00 0a 74 08 fb c7 00 18 70 0b 00 09 fb c2 00 0e fb c3 00 0c 68 23 fb c7 00 18 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2221 : VOID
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
  IF (d AND DW#16#FF00) <> DW#16#0 THEN
    rd := ROR(IN := d, N := 8);
  ELSE
    rd := SHR(IN := e, N := n);
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2222,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 7e 66 00 00 fb c2 00 0e 30 03 00 01 7e 66 00 08 70 02 7e 66 00 0c 70 02 7e 62 00 08 7e 62 00 0c 21 c0 ff b8 00 2e 30 03 00 01 7e 62 00 00 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff 7e 66 00 00 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff cf 7e 62 00 00 fb c6 00 14 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2222 : VOID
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
  tw := w;
  FOR i := 1 TO n DO
    tw := ROL(IN := tw, N := 1);
  END_FOR;
  rw := tw;
END_FUNCTION
"#,
    },
    Case {
        number: 2223,
        code: "68 1d 68 2c 41 61 00 0a 30 03 00 08 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 68 34 00 ff fb c5 00 16 fb c1 00 16 28 80 49 00 fb c5 00 16 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2223 : VOID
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
  rb := WORD_TO_BYTE(SHR(IN := w, N := 8));
  rb := rb OR B#16#80;
END_FUNCTION
"#,
    },
    // The source writes `ri := WORD_TO_INT(w AND W#16#0FFF);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2224,
        code: "68 1d 68 2c 41 61 00 0a 30 03 00 03 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 69 01 68 1c ff 60 fb 92 00 1e fb c2 00 02 30 07 0f ff 41 00 fb c6 00 1a 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2224 : VOID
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
  x := WORD_TO_BOOL(SHR(IN := w, N := 3));
  ri := WORD_TO_INT(w AND W#16#FFF);
END_FUNCTION
"#,
    },
    Case {
        number: 2225,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 0e fb c3 00 0a 68 13 fb c7 00 1c fb c3 00 10 fb c3 00 0c 68 37 fb c7 00 18 68 2c 65 00",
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
        source: r#"FUNCTION FC2225 : VOID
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
  rdi := DWORD_TO_DINT(SHL(IN := d, N := n));
  rd := DINT_TO_DWORD(dn) AND e;
END_FUNCTION
"#,
    },
    // The source writes `CASE WORD_TO_INT(w AND W#16#000F) OF 1: rb := B#16#01; 2: rb := SHL(IN := b, N := 1);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2226,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 30 07 00 0f 41 00 30 03 00 01 70 02 21 80 7e 66 00 0c ff f8 00 04 70 0b 00 07 28 01 fb c5 00 16 70 0b 00 2d 30 03 00 02 7e 62 00 0c 21 80 ff f8 00 04 70 0b 00 1d 30 03 00 01 fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff fb c5 00 16 70 0b 00 09 fb c1 00 06 01 00 68 34 00 ff fb c5 00 16 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2226 : VOID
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
  CASE WORD_TO_INT(w AND W#16#F) OF
    1: rb := B#16#1;
    2: rb := SHL(IN := b, N := 1);
  ELSE
    rb := NOT b;
  END_CASE;
END_FUNCTION
"#,
    },
    Case {
        number: 2227,
        code: "68 1d 68 2c 41 61 00 0a fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 68 1c fb 80 00 12 68 2d 7e 66 00 0c ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 30 03 00 01 70 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff 7e 62 00 0c 49 00 fb c6 00 14 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2227 : VOID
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
  rw := BOOL_TO_WORD(a) OR SHL(IN := BOOL_TO_WORD(NOT a), N := 1);
END_FUNCTION
"#,
    },
    Case {
        number: 2228,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 02 7e 66 00 00 30 03 00 00 fb c6 00 1a 7e 62 00 00 30 07 00 00 21 60 ff b8 00 28 7e 62 00 00 69 01 68 1c ff 60 ff b8 00 09 fb c2 00 1a 30 03 00 01 79 00 fb c6 00 1a 30 03 00 01 7e 62 00 00 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 7e 66 00 00 70 0b ff d5 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2228 : VOID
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
  tw := w;
  ri := 0;
  WHILE tw <> W#16#0 DO
    IF WORD_TO_BOOL(tw) THEN
      ri := ri + 1;
    END_IF;
    tw := SHR(IN := tw, N := 1);
  END_WHILE;
END_FUNCTION
"#,
    },
    Case {
        number: 2229,
        code: "68 1d 68 2c 41 61 00 0a fb c1 00 08 7e 65 00 02 fb c1 00 06 51 00 fb c2 00 0e 70 02 7e 65 00 0b 70 02 30 03 00 08 68 1e 70 02 68 1e 70 02 60 01 7e 61 00 0b fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 18 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 16 68 1c 00 61 00 0a 68 2c 65 00",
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
        source: r#"FUNCTION FC2229 : VOID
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
  tb := c;
  rb := ROR(IN := tb XOR b, N := n MOD 8);
END_FUNCTION
"#,
    },
    Case {
        number: 2230,
        code: "68 1d 68 2c 41 61 00 0a fb c1 00 06 68 36 00 00 00 ff 29 18 fb c2 00 02 68 36 00 00 ff ff 29 08 68 47 fb c7 00 18 68 2c 65 00",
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
        source: r#"FUNCTION FC2230 : VOID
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
  rd := SHL(IN := BYTE_TO_DWORD(b), N := 24) OR SHL(IN := WORD_TO_DWORD(w), N := 8);
END_FUNCTION
"#,
    },
    // The source writes `cnt := cnt OR B#16#01;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2220,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 ff b8 00 25 be 5a 00 10 be 5a 00 40 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff be 5e 00 40 be 5a 00 40 69 01 68 1c ff 60 ff b8 00 0a be 59 00 50 28 01 49 00 be 5d 00 50 70 0b 00 1b 30 03 00 01 be 59 00 50 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff be 5d 00 50 be 5a 00 40 be 5e 00 20 be 59 00 50 be 5d 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 02 00 01 01 05 01 04 02 02 02 04 0c 02 04 01 80 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : WORD ;	
  hits : BYTE ;	
END_VAR
VAR
  st : WORD  := W#16#8001;	
  cnt : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2220
VAR_INPUT
  go : BOOL;
  k : INT;
END_VAR
VAR_OUTPUT
  q : WORD;
  hits : BYTE;
END_VAR
VAR
  st : WORD := W#16#8001;
  cnt : BYTE;
END_VAR
BEGIN
  IF go THEN
    st := ROL(IN := st, N := k);
  END_IF;
  IF WORD_TO_BOOL(st) THEN
    cnt := cnt OR B#16#1;
  ELSE
    cnt := SHL(IN := cnt, N := 1);
  END_IF;
  q := st;
  hits := cnt;
END_FUNCTION_BLOCK
"#,
    },
];
