//! Held-out TIME, TIME_OF_DAY, DATE and CHAR blocks (lift88h, lift88h2, lift88h3).

use crate::tests::Case;

pub(in crate::tests) const TIME_HELD_OUT: &[Case] = &[
    // The source writes `hours := TIME_TO_DINT(acc) / 3600000;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2891,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 ff b8 00 1c be 5b 00 70 be 5b 00 10 60 0d be 5f 00 70 be 5b 00 90 be 5b 00 10 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d be 5f 00 90 be 5b 00 70 be 5f 00 30 38 03 00 36 ee 80 60 0e be 5f 00 50 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 0a 00 01 01 0b 01 0b 02 07 02 0b 0c 0a 0c 09 0c 90 5f 01 00 ff 5b 26 05 b2 0f 00",
        declarations: r#"
VAR_INPUT
  run : BOOL ;	
  step : TIME ;	
END_VAR
VAR_OUTPUT
  total : TIME ;	
  hours : DINT ;	
END_VAR
VAR
  acc : TIME  := T#1M30S;	
  last : TIME_OF_DAY  := TOD#23:59:59.999;	
  day : DATE  := D#2001-1-1;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2891
VAR_INPUT
  run : BOOL;
  step : TIME;
END_VAR
VAR_OUTPUT
  total : TIME;
  hours : DINT;
END_VAR
VAR
  acc : TIME := T#1M30S;
  last : TIME_OF_DAY := TOD#23:59:59.999;
  day : DATE := D#2001-1-1;
END_VAR
BEGIN
  IF run THEN
    acc := acc + step;
    last := last + step;
  END_IF;
  total := acc;
  hours := TIME_TO_DINT(total / 3600000);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `sep : CHAR := ' ';`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2894,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 10 be 5e 00 20 be 59 00 00 be 59 00 50 21 60 ff b8 00 0d be 5a 00 40 30 03 00 01 79 00 be 5e 00 40 be 59 00 00 be 5d 00 50 be 59 00 00 be 5d 00 30 be 59 00 58 21 80 ff b8 00 0f be 59 00 30 68 36 00 00 00 ff 28 78 21 80 ff b8 00 06 30 03 00 00 be 5e 00 40 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 01 00 03 01 0c 01 0c 02 02 02 05 02 03 0c 03 04 24",
        declarations: r#"
VAR_INPUT
  key : CHAR ;	
  pause : S5TIME ;	
END_VAR
VAR_OUTPUT
  held : S5TIME ;	
  code : BYTE ;	
  count : INT ;	
END_VAR
VAR
  prev : CHAR  := '$$';	
  sep : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2894
VAR_INPUT
  key : CHAR;
  pause : S5TIME;
END_VAR
VAR_OUTPUT
  held : S5TIME;
  code : BYTE;
  count : INT;
END_VAR
VAR
  prev : CHAR := '$$';
  sep : CHAR;
END_VAR
BEGIN
  held := pause;
  IF key <> prev THEN
    count := count + 1;
    prev := key;
  END_IF;
  code := CHAR_TO_BYTE(key);
  IF key = sep THEN
    IF BYTE_TO_CHAR(code) = 'x' THEN
      count := 0;
    END_IF;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2897,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 79 da 00 70 38 09 00 00 00 fa be 5f 00 80 fe 0a 00 70 fb 72 0b 4b fe 0a ff 90 be 5b 00 a0 be 5f 00 50 be 5b 00 10 be 5b 00 a0 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d be 5f 01 30 be 5f 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1e 00 0a 00 01 01 0a 01 0a 02 0b 02 15 4b 0b 11 04 07 01 01 0b 01 0b 02 07 02 0b 0c 0a 0c 09 0c 0a 04 90 5f 01 00 ff 5b 26 05 b2 0f 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  base : TIME_OF_DAY ;	
END_VAR
VAR_OUTPUT
  out1 : TIME_OF_DAY ;	
  out2 : TIME ;	
END_VAR
VAR
  inner : FB 2891;	
  mark : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2897
VAR_INPUT
  go : BOOL;
  base : TIME_OF_DAY;
END_VAR
VAR_OUTPUT
  out1 : TIME_OF_DAY;
  out2 : TIME;
END_VAR
VAR
  inner : FB2891;
  mark : TIME_OF_DAY;
END_VAR
BEGIN
  inner(run := go, step := T#250MS);
  out2 := inner.total;
  mark := base + inner.total;
  out1 := mark;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2892,
        code: "68 1d 68 2c 41 61 00 00 fb c1 00 02 28 30 21 a0 fb c1 00 02 28 39 41 62 00 00 21 c0 00 62 00 00 fb 92 00 06 fb 80 00 06 ff b8 00 0b fb c1 00 02 30 03 00 30 59 00 fb c6 00 04 70 0b 00 06 30 03 ff ff fb c6 00 04 fb c1 00 02 28 61 21 a0 fb c1 00 02 28 7a 41 62 00 00 21 c0 00 62 00 00 ff b8 00 0d fb c1 00 02 30 03 00 20 59 00 68 34 00 ff fb c5 00 08 70 0b 00 06 fb c1 00 02 fb c5 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 03 01 05 02 01 02 03 02 00",
        declarations: r#"
VAR_INPUT
  ch : CHAR ;	
END_VAR
VAR_OUTPUT
  digit : INT ;	
  isdig : BOOL ;	
  up : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION FC2892 : VOID
VAR_INPUT
  ch : CHAR;
END_VAR
VAR_OUTPUT
  digit : INT;
  isdig : BOOL;
  up : CHAR;
END_VAR
BEGIN
  isdig := ch >= '0' AND ch <= '9';
  IF isdig THEN
    digit := CHAR_TO_INT(ch) - 48;
  ELSE
    digit := -1;
  END_IF;
  IF ch >= 'a' AND ch <= 'z' THEN
    up := INT_TO_CHAR(CHAR_TO_INT(ch) - 32);
  ELSE
    up := ch;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2895,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 04 39 20 ff b8 00 08 fb c3 00 02 fb c7 00 06 70 0b 00 06 fb c3 00 04 fb c7 00 06 fb c3 00 02 fb c3 00 04 60 09 fb c7 00 08 fb c3 00 08 38 09 00 00 00 00 39 40 ff b8 00 07 fb c3 00 08 68 07 fb c7 00 08 38 09 fa 68 f8 3b fb c3 00 02 60 0d fb c7 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0b 01 0b 02 0b 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  t1a : TIME ;	
  t2a : TIME ;	
END_VAR
VAR_OUTPUT
  big : TIME ;	
  dif : TIME ;	
  neg : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2895 : VOID
VAR_INPUT
  t1a : TIME;
  t2a : TIME;
END_VAR
VAR_OUTPUT
  big : TIME;
  dif : TIME;
  neg : TIME;
END_VAR
BEGIN
  IF t1a > t2a THEN
    big := t1a;
  ELSE
    big := t2a;
  END_IF;
  dif := t1a - t2a;
  IF dif < T#0MS THEN
    dif := -dif;
  END_IF;
  neg := -T#1D2H3M4S5MS + t1a;
END_FUNCTION
"#,
    },
    Case {
        number: 2893,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c2 00 04 21 80 fb 92 00 0a fb c2 00 04 fb c2 00 02 60 09 fb c7 00 0c fb c3 00 06 fb c2 00 08 68 1e 60 0a 30 03 00 02 68 1e 60 0e fb c7 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 09 01 09 01 0b 01 05 01 01 02 07 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  d1a : DATE ;	
  d2a : DATE ;	
  dur : TIME ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  same : BOOL ;	
  days : DINT ;	
  scaled : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2893 : VOID
VAR_INPUT
  d1a : DATE;
  d2a : DATE;
  dur : TIME;
  k : INT;
END_VAR
VAR_OUTPUT
  same : BOOL;
  days : DINT;
  scaled : TIME;
END_VAR
BEGIN
  same := d1a = d2a;
  days := DATE_TO_DINT(d2a) - DATE_TO_DINT(d1a);
  scaled := dur * k / 2;
END_FUNCTION
"#,
    },
    // The source writes `morning := clk >= TOD#6:0:0 AND clk < TOD#12:0:0; IF clk < TOD#8:0:0 THEN ELSIF clk < TOD#16:0:0 THEN noon := DINT_TO_TOD(43200000);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2896,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 0b 01 49 97 00 39 a0 fb c3 00 02 38 0b 02 93 2e 00 41 62 00 00 39 40 00 62 00 00 fb 92 00 04 fb c3 00 02 38 0b 01 b7 74 00 39 40 ff b8 00 08 30 03 00 01 fb c6 00 06 70 0b 00 14 fb c3 00 02 38 0b 03 6e e8 00 39 40 ff b8 00 08 30 03 00 02 fb c6 00 06 70 0b 00 06 30 03 00 03 fb c6 00 06 38 0b 02 93 2e 00 fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 0a 01 01 02 05 02 0a 02 00",
        declarations: r#"
VAR_INPUT
  clk : TIME_OF_DAY ;	
END_VAR
VAR_OUTPUT
  morning : BOOL ;	
  crew : INT ;	
  noon : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"FUNCTION FC2896 : VOID
VAR_INPUT
  clk : TIME_OF_DAY;
END_VAR
VAR_OUTPUT
  morning : BOOL;
  crew : INT;
  noon : TIME_OF_DAY;
END_VAR
BEGIN
  morning := clk >= TOD#6:0:0.000 AND clk < TOD#12:0:0.000;
  IF clk < TOD#8:0:0.000 THEN
    crew := 1;
  ELSIF clk < TOD#16:0:0.000 THEN
    crew := 2;
  ELSE
    crew := 3;
  END_IF;
  noon := TOD#12:0:0.000;
END_FUNCTION
"#,
    },
    Case {
        number: 2890,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 04 fb c3 00 02 60 09 fb c3 00 06 70 02 60 09 fb c7 00 0a fb c3 00 0a 38 09 00 00 00 00 39 40 fb 92 00 08 fb 80 00 08 ff b8 00 04 fb c7 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0a 01 0a 01 0b 01 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  tbeg : TIME_OF_DAY ;	
  tcur : TIME_OF_DAY ;	
  lim : TIME ;	
END_VAR
VAR_OUTPUT
  over : BOOL ;	
  rest : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2890 : VOID
VAR_INPUT
  tbeg : TIME_OF_DAY;
  tcur : TIME_OF_DAY;
  lim : TIME;
END_VAR
VAR_OUTPUT
  over : BOOL;
  rest : TIME;
END_VAR
BEGIN
  rest := lim - (tcur - tbeg);
  over := rest < T#0MS;
  IF over THEN
    rest := T#0MS;
  END_IF;
END_FUNCTION
"#,
    },
];
