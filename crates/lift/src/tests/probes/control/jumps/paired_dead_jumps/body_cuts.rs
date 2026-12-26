//! Full-body cut-downs with one top-level piece left out (FB17801-FB17812).

use crate::tests::Case;

pub(in crate::tests) const PAIRED_DEAD_JUMPS_BODY_CUTS: &[Case] = &[
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17801,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17801
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17803,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17803
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17804,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17804
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17805,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17805
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17806,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17806
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17807,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17807
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17808,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17808
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17809,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17809
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17810,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17810
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17811,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17811
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  REPEAT
    statin21 := statin21 + 2;
    tmpwo12 := statwo17 XOR (statwo17 OR W#16#F0F0);
  UNTIL statin21 > 15
  END_REPEAT;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `tmpinres := tmpin13 * (tmpinres + kidx); IF tmpbo10 & outbo4 THEN statdw18 := (indw25 XOR indw25) XOR outdw8; statdi16 := indi23 - (statdi16 - statdi16); outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17812,
        code: "68 1d 68 2c 41 61 00 10 7e 62 00 02 30 03 00 09 21 40 ff b8 00 10 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 38 07 00 01 00 00 be 5f 01 a0 70 0b ff ed 7e 62 00 02 be 5a 01 60 68 1e 70 02 68 1e 70 02 60 01 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 7e 62 00 02 30 03 00 05 21 40 ff b8 00 1c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 f0 be 5a 01 40 60 04 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 f0 70 0b ff e1 68 1c 79 58 01 50 79 5c 01 e0 ff b8 00 12 be 5b 01 a0 be 5f 01 20 7e 62 00 0e 7e 62 00 08 79 00 7e 62 00 06 60 04 7e 66 00 0e 70 0b 00 52 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 02 21 c0 ff b8 00 26 00 60 00 00 79 58 00 c0 ff b8 00 04 70 0b 00 1e 68 1c 00 60 00 00 41 60 00 00 be 5a 01 f0 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 be 5e 01 40 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff d7 be 5a 01 60 30 03 00 11 21 40 ff b8 00 1c be 5a 01 60 30 03 00 01 79 00 be 5e 01 60 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5a 00 40 7e 66 00 08 70 02 30 03 00 17 21 20 ff b8 ff f1 70 0b ff e1 be 5b 01 20 be 5f 01 a0 30 03 00 06 7e 66 00 08 7e 62 00 08 30 03 00 01 21 a0 ff b8 00 20 be 5a 00 40 7e 62 00 06 60 00 be 5e 02 00 fe 0a 02 00 fb 72 4e 22 fe 0a fe 00 be 5a 02 10 7e 66 00 0e be 5b 00 50 be 5f 01 70 7e 62 00 08 30 03 ff fe 79 00 7e 66 00 08 70 0b ff dd 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 46 00 00 00 01 01 08 01 01 01 05 01 07 01 04 01 06 01 0b 01 01 02 07 02 08 02 04 02 06 02 05 02 01 04 05 04 07 04 04 04 06 04 0b 04 01 04 05 04 15 22 4e 11 04 03 05 01 05 02 05 04 01 05 05 05 04 05 05 05 05 05 07 05 05 05 00",
        declarations: r#"
VAR_INPUT
  inbo1 : BOOL ;	
  inre2 : REAL ;	
  inbo3 : BOOL ;	
  inin22 : INT ;	
  indi23 : DINT ;	
  inwo24 : WORD ;	
  indw25 : DWORD ;	
  inti26 : TIME ;	
END_VAR
VAR_OUTPUT
  outbo4 : BOOL ;	
  outdi5 : DINT ;	
  outre6 : REAL ;	
  outwo7 : WORD ;	
  outdw8 : DWORD ;	
  outin9 : INT ;	
END_VAR
VAR
  statbo14 : BOOL ;	
  statin15 : INT ;	
  statdi16 : DINT ;	
  statwo17 : WORD ;	
  statdw18 : DWORD ;	
  statti19 : TIME ;	
  statbo20 : BOOL ;	
  statin21 : INT ;	
  inst : FB 20002;	
END_VAR
VAR_TEMP
  tmpbo10 : BOOL ;	
  tmpin11 : INT ;	
  tmpwo12 : WORD ;	
  tmpin13 : INT ;	
  kidx : INT ;	
  tmpdires : DINT ;	
  tmpinres : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB17812
VAR_INPUT
  inbo1 : BOOL;
  inre2 : REAL;
  inbo3 : BOOL;
  inin22 : INT;
  indi23 : DINT;
  inwo24 : WORD;
  indw25 : DWORD;
  inti26 : TIME;
END_VAR
VAR_OUTPUT
  outbo4 : BOOL;
  outdi5 : DINT;
  outre6 : REAL;
  outwo7 : WORD;
  outdw8 : DWORD;
  outin9 : INT;
END_VAR
VAR
  statbo14 : BOOL;
  statin15 : INT;
  statdi16 : DINT;
  statwo17 : WORD;
  statdw18 : DWORD;
  statti19 : TIME;
  statbo20 : BOOL;
  statin21 : INT;
  inst : FB20002;
END_VAR
VAR_TEMP
  tmpbo10 : BOOL;
  tmpin11 : INT;
  tmpwo12 : WORD;
  tmpin13 : INT;
  kidx : INT;
  tmpdires : DINT;
  tmpinres : INT;
END_VAR
BEGIN
  WHILE tmpin11 < 9 DO
    tmpin11 := tmpin11 + 1;
    statdw18 := DW#16#10000;
  END_WHILE;
  inst(a := tmpin11 MOD statin15);
  statin21 := inst.o;
  WHILE tmpin11 < 5 DO
    tmpin11 := tmpin11 + 1;
    inst(a := statin21 * outin9);
    statin21 := inst.o;
  END_WHILE;
  IF statbo14 XOR statbo20 THEN
    outdw8 := statdw18;
    tmpinres := (tmpinres + kidx) * tmpin13;
  ELSE
    FOR kidx := 1 TO 2 DO
      IF tmpbo10 AND outbo4 THEN
        EXIT;
      END_IF;
      tmpbo10 := tmpbo10;
      inst(a := statin21);
      outin9 := inst.o;
    END_FOR;
    WHILE statin15 < 17 DO
      statin15 := statin15 + 1;
      REPEAT
        tmpin11 := tmpin11 + 2;
        kidx := inin22;
      UNTIL tmpin11 > 23
      END_REPEAT;
    END_WHILE;
  END_IF;
  statdw18 := outdw8;
  FOR kidx := 6 TO 1 BY -2 DO
    inst(a := inin22 / tmpin13);
    tmpinres := inst.o;
    statdi16 := indi23;
  END_FOR;
  FOR kidx := 1 TO 9 BY 2 DO
    outdw8 := outdw8 XOR statdw18 XOR DW#16#FFFF;
  END_FOR;
  IF statti19 > inti26 OR outwo7 <> W#16#1 THEN
    WHILE tmpin11 < 20 DO
      tmpin11 := tmpin11 + 1;
      WHILE outin9 < 16 DO
        outin9 := outin9 + 1;
        tmpinres := inin22 * inst.o + statin21;
      END_WHILE;
    END_WHILE;
  ELSIF tmpbo10 THEN
    REPEAT
      outin9 := outin9 + 2;
      CASE tmpin13 OF
        0: statwo17 := (outwo7 XOR W#16#8000) AND W#16#F0F0;
      ELSE
        kidx := 1;
      END_CASE;
    UNTIL outin9 > 10
    END_REPEAT;
  ELSIF statbo14 THEN
    statti19 := inti26;
    WHILE tmpin11 < 8 DO
      tmpin11 := tmpin11 + 1;
      outwo7 := inwo24 AND outwo7 AND statwo17;
    END_WHILE;
  ELSE
    IF FALSE THEN
      REPEAT
        statin15 := statin15 + 2;
        statdi16 := 70000 * statdi16 / (statdi16 MOD indi23);
      UNTIL statin15 > 28
      END_REPEAT;
    END_IF;
  END_IF;
  FOR kidx := 1 TO 3 DO
    IF inbo3 XOR statbo20 THEN
      EXIT;
    END_IF;
    outdw8 := statdw18;
  END_FOR;
  CASE tmpinres OF
    2: kidx := 100;
    6: outre6 := (1.5 - inre2) / inre2;
  END_CASE;
END_FUNCTION_BLOCK
"#,
    },
];
