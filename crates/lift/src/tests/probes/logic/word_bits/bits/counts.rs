//! Shifts by a variable count and widened BYTE masks (SHIFT_COUNT, SHIFT_COUNT_HELD_OUT).

use crate::tests::Case;

pub(in crate::tests) const SHIFT_COUNT: &[Case] = &[
    Case {
        number: 3742,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 04 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 fb c5 00 06 fb c2 00 04 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff fb c5 00 08 30 03 00 02 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 08 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 0a fb c2 00 04 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 18 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 00 ff fb c5 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 02 01 05 01 02 02 02 02 02 02 02 02 00",
        declarations: r#"
VAR_INPUT
  b : BYTE ;	
  n : INT ;	
END_VAR
VAR_OUTPUT
  o1 : BYTE ;	
  o2 : BYTE ;	
  o3 : BYTE ;	
  o4 : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC3742 : VOID
VAR_INPUT
  b : BYTE;
  n : INT;
END_VAR
VAR_OUTPUT
  o1 : BYTE;
  o2 : BYTE;
  o3 : BYTE;
  o4 : BYTE;
END_VAR
BEGIN
  o1 := SHR(IN := b, N := 4);
  o2 := SHL(IN := b, N := n);
  o3 := ROL(IN := b, N := 2);
  o4 := ROR(IN := b, N := n);
END_FUNCTION
"#,
    },
    // The source writes `i := BYTE_TO_INT(SHR(IN := b, N := 4)) * 10 + BYTE_TO_INT(b AND 16#F); d := WORD_TO_DINT(BYTE_TO_WORD(b AND 16#F));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 3743,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 04 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff 30 03 00 0a 60 04 fb c1 00 02 70 02 7e 66 00 02 70 02 28 0f 41 00 68 36 00 00 00 ff 7e 62 00 02 79 00 fb c6 00 04 fb c1 00 02 28 0f 41 00 68 36 00 00 00 ff 68 36 00 00 ff ff fb c7 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 02 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  i : INT ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3743 : VOID
VAR_INPUT
  b : BYTE;
END_VAR
VAR_OUTPUT
  i : INT;
  d : DINT;
END_VAR
BEGIN
  i := BYTE_TO_INT(SHR(IN := b, N := 4)) * 10 + BYTE_TO_INT(b AND B#16#F);
  d := WORD_TO_DINT(BYTE_TO_WORD(b AND B#16#F));
END_FUNCTION
"#,
    },
    // The source writes `d := (BYTE_TO_INT(SHR(IN := b, N := 4)) * 10 + WORD_TO_DINT(b AND 16#F)) * 10000 + BYTE_TO_INT(SHR(IN := c, N := 4)) * 10;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 3744,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 04 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff 30 03 00 0a 60 04 fb c1 00 02 70 02 7e 66 00 02 70 02 28 0f 41 00 68 36 00 00 00 ff 68 36 00 00 ff ff 7e 62 00 02 68 1e 60 0d 38 03 00 00 27 10 60 0a 30 03 00 04 70 02 7e 67 00 02 70 02 fb c1 00 04 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff 30 03 00 0a 60 04 68 1e 7e 63 00 02 60 0d fb c7 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 02 01 02 01 07 02 00",
        declarations: r#"
VAR_INPUT
  b : BYTE ;	
  c : BYTE ;	
END_VAR
VAR_OUTPUT
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3744 : VOID
VAR_INPUT
  b : BYTE;
  c : BYTE;
END_VAR
VAR_OUTPUT
  d : DINT;
END_VAR
BEGIN
  d := (BYTE_TO_INT(SHR(IN := b, N := 4)) * 10 + WORD_TO_DINT(BYTE_TO_WORD(b AND B#16#F))) * 10000 + INT_TO_DINT(BYTE_TO_INT(SHR(IN := c, N := 4)) * 10);
END_FUNCTION
"#,
    },
    Case {
        number: 3745,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 30 be 5a 00 00 fe 04 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 be 5e 00 40 be 5a 00 30 be 5b 00 10 68 13 be 5f 00 50 70 02 be 5a 00 00 fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 27 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff be 5e 00 70 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 04 04 06 04 05 04 04 04 06 04 04 04 00",
        declarations: r#"
VAR
  w : WORD ;	
  dw : DWORD ;	
  k : INT ;	
  r1 : WORD ;	
  r2 : DWORD ;	
  r3 : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3745
VAR
  w : WORD;
  dw : DWORD;
  k : INT;
  r1 : WORD;
  r2 : DWORD;
  r3 : WORD;
END_VAR
BEGIN
  r1 := SHR(IN := w, N := k);
  r2 := SHL(IN := dw, N := k);
  r3 := ROR(IN := w, N := k);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `d := INT_TO_DINT(BYTE_TO_INT(SHR(IN := b, N := 4)) * 10) + WORD_TO_DINT(b AND 16#F); e := n * 3 + WORD_TO_DINT(BYTE_TO_WORD(b OR 16#1)) * 7;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 3749,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 04 fb c1 00 02 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff 30 03 00 0a 60 04 68 1e fb c1 00 02 70 02 7e 67 00 02 70 02 28 0f 41 00 68 36 00 00 00 ff 68 36 00 00 ff ff 7e 63 00 02 60 0d fb c7 00 06 fb c2 00 04 30 03 00 03 60 04 fb c1 00 02 70 02 7e 66 00 02 70 02 28 01 49 00 68 36 00 00 00 ff 68 36 00 00 ff ff 38 03 00 00 00 07 60 0a 7e 62 00 02 68 1e 60 0d fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 02 01 05 01 07 02 07 02 00",
        declarations: r#"
VAR_INPUT
  b : BYTE ;	
  n : INT ;	
END_VAR
VAR_OUTPUT
  d : DINT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3749 : VOID
VAR_INPUT
  b : BYTE;
  n : INT;
END_VAR
VAR_OUTPUT
  d : DINT;
  e : DINT;
END_VAR
BEGIN
  d := INT_TO_DINT(BYTE_TO_INT(SHR(IN := b, N := 4)) * 10) + WORD_TO_DINT(BYTE_TO_WORD(b AND B#16#F));
  e := n * 3 + WORD_TO_DINT(BYTE_TO_WORD(b OR B#16#1)) * 7;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const SHIFT_COUNT_HELD_OUT: &[Case] = &[
    Case {
        number: 3746,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 04 fb c3 00 02 68 13 fb c7 00 06 fb c2 00 04 fb c3 00 02 68 23 fb c7 00 08 fb c2 00 04 fb c3 00 02 68 17 fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 06 01 05 01 06 02 06 02 06 02 00",
        declarations: r#"
VAR_INPUT
  dw : DWORD ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  a : DWORD ;	
  b : DWORD ;	
  c : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC3746 : VOID
VAR_INPUT
  dw : DWORD;
  k : INT;
END_VAR
VAR_OUTPUT
  a : DWORD;
  b : DWORD;
  c : DWORD;
END_VAR
BEGIN
  a := SHL(IN := dw, N := k);
  b := SHR(IN := dw, N := k);
  c := ROL(IN := dw, N := k);
END_FUNCTION
"#,
    },
    // The source writes `FC3748 := INT_TO_DINT(BYTE_TO_INT(x AND 16#F0)) + WORD_TO_DINT(BYTE_TO_WORD(y XOR 16#0F)) * 2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 3748,
        code: "68 1d 68 2c 41 61 00 00 fb c1 00 02 28 f0 41 00 68 36 00 00 00 ff 68 1e fb c1 00 04 70 02 7e 67 00 02 70 02 28 0f 51 00 68 36 00 00 00 ff 68 36 00 00 ff ff 38 03 00 00 00 02 60 0a 7e 63 00 02 60 0d fb c7 00 06 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 02 01 02 01 07 06 00",
        declarations: r#"
VAR_INPUT
  x : BYTE ;	
  y : BYTE ;	
END_VAR
VAR_OUTPUT
  RET_VAL : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3748 : DINT
VAR_INPUT
  x : BYTE;
  y : BYTE;
END_VAR
BEGIN
  FC3748 := INT_TO_DINT(BYTE_TO_INT(x AND B#16#F0)) + WORD_TO_DINT(BYTE_TO_WORD(y XOR B#16#F)) * 2;
END_FUNCTION
"#,
    },
    // The source writes `total := WORD_TO_DINT(BYTE_TO_WORD(SHR(IN := hi, N := 4))) * 100 + WORD_TO_DINT(BYTE_TO_WORD(lo AND 16#F)); wd := BYTE_TO_WORD(hi OR 16#80);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 3747,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 04 be 59 00 00 fe 04 70 02 38 07 00 00 00 08 21 a0 ff f8 00 07 70 02 fe 05 68 22 70 0b 00 05 38 07 00 00 00 00 68 36 00 00 00 ff 68 36 00 00 ff ff 38 03 00 00 00 64 60 0a be 59 00 08 70 02 7e 67 00 02 70 02 28 0f 41 00 68 36 00 00 00 ff 68 36 00 00 ff ff 7e 63 00 02 60 0d be 5f 00 10 be 59 00 00 be 59 00 08 41 00 68 36 00 00 00 ff 68 36 00 00 ff ff be 5f 00 40 70 02 28 80 49 00 68 36 00 00 00 ff be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 02 04 02 04 07 04 04 04 06 04 00",
        declarations: r#"
VAR
  hi : BYTE ;	
  lo : BYTE ;	
  total : DINT ;	
  wd : WORD ;	
  dd : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3747
VAR
  hi : BYTE;
  lo : BYTE;
  total : DINT;
  wd : WORD;
  dd : DWORD;
END_VAR
BEGIN
  total := WORD_TO_DINT(BYTE_TO_WORD(SHR(IN := hi, N := 4))) * 100 + WORD_TO_DINT(BYTE_TO_WORD(lo AND B#16#F));
  dd := WORD_TO_DWORD(BYTE_TO_WORD(hi AND lo));
  wd := BYTE_TO_WORD(hi OR B#16#80);
END_FUNCTION_BLOCK
"#,
    },
];
