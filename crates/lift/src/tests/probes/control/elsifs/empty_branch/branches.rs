//! Empty THEN, ELSE and CASE branches, an element beside a condition and an
//! FC's outputs loaded again after a store (FC/FB 2750-2786).

use crate::tests::Case;

pub(in crate::tests) const EMPTY_BRANCH_BODIES: &[Case] = &[
    // The source writes `IF a THEN ; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2750,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 04 fb 92 00 08 fb 80 00 02 ff b8 00 02 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2750 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := c;
  IF a THEN
    ;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN q := q; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2752,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 04 fb 92 00 08 fb 80 00 02 ff b8 00 06 fb 80 00 08 fb 92 00 08 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2752 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := c;
  IF a THEN
    q := q;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN ; END_IF; IF c THEN q := TRUE; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2753,
        code: "68 1d 68 2c 41 61 00 00 68 1c fb 92 00 08 fb c2 00 06 30 03 00 01 21 80 ff b8 00 0e fb 80 00 02 ff b8 00 02 68 1c fb 80 00 04 ff b8 00 05 68 1d fb 92 00 08 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2753 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := FALSE;
  IF i = 1 THEN
    IF a THEN
      ;
    END_IF;
    IF c THEN
      q := TRUE;
    END_IF;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN ; ELSE q := TRUE; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2754,
        code: "68 1d 68 2c 41 61 00 00 68 1c fb 92 00 08 fb 80 00 02 ff b8 00 04 70 0b 00 05 68 1d fb 92 00 08 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2754 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := FALSE;
  IF a THEN
    ;
  ELSE
    q := TRUE;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN ; ELSIF c THEN q := TRUE; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2755,
        code: "68 1d 68 2c 41 61 00 00 68 1c fb 92 00 08 fb 80 00 02 ff b8 00 04 70 0b 00 0a 68 1c fb 80 00 04 ff b8 00 05 68 1d fb 92 00 08 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2755 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := FALSE;
  IF a THEN
    ;
  ELSE
    IF c THEN
      q := TRUE;
    END_IF;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    Case {
        number: 2756,
        code: "68 1d 68 2c 41 61 00 00 68 1c fb 92 00 08 fb c2 00 06 30 03 00 01 70 02 21 80 7e 66 00 02 ff f8 00 12 70 0b 00 04 70 0b 00 0e 30 03 00 02 7e 62 00 02 21 80 ff f8 00 04 70 0b 00 05 68 1d fb 92 00 08 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2756 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := FALSE;
  CASE i OF
    1: ;
    2: q := TRUE;
  END_CASE;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN q := TRUE; ELSE ; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2757,
        code: "68 1d 68 2c 41 61 00 00 68 1c fb 92 00 08 fb 80 00 02 ff b8 00 07 68 1d fb 92 00 08 70 0b 00 02 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2757 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  q := FALSE;
  IF a THEN
    q := TRUE;
  ELSE
    ;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF i > 3 AND a THEN ; END_IF; IF c THEN w := i; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2758,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 0a fb c2 00 06 30 03 00 03 21 20 fb 80 00 02 ff b8 00 02 68 1c fb 80 00 04 ff b8 00 06 fb c2 00 06 fb c6 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 01 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2758 : VOID
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
BEGIN
  w := 0;
  IF i > 3 AND a THEN
    ;
  END_IF;
  IF c THEN
    w := i;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF a THEN ; END_IF; IF c THEN s := s + 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2759,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 10 30 03 00 01 21 80 ff b8 00 12 79 58 00 00 ff b8 00 02 68 1c 79 58 00 01 ff b8 00 09 be 5a 00 40 30 03 00 01 79 00 be 5e 00 40 68 1c 79 58 00 00 79 da 00 20 be 5a 00 40 be 5e 00 30 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 01 02 05 02 05 04 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
VAR
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2759
VAR_INPUT
  a : BOOL;
  c : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  q : BOOL;
  w : INT;
END_VAR
VAR
  s : INT;
END_VAR
BEGIN
  IF i = 1 THEN
    IF a THEN
      ;
    END_IF;
    IF c THEN
      s := s + 1;
    END_IF;
  END_IF;
  q := a;
  w := s;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF a AND DB2770.f[i] THEN DB2770.f[k] := TRUE; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2770,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 fb 80 00 02 fe 04 fb 78 0a d2 79 40 00 00 ff b8 00 0d fb c2 00 08 68 1e 38 03 00 00 00 01 60 09 68 1d fe 04 79 c2 00 00 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2770 : VOID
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
BEGIN
  IF a AND DB2770.f[i] THEN
    DB2770.f[k] := TRUE;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF DB2770.f[i] THEN DB2770.f[k] := TRUE; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2771,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 02 ff b8 00 1b fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 fe 04 fb 78 0a d2 79 40 00 00 ff b8 00 0d fb c2 00 08 68 1e 38 03 00 00 00 01 60 09 68 1d fe 04 79 c2 00 00 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2771 : VOID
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
BEGIN
  IF a THEN
    IF DB2770.f[i] THEN
      DB2770.f[k] := TRUE;
    END_IF;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF a AND DB2770.r[i].b THEN DB2770.r[k].g := TRUE; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2772,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 20 60 0a 38 03 00 00 00 20 60 0d fb 80 00 02 fe 04 fb 78 0a d2 79 40 00 00 ff b8 00 15 fb c2 00 08 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 20 60 0a 38 03 00 00 00 21 60 0d 68 1d fe 04 79 c2 00 00 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2772 : VOID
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
BEGIN
  IF a AND DB2770.r[i].b THEN
    DB2770.r[k].g := TRUE;
  END_IF;
  w := i;
END_FUNCTION
"#,
    },
    Case {
        number: 2773,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 fb 80 00 02 fe 04 fb 78 0a d2 79 40 00 00 fb 92 00 0a fb c2 00 06 fb c6 00 0c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2773 : VOID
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
BEGIN
  q := a AND DB2770.f[i];
  w := i;
END_FUNCTION
"#,
    },
    // The source writes `IF DB2770.f[i] AND a THEN w := k; ELSE w := i; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2774,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 fe 04 fb 78 0a d2 79 40 00 00 fb 80 00 02 ff b8 00 08 fb c2 00 08 fb c6 00 0c 70 0b 00 06 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2774 : VOID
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
BEGIN
  IF DB2770.f[i] AND a THEN
    w := k;
  ELSE
    w := i;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF a OR DB2770.f[i] THEN w := k; ELSE w := i; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2775,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 fb 80 00 02 fe 04 fb 78 0a d2 79 42 00 00 ff b8 00 08 fb c2 00 08 fb c6 00 0c 70 0b 00 06 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2775 : VOID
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
BEGIN
  IF a OR DB2770.f[i] THEN
    w := k;
  ELSE
    w := i;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF a AND c AND DB2770.f[i] THEN w := k; ELSE w := i; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2777,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 02 fb 80 00 04 fb c2 00 06 68 1e 38 03 00 00 00 01 60 09 fe 04 fb 78 0a d2 79 40 00 00 ff b8 00 08 fb c2 00 08 fb c6 00 0c 70 0b 00 06 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2777 : VOID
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
BEGIN
  IF a AND c AND DB2770.f[i] THEN
    w := k;
  ELSE
    w := i;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF i > 3 AND DB2770.f[k] THEN w := k; ELSE w := i; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2778,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 30 03 00 03 21 20 fb c2 00 08 68 1e 38 03 00 00 00 01 60 09 fe 04 fb 78 0a d2 79 40 00 00 ff b8 00 08 fb c2 00 08 fb c6 00 0c 70 0b 00 06 fb c2 00 06 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 01 01 01 01 05 01 05 01 01 02 05 02 00",
        declarations: r#"
VAR_INPUT
  a : BOOL ;	
  c : BOOL ;	
  i : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  w : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2778 : VOID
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
BEGIN
  IF i > 3 AND DB2770.f[k] THEN
    w := k;
  ELSE
    w := i;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2781,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 30 03 00 03 60 04 7e 66 00 00 fb c6 00 06 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 05 01 05 06 05 02 05 05 00",
        declarations: r#"
VAR_INPUT
  x : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  w : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2781 : INT
VAR_INPUT
  x : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := x * 3;
  w := s;
  FC2781 := s;
END_FUNCTION
"#,
    },
    // The source writes `IF a AND f[i] THEN n := n + 1; END_IF; IF a AND DB2770.f[i] THEN n := n - 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2776,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 10 68 1e 38 03 00 00 00 01 60 09 fe 0d 60 0d 79 58 00 00 fe 04 79 50 00 40 ff b8 00 09 be 5a 00 30 30 03 00 01 79 00 be 5e 00 30 be 5a 00 10 68 1e 38 03 00 00 00 01 60 09 68 1c 79 58 00 00 fe 04 fb 78 0a d2 79 40 00 00 ff b8 00 09 be 5a 00 30 30 03 00 01 59 00 be 5e 00 30 be 5a 00 30 be 5e 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 11 00 00 00 01 01 05 01 05 02 05 04 10 04 01 01 00 08 00 01 04",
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
  f : ARRAY  [1 .. 8 ] OF BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2776
VAR_INPUT
  a : BOOL;
  i : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR
  n : INT;
  f : ARRAY[1..8] OF BOOL;
END_VAR
BEGIN
  IF a AND f[i] THEN
    n := n + 1;
  END_IF;
  IF a AND DB2770.f[i] THEN
    n := n - 1;
  END_IF;
  w := n;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `s := n - 2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2780,
        code: "68 1d 68 2c 41 61 00 02 be 5a 00 00 30 03 00 03 60 04 7e 66 00 00 be 5e 00 10 30 03 00 01 79 00 be 5e 00 20 be 5e 00 00 be 5e 00 30 30 03 00 02 59 00 7e 66 00 00 be 5e 00 10 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 05 02 05 03 05 04 05 05 00",
        declarations: r#"
VAR_INPUT
  x : INT ;	
END_VAR
VAR_OUTPUT
  w : INT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
VAR
  n : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2780
VAR_INPUT
  x : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
VAR
  n : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := x * 3;
  w := s;
  io := w + 1;
  x := io;
  n := x;
  s := x - 2;
  w := s;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2782,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 30 03 00 03 60 04 7e 66 00 00 fb c6 00 08 fb c2 00 08 30 03 00 01 79 00 fb c6 00 06 30 03 00 00 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 05 06 05 02 05 03 05 05 00",
        declarations: r#"
VAR_INPUT
  x : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  w : INT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2782 : INT
VAR_INPUT
  x : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := x * 3;
  io := s;
  w := io + 1;
  FC2782 := 0;
END_FUNCTION
"#,
    },
    Case {
        number: 2784,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 30 03 00 03 60 04 fb c6 00 06 fb c2 00 06 30 03 00 01 79 00 fb c6 00 08 30 03 00 00 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 05 06 05 02 05 03 05 05 00",
        declarations: r#"
VAR_INPUT
  x : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  w : INT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2784 : INT
VAR_INPUT
  x : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  w := x * 3;
  io := w + 1;
  FC2784 := 0;
END_FUNCTION
"#,
    },
    Case {
        number: 2785,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 30 03 00 03 60 04 7e 66 00 00 fb c6 00 08 fb c6 00 06 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 05 06 05 02 05 03 05 05 00",
        declarations: r#"
VAR_INPUT
  x : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  w : INT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2785 : INT
VAR_INPUT
  x : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := x * 3;
  io := s;
  w := s;
  FC2785 := s;
END_FUNCTION
"#,
    },
    Case {
        number: 2786,
        code: "68 1d 68 2c 41 61 00 02 fb c2 00 02 30 03 00 03 60 04 7e 66 00 00 fb c6 00 06 fb c2 00 06 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 05 06 05 02 05 03 05 05 00",
        declarations: r#"
VAR_INPUT
  x : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  w : INT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
VAR_TEMP
  s : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2786 : INT
VAR_INPUT
  x : INT;
END_VAR
VAR_OUTPUT
  w : INT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
VAR_TEMP
  s : INT;
END_VAR
BEGIN
  s := x * 3;
  w := s;
  FC2786 := w;
END_FUNCTION
"#,
    },
];
