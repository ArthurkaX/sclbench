//! Loop control flow: FOR, WHILE and REPEAT with EXIT, CONTINUE, RETURN and nested loops (lift6 FC1850-FC1869).

use crate::tests::Case;

pub(in crate::tests) const LOOP_CONTROL: &[Case] = &[
    Case {
        number: 1850,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 30 03 00 0a 7e 66 00 00 7e 62 00 00 30 03 00 01 21 a0 ff b8 00 12 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 30 03 ff ff 79 00 7e 66 00 00 70 0b ff eb 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1850 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 10 TO 1 BY -1 DO
    s := s + i;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1851,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 04 30 03 00 01 79 00 7e 66 00 00 fb c2 00 02 30 03 00 01 59 00 7e 66 00 0c 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 12 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff eb 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1851 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := m + 1 TO n - 1 DO
    s := s + i;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1852,
        code: "68 1d 68 2c 41 62 00 0a 38 03 00 00 00 00 fb c7 00 0e fb c3 00 0a 38 03 00 00 00 01 7e 67 00 06 70 02 7e 67 00 0c 70 02 7e 63 00 06 7e 63 00 0c 39 c0 ff b8 00 13 fb c3 00 0e 7e 63 00 06 60 0d fb c7 00 0e 7e 63 00 06 38 03 00 00 00 01 60 0d 7e 67 00 06 70 0b ff ea 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1852 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  q := 0;
  FOR k := 1 TO d DO
    q := q + k;
  END_FOR;
END_FUNCTION
"#,
    },
    Case {
        number: 1853,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 0c 70 02 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 2c fb c2 00 04 7e 62 00 00 7e 66 00 02 70 02 7e 66 00 0e 70 02 7e 62 00 02 7e 62 00 0e 21 c0 ff b8 00 12 7e 62 00 04 7e 62 00 02 79 00 7e 66 00 04 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff eb 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff d1 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1853 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n DO
    FOR j := i TO m DO
      s := s + j;
    END_FOR;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    // The source writes `WHILE i > 0 AND (a OR i < m) DO`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1854,
        code: "68 1d 68 2c 41 62 00 0a fb c2 00 02 7e 66 00 00 7e 62 00 00 30 03 00 00 21 20 7e 62 00 00 fb c2 00 04 41 63 00 0a 21 40 fb 82 00 06 00 63 00 0a ff b8 00 0b 7e 62 00 00 30 03 00 01 59 00 7e 66 00 00 70 0b ff e7 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1854 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := n;
  WHILE i > 0 AND (i < m OR a) DO
    i := i - 1;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1855,
        code: "68 1d 68 2c 41 62 00 0a 68 1c 41 60 00 0a 30 03 00 00 7e 66 00 00 68 1c 00 60 00 0a 68 2d ff b8 00 10 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb c2 00 02 21 a0 41 60 00 0a 70 0b ff ee 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1855 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  done := FALSE;
  i := 0;
  WHILE NOT done DO
    i := i + 1;
    done := i >= n;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1856,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb c2 00 04 21 80 ff b8 00 04 70 0b 00 12 7e 62 00 04 30 03 00 64 21 20 ff b8 00 04 70 0b 00 10 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 fb c2 00 02 21 a0 ff b8 ff dd 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1856 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  s := 0;
  REPEAT
    i := i + 1;
    IF i = m THEN
      CONTINUE;
    END_IF;
    IF s > 100 THEN
      EXIT;
    END_IF;
    s := s + i;
  UNTIL i >= n
  END_REPEAT;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1857,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 13 fb 80 00 06 ff b8 00 0f 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 70 0b ff ee 70 0b 00 04 70 0b ff ea 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1857 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE i < n DO
    IF a THEN
      i := i + 2;
    ELSE
      EXIT;
    END_IF;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    // The source writes `i := 1; WHILE i <= 100 DO i := i + 1; END_WHILE;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 1858,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 64 21 c0 ff b8 00 12 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff eb 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1858 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO 100 DO
    s := s + i;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1859,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 04 fb c2 00 02 70 02 7e 66 00 0c 70 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 0e 70 02 7e 62 00 0c 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 fb c2 00 04 21 80 41 63 00 0a 68 1c 00 63 00 0a ff f8 00 0b 7e 62 00 00 7e 62 00 0e 21 a0 ff b8 00 1b 70 0b 00 09 7e 62 00 00 7e 62 00 0e 21 c0 ff b8 00 12 7e 62 00 04 7e 62 00 00 79 00 7e 66 00 04 7e 62 00 00 7e 62 00 0c 79 00 7e 66 00 00 70 0b ff dd 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1859 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n BY m DO
    s := s + i;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1860,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 fb 80 00 06 ff b8 00 14 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 11 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff f2 70 0b 00 06 fb c2 00 04 7e 66 00 00 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1860 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  IF a THEN
    WHILE i < n DO
      i := i + 1;
    END_WHILE;
  ELSE
    i := m;
  END_IF;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1861,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 1a 7e 62 00 00 fb c2 00 04 21 80 ff b8 00 0a 30 03 ff ff fb c6 00 0c 00 62 00 0a 68 2c 65 01 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff e3 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1861 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE i < n DO
    IF i = m THEN
      r := -1;
      RETURN;
    END_IF;
    i := i + 1;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1862,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 fb c2 00 02 30 03 00 01 7e 66 00 00 70 02 7e 66 00 0c 70 02 7e 62 00 00 7e 62 00 0c 21 c0 ff b8 00 2f 30 03 00 00 7e 66 00 02 7e 62 00 02 fb c2 00 04 21 40 ff b8 00 14 7e 62 00 02 7e 62 00 00 21 80 ff b8 00 04 70 0b 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff e9 7e 62 00 04 7e 62 00 02 79 00 7e 66 00 04 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ce 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1862 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 1 TO n DO
    j := 0;
    WHILE j < m DO
      IF j = i THEN
        EXIT;
      END_IF;
      j := j + 1;
    END_WHILE;
    s := s + j;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1863,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb c2 00 02 21 20 ff b8 ff f6 70 0b 00 04 70 0b ff f2 7e 62 00 00 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1863 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE TRUE DO
    i := i + 1;
    IF i > n THEN
      EXIT;
    END_IF;
  END_WHILE;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1864,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb c2 00 02 21 a0 41 63 00 0a fb 80 00 08 68 2d 00 63 00 0a ff b8 ff ef 7e 62 00 00 fb c6 00 0c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1864 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  REPEAT
    i := i + 1;
  UNTIL i >= n AND NOT b
  END_REPEAT;
  r := i;
END_FUNCTION
"#,
    },
    Case {
        number: 1865,
        code: "68 1d 68 2c 41 62 00 0a fb c3 00 0a 7e 67 00 06 7e 63 00 06 38 03 00 00 03 e8 39 40 ff b8 00 0c 7e 63 00 06 38 03 00 00 00 02 60 0a 7e 67 00 06 70 0b ff f0 7e 63 00 06 fb c7 00 0e 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1865 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  k := d;
  WHILE k < 1000 DO
    k := k * 2;
  END_WHILE;
  q := k;
END_FUNCTION
"#,
    },
    Case {
        number: 1866,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 05 21 c0 ff b8 00 12 fb c2 00 0c 7e 62 00 00 79 00 fb c6 00 0c 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff eb 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1866 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  FOR i := 1 TO 5 DO
    r := r + i;
  END_FOR;
END_FUNCTION
"#,
    },
    Case {
        number: 1867,
        code: "68 1d 68 2c 41 62 00 0a fb 80 00 06 ff b8 00 0a fb 80 00 08 fb 92 00 10 00 62 00 0a 68 2c 65 01 68 1c fb 80 00 08 68 2d fb 92 00 10 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1867 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  IF a THEN
    z := b;
    RETURN;
  END_IF;
  z := NOT b;
END_FUNCTION
"#,
    },
    Case {
        number: 1868,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 04 7e 66 00 00 7e 62 00 00 30 03 00 14 21 c0 ff b8 00 22 7e 62 00 00 fb c2 00 02 21 20 ff b8 00 0b 7e 62 00 04 30 03 00 01 79 00 7e 66 00 04 70 0b 00 09 7e 62 00 04 30 03 00 01 59 00 7e 66 00 04 7e 62 00 00 30 03 00 05 79 00 7e 66 00 00 70 0b ff db 7e 62 00 04 fb c6 00 0c 68 1c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1868 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  s := 0;
  FOR i := 0 TO 20 BY 5 DO
    IF i > n THEN
      s := s + 1;
    ELSE
      s := s - 1;
    END_IF;
  END_FOR;
  r := s;
END_FUNCTION
"#,
    },
    Case {
        number: 1869,
        code: "68 1d 68 2c 41 62 00 0a 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 02 21 40 ff b8 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff f2 7e 62 00 00 30 03 00 01 59 00 7e 66 00 00 fb c2 00 04 21 c0 ff b8 ff f6 7e 62 00 00 fb c6 00 0c 00 62 00 0a 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 01 01 01 01 01 07 01 05 02 07 02 01 02 05 05 05 05 05 05 07 05 01 05 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  m : INT ;	
  a : BOOL ;	
  b : BOOL ;	
  d : DINT ;	
END_VAR
VAR_OUTPUT
  r : INT ;	
  q : DINT ;	
  z : BOOL ;	
END_VAR
VAR_TEMP
  i : INT ;	
  j : INT ;	
  s : INT ;	
  k : DINT ;	
  done : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION FC1869 : VOID
VAR_INPUT
  n : INT;
  m : INT;
  a : BOOL;
  b : BOOL;
  d : DINT;
END_VAR
VAR_OUTPUT
  r : INT;
  q : DINT;
  z : BOOL;
END_VAR
VAR_TEMP
  i : INT;
  j : INT;
  s : INT;
  k : DINT;
  done : BOOL;
END_VAR
BEGIN
  i := 0;
  WHILE i < n DO
    i := i + 1;
  END_WHILE;
  REPEAT
    i := i - 1;
  UNTIL i <= m
  END_REPEAT;
  r := i;
END_FUNCTION
"#,
    },
];
