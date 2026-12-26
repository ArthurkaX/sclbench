//! TIME, TIME_OF_DAY, DATE, S5TIME and CHAR values, literals, initial values and conversions.

use crate::tests::Case;

pub(in crate::tests) const TIME: &[Case] = &[
    Case {
        number: 2820,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 09 00 00 05 dc 60 0d fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 0b 01 0b 02 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2820 : VOID
VAR_INPUT
  t : TIME;
END_VAR
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  r := t + T#1S500MS;
END_FUNCTION
"#,
    },
    Case {
        number: 2821,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 09 00 00 07 d0 39 20 ff b8 00 0c fb c3 00 02 38 09 00 00 00 64 60 09 fb c7 00 04 70 0b 00 07 38 09 00 00 00 00 fb c7 00 04 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 0b 01 0b 02 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2821 : VOID
VAR_INPUT
  t : TIME;
END_VAR
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  IF t > T#2S THEN
    r := t - T#100MS;
  ELSE
    r := T#0MS;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2822,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c7 00 06 fb c3 00 06 38 03 00 00 00 02 60 0a fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 0b 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2822 : VOID
VAR_INPUT
  t : TIME;
END_VAR
VAR_OUTPUT
  r : TIME;
  d : DINT;
END_VAR
BEGIN
  d := TIME_TO_DINT(t);
  r := DINT_TO_TIME(d * 2);
END_FUNCTION
"#,
    },
    // The source writes `IF ci = 'Z' THEN q := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2826,
        code: "68 1d 68 2c 41 61 00 00 28 41 fb c5 00 06 30 03 00 00 fb c6 00 04 fb c1 00 02 28 5a 21 80 ff b8 00 06 30 03 00 01 fb c6 00 04 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 03 01 05 02 03 02 00",
        declarations: r#"
VAR_INPUT
  ci : CHAR ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
  ch : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION FC2826 : VOID
VAR_INPUT
  ci : CHAR;
END_VAR
VAR_OUTPUT
  q : INT;
  ch : CHAR;
END_VAR
BEGIN
  ch := 'A';
  q := 0;
  IF ci = 'Z' THEN
    q := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF tt >= T#10S THEN w := tt; ELSE w := T#10S; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2829,
        code: "68 1d 68 2c 41 61 00 04 be 5b 00 00 68 2e 60 0d 7e 67 00 00 38 09 00 00 27 10 39 a0 ff b8 00 08 7e 63 00 00 be 5f 00 20 70 0b 00 07 38 09 00 00 27 10 be 5f 00 20 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 0b 01 0b 02 0b 05 00",
        declarations: r#"
VAR_INPUT
  ti : TIME ;	
END_VAR
VAR_OUTPUT
  w : TIME ;	
END_VAR
VAR_TEMP
  tt : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2829
VAR_INPUT
  ti : TIME;
END_VAR
VAR_OUTPUT
  w : TIME;
END_VAR
VAR_TEMP
  tt : TIME;
END_VAR
BEGIN
  tt := ti + ti;
  IF tt >= T#10S THEN
    w := tt;
  ELSE
    w := T#10S;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2841,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 20 be 5f 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 04 00 07 02 0b 0c 88 13 00 00 00",
        declarations: r#"
VAR_OUTPUT
  w : DINT ;	
END_VAR
VAR
  tm : TIME  := T#5S;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2841
VAR_OUTPUT
  w : DINT;
END_VAR
VAR
  tm : TIME := T#5S;
END_VAR
BEGIN
  w := TIME_TO_DINT(tm);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tv : TIME_OF_DAY := TOD#1:0:0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2843,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 20 be 5f 00 40 68 2c 65 00",
        ssb: "01 00 00 06 00 04 00 07 02 0a 0c 0a 04 80 ee 36 00 00",
        declarations: r#"
VAR_OUTPUT
  w : DINT ;	
END_VAR
VAR
  tv : TIME_OF_DAY  := TOD#1:0:0.000;	
  tz : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2843
VAR_OUTPUT
  w : DINT;
END_VAR
VAR
  tv : TIME_OF_DAY := TOD#1:0:0.000;
  tz : TIME_OF_DAY;
END_VAR
BEGIN
  tz := tv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `dv : DATE := D#2001-01-01;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2844,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 20 be 5e 00 30 68 2c 65 00",
        ssb: "01 00 00 06 00 02 00 07 02 09 0c 09 04 b2 0f 00",
        declarations: r#"
VAR_OUTPUT
  w : DINT ;	
END_VAR
VAR
  dv : DATE  := D#2001-1-1;	
  dz : DATE ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2844
VAR_OUTPUT
  w : DINT;
END_VAR
VAR
  dv : DATE := D#2001-1-1;
  dz : DATE;
END_VAR
BEGIN
  dz := dv;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2845,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 40 be 5d 00 48 be 5b 00 00 be 5f 00 20 68 2c 65 00",
        ssb: "01 00 00 08 00 05 00 0b 09 07 02 03 0c 03 04 fa 00 00 00 78",
        declarations: r#"
VAR_INPUT
  ti : TIME  := T#250MS;	
END_VAR
VAR_OUTPUT
  w : DINT ;	
END_VAR
VAR
  cv : CHAR  := 'x';	
  cz : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2845
VAR_INPUT
  ti : TIME := T#250MS;
END_VAR
VAR_OUTPUT
  w : DINT;
END_VAR
VAR
  cv : CHAR := 'x';
  cz : CHAR;
END_VAR
BEGIN
  cz := cv;
  w := TIME_TO_DINT(ti);
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2831,
        code: "68 1d 68 2c 41 61 00 00 38 09 05 97 07 c5 fb c7 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 0b 02 00",
        declarations: r#"
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2831 : VOID
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  r := T#1D2H3M4S5MS;
END_FUNCTION
"#,
    },
    Case {
        number: 2833,
        code: "68 1d 68 2c 41 61 00 00 38 09 7f ff ff ff fb c7 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 0b 02 00",
        declarations: r#"
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2833 : VOID
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  r := T#24D20H31M23S647MS;
END_FUNCTION
"#,
    },
    Case {
        number: 2836,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 0c 01 0c 02 00",
        declarations: r#"
VAR_INPUT
  s : S5TIME ;	
END_VAR
VAR_OUTPUT
  q : S5TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2836 : VOID
VAR_INPUT
  s : S5TIME;
END_VAR
VAR_OUTPUT
  q : S5TIME;
END_VAR
BEGIN
  q := s;
END_FUNCTION
"#,
    },
    // The source writes `IF ta > TOD#08:00:00 THEN q := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2837,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 06 fb c3 00 02 38 0b 01 b7 74 00 39 20 ff b8 00 06 30 03 00 01 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0a 01 09 01 05 02 0a 02 09 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  da : DATE ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
  tb : TIME_OF_DAY ;	
  dz : DATE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2837 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  da : DATE;
END_VAR
VAR_OUTPUT
  q : INT;
  tb : TIME_OF_DAY;
  dz : DATE;
END_VAR
BEGIN
  q := 0;
  IF ta > TOD#8:0:0.000 THEN
    q := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF da = D#2020-02-29 THEN q := 2; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2838,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 06 fb c2 00 04 30 0a 2b 08 21 80 ff b8 00 06 30 03 00 02 fb c6 00 06 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0a 01 09 01 05 02 0a 02 09 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  da : DATE ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
  tb : TIME_OF_DAY ;	
  dz : DATE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2838 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  da : DATE;
END_VAR
VAR_OUTPUT
  q : INT;
  tb : TIME_OF_DAY;
  dz : DATE;
END_VAR
BEGIN
  q := 0;
  IF da = D#2020-2-29 THEN
    q := 2;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `tb := TOD#12:30:00.5;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2839,
        code: "68 1d 68 2c 41 61 00 00 38 0b 02 ae a7 34 fb c7 00 08 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0a 01 09 01 05 02 0a 02 09 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  da : DATE ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
  tb : TIME_OF_DAY ;	
  dz : DATE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2839 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  da : DATE;
END_VAR
VAR_OUTPUT
  q : INT;
  tb : TIME_OF_DAY;
  dz : DATE;
END_VAR
BEGIN
  tb := TOD#12:30:0.500;
END_FUNCTION
"#,
    },
    // The source writes `dz := D#1990-01-02;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2840,
        code: "68 1d 68 2c 41 61 00 00 30 0a 00 01 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0a 01 09 01 05 02 0a 02 09 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  da : DATE ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
  tb : TIME_OF_DAY ;	
  dz : DATE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2840 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  da : DATE;
END_VAR
VAR_OUTPUT
  q : INT;
  tb : TIME_OF_DAY;
  dz : DATE;
END_VAR
BEGIN
  dz := D#1990-1-2;
END_FUNCTION
"#,
    },
    Case {
        number: 2846,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c7 00 08 fb c2 00 04 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0a 01 09 01 05 02 0a 02 09 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  da : DATE ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
  tb : TIME_OF_DAY ;	
  dz : DATE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2846 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  da : DATE;
END_VAR
VAR_OUTPUT
  q : INT;
  tb : TIME_OF_DAY;
  dz : DATE;
END_VAR
BEGIN
  tb := ta;
  dz := da;
END_FUNCTION
"#,
    },
    Case {
        number: 2850,
        code: "68 1d 68 2c 41 61 00 00 38 09 ff ff ec 78 fb c7 00 02 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 0b 02 00",
        declarations: r#"
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2850 : VOID
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  r := -T#5S;
END_FUNCTION
"#,
    },
    Case {
        number: 2860,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c2 00 06 68 1e 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2860 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : DINT;
END_VAR
BEGIN
  r := ta * n;
END_FUNCTION
"#,
    },
    Case {
        number: 2861,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 08 60 0e fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2861 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : DINT;
END_VAR
BEGIN
  r := ta / k;
END_FUNCTION
"#,
    },
    Case {
        number: 2862,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 04 60 09 38 09 00 00 00 14 60 0d fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2862 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : DINT;
END_VAR
BEGIN
  r := ta - tb + T#20MS;
END_FUNCTION
"#,
    },
    Case {
        number: 2863,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 08 60 0d fb c7 00 0c fb c3 00 0c 38 03 00 00 03 e8 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2863 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : DINT;
END_VAR
BEGIN
  q := TIME_TO_DINT(ta) + k;
  r := DINT_TO_TIME(q * 1000);
END_FUNCTION
"#,
    },
    // The source writes `IF ta < tb THEN q := 1; ELSIF ta <> tb THEN q := 2; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2864,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 00 fb c7 00 0c fb c3 00 02 fb c3 00 04 39 40 ff b8 00 09 38 03 00 00 00 01 fb c7 00 0c 70 0b 00 0e fb c3 00 02 fb c3 00 04 39 60 ff b8 00 07 38 03 00 00 00 02 fb c7 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2864 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : DINT;
END_VAR
BEGIN
  q := 0;
  IF ta < tb THEN
    q := 1;
  ELSE
    IF ta <> tb THEN
      q := 2;
    END_IF;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2872,
        code: "68 1d 68 2c 41 61 00 00 fb c1 00 02 fb c6 00 0c 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 03 01 03 01 05 01 02 01 03 02 05 02 02 02 00",
        declarations: r#"
VAR_INPUT
  ca : CHAR ;	
  cb : CHAR ;	
  n : INT ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  c : CHAR ;	
  q : INT ;	
  y : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2872 : VOID
VAR_INPUT
  ca : CHAR;
  cb : CHAR;
  n : INT;
  b : BYTE;
END_VAR
VAR_OUTPUT
  c : CHAR;
  q : INT;
  y : BYTE;
END_VAR
BEGIN
  q := CHAR_TO_INT(ca);
END_FUNCTION
"#,
    },
    Case {
        number: 2873,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 30 03 00 30 79 00 68 34 00 ff fb c5 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 03 01 03 01 05 01 02 01 03 02 05 02 02 02 00",
        declarations: r#"
VAR_INPUT
  ca : CHAR ;	
  cb : CHAR ;	
  n : INT ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  c : CHAR ;	
  q : INT ;	
  y : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2873 : VOID
VAR_INPUT
  ca : CHAR;
  cb : CHAR;
  n : INT;
  b : BYTE;
END_VAR
VAR_OUTPUT
  c : CHAR;
  q : INT;
  y : BYTE;
END_VAR
BEGIN
  c := INT_TO_CHAR(n + 48);
END_FUNCTION
"#,
    },
    Case {
        number: 2874,
        code: "68 1d 68 2c 41 61 00 00 fb c1 00 02 fb c5 00 0e fb c1 00 08 68 36 00 00 00 ff fb c5 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 03 01 03 01 05 01 02 01 03 02 05 02 02 02 00",
        declarations: r#"
VAR_INPUT
  ca : CHAR ;	
  cb : CHAR ;	
  n : INT ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  c : CHAR ;	
  q : INT ;	
  y : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2874 : VOID
VAR_INPUT
  ca : CHAR;
  cb : CHAR;
  n : INT;
  b : BYTE;
END_VAR
VAR_OUTPUT
  c : CHAR;
  q : INT;
  y : BYTE;
END_VAR
BEGIN
  y := CHAR_TO_BYTE(ca);
  c := BYTE_TO_CHAR(b);
END_FUNCTION
"#,
    },
    // The source writes `IF ca < cb THEN q := 1; END_IF; IF ca >= 'a' AND ca <= 'z' THEN q := q + 2; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2875,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 0c fb c1 00 02 fb c1 00 04 21 40 ff b8 00 06 30 03 00 01 fb c6 00 0c fb c1 00 02 28 61 21 a0 fb c1 00 02 28 7a 41 62 00 00 21 c0 00 62 00 00 ff b8 00 09 fb c2 00 0c 30 03 00 02 79 00 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 03 01 03 01 05 01 02 01 03 02 05 02 02 02 00",
        declarations: r#"
VAR_INPUT
  ca : CHAR ;	
  cb : CHAR ;	
  n : INT ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  c : CHAR ;	
  q : INT ;	
  y : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2875 : VOID
VAR_INPUT
  ca : CHAR;
  cb : CHAR;
  n : INT;
  b : BYTE;
END_VAR
VAR_OUTPUT
  c : CHAR;
  q : INT;
  y : BYTE;
END_VAR
BEGIN
  q := 0;
  IF ca < cb THEN
    q := 1;
  END_IF;
  IF ca >= 'a' AND ca <= 'z' THEN
    q := q + 2;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `IF ca = cb THEN c := ca; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2876,
        code: "68 1d 68 2c 41 61 00 00 28 23 fb c5 00 0a fb c1 00 02 fb c1 00 04 21 80 ff b8 00 06 fb c1 00 02 fb c5 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 03 01 03 01 05 01 02 01 03 02 05 02 02 02 00",
        declarations: r#"
VAR_INPUT
  ca : CHAR ;	
  cb : CHAR ;	
  n : INT ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  c : CHAR ;	
  q : INT ;	
  y : BYTE ;	
END_VAR
"#,
        source: r#"FUNCTION FC2876 : VOID
VAR_INPUT
  ca : CHAR;
  cb : CHAR;
  n : INT;
  b : BYTE;
END_VAR
VAR_OUTPUT
  c : CHAR;
  q : INT;
  y : BYTE;
END_VAR
BEGIN
  c := '#';
  IF ca = cb THEN
    c := ca;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `tz : TIME_OF_DAY := TOD#06:30:00; dv : DATE := D#2015-06-30;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2877,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 00 be 5b 00 70 60 0d be 5b 00 90 60 0d be 5f 00 40 be 5a 00 b0 be 5e 00 60 be 59 00 c0 be 5d 00 c8 68 2c 65 00",
        ssb: "01 00 00 14 00 13 00 0b 09 0a 09 0b 02 09 02 0b 0c 0b 0c 09 0c 03 0c 03 04 0c 04 fa 00 00 00 40 0e 65 01 90 5f 01 00 d0 07 00 00 5f 24 51",
        declarations: r#"
VAR_INPUT
  ti : TIME  := T#250MS;	
  tz : TIME_OF_DAY  := TOD#6:30:0.000;	
END_VAR
VAR_OUTPUT
  w : TIME ;	
  dq : DATE ;	
END_VAR
VAR
  tm : TIME  := T#1M30S;	
  tn : TIME  := T#2S;	
  dv : DATE  := D#2015-6-30;	
  cv : CHAR  := 'Q';	
  ct : CHAR ;	
  sv : S5TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2877
VAR_INPUT
  ti : TIME := T#250MS;
  tz : TIME_OF_DAY := TOD#6:30:0.000;
END_VAR
VAR_OUTPUT
  w : TIME;
  dq : DATE;
END_VAR
VAR
  tm : TIME := T#1M30S;
  tn : TIME := T#2S;
  dv : DATE := D#2015-6-30;
  cv : CHAR := 'Q';
  ct : CHAR;
  sv : S5TIME;
END_VAR
BEGIN
  w := ti + tm + tn;
  dq := dv;
  ct := cv;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2878,
        code: "68 1d 68 2c 41 61 00 00 38 09 00 00 03 e8 be 5f 00 30 fe 0a 00 30 fb 72 0b 3d fe 0a ff d0 be 5b 00 70 be 5f 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1e 00 13 00 01 01 0b 02 15 3d 0b 11 04 0a 0b 09 0a 09 0b 02 09 02 0b 0c 0b 0c 09 0c 03 0c 03 04 0c 04 fa 00 00 00 40 0e 65 01 90 5f 01 00 d0 07 00 00 5f 24 51",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  w : TIME ;	
END_VAR
VAR
  inst : FB 2877;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2878
VAR_INPUT
  go : BOOL;
END_VAR
VAR_OUTPUT
  w : TIME;
END_VAR
VAR
  inst : FB2877;
END_VAR
BEGIN
  inst(ti := T#1S);
  w := inst.w;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2880,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 20 be 5f 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 04 00 0b 02 0b 0c 30 f8 ff ff 00",
        declarations: r#"
VAR_OUTPUT
  w : TIME ;	
END_VAR
VAR
  tn : TIME  := T#-2S;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2880
VAR_OUTPUT
  w : TIME;
END_VAR
VAR
  tn : TIME := -T#2S;
END_VAR
BEGIN
  w := tn;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF r <= -T#1S THEN r := T#0MS; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2865,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 68 07 fb c7 00 0a fb c3 00 0a 38 09 ff ff fc 18 39 c0 ff b8 00 07 38 09 00 00 00 00 fb c7 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2865 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : DINT;
END_VAR
BEGIN
  r := -ta;
  IF r <= (-T#1S) THEN
    r := T#0MS;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2866,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 06 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c7 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0a 01 0a 01 0b 01 09 01 09 01 0a 02 0b 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
  da : DATE ;	
  dc : DATE ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2866 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
  da : DATE;
  dc : DATE;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
  e : DINT;
END_VAR
BEGIN
  r := ta + du;
END_FUNCTION
"#,
    },
    Case {
        number: 2867,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 04 fb c3 00 02 60 09 fb c7 00 0e 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0a 01 0a 01 0b 01 09 01 09 01 0a 02 0b 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
  da : DATE ;	
  dc : DATE ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2867 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
  da : DATE;
  dc : DATE;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
  e : DINT;
END_VAR
BEGIN
  w := tb - ta;
END_FUNCTION
"#,
    },
    Case {
        number: 2868,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c7 00 12 fb c3 00 12 38 03 00 00 00 01 60 0d fb c7 00 0c 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0a 01 0a 01 0b 01 09 01 09 01 0a 02 0b 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
  da : DATE ;	
  dc : DATE ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2868 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
  da : DATE;
  dc : DATE;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
  e : DINT;
END_VAR
BEGIN
  e := TOD_TO_DINT(ta);
  r := DINT_TO_TOD(e + 1);
END_FUNCTION
"#,
    },
    // The source writes `IF da < dc THEN q := 1; END_IF; IF da >= D#2000-01-01 THEN q := q + 2; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2869,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 10 fb c2 00 08 fb c2 00 0a 21 40 ff b8 00 06 30 03 00 01 fb c6 00 10 fb c2 00 08 30 0a 0e 44 21 a0 ff b8 00 09 fb c2 00 10 30 03 00 02 79 00 fb c6 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0a 01 0a 01 0b 01 09 01 09 01 0a 02 0b 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
  da : DATE ;	
  dc : DATE ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2869 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
  da : DATE;
  dc : DATE;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
  e : DINT;
END_VAR
BEGIN
  q := 0;
  IF da < dc THEN
    q := 1;
  END_IF;
  IF da >= D#2000-1-1 THEN
    q := q + 2;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2870,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 08 fb c7 00 12 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0a 01 0a 01 0b 01 09 01 09 01 0a 02 0b 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
  da : DATE ;	
  dc : DATE ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2870 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
  da : DATE;
  dc : DATE;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
  e : DINT;
END_VAR
BEGIN
  e := DATE_TO_DINT(da);
END_FUNCTION
"#,
    },
    // The source writes `IF ta = tb THEN q := 3; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2871,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 10 fb c3 00 02 fb c3 00 04 39 80 ff b8 00 06 30 03 00 03 fb c6 00 10 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0a 01 0a 01 0b 01 09 01 09 01 0a 02 0b 02 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
  da : DATE ;	
  dc : DATE ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
  e : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2871 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
  da : DATE;
  dc : DATE;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
  e : DINT;
END_VAR
BEGIN
  q := 0;
  IF ta = tb THEN
    q := 3;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `FC2866(ta := TOD#01:00:00, tb := TOD#02:00:00, du := ta, da := D#2000-01-01, dc := D#2000-01-02, r := tt, w := r, q := qq, e := ee);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2879,
        code: "68 1d 68 2c 41 61 00 0a 38 0b 00 36 ee 80 7e 67 00 0c 38 0b 00 6d dd 00 7e 67 00 10 fb c3 00 02 7e 67 00 14 30 0a 0e 44 7e 66 00 18 30 0a 0e 45 7e 66 00 1a fb 70 0b 32 70 0b 00 14 87 00 00 60 87 00 00 80 87 00 00 a0 87 00 00 c0 87 00 00 d0 87 00 00 00 87 00 00 e0 87 00 00 20 87 00 00 30 7e 63 00 1c fb c7 00 04 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0b 02 0a 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
END_VAR
VAR_TEMP
  tt : TIME_OF_DAY ;	
  qq : INT ;	
  ee : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2879 : VOID
VAR_INPUT
  ta : TIME;
END_VAR
VAR_OUTPUT
  r : TIME;
END_VAR
VAR_TEMP
  tt : TIME_OF_DAY;
  qq : INT;
  ee : DINT;
END_VAR
BEGIN
  FC2866(ta := TOD#1:0:0.000, tb := TOD#2:0:0.000, du := ta, da := D#2000-1-1, dc := D#2000-1-2, r := tt, w := r, q := qq, e := ee);
END_FUNCTION
"#,
    },
    Case {
        number: 2881,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 06 60 09 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0a 01 0a 01 0b 01 0a 02 0b 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2881 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
END_VAR
BEGIN
  r := ta - du;
END_FUNCTION
"#,
    },
    Case {
        number: 2882,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 09 00 36 ee 80 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0a 01 0a 01 0b 01 0a 02 0b 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2882 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
END_VAR
BEGIN
  r := ta + T#1H;
END_FUNCTION
"#,
    },
    Case {
        number: 2883,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 06 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c3 00 06 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0a 01 0a 01 0b 01 0a 02 0b 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2883 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
END_VAR
BEGIN
  r := ta + du + du;
END_FUNCTION
"#,
    },
    // The source writes `w := (ta + du) - tb;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2884,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 06 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c3 00 04 60 09 fb c7 00 0a 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0a 01 0a 01 0b 01 0a 02 0b 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2884 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
END_VAR
BEGIN
  w := ta + du - tb;
END_FUNCTION
"#,
    },
    // The source writes `IF ta + du > tb THEN q := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2885,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 06 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c3 00 04 39 20 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0a 01 0a 01 0b 01 0a 02 0b 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2885 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
END_VAR
BEGIN
  IF ta + du > tb THEN
    q := 1;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 2887,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 09 00 6d dd 00 60 09 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c3 00 06 60 09 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 0a 01 0a 01 0b 01 0a 02 0b 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  tb : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  w : TIME ;	
  q : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2887 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  tb : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  w : TIME;
  q : INT;
END_VAR
BEGIN
  r := ta - T#2H - du;
END_FUNCTION
"#,
    },
    Case {
        number: 2900,
        code: "68 1d 68 2c 41 61 00 04 fb c2 00 06 68 1e fb c3 00 02 70 02 60 0e fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2900 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := ta / INT_TO_DINT(n);
END_FUNCTION
"#,
    },
    Case {
        number: 2901,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c2 00 06 68 1e 60 0e fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2901 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := ta / n;
END_FUNCTION
"#,
    },
    Case {
        number: 2902,
        code: "68 1d 68 2c 41 61 00 04 fb c2 00 06 68 1e fb c3 00 02 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2902 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := ta * INT_TO_DINT(n);
END_FUNCTION
"#,
    },
    Case {
        number: 2903,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c3 00 04 60 0d fb c2 00 06 68 1e 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2903 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := (ta + tb) * n;
END_FUNCTION
"#,
    },
    Case {
        number: 2904,
        code: "68 1d 68 2c 41 61 00 04 fb c2 00 06 30 03 00 01 79 00 fb c3 00 02 70 02 68 1e 70 02 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2904 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := ta * (n + 1);
END_FUNCTION
"#,
    },
    Case {
        number: 2905,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c2 00 06 68 1e 60 0a fb c3 00 04 70 02 7e 67 00 06 70 02 fb c2 00 08 68 1e 60 0a 7e 63 00 06 60 0d fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2905 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := ta * n + tb * k;
END_FUNCTION
"#,
    },
    // The source writes `d := INT_TO_DINT(n); r := ta * d;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2906,
        code: "68 1d 68 2c 41 61 00 04 fb c2 00 06 68 1e 7e 67 00 00 fb c3 00 02 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2906 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  d := INT_TO_DINT(n);
  r := ta * d;
END_FUNCTION
"#,
    },
    // The source writes `IF ta * n > tb THEN q := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2907,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c2 00 06 68 1e 60 0a fb c3 00 04 39 20 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2907 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  IF ta * n > tb THEN
    q := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `r := (ta + tb) / INT_TO_DINT(n);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 2908,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c3 00 04 60 0d fb c2 00 06 68 1e 60 0e fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2908 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := (ta + tb) / n;
END_FUNCTION
"#,
    },
    Case {
        number: 2909,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c2 00 06 68 1e 60 0a fb c3 00 04 70 02 60 09 fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 0b 01 0b 01 05 01 05 01 0b 02 05 02 07 05 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  k : INT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
  q : INT ;	
END_VAR
VAR_TEMP
  d : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC2909 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  k : INT;
END_VAR
VAR_OUTPUT
  r : TIME;
  q : INT;
END_VAR
VAR_TEMP
  d : DINT;
END_VAR
BEGIN
  r := tb - ta * n;
END_FUNCTION
"#,
    },
    Case {
        number: 2911,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 04 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d fb c7 00 06 fb c3 00 02 fb c7 00 08 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 0a 01 0b 01 0a 02 0a 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME_OF_DAY ;	
  du : TIME ;	
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY ;	
  s : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"FUNCTION FC2911 : VOID
VAR_INPUT
  ta : TIME_OF_DAY;
  du : TIME;
END_VAR
VAR_OUTPUT
  r : TIME_OF_DAY;
  s : TIME_OF_DAY;
END_VAR
BEGIN
  r := ta + du;
  s := ta;
END_FUNCTION
"#,
    },
    Case {
        number: 2910,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 68 34 00 ff be 5d 00 30 28 61 21 80 ff b8 00 06 30 03 00 01 be 5e 00 20 be 59 00 10 68 36 00 00 00 ff be 5d 00 38 28 62 21 80 ff b8 00 06 30 03 00 02 be 5e 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 02 01 05 02 03 04 03 04 00",
        declarations: r#"
VAR_INPUT
  n : INT ;	
  b : BYTE ;	
END_VAR
VAR_OUTPUT
  q : INT ;	
END_VAR
VAR
  c : CHAR ;	
  e : CHAR ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB2910
VAR_INPUT
  n : INT;
  b : BYTE;
END_VAR
VAR_OUTPUT
  q : INT;
END_VAR
VAR
  c : CHAR;
  e : CHAR;
END_VAR
BEGIN
  c := INT_TO_CHAR(n);
  IF c = 'a' THEN
    q := 1;
  END_IF;
  e := BYTE_TO_CHAR(b);
  IF e = 'b' THEN
    q := 2;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 2923,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 08 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  dd2 : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2923 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  dd2 : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  r := ta * dd2;
END_FUNCTION
"#,
    },
    Case {
        number: 2925,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 04 60 0d fb c3 00 08 60 0a fb c7 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0b 01 05 01 07 01 0b 02 00",
        declarations: r#"
VAR_INPUT
  ta : TIME ;	
  tb : TIME ;	
  n : INT ;	
  dd2 : DINT ;	
END_VAR
VAR_OUTPUT
  r : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC2925 : VOID
VAR_INPUT
  ta : TIME;
  tb : TIME;
  n : INT;
  dd2 : DINT;
END_VAR
VAR_OUTPUT
  r : TIME;
END_VAR
BEGIN
  r := (ta + tb) * dd2;
END_FUNCTION
"#,
    },
];
