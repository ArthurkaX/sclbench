//! Pairwise-fuzzer blocks and their callees, FBs and DBs (CHECKED_CODELESS_FUZZ and companions).

use crate::tests::{Case, DbCase};

pub(in crate::tests) const CHECKED_CODELESS_FUZZ_CALLEES: &[Case] = &[
    Case {
        number: 20001,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 68 1e fb c3 00 04 68 5f 60 0d fb c7 00 08 fb c2 00 0a fb c2 00 02 79 00 fb c6 00 0a fb c2 00 02 30 03 00 02 60 04 fb c6 00 06 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 08 01 05 06 07 02 05 03 00",
        declarations: r#"
VAR_INPUT
  a : INT ;	
  b : REAL ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  o : DINT ;	
END_VAR
VAR_IN_OUT
  io : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC20001 : INT
VAR_INPUT
  a : INT;
  b : REAL;
END_VAR
VAR_OUTPUT
  o : DINT;
END_VAR
VAR_IN_OUT
  io : INT;
END_VAR
BEGIN
  o := INT_TO_DINT(a) + TRUNC(b);
  io := io + a;
  FC20001 := a * 2;
END_FUNCTION
"#,
    },
    // The source writes `FC20004 := a + DINT#7;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20004,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 38 03 00 00 00 07 60 0d fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 07 01 07 06 00",
        declarations: r#"
VAR_INPUT
  a : DINT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC20004 : DINT
VAR_INPUT
  a : DINT;
END_VAR
BEGIN
  FC20004 := a + 7;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const CHECKED_CODELESS_FUZZ_FBS: &[Case] = &[Case {
    number: 20002,
    code: "68 1d 68 2c 41 61 00 00 be 5a 00 20 be 5a 00 00 79 00 be 5e 00 20 be 5e 00 10 68 2c 65 00",
    ssb: "01 00 00 06 00 00 00 05 01 05 02 05 04 00",
    declarations: r#"
VAR_INPUT
  a : INT ;	
END_VAR
VAR_OUTPUT
  o : INT ;	
END_VAR
VAR
  total : INT ;	
END_VAR
"#,
    source: r#"FUNCTION_BLOCK FB20002
VAR_INPUT
  a : INT;
END_VAR
VAR_OUTPUT
  o : INT;
END_VAR
VAR
  total : INT;
END_VAR
BEGIN
  total := total + a;
  o := total;
END_FUNCTION_BLOCK
"#,
}];

pub(in crate::tests) const CHECKED_CODELESS_FUZZ_DBS: &[DbCase] = &[
    DbCase {
        number: 20000,
        ssb: "05 20 4e 1e 00 00 00 11 04 0a 01 04 05 04 07 04 08 04 04 04 06 04 02 04 03 04 0b 04 10 04 01 01 00 04 00 05 04 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 20 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[
            "gbool", "gint", "gdint", "greal", "gword", "gdword", "gbyte", "gchar", "gtime",
            "garr[1]", "garr[2]", "garr[3]", "garr[4]",
        ],
    },
    DbCase {
        number: 20003,
        ssb: "0a 22 4e 06 00 00 00 05 01 05 02 05 04 00",
        image: "00 00 00 00 00 00",
        names: &["a", "o", "total"],
    },
];

pub(in crate::tests) const CHECKED_CODELESS_FUZZ: &[Case] = &[
    // The source writes `tmpre13 := inre4 / inre4; 4..6: tmpbo14 := inin7 = -5; tmpre13 := (1.5 + inre4) * --0.5; arrv[4] := (FC20001(a := arrv[kidx], b := inre4, o := DB20000.gdint, io := tmpinres)) MOD (FC20001(a := 7, b := tmpre13, o := DB20000.gdint, io := tmpin15)); outdi9 := tmpdires + FC20004(a := DB20000.gdint * DINT#0); outbo10 := inbo6 & (inin2 <= 1); tmpdires := TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(outin8))) - (tmpdires / indi3); tmpbo12 := outbo10 & (tmpdires = DINT#0);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20259,
        code: "68 1d 68 2c 41 61 00 22 38 01 3f 80 00 00 7e 67 00 02 30 07 80 00 7e 66 00 1c 7e 62 00 0a 68 1e 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 fe 04 be 62 00 90 68 1c 00 61 00 22 68 2c 30 07 80 00 21 80 fb 92 00 16 fb 78 4e 20 7e 42 00 02 7e 66 00 24 30 03 00 04 70 02 21 c0 30 03 00 06 70 02 41 62 00 22 21 a0 00 62 00 22 ff f8 00 04 70 0b 00 0b fb c2 00 0e 30 03 ff fb 21 80 41 60 00 06 70 0b 00 0d 7e 62 00 12 68 1e 68 06 68 1c 00 61 00 22 68 2c 60 06 7e 67 00 02 30 03 00 01 7e 66 00 0a 7e 62 00 0a 30 03 00 03 21 c0 ff b8 00 32 fb 80 00 16 ff b8 00 04 70 0b 00 1c 38 01 3f c0 00 00 fb c3 00 08 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 38 01 3f 00 00 00 60 07 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 67 00 02 7e 62 00 0a 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 66 00 0a 70 0b ff cb 38 01 40 00 00 00 7e 67 00 24 fb 70 4e 21 70 0b 00 0c 87 00 00 80 87 00 01 20 87 00 01 40 87 00 01 50 87 00 00 80 7e 63 00 2a fb 78 4e 20 7e 47 00 04 7e 62 00 28 fb c6 00 18 7e 63 00 1e 7e 63 00 1e 60 0e ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 67 00 1e 7e 62 00 08 fb c2 00 18 59 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 fb c2 00 0e 70 02 7e 66 00 24 70 02 30 07 00 00 21 a0 70 02 ff f8 00 0a 09 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 68 1c 00 61 00 22 68 2c 7e 62 00 24 70 02 68 1e 70 02 68 1e 70 02 60 01 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 fb c6 00 12 fb c2 00 18 30 03 00 02 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 fb c6 00 18 7e 62 00 0a 68 1e 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 38 03 00 00 00 10 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 fb c3 00 08 7e 67 00 24 70 02 fe 04 be 62 00 90 7e 66 00 28 70 02 7e 67 00 2a 70 02 fb 70 4e 21 70 0b 00 0c 87 00 01 40 87 00 01 20 87 00 01 70 87 00 01 80 87 00 00 80 7e 63 00 30 fb 78 4e 20 7e 47 00 04 30 03 00 07 7e 66 00 24 fb 70 4e 21 70 0b 00 0c 87 00 01 20 87 00 00 10 87 00 01 30 87 00 01 50 87 00 00 40 7e 63 00 2a 7e 47 00 04 7e 62 00 2e 7e 62 00 26 68 1e 70 02 68 1e 70 02 60 01 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 66 00 18 fb c2 00 18 30 03 00 05 21 20 ff b8 ff 8a 38 03 00 00 00 00 7e 67 00 24 fb 70 4e 24 70 0b 00 06 87 00 01 20 87 00 01 50 7e 63 00 0c 7e 63 00 2a 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 fb c7 00 14 30 03 00 05 7e 62 00 1c fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 13 70 02 38 07 00 00 00 10 21 a0 ff f8 00 07 70 02 fe 05 68 12 70 0b 00 0a 38 07 00 00 00 00 70 0b 00 05 68 1c 41 61 00 22 68 36 00 00 ff ff 68 1c 00 61 00 22 68 2c fb 78 4e 20 7e 46 00 0c fb c2 00 04 30 03 00 01 21 c0 fb 80 00 0c fb 92 00 16 fb c3 00 08 38 01 42 c8 00 00 31 60 ff b8 00 06 00 61 00 22 68 2c 65 01 fb c2 00 12 68 1e 68 1c 00 61 00 22 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 22 68 1c 00 61 00 22 68 2c 68 2c 7e 63 00 0c 70 02 7e 67 00 24 70 02 fb c3 00 06 60 0e ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 63 00 24 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 22 7e 67 00 0c 38 03 00 00 00 00 39 80 fb 80 00 16 41 60 00 00 00 61 00 22 68 2c 65 00",
        ssb: "01 00 00 38 00 00 00 01 01 05 01 07 01 08 01 06 01 01 01 05 01 04 01 05 02 07 02 01 02 05 02 01 05 08 05 01 05 05 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05 11 05 03 05 05 04 05 07 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inre4 : REAL ;	
  indw5 : DWORD ;	
  inbo6 : BOOL ;	
  inin7 : INT ;	
  inwo16 : WORD ;	
END_VAR
VAR_OUTPUT
  outin8 : INT ;	
  outdi9 : DINT ;	
  outbo10 : BOOL ;	
  outin11 : INT ;	
END_VAR
VAR_TEMP
  tmpbo12 : BOOL ;	
  tmpre13 : REAL ;	
  tmpbo14 : BOOL ;	
  tmpin15 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
  rec : STRUCT 	
   mint : INT ;	
   mword : WORD ;	
   mdint : DINT ;	
  END_STRUCT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC20259 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inre4 : REAL;
  indw5 : DWORD;
  inbo6 : BOOL;
  inin7 : INT;
  inwo16 : WORD;
END_VAR
VAR_OUTPUT
  outin8 : INT;
  outdi9 : DINT;
  outbo10 : BOOL;
  outin11 : INT;
END_VAR
VAR_TEMP
  tmpbo12 : BOOL;
  tmpre13 : REAL;
  tmpbo14 : BOOL;
  tmpin15 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
  rec : STRUCT
    mint : INT;
    mword : WORD;
    mdint : DINT;
  END_STRUCT;
END_VAR
BEGIN
  tmpre13 := 1.0;
  rec.mword := W#16#8000;
  outbo10 := INT_TO_WORD(arrv[kidx]) = W#16#8000;
  CASE DB20000.gint OF
    4..6: tmpbo14 := inin7 = (-5);
  ELSE
    tmpre13 := -INT_TO_REAL(arrv[1]);
  END_CASE;
  FOR kidx := 1 TO 3 DO
    IF outbo10 THEN
      CONTINUE;
    END_IF;
    tmpre13 := (1.5 + inre4) * 0.5;
  END_FOR;
  outin11 := FC20001(a := tmpinres, b := 2.0, o := DB20000.gdint, io := tmpinres);
  rec.mdint := rec.mdint / rec.mdint;
  outin8 := (tmpin15 - outin11) MOD ABS(inin7);
  REPEAT
    outin11 := outin11 + 2;
    arrv[4] := FC20001(a := arrv[kidx], b := inre4, o := DB20000.gdint, io := tmpinres) MOD FC20001(a := 7, b := tmpre13, o := DB20000.gdint, io := tmpin15);
  UNTIL outin11 > 5
  END_REPEAT;
  outdi9 := tmpdires + FC20004(a := 0);
  DB20000.gword := SHL(IN := rec.mword, N := 5);
  outbo10 := inin2 <= 1 AND inbo6;
  IF inre4 <> 100.0 THEN
    RETURN;
  END_IF;
  tmpdires := TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(outin8))) - tmpdires / indi3;
  tmpbo12 := tmpdires = 0 AND outbo10;
END_FUNCTION
"#,
    },
    // The source writes `DB20000.gword := 16#1; tmpinres := DINT_TO_INT(DINT#1 / DB20000.gdint); tmpinres := tmpinres + (10 - tmpinres);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20916,
        code: "68 1d 68 2c 41 61 00 18 fb c3 00 10 68 5f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 68 1c 00 61 00 18 68 2c 7e 62 00 16 68 1e 68 2c 70 02 70 02 60 01 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 fb c7 00 0e 7e 62 00 16 68 1e 68 1c 00 61 00 18 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 18 68 1c 00 61 00 18 68 2c 68 2c 7e 63 00 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 67 00 12 7e 62 00 16 30 03 00 07 21 40 ff b8 00 40 7e 62 00 16 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 66 00 16 fb c2 00 14 30 03 00 02 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 fb c6 00 14 fb 78 4e 20 7e 43 00 04 68 2e 68 36 ff ff 80 00 ff 88 00 0a 68 56 ff ff 80 00 ff 88 00 05 68 1c 41 61 00 18 70 02 7e 66 00 10 68 1c 00 61 00 18 68 2c fb c2 00 14 30 03 00 16 21 20 ff b8 ff d4 70 0b ff bd 7e 62 00 16 30 03 00 02 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 66 00 16 fb c2 00 14 30 03 00 0f 21 40 ff b8 00 18 fb c2 00 14 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 fb c6 00 14 30 07 00 01 fb 78 4e 20 7e 46 00 0c 70 0b ff e5 7e 62 00 16 30 03 00 07 21 20 ff b8 ff d0 7e 63 00 06 68 5f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 67 00 12 68 1c 00 61 00 18 68 2c 68 1c fb 80 00 12 ff b8 00 14 30 03 00 00 fb 78 4e 20 7e 42 00 18 60 04 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 66 00 16 70 0b 00 06 30 03 00 01 7e 66 00 16 fb 78 4e 20 7e 42 00 0c 7e 46 00 0c 30 03 00 01 7e 66 00 10 7e 62 00 10 30 03 00 05 21 c0 ff b8 00 41 fb c2 00 0c fb 78 4e 20 7e 42 00 0c 21 60 ff b8 00 04 70 0b 00 36 38 03 00 00 00 01 fb 78 4e 20 7e 43 00 04 60 0e ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 68 2e 68 36 ff ff 80 00 ff 88 00 0a 68 56 ff ff 80 00 ff 88 00 05 68 1c 41 61 00 18 70 02 7e 66 00 16 68 1c 00 61 00 18 68 2c 7e 62 00 10 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 66 00 10 70 0b ff bc 30 03 00 01 7e 66 00 10 7e 62 00 10 30 03 00 06 21 c0 ff b8 00 2a 30 03 00 0a 7e 62 00 16 59 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 62 00 16 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 66 00 16 7e 62 00 10 30 03 00 03 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 18 7e 66 00 10 70 0b ff d3 68 1c 00 61 00 18 68 2c 65 00",
        ssb: "01 00 00 24 00 00 00 05 01 08 01 06 01 01 01 07 01 04 01 07 02 08 02 01 02 05 02 01 05 07 05 08 05 06 05 01 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inin1 : INT ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inbo4 : BOOL ;	
  indi14 : DINT ;	
  inwo15 : WORD ;	
END_VAR
VAR_OUTPUT
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outbo7 : BOOL ;	
  outin8 : INT ;	
END_VAR
VAR_TEMP
  tmpbo9 : BOOL ;	
  tmpdi10 : DINT ;	
  tmpre11 : REAL ;	
  tmpdw12 : DWORD ;	
  tmpbo13 : BOOL ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC20916 : VOID
VAR_INPUT
  inin1 : INT;
  inre2 : REAL;
  indw3 : DWORD;
  inbo4 : BOOL;
  indi14 : DINT;
  inwo15 : WORD;
END_VAR
VAR_OUTPUT
  outdi5 : DINT;
  outre6 : REAL;
  outbo7 : BOOL;
  outin8 : INT;
END_VAR
VAR_TEMP
  tmpbo9 : BOOL;
  tmpdi10 : DINT;
  tmpre11 : REAL;
  tmpdw12 : DWORD;
  tmpbo13 : BOOL;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  outdi5 := TRUNC(outre6) MOD INT_TO_DINT(tmpinres);
  tmpdires := TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(tmpinres))) - tmpdi10;
  WHILE tmpinres < 7 DO
    tmpinres := tmpinres + 1;
    REPEAT
      outin8 := outin8 + 2;
      kidx := DINT_TO_INT(DB20000.gdint);
    UNTIL outin8 > 22
    END_REPEAT;
  END_WHILE;
  REPEAT
    tmpinres := tmpinres + 2;
    WHILE outin8 < 15 DO
      outin8 := outin8 + 1;
      DB20000.gword := W#16#1;
    END_WHILE;
  UNTIL tmpinres > 7
  END_REPEAT;
  tmpdires := TRUNC(tmpre11);
  IF outbo7 THEN
    tmpinres := 0 * DB20000.garr[1];
  ELSE
    tmpinres := 1;
  END_IF;
  DB20000.gword := DB20000.gword;
  FOR kidx := 1 TO 5 DO
    IF inwo15 <> DB20000.gword THEN
      EXIT;
    END_IF;
    tmpinres := DINT_TO_INT(1 / DB20000.gdint);
  END_FOR;
  FOR kidx := 1 TO 6 BY 3 DO
    tmpinres := 10 - tmpinres + tmpinres;
  END_FOR;
END_FUNCTION
"#,
    },
    // The source writes `outdi6 := tmpdires - FC20004(a := indi2 / indi2); IF tmpbo11 & inbo1 THEN outdi6 := (indi2 * indi2) + indi2; ELSIF tmpinres <= outin10 THEN tmpbo11 := DWORD_TO_DINT(indw4) <> DINT#4096; outbo9 := INT_TO_DINT(tmpinres) >= DINT#4096; tmpbo11 := DINT#4096 >= INT_TO_DINT(tmpin12); tmpbo11 := DWORD_TO_DINT(indw4) <> DINT#4096; outdw7 := (tmpdw14 AND indw4) XOR tmpdw14; outti8 := inti17 - inti17; outin10 := DB20000.garr[2] * 0; outbo9 := (outbo9 AND inbo1) OR (inbo5 OR tmpbo11); outdw7 := (tmpdw14 AND tmpdw14) AND indw4;`;
    // the lifted text recompiles to the same code.
    // The source writes `tmpwo12 := (tmpwo12 OR tmpwo12) XOR (16#FF XOR tmpwo12); tmpdires := indi22 * (DB20000.gdint / DINT#0); tmpwo12 := (tmpwo12 OR 16#8000) XOR (statwo17 AND tmpwo12); DB20000.greal := (outre7 / statre16) - (statre16 - inre23); ELSIF inbo3 THEN 0..2: outby9 := B#16#1; 9: statwo17 := inwo2 XOR (W#16#F0F0 XOR tmpwo12); inst(a := tmpin14 MOD tmpin14);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20746,
        code: "68 1d 68 2c 41 61 00 10 30 03 00 08 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 1c 30 07 00 ff 7e 62 00 02 51 00 7e 62 00 02 51 00 7e 66 00 02 7e 62 00 08 30 03 ff ff 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 7e 66 00 08 70 0b ff e1 be 5a 01 b0 7e 66 00 12 30 03 00 03 70 02 21 80 ff f8 00 04 70 0b 00 1c 7e 62 00 08 be 5a 01 b0 59 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 be 5e 01 a0 fe 0a 01 a0 fb 72 4e 22 fe 0a fe 60 be 5a 01 b0 be 5e 01 90 70 0b 00 61 30 03 00 02 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 48 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 04 21 c0 ff b8 00 4d 7e 62 00 00 be 5a 01 b0 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 7e 66 00 0e fb 78 4e 20 7e 43 00 04 38 03 00 00 00 00 60 0e ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 be 5b 00 40 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 7e 67 00 0a 7e 62 00 08 30 03 00 03 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 7e 66 00 08 70 0b ff c2 70 0b 00 12 7e 62 00 02 30 07 80 00 49 00 7e 66 00 14 70 02 be 5a 01 50 41 00 7e 62 00 14 51 00 7e 66 00 02 be 5b 00 d0 fb 78 4e 20 7e 43 00 08 60 07 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 fb 78 4e 20 7e 47 00 08 be 5b 00 d0 be 5b 01 30 60 03 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 be 5b 01 30 70 02 7e 67 00 12 70 02 be 5b 00 60 60 0b ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 7e 63 00 12 70 02 60 0b ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 fb 78 4e 20 7e 47 00 08 68 1c 79 58 00 b0 ff b8 00 23 28 30 7e 45 00 13 7e 62 00 08 7e 62 00 00 68 1e 70 02 68 1e 70 02 60 01 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 be 5e 01 a0 fe 0a 01 a0 fb 72 4e 22 fe 0a fe 60 be 5a 01 b0 7e 66 00 0e 70 0b 00 1f 68 1c 79 58 00 20 ff b8 00 1a 7e 62 00 08 be 5a 01 b0 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 be 5e 01 a0 fe 0a 01 a0 fb 72 4e 22 fe 0a fe 60 be 5a 01 b0 7e 66 00 0e 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 21 be 59 00 a0 28 01 21 60 ff b8 00 04 70 0b 00 19 be 59 00 a0 be 59 01 10 21 80 79 da 01 20 7e 62 00 08 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 7e 66 00 08 70 0b ff dc 30 03 00 ff be 5a 00 30 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 be 5e 01 a0 fe 0a 01 a0 fb 72 4e 22 fe 0a fe 60 be 5a 01 b0 7e 66 00 0e 30 03 00 00 70 02 21 c0 30 03 00 02 70 02 41 62 00 10 21 a0 00 62 00 10 7e 66 00 12 ff f8 00 04 70 0b 00 07 28 01 be 5d 01 10 70 0b 00 15 30 03 00 09 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0c 30 07 f0 f0 7e 62 00 02 51 00 be 5a 00 10 51 00 be 5e 01 50 be 5a 01 90 7e 66 00 0e 68 1c 79 58 01 88 68 2d ff b8 00 06 00 61 00 10 68 2c 65 01 be 5b 00 60 38 01 42 c8 00 00 60 03 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 10 68 1c 00 61 00 10 68 2c fb 78 4e 20 7e 43 00 08 68 2c 39 60 79 da 01 88 30 03 00 00 be 5e 01 a0 fe 0a 01 a0 fb 72 4e 22 fe 0a fe 60 be 5a 01 b0 be 5e 00 c0 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 04 01 01 01 05 01 07 01 08 01 06 01 02 01 03 01 01 02 05 02 08 02 06 02 02 02 03 02 01 04 08 04 04 04 06 04 03 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 05 05 04 05 01 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inwo2 : WORD ;	
  inbo3 : BOOL ;	
  inin4 : INT ;	
  indi22 : DINT ;	
  inre23 : REAL ;	
  indw24 : DWORD ;	
  inby25 : BYTE ;	
  inch26 : CHAR ;	
END_VAR
VAR_OUTPUT
  outbo5 : BOOL ;	
  outin6 : INT ;	
  outre7 : REAL ;	
  outdw8 : DWORD ;	
  outby9 : BYTE ;	
  outch10 : CHAR ;	
END_VAR
VAR
  statbo15 : BOOL ;	
  statre16 : REAL ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statch19 : CHAR ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpbo13 : BOOL ;	
  tmpin14 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB20746
VAR_INPUT
  inbo1 : BOOL;
  inwo2 : WORD;
  inbo3 : BOOL;
  inin4 : INT;
  indi22 : DINT;
  inre23 : REAL;
  indw24 : DWORD;
  inby25 : BYTE;
  inch26 : CHAR;
END_VAR
VAR_OUTPUT
  outbo5 : BOOL;
  outin6 : INT;
  outre7 : REAL;
  outdw8 : DWORD;
  outby9 : BYTE;
  outch10 : CHAR;
END_VAR
VAR
  statbo15 : BOOL;
  statre16 : REAL;
  statwo17 : WORD;
  statdw18 : DWORD;
  statch19 : CHAR;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpbo13 : BOOL;
  tmpin14 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  FOR kidx := 8 TO 1 BY -1 DO
    tmpwo12 := W#16#FF XOR tmpwo12 XOR tmpwo12;
  END_FOR;
  CASE inst.o OF
    3:
      inst(a := kidx - inst.o);
      statin21 := inst.o;
    2:
      FOR kidx := 1 TO 4 BY 3 DO
        tmpinres := tmpin11 + inst.o;
        tmpdires := DB20000.gdint / 0 * indi22;
      END_FOR;
  ELSE
    tmpwo12 := (tmpwo12 OR W#16#8000) XOR tmpwo12 AND statwo17;
  END_CASE;
  DB20000.greal := outre7 * DB20000.greal;
  DB20000.greal := outre7 / statre16 - (statre16 - inre23);
  IF outbo5 THEN
    DB20000.gchar := '0';
    inst(a := kidx MOD tmpin11);
    tmpinres := inst.o;
  ELSE
    IF inbo3 THEN
      inst(a := kidx + inst.o);
      tmpinres := inst.o;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 2 DO
    IF inby25 <> B#16#1 THEN
      EXIT;
    END_IF;
    statbo15 := inby25 = outby9;
  END_FOR;
  inst(a := 255 / inin4);
  tmpinres := inst.o;
  CASE tmpinres OF
    0..2: outby9 := B#16#1;
    9: statwo17 := W#16#F0F0 XOR tmpwo12 XOR inwo2;
  END_CASE;
  tmpinres := statin21;
  IF NOT statbo20 THEN
    RETURN;
  END_IF;
  statbo20 := REAL_TO_DWORD(inre23 / 100.0) <> REAL_TO_DWORD(DB20000.greal);
  inst(a := 0);
  outin6 := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kidx := 0 * zarr[3]; tmpinres := FC20001(a := FC20001(a := kidx, b := 100.0, o := outdi7, io := outin6), b := INT_TO_REAL(outin6), o := tmpdi11, io := outin6); 9: DB20000.gdint := DINT#3; 4: DB20000.greal := INT_TO_REAL(outin6); tmpbo9 := NOT (NOT outbo5); tmpdi11 := DINT#4096; tmpdi11 := DINT#4096; tmpbo13 := DB20000.gdint <= DINT#4096; tmpin10 := ABS(inin4) + (inin4 * 1); 7..9: tmpbo13 := (inwo3 = 16#8000) AND (tmpbo13 AND tmpbo9);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 21071,
        code: "68 1d 68 2c 41 61 00 30 7e 63 00 18 7e 67 00 18 30 03 00 00 7e 66 00 10 38 01 42 c8 00 00 7e 67 00 32 fb c2 00 12 7e 66 00 36 fb 70 4e 21 70 0b 00 0c 87 00 00 80 87 00 01 90 87 00 01 c0 87 00 01 d0 87 00 01 b0 7e 63 00 3a fb c7 00 14 7e 62 00 36 fb c6 00 12 fb c2 00 12 68 1e 68 06 7e 67 00 32 fb c2 00 12 7e 66 00 36 fb 70 4e 21 70 0b 00 0c 87 00 01 c0 87 00 01 90 87 00 00 b0 87 00 00 20 87 00 01 b0 7e 62 00 36 fb c6 00 12 30 03 00 01 7e 66 00 10 7e 62 00 10 30 03 00 03 21 c0 ff b8 00 1b 00 60 00 00 68 2d ff b8 00 04 70 0b 00 14 7e 63 00 1c fb 78 4e 20 7e 43 00 04 39 a0 41 60 00 00 7e 62 00 10 30 03 00 01 79 00 7e 66 00 10 70 0b ff e2 7e 62 00 16 30 03 00 09 70 02 21 80 7e 66 00 32 ff f8 00 04 70 0b 00 0b 38 03 00 00 00 03 fb 78 4e 20 7e 47 00 04 70 0b 00 13 30 03 00 04 7e 62 00 32 21 80 ff f8 00 04 70 0b 00 0a fb c2 00 12 68 1e 68 06 fb 78 4e 20 7e 47 00 08 fb 78 4e 20 7e 43 00 08 60 06 7e 67 00 32 fb c2 00 12 7e 66 00 36 fb c2 00 12 7e 66 00 38 fb 70 4e 21 70 0b 00 0c 87 00 01 b0 87 00 01 90 87 00 01 d0 87 00 00 20 87 00 01 c0 7e 62 00 3a fb c6 00 12 7e 62 00 38 fb c6 00 12 fb 80 00 02 ff b8 00 18 7e 63 00 04 7e 63 00 20 70 02 7e 67 00 32 70 02 7e 63 00 08 60 09 7e 63 00 32 60 0d 7e 67 00 08 fb 80 00 10 68 2d 68 2d 41 60 00 00 38 03 00 00 10 00 7e 67 00 04 7e 67 00 04 fb 78 4e 20 7e 43 00 04 38 03 00 00 10 00 39 c0 41 60 00 0c fb c2 00 08 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 fb c2 00 08 79 00 7e 66 00 02 38 01 bf 00 00 00 fb 78 4e 20 7e 47 00 08 fb c3 00 0e fb c3 00 0e 60 0d 38 07 05 26 5c 00 60 01 ff 48 00 04 70 0b 00 06 38 07 05 26 5c 00 60 0d 7e 67 00 24 7e 62 00 16 30 03 00 09 21 40 ff b8 00 11 7e 62 00 16 30 03 00 01 79 00 7e 66 00 16 fb c3 00 04 fb 78 4e 20 7e 47 00 08 70 0b ff ec 7e 62 00 02 30 03 00 07 70 02 21 c0 30 03 00 09 70 02 41 62 00 30 21 a0 00 62 00 30 7e 66 00 32 ff f8 00 04 70 0b 00 11 fb c2 00 06 30 07 80 00 21 80 41 62 00 30 00 60 00 0c 00 60 00 00 00 62 00 30 41 60 00 0c 68 1c 00 61 00 30 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 01 01 08 01 04 01 05 01 07 01 06 01 0b 01 01 02 05 02 07 02 06 02 01 05 05 05 07 05 0b 05 01 05 05 05 05 05 07 05 05 05 11 05 03 06 05 07 05 0b 05 0a 05 10 05 01 01 00 04 00 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inwo3 : WORD ;	
  inin4 : INT ;	
  indi15 : DINT ;	
  indw16 : DWORD ;	
  inti17 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo5 : BOOL ;	
  outin6 : INT ;	
  outdi7 : DINT ;	
  outdw8 : DWORD ;	
END_VAR
VAR_TEMP
  tmpbo9 : BOOL ;	
  tmpin10 : INT ;	
  tmpdi11 : DINT ;	
  tmpti12 : TIME ;	
  tmpbo13 : BOOL ;	
  tmpin14 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  rec : STRUCT 	
   mdword : DWORD ;	
   mdint : DINT ;	
   mtime : TIME ;	
  END_STRUCT ;	
  tmptimeofdaylate : TIME_OF_DAY ;	
  zarr : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC21071 : VOID
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inwo3 : WORD;
  inin4 : INT;
  indi15 : DINT;
  indw16 : DWORD;
  inti17 : TIME;
END_VAR
VAR_OUTPUT
  outbo5 : BOOL;
  outin6 : INT;
  outdi7 : DINT;
  outdw8 : DWORD;
END_VAR
VAR_TEMP
  tmpbo9 : BOOL;
  tmpin10 : INT;
  tmpdi11 : DINT;
  tmpti12 : TIME;
  tmpbo13 : BOOL;
  tmpin14 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  rec : STRUCT
    mdword : DWORD;
    mdint : DINT;
    mtime : TIME;
  END_STRUCT;
  tmptimeofdaylate : TIME_OF_DAY;
  zarr : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  rec.mdword := rec.mdword;
  kidx := 0;
  tmpinres := FC20001(a := FC20001(a := kidx, b := 100.0, o := outdi7, io := outin6), b := DINT_TO_REAL(INT_TO_DINT(outin6)), o := tmpdi11, io := outin6);
  FOR kidx := 1 TO 3 DO
    IF NOT tmpbo9 THEN
      EXIT;
    END_IF;
    tmpbo9 := rec.mdint >= DB20000.gdint;
  END_FOR;
  CASE tmpinres OF
    9: DB20000.gdint := 3;
    4: DB20000.greal := DINT_TO_REAL(INT_TO_DINT(outin6));
  END_CASE;
  outin6 := FC20001(a := outin6, b := -DB20000.greal, o := tmpdi11, io := outin6);
  IF inbo1 THEN
    tmpti12 := DINT_TO_TIME(tmpdi11) + (rec.mtime - tmpti12);
    tmpbo9 := NOT NOT outbo5;
  END_IF;
  tmpdi11 := 4096;
  tmpdi11 := 4096;
  tmpbo13 := DB20000.gdint <= 4096;
  tmpin10 := ABS(inin4) + inin4;
  DB20000.greal := -0.5;
  tmptimeofdaylate := DINT_TO_TOD(TIME_TO_DINT(inti17)) + inti17;
  WHILE tmpinres < 9 DO
    tmpinres := tmpinres + 1;
    DB20000.greal := inre2;
  END_WHILE;
  CASE tmpin10 OF
    7..9: tmpbo13 := inwo3 = W#16#8000 AND (tmpbo13 AND tmpbo9);
  END_CASE;
END_FUNCTION
"#,
    },
    // The source writes `outwo8 := INT_TO_WORD(tmpinres) XOR (ROL(IN := inwo19, N := 6)); tmpre15 := -outre7 - (tmpre15 + -0.5); IF inbo18 & outbo10 THEN outbo10 := (outwo8 <> inwo19) OR (NOT outbo5); tmpdw17 := 16#1 OR (outdw9 OR tmpdw17); 8..10: tmpre15 := inre2; outdi6 := DINT#0 / tmpdires; outbo5 := DINT_TO_DATE(tmpdires) <> DINT_TO_DATE(TIME_TO_DINT(inti20)); outdi6 := TIME_TO_DINT(DINT_TO_TIME(outdi6)); tmpre15 := INT_TO_REAL(tmpinres) + (outre7 * tmpre15); kidx := (tmpinres * tmpin13) / ABS(DB20003.o); 2: outin11 := inin4; 8: outwo8 := INT_TO_WORD(inin4) XOR (16#1 AND outwo8); IF outbo10 & outbo10 THEN kidx := DB20000.garr[2] * 0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 20193,
        code: "68 1d 68 2c 41 61 00 22 fb 70 4e 21 70 0b 00 0c 87 00 00 e0 87 00 00 40 87 00 01 20 87 00 00 20 87 00 00 10 7e 62 00 24 fb 78 4e 23 7e 46 00 00 fe 0b 84 00 00 00 fb 7c fb 72 4e 22 fb 7c 7e 42 00 02 7e 66 00 02 30 03 00 01 7e 66 00 12 7e 62 00 12 30 03 00 03 21 c0 ff b8 00 3d fb 80 00 1a ff b8 00 04 70 0b 00 37 7e 62 00 18 30 03 00 06 70 02 7e 66 00 24 70 02 fb c2 00 0c fe 04 70 02 38 07 00 00 00 10 60 01 38 07 00 00 00 00 39 80 ff f8 00 0f 70 02 fe 05 68 13 fe 04 38 07 00 00 00 10 70 02 68 23 fe 05 68 47 70 0b 00 03 fe 05 68 36 00 00 ff ff 7e 62 00 24 51 00 fb c6 00 16 7e 62 00 12 30 03 00 01 79 00 7e 66 00 12 70 0b ff c0 7e 62 00 12 fb c2 00 1c 79 00 fb 78 4e 23 7e 46 00 00 fe 0b 84 00 00 00 fb 7c fb 72 4e 22 fb 7c 7e 42 00 02 7e 66 00 02 fb c3 00 14 60 06 7e 63 00 08 70 02 7e 67 00 24 70 02 38 01 bf 00 00 00 60 0f 7e 63 00 24 70 02 60 0b 7e 67 00 08 fb 80 00 1a ff b8 00 c3 fb 80 00 0a fb 80 00 1a ff b8 00 16 fb 80 00 1a 41 60 00 00 fb c2 00 16 fb c2 00 0c 21 60 41 62 00 22 fb 80 00 10 68 2d 01 62 00 22 fb 92 00 1a 70 0b 00 79 68 1c fb 80 00 10 ff b8 00 0f fb c3 00 18 7e 63 00 0e 68 47 38 07 00 00 00 01 68 47 7e 67 00 0e 70 0b 00 29 7e 63 00 08 60 02 7e 67 00 24 30 03 00 03 7e 66 00 28 fb c2 00 1c 7e 66 00 2a fb 70 4e 21 70 0b 00 0c 87 00 01 40 87 00 01 20 87 00 01 60 87 00 01 70 87 00 01 50 7e 63 00 2e fb c7 00 12 7e 62 00 2c fb c6 00 1c 7e 62 00 2a fb c6 00 1c 7e 62 00 12 68 1e 38 03 00 00 00 01 39 a0 00 61 00 22 41 61 00 22 70 02 38 03 00 00 00 04 39 c0 00 61 00 22 41 61 00 22 70 02 38 03 00 00 00 01 60 09 38 03 00 00 00 10 60 0a fe 04 be 62 00 d0 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 fb c2 00 1c 70 02 7e 66 00 24 70 02 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 7e 62 00 24 70 02 68 1e 70 02 68 1e 70 02 60 01 7e 66 00 12 30 03 00 01 7e 66 00 12 7e 62 00 12 30 03 00 06 21 c0 ff b8 00 c9 fb 78 4e 23 7e 42 00 02 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 fb 78 4e 23 7e 46 00 00 fe 0b 84 00 00 00 fb 7c fb 72 4e 22 fb 7c 7e 42 00 02 7e 66 00 02 7e 62 00 12 30 03 00 01 79 00 7e 66 00 12 70 0b ff d8 70 0b 00 a4 68 1c fb 80 00 1a ff b8 00 26 fb c3 00 02 7e 66 00 24 fb c3 00 04 7e 67 00 26 fb c2 00 1c 7e 66 00 2a fb 70 4e 21 70 0b 00 0c 87 00 01 20 87 00 01 30 87 00 01 60 87 00 00 a0 87 00 01 50 7e 62 00 2c fb c6 00 1c 7e 62 00 2a fb c6 00 1c 70 0b 00 7b fb c2 00 1c 30 03 00 05 70 02 21 c0 30 03 00 07 70 02 41 62 00 22 21 a0 00 62 00 22 7e 66 00 24 ff f8 00 04 70 0b 00 21 30 03 00 01 7e 66 00 12 7e 62 00 12 30 03 00 08 21 c0 ff b8 00 2b 7e 63 00 08 68 5c fb c3 00 12 70 02 60 09 7e 67 00 04 7e 62 00 12 30 03 00 03 79 00 7e 66 00 12 70 0b ff e9 70 0b 00 17 30 03 00 08 7e 62 00 24 21 c0 30 03 00 0a 70 02 41 62 00 22 21 a0 00 62 00 22 ff f8 00 04 70 0b 00 06 fb c3 00 04 7e 67 00 08 30 03 00 01 7e 66 00 12 7e 62 00 12 30 03 00 04 21 c0 ff b8 00 28 38 03 00 00 00 00 fb c7 00 12 fb c2 00 1c 30 03 00 ff 68 1e 70 02 68 1e 70 02 60 01 fb 78 4e 23 7e 46 00 00 fe 0b 84 00 00 00 fb 7c fb 72 4e 22 fb 7c 7e 42 00 02 7e 66 00 02 7e 62 00 12 30 03 00 01 79 00 7e 66 00 12 70 0b ff d5 fb c3 00 02 7e 63 00 14 60 0e fb c3 00 02 7e 67 00 24 70 02 7e 67 00 28 70 02 fb 70 4e 24 70 0b 00 06 87 00 01 20 87 00 01 60 7e 63 00 2c 7e 63 00 28 70 02 60 09 fb c7 00 12 fb c3 00 02 fb c7 00 12 7e 63 00 04 7e 66 00 18 7e 63 00 14 fb c3 00 0e 21 60 fb 92 00 10 30 03 00 01 7e 66 00 12 7e 62 00 12 30 03 00 04 21 c0 ff b8 00 28 fb c3 00 12 fb c7 00 12 00 60 00 00 68 2d ff b8 00 04 70 0b 00 1d 7e 62 00 18 68 1e 68 06 fb c3 00 14 70 02 7e 67 00 24 70 02 7e 63 00 08 60 07 7e 63 00 24 60 0f 7e 67 00 08 7e 62 00 12 30 03 00 01 79 00 7e 66 00 12 70 0b ff d5 68 1c 00 60 00 00 ff b8 00 26 7e 62 00 18 7e 62 00 02 60 04 fb 78 4e 23 7e 42 00 02 70 02 7e 66 00 24 70 02 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 7e 62 00 24 70 02 60 00 7e 66 00 12 7e 63 00 08 fb c3 00 04 60 03 68 5f 7e 67 00 14 70 0b 00 2a fb c2 00 08 30 07 00 00 21 a0 70 02 ff f8 00 03 09 00 7e 66 00 24 7e 63 00 08 fb c3 00 14 60 0f 7e 67 00 26 fb 70 4e 21 70 0b 00 0c 87 00 01 20 87 00 01 30 87 00 00 10 87 00 01 50 87 00 00 10 7e 63 00 2a fb c7 00 12 7e 62 00 0c fb c6 00 16 7e 62 00 20 7e 66 00 24 30 03 00 02 70 02 21 80 ff f8 00 04 70 0b 00 08 fb c2 00 08 fb c6 00 1c 70 0b 00 1b 30 03 00 08 7e 62 00 24 21 80 ff f8 00 04 70 0b 00 12 fb c2 00 08 30 07 00 01 70 02 7e 66 00 26 70 02 fb c2 00 16 41 00 7e 62 00 26 51 00 fb c6 00 16 30 03 00 01 7e 66 00 12 7e 62 00 12 30 03 00 05 21 c0 ff b8 00 15 fb 80 00 1a ff b8 00 04 70 0b 00 06 fb c3 00 14 fb c7 00 14 7e 62 00 12 30 03 00 01 79 00 7e 66 00 12 70 0b ff e8 30 03 00 00 7e 66 00 12 fb c3 00 12 7e 66 00 24 fb c3 00 14 7e 67 00 26 fb 70 4e 21 70 0b 00 0c 87 00 01 20 87 00 01 30 87 00 00 c0 87 00 00 20 87 00 00 10 00 61 00 22 68 2c 65 00",
        ssb: "01 00 00 37 00 00 00 07 01 08 01 06 01 05 01 01 01 04 01 0b 01 01 02 07 02 08 02 04 02 06 02 01 02 05 02 01 05 05 05 07 05 08 05 04 05 06 05 05 05 07 05 05 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  indi1 : DINT ;	
  inre2 : REAL ;	
  indw3 : DWORD ;	
  inin4 : INT ;	
  inbo18 : BOOL ;	
  inwo19 : WORD ;	
  inti20 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo5 : BOOL ;	
  outdi6 : DINT ;	
  outre7 : REAL ;	
  outwo8 : WORD ;	
  outdw9 : DWORD ;	
  outbo10 : BOOL ;	
  outin11 : INT ;	
END_VAR
VAR_TEMP
  tmpbo12 : BOOL ;	
  tmpin13 : INT ;	
  tmpdi14 : DINT ;	
  tmpre15 : REAL ;	
  tmpwo16 : WORD ;	
  tmpdw17 : DWORD ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='y'}
FUNCTION FC20193 : VOID
VAR_INPUT
  indi1 : DINT;
  inre2 : REAL;
  indw3 : DWORD;
  inin4 : INT;
  inbo18 : BOOL;
  inwo19 : WORD;
  inti20 : TIME;
END_VAR
VAR_OUTPUT
  outbo5 : BOOL;
  outdi6 : DINT;
  outre7 : REAL;
  outwo8 : WORD;
  outdw9 : DWORD;
  outbo10 : BOOL;
  outin11 : INT;
END_VAR
VAR_TEMP
  tmpbo12 : BOOL;
  tmpin13 : INT;
  tmpdi14 : DINT;
  tmpre15 : REAL;
  tmpwo16 : WORD;
  tmpdw17 : DWORD;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  FB20002.DB20003(a := FC20001(a := arrv[2], b := tmpre15, o := tmpdi14, io := tmpin13));
  tmpin13 := DB20003.o;
  FOR kidx := 1 TO 3 DO
    IF outbo10 THEN
      EXIT;
    END_IF;
    outwo8 := INT_TO_WORD(tmpinres) XOR ROL(IN := inwo19, N := 6);
  END_FOR;
  FB20002.DB20003(a := kidx + outin11);
  tmpin13 := DB20003.o;
  tmpre15 := -outre7 - (tmpre15 + (-0.5));
  IF outbo10 THEN
    IF inbo18 AND outbo10 THEN
      tmpbo12 := outbo10;
      outbo10 := outwo8 <> inwo19 OR NOT outbo5;
    ELSE
      IF outbo5 THEN
        tmpdw17 := outdw9 OR tmpdw17 OR DW#16#1;
      ELSE
        outin11 := FC20001(a := 3, b := ABS(tmpre15), o := outdi6, io := outin11);
      END_IF;
      kidx := ABS(arrv[kidx]) MOD ABS(outin11);
    END_IF;
    FOR kidx := 1 TO 6 DO
      FB20002.DB20003(a := ABS(DB20003.o));
      tmpin13 := DB20003.o;
    END_FOR;
  ELSIF outbo10 THEN
    outin11 := FC20001(a := DINT_TO_INT(indi1), b := inre2, o := tmpdires, io := outin11);
  ELSE
    CASE outin11 OF
      5..7:
        FOR kidx := 1 TO 8 BY 3 DO
          tmpdi14 := outdi6 - ROUND(tmpre15);
        END_FOR;
      8..10: tmpre15 := inre2;
    END_CASE;
    FOR kidx := 1 TO 4 DO
      outdi6 := 0;
      FB20002.DB20003(a := outin11 MOD 255);
      tmpin13 := DB20003.o;
    END_FOR;
  END_IF;
  outdi6 := TIME_TO_DINT(DINT_TO_TIME(indi1 / tmpdires) - DINT_TO_TIME(FC20004(a := indi1)));
  outdi6 := indi1;
  tmpinres := DINT_TO_INT(tmpdi14);
  outbo5 := DINT_TO_INT(tmpdires) <> DINT_TO_INT(TIME_TO_DINT(inti20));
  FOR kidx := 1 TO 4 DO
    outdi6 := outdi6;
    IF NOT tmpbo12 THEN
      EXIT;
    END_IF;
    tmpre15 := DINT_TO_REAL(INT_TO_DINT(tmpinres)) + outre7 * tmpre15;
  END_FOR;
  IF tmpbo12 THEN
    kidx := tmpinres * tmpin13 / ABS(DB20003.o);
    tmpdires := TRUNC(tmpre15 / inre2);
  ELSE
    tmpin13 := FC20001(a := ABS(inin4), b := tmpre15 + outre7, o := outdi6, io := tmpin13);
    outwo8 := tmpwo16;
  END_IF;
  CASE arrv[4] OF
    2: outin11 := inin4;
    8: outwo8 := INT_TO_WORD(inin4) XOR W#16#1 AND outwo8;
  END_CASE;
  FOR kidx := 1 TO 5 DO
    IF outbo10 THEN
      CONTINUE;
    END_IF;
    outre7 := outre7;
  END_FOR;
  kidx := 0;
  tmpinres := FC20001(a := DINT_TO_INT(outdi6), b := outre7, o := tmpdi14, io := tmpin13);
END_FUNCTION
"#,
    },
    // The source writes `tmpin15 := FC20001(a := -5 - 100, b := inre4 + DB20000.greal, o := DB20000.gdint, io := statin20); DB20000.greal := INT_TO_REAL(kidx); outbo7 := DINT_TO_DATE(TIME_TO_DINT(statti18)) >= DINT_TO_DATE(tmpdi12);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 21000,
        code: "68 1d 68 2c 41 61 00 16 fb 78 4e 20 7e 42 00 02 7e 66 00 18 be 5b 00 40 7e 67 00 1a be 5a 00 d0 7e 66 00 1e fe 6f 00 20 fb 70 4e 21 70 0b 00 0c 87 00 00 c0 87 00 00 d0 87 00 01 20 87 00 00 10 87 00 00 f0 fe 6b 00 20 7e 63 00 02 7e 62 00 1e be 5e 00 d0 7e 62 00 0e 7e 62 00 24 60 04 7e 66 00 14 be 5b 00 60 be 5f 01 40 be 5a 00 d0 30 03 00 0c 21 40 ff b8 00 38 be 5a 00 d0 30 03 00 01 79 00 be 5e 00 d0 be 5b 00 40 fb 78 4e 20 7e 43 00 08 60 0f 7e 67 00 18 30 03 ff 97 7e 66 00 1c be 5a 01 70 7e 66 00 1e fe 6f 00 20 fb 70 4e 21 70 0b 00 0c 87 00 00 e0 87 00 00 c0 87 00 00 60 87 00 01 20 87 00 00 f0 fe 6b 00 20 7e 62 00 0c 7e 63 00 24 7e 47 00 04 7e 62 00 1e be 5e 01 70 70 0b ff c5 7e 63 00 02 7e 66 00 18 be 5b 01 10 fb 78 4e 20 7e 43 00 08 60 0b 7e 67 00 1a be 5a 01 70 7e 66 00 1e fe 6f 00 20 fb 70 4e 21 70 0b 00 0c 87 00 00 c0 87 00 00 d0 87 00 00 60 87 00 01 20 87 00 00 f0 fe 6b 00 20 7e 62 00 0c 7e 63 00 24 7e 47 00 04 7e 62 00 1e be 5e 01 70 30 03 00 01 7e 66 00 0e 7e 62 00 0e 30 03 00 03 21 c0 ff b8 00 12 be 5a 01 70 7e 62 00 14 60 00 7e 66 00 0c 7e 62 00 0e 30 03 00 01 79 00 7e 66 00 0e 70 0b ff eb be 5a 01 70 7e 62 00 00 60 04 be 5e 01 80 fe 0a 01 80 fb 72 4e 22 fe 0a fe 80 be 5a 01 90 7e 66 00 00 be 5a 01 70 30 03 00 06 21 40 ff b8 00 37 be 5a 01 70 30 03 00 01 79 00 be 5e 01 70 30 03 00 01 7e 62 00 0e 68 1e 70 02 68 1e 70 02 60 01 7e 66 00 18 fb 78 4e 20 7e 43 00 08 be 5b 01 10 60 0b 7e 67 00 1a 7e 62 00 0c fe 6f 00 20 fb 70 4e 21 70 0b 00 0c 87 00 00 c0 87 00 00 d0 87 00 00 60 87 00 00 10 87 00 00 60 fe 6b 00 20 7e 62 00 0c 7e 63 00 02 70 0b ff c6 7e 62 00 0e 68 1e 68 06 fb 78 4e 20 7e 47 00 08 be 5b 01 40 7e 63 00 02 70 02 70 02 21 a0 79 da 00 c0 30 03 00 f0 7e 66 00 14 7e 62 00 06 70 02 70 02 21 40 79 da 01 00 be 5a 00 90 30 03 00 f0 70 02 21 60 79 da 01 60 7e 42 00 02 7e 62 00 00 60 04 be 5e 01 80 fe 0a 01 80 fb 72 4e 22 fe 0a fe 80 be 5a 01 90 be 5e 01 70 00 61 00 16 68 2c 65 00",
        ssb: "01 00 00 3e 00 00 00 01 01 05 01 07 01 08 01 0b 01 01 01 04 01 06 01 01 02 05 02 08 02 01 02 08 04 04 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 05 05 07 05 04 05 0b 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inin2 : INT ;	
  indi3 : DINT ;	
  inre4 : REAL ;	
  inti5 : TIME ;	
  inbo6 : BOOL ;	
  inwo21 : WORD ;	
  indw22 : DWORD ;	
END_VAR
VAR_OUTPUT
  outbo7 : BOOL ;	
  outin8 : INT ;	
  outre9 : REAL ;	
  outbo10 : BOOL ;	
END_VAR
VAR
  statre16 : REAL ;	
  statwo17 : WORD ;	
  statti18 : TIME ;	
  statbo19 : BOOL ;	
  statin20 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpin11 : INT ;	
  tmpdi12 : DINT ;	
  tmpwo13 : WORD ;	
  tmpti14 : TIME ;	
  tmpin15 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB21000
VAR_INPUT
  inbo1 : BOOL;
  inin2 : INT;
  indi3 : DINT;
  inre4 : REAL;
  inti5 : TIME;
  inbo6 : BOOL;
  inwo21 : WORD;
  indw22 : DWORD;
END_VAR
VAR_OUTPUT
  outbo7 : BOOL;
  outin8 : INT;
  outre9 : REAL;
  outbo10 : BOOL;
END_VAR
VAR
  statre16 : REAL;
  statwo17 : WORD;
  statti18 : TIME;
  statbo19 : BOOL;
  statin20 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpin11 : INT;
  tmpdi12 : DINT;
  tmpwo13 : WORD;
  tmpti14 : TIME;
  tmpin15 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  tmpinres := kidx * FC20001(a := DB20000.gint, b := inre4, o := tmpdi12, io := outin8);
  statti18 := inti5;
  WHILE outin8 < 12 DO
    outin8 := outin8 + 1;
    tmpin15 := FC20001(a := -105, b := inre4 + DB20000.greal, o := DB20000.gdint, io := statin20);
  END_WHILE;
  tmpin15 := FC20001(a := DINT_TO_INT(tmpdi12), b := statre16 - DB20000.greal, o := DB20000.gdint, io := statin20);
  FOR kidx := 1 TO 3 DO
    tmpin15 := statin20 / tmpinres;
  END_FOR;
  inst(a := statin20 * tmpin11);
  tmpin11 := inst.o;
  WHILE statin20 < 6 DO
    statin20 := statin20 + 1;
    tmpin15 := FC20001(a := 1 MOD kidx, b := DB20000.greal - statre16, o := tmpdi12, io := tmpin15);
  END_WHILE;
  DB20000.greal := DINT_TO_REAL(INT_TO_DINT(kidx));
  outbo7 := DINT_TO_INT(TIME_TO_DINT(statti18)) >= DINT_TO_INT(tmpdi12);
  tmpinres := 240;
  outbo10 := 240 < WORD_TO_INT(tmpwo13);
  statbo19 := 240 <> WORD_TO_INT(inwo21);
  inst(a := DB20000.gint * tmpin11);
  statin20 := inst.o;
END_FUNCTION_BLOCK
"#,
    },
];
