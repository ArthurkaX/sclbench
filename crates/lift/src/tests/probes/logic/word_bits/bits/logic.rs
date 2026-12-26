//! BYTE, WORD and DWORD values, word logic, NOT, comparisons, conversions and
//! BOOL conversions (BITS, BITS_FB).

use crate::tests::Case;

pub(in crate::tests) const BITS: &[Case] = &[
    Case {
        number: 2180,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 fb c6 00 14 fb c1 00 06 fb c5 00 16 fb c3 00 0a fb c7 00 18 fb c2 00 04 7e 66 00 00 fb c6 00 14 68 2c 65 00",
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
        source: r#"FUNCTION FC2180 : VOID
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
  rw := w;
  rb := b;
  rd := d;
  tw := v;
  rw := tw;
END_FUNCTION
"#,
    },
    // The source writes `rw := 16#00FF; rb := 16#A5; rd := 16#12345678;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2181,
        code: "68 1d 68 2c 41 61 00 08 30 07 00 ff fb c6 00 14 28 a5 fb c5 00 16 38 07 12 34 56 78 fb c7 00 18 30 07 80 01 7e 66 00 00 38 07 ff ff 00 00 7e 67 00 04 28 00 7e 65 00 02 7e 62 00 00 fb c6 00 14 7e 63 00 04 fb c7 00 18 7e 61 00 02 fb c5 00 16 68 2c 65 00",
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
        source: r#"FUNCTION FC2181 : VOID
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
  rw := W#16#FF;
  rb := B#16#A5;
  rd := DW#16#12345678;
  tw := W#16#8001;
  td := DW#16#FFFF0000;
  tb := B#16#0;
  rw := tw;
  rd := td;
  rb := tb;
END_FUNCTION
"#,
    },
    // The source writes `tw := w AND 16#0F0F;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2182,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 fb c2 00 04 41 00 fb c6 00 14 fb c1 00 06 fb c1 00 08 49 00 fb c5 00 16 fb c3 00 0a fb c3 00 0c 68 57 fb c7 00 18 fb c2 00 02 30 07 0f 0f 41 00 7e 66 00 00 fb c2 00 04 49 00 fb c6 00 14 68 2c 65 00",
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
        source: r#"FUNCTION FC2182 : VOID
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
  rw := w AND v;
  rb := b OR c;
  rd := d XOR e;
  tw := w AND W#16#F0F;
  rw := tw OR v;
END_FUNCTION
"#,
    },
    Case {
        number: 2183,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 01 00 fb c6 00 14 fb c1 00 06 01 00 68 34 00 ff fb c5 00 16 fb c3 00 0a 68 0d fb c7 00 18 fb c2 00 02 fb c2 00 04 41 00 01 00 fb c6 00 14 68 2c 65 00",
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
        source: r#"FUNCTION FC2183 : VOID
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
  rw := NOT w;
  rb := NOT b;
  rd := NOT d;
  rw := NOT (w AND v);
END_FUNCTION
"#,
    },
    // The source writes `x := w = 16#FFFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2184,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 fb c2 00 04 21 80 fb 92 00 1e fb c1 00 06 fb c1 00 08 21 60 fb 92 00 1e fb c3 00 0a fb c3 00 0c 39 80 fb 92 00 1e fb c2 00 02 30 07 ff ff 21 80 fb 92 00 1e 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2184 : VOID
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
  x := w = v;
  x := b <> c;
  x := d = e;
  x := w = W#16#FFFF;
END_FUNCTION
"#,
    },
    // The source writes `ELSIF (w AND 16#0001) <> 0 THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2185,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 fb c2 00 04 21 80 ff b8 00 08 fb c2 00 02 fb c6 00 14 70 0b 00 10 fb c2 00 02 30 07 00 01 41 00 30 07 00 00 21 60 ff b8 00 06 fb c2 00 04 fb c6 00 14 fb c1 00 06 7e 65 00 02 7e 61 00 02 fb c1 00 08 21 60 ff b8 00 08 fb c1 00 08 7e 65 00 02 70 0b ff f5 68 1c 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2185 : VOID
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
  IF w = v THEN
    rw := w;
  ELSE
    IF (w AND W#16#1) <> W#16#0 THEN
      rw := v;
    END_IF;
  END_IF;
  tb := b;
  WHILE tb <> c DO
    tb := c;
  END_WHILE;
END_FUNCTION
"#,
    },
    Case {
        number: 2186,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 fb c6 00 1a fb c2 00 0e fb c6 00 14 fb c3 00 0a fb c7 00 1c fb c3 00 10 fb c7 00 18 68 2c 65 00",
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
        source: r#"FUNCTION FC2186 : VOID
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
  ri := WORD_TO_INT(w);
  rw := INT_TO_WORD(n);
  rdi := DWORD_TO_DINT(d);
  rd := DINT_TO_DWORD(dn);
END_FUNCTION
"#,
    },
    Case {
        number: 2187,
        code: "68 1d 68 2c 41 61 00 08 fb c1 00 06 68 36 00 00 00 ff fb c6 00 14 fb c2 00 02 68 36 00 00 ff ff fb c7 00 18 fb c2 00 02 68 34 00 ff fb c5 00 16 fb c3 00 0a fb c6 00 14 fb c1 00 06 68 36 00 00 00 ff fb c7 00 18 fb c3 00 0a 68 36 00 00 00 ff fb c5 00 16 68 2c 65 00",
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
        source: r#"FUNCTION FC2187 : VOID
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
  rw := BYTE_TO_WORD(b);
  rd := WORD_TO_DWORD(w);
  rb := WORD_TO_BYTE(w);
  rw := DWORD_TO_WORD(d);
  rd := BYTE_TO_DWORD(b);
  rb := DWORD_TO_BYTE(d);
END_FUNCTION
"#,
    },
    Case {
        number: 2188,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 03 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 ff ff fb c6 00 14 fb c2 00 0e fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c6 00 14 fb c3 00 0a 29 08 fb c7 00 18 30 03 00 01 fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c5 00 16 68 1c 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2188 : VOID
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
  rw := SHL(IN := w, N := 3);
  rw := SHR(IN := w, N := n);
  rd := SHL(IN := d, N := 8);
  rb := SHR(IN := b, N := 1);
END_FUNCTION
"#,
    },
    Case {
        number: 2189,
        code: "68 1d 68 2c 41 61 00 08 30 03 00 04 fb c2 00 02 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff fb c6 00 14 fb c2 00 0e fb c3 00 0a 68 27 fb c7 00 18 30 03 00 02 fb c1 00 06 fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 08 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 16 68 1c 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2189 : VOID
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
  rw := ROL(IN := w, N := 4);
  rd := ROR(IN := d, N := n);
  rb := ROL(IN := b, N := 2);
END_FUNCTION
"#,
    },
    // The source writes `ri := WORD_TO_INT(w AND 16#00FF) + n; x := (WORD_TO_INT(w) > n) AND a;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2190,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 30 07 00 ff 41 00 fb c2 00 0e 79 00 fb c6 00 1a fb c2 00 0e 30 03 00 01 79 00 fb c2 00 04 49 00 fb c6 00 14 fb c2 00 02 fb c2 00 0e 21 20 fb 80 00 12 fb 92 00 1e 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2190 : VOID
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
  ri := WORD_TO_INT(w AND W#16#FF) + n;
  rw := INT_TO_WORD(n + 1) OR v;
  x := WORD_TO_INT(w) > n AND a;
END_FUNCTION
"#,
    },
    // The source writes `rw := w OR 16#8000; rw := w AND 16#7FFF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2191,
        code: "68 1d 68 2c 41 61 00 08 fb c2 00 02 fb c6 00 14 fb 80 00 12 ff b8 00 0b fb c2 00 02 30 07 80 00 49 00 fb c6 00 14 70 0b 00 09 fb c2 00 02 30 07 7f ff 41 00 fb c6 00 14 fb c2 00 14 68 36 00 00 ff ff fb c3 00 0a 68 47 fb c7 00 18 68 1c 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2191 : VOID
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
  rw := w;
  IF a THEN
    rw := w OR W#16#8000;
  ELSE
    rw := w AND W#16#7FFF;
  END_IF;
  rd := WORD_TO_DWORD(rw) OR d;
END_FUNCTION
"#,
    },
    Case {
        number: 2192,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 0a fb c2 00 02 49 00 fb c6 00 0a fb c1 00 0c fb c1 00 06 41 00 fb c5 00 0c fb c2 00 0a fb c2 00 04 51 00 fb c6 00 08 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 01 04 01 02 01 04 06 04 03 02 03 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  v : WORD ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  RET_VAL : WORD ;	
END_VAR
VAR_IN_OUT
  io : WORD ;	
  iob : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2192 : WORD
VAR_INPUT
  w : WORD;
  v : WORD;
  b : BYTE;
END_VAR
VAR_IN_OUT
  io : WORD;
  iob : BYTE;
END_VAR
BEGIN
  io := io OR w;
  iob := iob AND b;
  FC2192 := io XOR v;
END_FUNCTION
"#,
    },
    Case {
        number: 2193,
        code: "68 1d 68 2c 41 61 00 08 fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c6 00 14 fb c2 00 02 69 01 68 1c ff 60 fb 92 00 1e fb 80 00 12 ff f8 00 06 30 07 00 00 70 0b 00 04 30 07 00 01 fb c5 00 16 68 1c 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION FC2193 : VOID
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
  rw := BOOL_TO_WORD(a);
  x := WORD_TO_BOOL(w);
  rb := BOOL_TO_BYTE(a);
END_FUNCTION
"#,
    },
    // The source writes `tw := FC2192(w := w, v := 16#0101, b := b, io := rw, iob := tb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2194,
        code: "68 1d 68 2c 41 61 00 03 fb c2 00 02 7e 66 00 04 30 07 01 01 7e 66 00 06 fb c1 00 04 7e 65 00 08 fb c2 00 06 7e 66 00 0a fb 70 08 90 70 0b 00 0e 87 00 00 20 87 00 00 30 87 00 00 40 87 00 00 00 87 00 00 50 87 00 00 10 7e 62 00 0a fb c6 00 06 7e 62 00 00 fb c6 00 06 00 61 00 03 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 04 01 02 01 04 02 04 05 02 05 00",
        declarations: r#"
VAR_INPUT
  w : WORD ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2194 : VOID
VAR_INPUT
  w : WORD;
  b : BYTE;
END_VAR
VAR_OUTPUT
  rw : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
END_VAR
BEGIN
  tw := FC2192(w := w, v := W#16#101, b := b, io := rw, iob := tb);
  rw := tw;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const BITS_FB: &[Case] = &[
    // The source writes `w : WORD := 16#1234; b : BYTE := 16#7F; sw : WORD := W#16#00FF; sd : DWORD := 16#DEADBEEF; sd := sd AND WORD_TO_DWORD(sw);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2180,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 30 be 5a 00 00 51 00 be 5e 00 30 be 59 00 60 be 59 00 10 49 00 be 5d 00 60 be 5a 00 30 68 36 00 00 ff ff be 5b 00 40 68 37 be 5f 00 40 be 5a 00 30 be 5e 00 20 68 2c 65 00",
        ssb: "01 00 00 0c 00 09 00 04 09 02 09 04 02 04 0c 06 0c 02 04 34 12 7f ff 00 ef be ad de",
        declarations: r#"
VAR_INPUT
  w : WORD  := W#16#1234;	
  b : BYTE  := B#16#7F;	
END_VAR
VAR_OUTPUT
  rw : WORD ;	
END_VAR
VAR
  sw : WORD  := W#16#FF;	
  sd : DWORD  := DW#16#DEADBEEF;	
  sb : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2180
VAR_INPUT
  w : WORD := W#16#1234;
  b : BYTE := B#16#7F;
END_VAR
VAR_OUTPUT
  rw : WORD;
END_VAR
VAR
  sw : WORD := W#16#FF;
  sd : DWORD := DW#16#DEADBEEF;
  sb : BYTE;
END_VAR
BEGIN
  sw := sw XOR w;
  sb := sb OR b;
  sd := WORD_TO_DWORD(sw) AND sd;
  rw := sw;
END_FUNCTION_BLOCK
"#,
    },
];
