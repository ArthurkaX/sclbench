//! Held-out blocks: loops with CONTINUE/EXIT and ELSIF chains against nested
//! IFs (FC/FB 2760-2809).

use crate::tests::Case;

pub(in crate::tests) const EMPTY_BRANCH_HELD_OUT: &[Case] = &[
    // The source writes `IF j = i THEN ; ELSE s := s + j; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2760,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 7e 66 00 02 fb c2 00 08 30 03 00 01 7e 66 00 00 70 02 7e 66 00 06 70 02 7e 62 00 00 7e 62 00 06 21 c0 ff b8 00 1b 7e 62 00 00 fb c2 00 06 21 80 ff b8 00 04 70 0b 00 09 7e 62 00 02 7e 62 00 00 79 00 7e 66 00 02 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff e2 7e 62 00 02 fb c6 00 0e fb c6 00 0a 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 01 01 01 01 05 01 05 01 05 06 01 02 05 02 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR_TEMP
  j : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2760 : INT
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR_TEMP
  j : INT;
  s : INT;
END_VAR
BEGIN
  s := 0;
  FOR j := 1 TO k DO
    IF j = i THEN
      CONTINUE;
    END_IF;
    s := s + j;
  END_FOR;
  w := s;
  FC2760 := s;
END_FUNCTION
"#,
    },
    // The source writes `IF i = 1 THEN q := a; ELSIF i = 2 THEN ; ELSIF i = 3 THEN q := c; ELSE ;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2761,
        code: "68 1d 68 2c 41 61 00 04 68 1c fb 92 00 0c fb c2 00 06 30 03 00 01 21 80 ff b8 00 08 fb 80 00 02 fb 92 00 0c 70 0b 00 18 fb c2 00 06 30 03 00 02 21 80 ff b8 00 04 70 0b 00 0f fb c2 00 06 30 03 00 03 21 80 ff b8 00 08 fb 80 00 04 fb 92 00 0c 70 0b 00 02 fb c2 00 06 fb c6 00 0e 30 03 00 00 fb c6 00 0a 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 01 01 01 01 05 01 05 01 05 06 01 02 05 02 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR_TEMP
  j : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2761 : INT
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR_TEMP
  j : INT;
  s : INT;
END_VAR
BEGIN
  q := FALSE;
  IF i = 1 THEN
    q := a;
  ELSIF i = 2 THEN
    ;
  ELSIF i = 3 THEN
    q := c;
  ELSE
    ;
  END_IF;
  w := i;
  FC2761 := 0;
END_FUNCTION
"#,
    },
    // The source writes `ELSE ;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2762,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 fb c6 00 0e fb c2 00 06 30 03 00 01 70 02 21 80 7e 66 00 06 ff f8 00 04 70 0b 00 08 30 03 00 05 fb c6 00 0e 70 0b 00 19 30 03 00 02 7e 62 00 06 21 c0 30 03 00 04 70 02 41 62 00 04 21 a0 00 62 00 04 ff f8 00 04 70 0b 00 08 fb c2 00 08 fb c6 00 0e 70 0b 00 02 fb c2 00 0e fb c6 00 0a 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 01 01 01 01 05 01 05 01 05 06 01 02 05 02 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR_TEMP
  j : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2762 : INT
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR_TEMP
  j : INT;
  s : INT;
END_VAR
BEGIN
  w := 0;
  CASE i OF
    1: w := 5;
    2..4: w := k;
  ELSE
    ;
  END_CASE;
  FC2762 := w;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN ; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2763,
        code: "68 1d 68 2c 41 61 00 04 fb c2 00 06 7e 66 00 02 7e 62 00 02 fb c2 00 08 21 40 ff b8 00 0f fb 80 00 02 ff b8 00 02 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff ee 7e 62 00 02 fb c6 00 0e fb c6 00 0a 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 01 01 01 01 05 01 05 01 05 06 01 02 05 02 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR_TEMP
  j : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2763 : INT
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR_TEMP
  j : INT;
  s : INT;
END_VAR
BEGIN
  s := i;
  WHILE s < k DO
    IF a THEN
      ;
    END_IF;
    s := s + 1;
  END_WHILE;
  w := s;
  FC2763 := s;
END_FUNCTION
"#,
    },
    // The source writes `IF c THEN ; ELSE q := NOT a; END_IF; IF a OR c THEN ; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2764,
        code: "68 1d 68 2c 41 61 00 04 fb 80 00 02 fb 92 00 0c fb c2 00 06 fb c2 00 08 21 20 ff b8 00 10 fb 80 00 04 ff b8 00 04 70 0b 00 11 68 1c fb 80 00 02 68 2d fb 92 00 0c 70 0b 00 09 68 1c fb 80 00 02 fb 82 00 04 ff b8 00 02 fb c2 00 08 fb c6 00 0e fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 01 01 01 01 05 01 05 01 05 06 01 02 05 02 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR_TEMP
  j : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2764 : INT
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR_TEMP
  j : INT;
  s : INT;
END_VAR
BEGIN
  q := a;
  IF i > k THEN
    IF c THEN
      ;
    ELSE
      q := NOT a;
    END_IF;
  ELSE
    IF a OR c THEN
      ;
    END_IF;
  END_IF;
  w := k;
  FC2764 := i;
END_FUNCTION
"#,
    },
    // The source writes `IF s = i THEN ; ELSE ; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2765,
        code: "68 1d 68 2c 41 61 00 04 30 03 00 00 7e 66 00 02 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 fb c2 00 06 21 80 ff b8 00 04 70 0b 00 02 7e 62 00 02 fb c2 00 08 21 20 ff b8 ff ed 7e 62 00 02 fb c6 00 0e 30 03 00 01 fb c6 00 0a 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 01 01 01 01 05 01 05 01 05 06 01 02 05 02 05 05 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR_TEMP
  j : INT ;	
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2765 : INT
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR_TEMP
  j : INT;
  s : INT;
END_VAR
BEGIN
  s := 0;
  REPEAT
    s := s + 2;
    IF s = i THEN
      CONTINUE;
    END_IF;
  UNTIL s > k
  END_REPEAT;
  w := s;
  FC2765 := 1;
END_FUNCTION
"#,
    },
    // The source writes `IF f[j] THEN ; ELSE n := n + 1; END_IF; IF a AND f[i] THEN ; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2766,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 01 7e 66 00 00 7e 62 00 00 30 03 00 08 21 c0 ff b8 00 22 7e 62 00 00 68 1e 38 03 00 00 00 01 60 09 fe 0d 60 0d fe 04 79 50 00 50 ff b8 00 04 70 0b 00 09 be 5a 00 40 30 03 00 01 79 00 be 5e 00 40 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff db be 5a 00 10 68 1e 38 03 00 00 00 01 60 09 fe 0d 60 0d 68 1c 79 58 00 00 fe 04 79 50 00 50 ff b8 00 02 68 1c 79 58 00 51 79 da 00 20 be 5a 00 40 be 5e 00 30 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 15 00 00 00 01 01 05 01 01 02 05 02 05 04 10 04 01 01 00 08 00 01 04 05 05",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR
  n : INT ;	
  f : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
VAR_TEMP
  j : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2766
VAR_INPUT
  a : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR
  n : INT;
  f : ARRAY[1..8] OF BOOL;
END_VAR
VAR_TEMP
  j : INT;
END_VAR
BEGIN
  FOR j := 1 TO 8 DO
    IF f[j] THEN
      CONTINUE;
    END_IF;
    n := n + 1;
  END_FOR;
  IF a AND f[i] THEN
    ;
  END_IF;
  q := f[2];
  w := n;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF i > 0 THEN ; ELSIF i < -5 THEN n := 0; ELSE n := n + i; END_IF; ELSE ;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2767,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 ff b8 00 21 be 5a 00 10 30 03 00 00 21 20 ff b8 00 04 70 0b 00 18 be 5a 00 10 30 03 ff fb 21 40 ff b8 00 08 30 03 00 00 be 5e 00 30 70 0b 00 0b be 5a 00 30 be 5a 00 10 79 00 be 5e 00 30 70 0b 00 02 be 5a 00 30 be 5e 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 01 01 05 01 05 02 05 04 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR
  n : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2767
VAR_INPUT
  a : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR
  n : INT;
END_VAR
BEGIN
  IF a THEN
    IF i > 0 THEN
      ;
    ELSIF i < (-5) THEN
      n := 0;
    ELSE
      n := n + i;
    END_IF;
  ELSE
    ;
  END_IF;
  w := n;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF i > 5 THEN w := 1; ELSIF i > 3 THEN w := 2; ELSIF i > 1 THEN w := 3; END_IF; ELSE w := 4;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2800,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 29 fb c2 00 06 30 03 00 05 21 20 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 1a fb c2 00 06 30 03 00 03 21 20 ff b8 00 08 30 03 00 02 fb c6 00 0a 70 0b 00 0d fb c2 00 06 30 03 00 01 21 20 ff b8 00 0c 30 03 00 03 fb c6 00 0a 70 0b 00 06 30 03 00 04 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2800 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  IF a THEN
    IF i > 5 THEN
      w := 1;
    ELSIF i > 3 THEN
      w := 2;
    ELSIF i > 1 THEN
      w := 3;
    END_IF;
  ELSE
    w := 4;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF i > 5 THEN w := 1; ELSE IF i > 3 THEN w := 2; ELSE IF i > 1 THEN w := 3; END_IF; END_IF; END_IF; ELSE w := 4;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2801,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 29 fb c2 00 06 30 03 00 05 21 20 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 20 fb c2 00 06 30 03 00 03 21 20 ff b8 00 08 30 03 00 02 fb c6 00 0a 70 0b 00 0d fb c2 00 06 30 03 00 01 21 20 ff b8 00 06 30 03 00 03 fb c6 00 0a 70 0b 00 06 30 03 00 04 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2801 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  IF a THEN
    IF i > 5 THEN
      w := 1;
    ELSE
      IF i > 3 THEN
        w := 2;
      ELSE
        IF i > 1 THEN
          w := 3;
        END_IF;
      END_IF;
    END_IF;
  ELSE
    w := 4;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF a THEN w := w + 1; ELSIF c THEN w := w + 2; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2802,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 24 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b 00 0e 68 1c fb 80 00 04 ff b8 ff e2 fb c2 00 0a 30 03 00 02 79 00 fb c6 00 0a 70 0b ff d9 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2802 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := 0;
  w := 0;
  WHILE s < k DO
    s := s + 1;
    IF a THEN
      w := w + 1;
    ELSIF c THEN
      w := w + 2;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF a THEN w := w + 1; ELSE IF c THEN w := w + 2; END_IF; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2803,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 24 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b ff e7 68 1c fb 80 00 04 ff b8 00 09 fb c2 00 0a 30 03 00 02 79 00 fb c6 00 0a 70 0b ff d9 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2803 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := 0;
  w := 0;
  WHILE s < k DO
    s := s + 1;
    IF a THEN
      w := w + 1;
    ELSE
      IF c THEN
        w := w + 2;
      END_IF;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `1: IF a THEN w := 1; ELSIF c THEN w := 2; ELSE w := 3; END_IF; 2: IF a THEN w := 4; ELSE IF c THEN w := 5; ELSE w := 6; END_IF; END_IF; ELSE w := 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2804,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 08 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 1e 68 1c fb 80 00 02 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 3c 68 1c fb 80 00 04 ff b8 00 08 30 03 00 02 fb c6 00 0a 70 0b 00 31 30 03 00 03 fb c6 00 0a 70 0b 00 2b 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 1e 68 1c fb 80 00 02 ff b8 00 08 30 03 00 04 fb c6 00 0a 70 0b 00 17 68 1c fb 80 00 04 ff b8 00 08 30 03 00 05 fb c6 00 0a 70 0b 00 06 30 03 00 06 fb c6 00 0a 70 0b 00 06 30 03 00 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2804 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  CASE k OF
    1:
      IF a THEN
        w := 1;
      ELSIF c THEN
        w := 2;
      ELSE
        w := 3;
      END_IF;
    2:
      IF a THEN
        w := 4;
      ELSE
        IF c THEN
          w := 5;
        ELSE
          w := 6;
        END_IF;
      END_IF;
  ELSE
    w := 0;
  END_CASE;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN w := 1; ELSIF c THEN w := 2; ELSE IF k > 0 THEN w := 3; END_IF; END_IF; ELSE w := 4;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2805,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 06 30 03 00 00 21 20 ff b8 00 24 fb 80 00 02 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 1e 68 1c fb 80 00 04 ff b8 00 08 30 03 00 02 fb c6 00 0a 70 0b 00 13 fb c2 00 08 30 03 00 00 21 20 ff b8 00 06 30 03 00 03 fb c6 00 0a 70 0b 00 06 30 03 00 04 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2805 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  IF i > 0 THEN
    IF a THEN
      w := 1;
    ELSIF c THEN
      w := 2;
    ELSE
      IF k > 0 THEN
        w := 3;
      END_IF;
    END_IF;
  ELSE
    w := 4;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN w := 1; ELSE IF c THEN w := 2; ELSIF k > 0 THEN w := 3; END_IF; END_IF; ELSE w := 4;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2806,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 06 30 03 00 00 21 20 ff b8 00 24 fb 80 00 02 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 1e 68 1c fb 80 00 04 ff b8 00 08 30 03 00 02 fb c6 00 0a 70 0b 00 0d fb c2 00 08 30 03 00 00 21 20 ff b8 00 06 30 03 00 03 fb c6 00 0a 70 0b 00 06 30 03 00 04 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2806 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  IF i > 0 THEN
    IF a THEN
      w := 1;
    ELSE
      IF c THEN
        w := 2;
      ELSE
        IF k > 0 THEN
          w := 3;
        END_IF;
      END_IF;
    END_IF;
  ELSE
    w := 4;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF i > 0 THEN w := 9; IF a THEN w := 1; ELSIF c THEN w := 2; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2808,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 06 30 03 00 00 21 20 ff b8 00 08 30 03 00 09 fb c6 00 0a 70 0b 00 16 68 1c fb 80 00 02 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 0b 68 1c fb 80 00 04 ff b8 00 06 30 03 00 02 fb c6 00 0a fb c2 00 0a fb c2 00 08 79 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2808 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  IF i > 0 THEN
    w := 9;
  ELSIF a THEN
    w := 1;
  ELSE
    IF c THEN
      w := 2;
    END_IF;
  END_IF;
  w := w + k;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF a THEN w := w + 1; ELSIF c THEN w := w + 2; ELSIF i > s THEN w := w + 3; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2809,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 68 1c fb 80 00 02 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b 00 1e 68 1c fb 80 00 04 ff b8 00 0b fb c2 00 0a 30 03 00 02 79 00 fb c6 00 0a 70 0b 00 10 fb c2 00 06 7e 62 00 00 21 20 ff b8 00 09 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 a0 ff b8 ff ca 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2809 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := 0;
  w := 0;
  REPEAT
    s := s + 1;
    IF a THEN
      w := w + 1;
    ELSIF c THEN
      w := w + 2;
    ELSE
      IF i > s THEN
        w := w + 3;
      END_IF;
    END_IF;
  UNTIL s >= k
  END_REPEAT;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN n := n + 1; ELSIF c THEN n := n - 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2807,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 10 30 03 00 01 be 5e 00 40 70 02 7e 66 00 02 70 02 be 5a 00 40 7e 62 00 02 21 c0 ff b8 00 24 79 58 00 00 ff b8 00 0b be 5a 00 30 30 03 00 01 79 00 be 5e 00 30 70 0b 00 0e 68 1c 79 58 00 01 ff b8 00 09 be 5a 00 30 30 03 00 01 59 00 be 5e 00 30 be 5a 00 40 30 03 00 01 79 00 be 5e 00 40 70 0b ff d9 be 5a 00 30 be 5e 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 02 05 04 05 04 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR
  n : INT ;	
  j : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2807
VAR_INPUT
  a : BOOL;
  c : BOOL;
  k : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR
  n : INT;
  j : INT;
END_VAR
BEGIN
  FOR j := 1 TO k DO
    IF a THEN
      n := n + 1;
    ELSE
      IF c THEN
        n := n - 1;
      END_IF;
    END_IF;
  END_FOR;
  w := n;
END_FUNCTION_BLOCK
"#,
    },
];
