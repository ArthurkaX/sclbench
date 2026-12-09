//! A CASE whose last arm is empty and has no ELSE: `JC end; JU end`. Generated
//! by gen_tests.py from oracle runs lift172, lift173h.

use crate::tests::Case;

pub(in crate::tests) const CASE_EMPTY_LAST: &[Case] = &[
    Case {
        number: 3689,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 20 7e 66 00 02 30 03 00 01 70 02 21 80 ff f8 00 38 70 0b 00 04 70 0b 00 34 30 03 00 02 7e 62 00 02 21 80 ff f8 00 2d 70 0b 00 04 70 0b 00 29 30 03 00 03 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 be 5b 00 00 be 5f 00 30 70 0b 00 1a 30 03 00 04 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 be 5b 00 00 be 5f 00 50 70 0b 00 0b 30 03 00 05 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 02 68 1d 79 da 00 70 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 08 01 11 04 02 05 04 10 04 01 01 00 02 00 08 04 01 04 00",
        declarations: r#"
VAR_INPUT
  inp : REAL ;	
END_VAR
VAR
  st : STRUCT 	
   step : INT ;	
   vals : ARRAY  [1 .. 2 ] OF REAL ;	
  END_STRUCT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3689
VAR_INPUT
  inp : REAL;
END_VAR
VAR
  st : STRUCT
    step : INT;
    vals : ARRAY[1..2] OF REAL;
  END_STRUCT;
  done : BOOL;
END_VAR
BEGIN
  CASE st.step OF
    1: ;
    2: ;
    3: st.vals[1] := inp;
    4: st.vals[2] := inp;
    5: ;
  END_CASE;
  done := TRUE;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 3690,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 04 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 1e 70 0b 00 04 70 0b 00 1a 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 30 03 00 02 fb c6 00 04 70 0b 00 0b 30 03 00 03 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 02 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 06 00",
        declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3690 : INT
VAR_INPUT
  k : INT;
END_VAR
BEGIN
  FC3690 := 0;
  CASE k OF
    1: ;
    2: FC3690 := 2;
    3: ;
  END_CASE;
END_FUNCTION
"#,
    },
    Case {
        number: 3691,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 04 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 08 30 03 00 01 fb c6 00 04 70 0b 00 11 30 03 00 02 7e 62 00 02 21 80 ff f8 00 0a 70 0b 00 04 70 0b 00 06 30 03 00 09 fb c6 00 04 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 06 00",
        declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3691 : INT
VAR_INPUT
  k : INT;
END_VAR
BEGIN
  FC3691 := 0;
  CASE k OF
    1: FC3691 := 1;
    2: ;
  ELSE
    FC3691 := 9;
  END_CASE;
END_FUNCTION
"#,
    },
    Case {
        number: 3692,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 04 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 38 70 0b 00 04 70 0b 00 34 30 03 00 07 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 30 03 00 07 fb c6 00 04 70 0b 00 25 30 03 00 0f 7e 62 00 02 21 80 ff f8 00 1e 70 0b 00 04 70 0b 00 1a 30 03 00 16 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 30 03 00 16 fb c6 00 04 70 0b 00 0b 30 03 00 1e 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 02 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 05 06 00",
        declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3692 : INT
VAR_INPUT
  k : INT;
END_VAR
BEGIN
  FC3692 := 0;
  CASE k OF
    1: ;
    7: FC3692 := 7;
    15: ;
    22: FC3692 := 22;
    30: ;
  END_CASE;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const CASE_EMPTY_LAST_HELD_OUT: &[Case] = &[
    Case {
        number: 3693,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 01 fb c6 00 06 fb 80 00 02 ff b8 00 22 fb c2 00 04 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 08 30 03 00 0a fb c6 00 06 70 0b 00 11 30 03 00 02 7e 62 00 02 21 80 ff f8 00 0a 30 03 00 04 70 02 21 80 ff f8 00 04 70 0b 00 02 70 0b 00 06 30 03 00 02 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 01 01 05 01 05 06 00",
        declarations: r#"
VAR_INPUT
  p : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3693 : INT
VAR_INPUT
  p : BOOL;
  k : INT;
END_VAR
BEGIN
  FC3693 := 1;
  IF p THEN
    CASE k OF
      1: FC3693 := 10;
      2, 4: ;
    END_CASE;
  ELSE
    FC3693 := 2;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 3694,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 7e 66 00 02 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 06 70 02 7e 62 00 00 7e 62 00 06 21 c0 ff b8 00 31 7e 62 00 00 30 03 00 01 70 02 21 80 7e 66 00 08 ff f8 00 04 70 0b 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b 00 13 30 03 00 05 7e 62 00 08 21 c0 30 03 00 09 70 02 41 62 00 04 21 a0 00 62 00 04 ff f8 00 04 70 0b 00 02 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff cc 7e 62 00 02 fb c6 00 04 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 05 06 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
VAR_TEMP
  i : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3694 : INT
VAR_INPUT
  n : INT;
END_VAR
VAR_TEMP
  i : INT;
  s : INT;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n DO
    CASE i OF
      1: s := s + 1;
      5..9: ;
    END_CASE;
  END_FOR;
  FC3694 := s;
END_FUNCTION
"#,
    },
    Case {
        number: 3696,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 06 fb c2 00 02 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 04 70 0b 00 1f fb c2 00 04 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 08 30 03 00 0b fb c6 00 06 70 0b 00 0b 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 02 70 0b 00 1a 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 30 03 00 14 fb c6 00 06 70 0b 00 0b 30 03 00 28 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 02 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 05 01 05 06 00",
        declarations: r#"
VAR_INPUT
  a : INT ;	
  b : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC3696 : INT
VAR_INPUT
  a : INT;
  b : INT;
END_VAR
BEGIN
  FC3696 := 0;
  CASE a OF
    1:
      CASE b OF
        1: FC3696 := 11;
        2: ;
      END_CASE;
    2: FC3696 := 20;
    40: ;
  END_CASE;
END_FUNCTION
"#,
    },
    Case {
        number: 3695,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 08 ff b8 00 44 be 59 00 00 68 36 00 00 00 ff 30 03 00 00 70 02 21 80 7e 66 00 02 ff f8 00 30 70 0b 00 04 70 0b 00 2c 30 03 00 03 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 0b be 5a 00 10 30 03 00 01 79 00 be 5e 00 10 70 0b 00 1a 30 03 00 0c 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 08 30 03 00 0c be 5e 00 20 70 0b 00 0b 30 03 00 14 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 02 be 5a 00 20 30 03 00 01 79 00 be 5e 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 02 01 01 01 05 04 05 04 00",
        declarations: r#"
VAR_INPUT
  code : BYTE ;	
  go : BOOL ;	
END_VAR
VAR
  hits : INT ;	
  last : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB3695
VAR_INPUT
  code : BYTE;
  go : BOOL;
END_VAR
VAR
  hits : INT;
  last : INT;
END_VAR
BEGIN
  IF go THEN
    CASE BYTE_TO_INT(code) OF
      0: ;
      3: hits := hits + 1;
      12: last := 12;
      20: ;
    END_CASE;
    last := last + 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
];
