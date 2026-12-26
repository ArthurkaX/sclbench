//! ELSIF chains against nested IFs and EXIT/CONTINUE in loops
//! (FC/FB 2790-2817).

use crate::tests::Case;

pub(in crate::tests) const EMPTY_BRANCH_CHAINS: &[Case] = &[
    // The source writes `IF i > 0 THEN ; ELSE IF i < -5 THEN n := 0; ELSE n := n + i; END_IF; END_IF; ELSE ;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2790,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 ff b8 00 21 be 5a 00 10 30 03 00 00 21 20 ff b8 00 04 70 0b 00 18 be 5a 00 10 30 03 ff fb 21 40 ff b8 00 08 30 03 00 00 be 5e 00 30 70 0b 00 09 be 5a 00 30 be 5a 00 10 79 00 be 5e 00 30 70 0b 00 02 be 5a 00 30 be 5e 00 20 68 1c 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB2790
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
    ELSE
      IF i < (-5) THEN
        n := 0;
      ELSE
        n := n + i;
      END_IF;
    END_IF;
  ELSE
    ;
  END_IF;
  w := n;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF i > 0 THEN w := 1; ELSIF i < 0 THEN w := 2; END_IF; ELSE w := 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2791,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 1c fb c2 00 06 30 03 00 00 21 20 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 0d fb c2 00 06 30 03 00 00 21 40 ff b8 00 0c 30 03 00 02 fb c6 00 0a 70 0b 00 06 30 03 00 03 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2791 : VOID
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
    IF i > 0 THEN
      w := 1;
    ELSIF i < 0 THEN
      w := 2;
    END_IF;
  ELSE
    w := 3;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF i > 0 THEN w := 1; ELSE IF i < 0 THEN w := 2; END_IF; END_IF; ELSE w := 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2792,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 1c fb c2 00 06 30 03 00 00 21 20 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 13 fb c2 00 06 30 03 00 00 21 40 ff b8 00 06 30 03 00 02 fb c6 00 0a 70 0b 00 06 30 03 00 03 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2792 : VOID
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
    IF i > 0 THEN
      w := 1;
    ELSE
      IF i < 0 THEN
        w := 2;
      END_IF;
    END_IF;
  ELSE
    w := 3;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF i > 0 THEN w := 1; ELSE w := 4; END_IF; ELSE w := 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2793,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 15 fb c2 00 06 30 03 00 00 21 20 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 0c 30 03 00 04 fb c6 00 0a 70 0b 00 06 30 03 00 03 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2793 : VOID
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
    IF i > 0 THEN
      w := 1;
    ELSE
      w := 4;
    END_IF;
  ELSE
    w := 3;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN s := s + 1; ELSIF c THEN s := s + 2; ELSE s := s + 3; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2794,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 26 fb 80 00 02 ff b8 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c fb 80 00 04 ff b8 00 0b 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 70 0b ff e0 7e 62 00 00 30 03 00 03 79 00 7e 66 00 00 70 0b ff d7 7e 62 00 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2794 : VOID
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
  WHILE s < k DO
    IF a THEN
      s := s + 1;
    ELSIF c THEN
      s := s + 2;
    ELSE
      s := s + 3;
    END_IF;
  END_WHILE;
  w := s;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN s := s + 1; ELSE IF c THEN s := s + 2; ELSE s := s + 3; END_IF; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2795,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 26 fb 80 00 02 ff b8 00 0b 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 70 0b ff ee 68 1c fb 80 00 04 ff b8 00 0b 7e 62 00 00 30 03 00 02 79 00 7e 66 00 00 70 0b 00 09 7e 62 00 00 30 03 00 03 79 00 7e 66 00 00 70 0b ff d7 7e 62 00 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2795 : VOID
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
  WHILE s < k DO
    IF a THEN
      s := s + 1;
    ELSE
      IF c THEN
        s := s + 2;
      ELSE
        s := s + 3;
      END_IF;
    END_IF;
  END_WHILE;
  w := s;
END_FUNCTION
"#,
    },
    // The source writes `1: IF a THEN w := 1; ELSIF c THEN w := 2; END_IF; ELSE w := 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2796,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 08 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 18 68 1c fb 80 00 02 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 0b 68 1c fb 80 00 04 ff b8 00 1b 30 03 00 02 fb c6 00 0a 70 0b 00 15 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 05 fb c6 00 0a 70 0b 00 06 30 03 00 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2796 : VOID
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
      END_IF;
    2: w := 5;
  ELSE
    w := 0;
  END_CASE;
END_FUNCTION
"#,
    },
    // The source writes `1: IF a THEN w := 1; ELSE IF c THEN w := 2; END_IF; END_IF; ELSE w := 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2797,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 08 30 03 00 01 70 02 21 80 7e 66 00 04 ff f8 00 04 70 0b 00 18 68 1c fb 80 00 02 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 20 68 1c fb 80 00 04 ff b8 00 06 30 03 00 02 fb c6 00 0a 70 0b 00 15 30 03 00 02 7e 62 00 04 21 80 ff f8 00 04 70 0b 00 08 30 03 00 05 fb c6 00 0a 70 0b 00 06 30 03 00 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2797 : VOID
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
      ELSE
        IF c THEN
          w := 2;
        END_IF;
      END_IF;
    2: w := 5;
  ELSE
    w := 0;
  END_CASE;
END_FUNCTION
"#,
    },
    // The source writes `IF c THEN w := 1; ELSIF i > 2 THEN w := 2; ELSIF i > 1 THEN w := 3; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2798,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 22 fb 80 00 04 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 18 fb c2 00 06 30 03 00 02 21 20 ff b8 00 06 fb c6 00 0a 70 0b 00 0d fb c2 00 06 30 03 00 01 21 20 ff b8 00 06 30 03 00 03 fb c6 00 0a fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2798 : VOID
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
    IF c THEN
      w := 1;
    ELSIF i > 2 THEN
      w := 2;
    ELSE
      IF i > 1 THEN
        w := 3;
      END_IF;
    END_IF;
  END_IF;
  w := w + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF c THEN w := 1; ELSE IF i > 2 THEN w := 2; ELSE IF i > 1 THEN w := 3; END_IF; END_IF; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2799,
        code: "68 1d 68 2c 41 61 00 02 fb 80 00 02 ff b8 00 22 fb 80 00 04 ff b8 00 08 30 03 00 01 fb c6 00 0a 70 0b 00 18 fb c2 00 06 30 03 00 02 21 20 ff b8 00 06 fb c6 00 0a 70 0b 00 0d fb c2 00 06 30 03 00 01 21 20 ff b8 00 06 30 03 00 03 fb c6 00 0a fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2799 : VOID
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
    IF c THEN
      w := 1;
    ELSIF i > 2 THEN
      w := 2;
    ELSE
      IF i > 1 THEN
        w := 3;
      END_IF;
    END_IF;
  END_IF;
  w := w + 1;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF i > s THEN w := w + 1; ELSIF c THEN EXIT; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2810,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 2f 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 1b fb c2 00 06 7e 62 00 00 21 20 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b 00 09 68 1c fb 80 00 04 ff b8 ff db 70 0b 00 0d 70 0b ff d7 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 70 0b ff ce 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2810 : VOID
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
      IF i > s THEN
        w := w + 1;
      ELSIF c THEN
        EXIT;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF i > s THEN w := w + 1; ELSE IF c THEN EXIT; END_IF; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2811,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 2f 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 1b fb c2 00 06 7e 62 00 00 21 20 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b ff e0 68 1c fb 80 00 04 ff b8 00 04 70 0b 00 0d 70 0b ff d7 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 70 0b ff ce 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2811 : VOID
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
      IF i > s THEN
        w := w + 1;
      ELSE
        IF c THEN
          EXIT;
        END_IF;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF i > s THEN w := w + 1; ELSIF c THEN CONTINUE; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2812,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 36 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 1b fb c2 00 06 7e 62 00 00 21 20 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b 00 09 68 1c fb 80 00 04 ff b8 00 0d 70 0b ff d9 70 0b 00 09 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a fb c2 00 0a 30 03 00 05 79 00 fb c6 00 0a 70 0b ff c7 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2812 : VOID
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
      IF i > s THEN
        w := w + 1;
      ELSIF c THEN
        CONTINUE;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
    w := w + 5;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF i > s THEN w := w + 1; ELSE IF c THEN CONTINUE; END_IF; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2813,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 36 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 1b fb c2 00 06 7e 62 00 00 21 20 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b 00 12 68 1c fb 80 00 04 ff b8 00 04 70 0b ff d9 70 0b 00 09 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a fb c2 00 0a 30 03 00 05 79 00 fb c6 00 0a 70 0b ff c7 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2813 : VOID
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
      IF i > s THEN
        w := w + 1;
      ELSE
        IF c THEN
          CONTINUE;
        END_IF;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
    w := w + 5;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF c THEN EXIT; ELSIF i > s THEN w := w + 1; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2814,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 2e 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 1a fb 80 00 04 ff b8 00 06 70 0b 00 1d 70 0b 00 10 fb c2 00 06 7e 62 00 00 21 20 ff b8 ff e1 fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b ff d8 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 70 0b ff cf 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2814 : VOID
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
      IF c THEN
        EXIT;
      ELSIF i > s THEN
        w := w + 1;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF c THEN EXIT; ELSE IF i > s THEN w := w + 1; END_IF; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2815,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 2e 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 1a fb 80 00 04 ff b8 00 06 70 0b 00 1d 70 0b ff e8 fb c2 00 06 7e 62 00 00 21 20 ff b8 00 09 fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b ff d8 fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 70 0b ff cf 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2815 : VOID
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
      IF c THEN
        EXIT;
      ELSE
        IF i > s THEN
          w := w + 1;
        END_IF;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF c THEN EXIT; ELSIF i > s THEN w := w + 1; ELSE w := w + 2; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2816,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 37 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 23 fb 80 00 04 ff b8 00 06 70 0b 00 26 70 0b ff e8 fb c2 00 06 7e 62 00 00 21 20 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b ff d8 fb c2 00 0a 30 03 00 02 79 00 fb c6 00 0a 70 0b ff cf fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 70 0b ff c6 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2816 : VOID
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
      IF c THEN
        EXIT;
      ELSIF i > s THEN
        w := w + 1;
      ELSE
        w := w + 2;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
    // The source writes `s := 0; w := 0; IF c THEN EXIT; ELSE IF i > s THEN w := w + 1; ELSE w := w + 2; END_IF; END_IF; ELSE w := w + 3;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2817,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 00 7e 66 00 00 fb c6 00 0a 7e 62 00 00 fb c2 00 08 21 40 ff b8 00 37 7e 62 00 00 30 03 00 01 79 00 7e 66 00 00 fb 80 00 02 ff b8 00 23 fb 80 00 04 ff b8 00 06 70 0b 00 26 70 0b ff e8 fb c2 00 06 7e 62 00 00 21 20 ff b8 00 0b fb c2 00 0a 30 03 00 01 79 00 fb c6 00 0a 70 0b 00 09 fb c2 00 0a 30 03 00 02 79 00 fb c6 00 0a 70 0b ff cf fb c2 00 0a 30 03 00 03 79 00 fb c6 00 0a 70 0b ff c6 68 1c 00 61 00 02 68 2c 65 00",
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
        source: r#"FUNCTION FC2817 : VOID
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
      IF c THEN
        EXIT;
      ELSE
        IF i > s THEN
          w := w + 1;
        ELSE
          w := w + 2;
        END_IF;
      END_IF;
    ELSE
      w := w + 3;
    END_IF;
  END_WHILE;
END_FUNCTION
"#,
    },
];
