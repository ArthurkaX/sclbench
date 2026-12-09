//! A THEN ending in a WHILE before an empty ELSE: the WHILE's exit is
//! threaded past the `JU` of the ELSE, a block of its own. Taken from the
//! oracle run lift804 (FB 1102, its source anonymous).

use crate::tests::Case;

pub(in crate::tests) const EMPTY_ELSE_AFTER_WHILE: &[Case] = &[
    // The lifted text recompiles to the same code.
    Case {
        number: 1102,
        code: "68 1d 68 2c 41 61 00 04 be 5a 00 c0 7e 66 00 00 30 03 00 00 21 20 ff b8 00 2e be 5e 00 c0 30 03 00 01 7e 66 00 02 7e 62 00 02 7e 62 00 00 21 c0 ff b8 00 21 7e 62 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a fe 0d 60 0d 30 03 00 00 70 02 fe 04 70 02 be 56 00 00 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff de 70 0b 00 02 30 03 00 01 7e 66 00 02 7e 62 00 02 30 03 00 06 21 c0 ff b8 00 30 7e 62 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a fe 0d 60 0d 7e 62 00 02 68 1e 70 02 7e 67 00 06 70 02 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a fe 0d 60 0d fe 04 be 52 00 00 fe 63 00 06 be 56 00 60 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff cd 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 18 00 00 00 10 04 01 01 00 06 00 05 04 10 04 01 01 00 06 00 05 04 05 04 05 05 05 05 00",
        declarations: r#"
VAR
  a : ARRAY  [1 .. 6 ] OF INT ;	
  b : ARRAY  [1 .. 6 ] OF INT ;	
  s : INT ;	
END_VAR
VAR_TEMP
  t : INT ;	
  i : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB1102
VAR
  a : ARRAY[1..6] OF INT;
  b : ARRAY[1..6] OF INT;
  s : INT;
END_VAR
VAR_TEMP
  t : INT;
  i : INT;
END_VAR
BEGIN
  t := s;
  IF t > 0 THEN
    s := 0;
    i := 1;
    WHILE i <= t DO
      a[i] := 0;
      i := i + 1;
    END_WHILE;
  ELSE
    ;
  END_IF;
  FOR i := 1 TO 6 DO
    b[i] := a[i];
  END_FOR;
END_FUNCTION_BLOCK
"#,
    },
];
