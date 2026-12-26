//! Reduced cut-downs holding only the IF chain and adjacent tail statements (FB17821-FB17825).

use crate::tests::Case;

pub(in crate::tests) const PAIRED_DEAD_JUMPS_FRAGMENTS: &[Case] = &[
    // The source writes `IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17821,
        code: "68 1d 68 2c 41 61 00 10 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 68 1c 00 61 00 10 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB17821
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
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17823,
        code: "68 1d 68 2c 41 61 00 10 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 68 1c 00 61 00 10 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB17823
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
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `outdw8 := 16#FFFF XOR (outdw8 XOR statdw18); IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17824,
        code: "68 1d 68 2c 41 61 00 10 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 09 21 c0 ff b8 00 16 be 5b 01 20 be 5b 01 a0 68 57 38 07 00 00 ff ff 68 57 be 5f 01 20 7e 62 00 08 30 03 00 02 79 00 7e 66 00 08 70 0b ff e7 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 68 1c 00 61 00 10 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB17824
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
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `IF (statti19 > inti26) OR (outwo7 <> 16#1) THEN tmpinres := (inin22 * inst.o) + statin21; 0: statwo17 := (outwo7 XOR 16#8000) AND (W#16#F0F0 OR 16#8000); IF statbo14 THEN outwo7 := (inwo24 AND outwo7) AND (statwo17 OR statwo17); ELSIF statbo14 XOR statbo14 THEN statdi16 := (DINT#70000 * statdi16) / (statdi16 MOD indi23); 2: kidx := 100; 6: outre6 := (1.5 - inre2) / inre2;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 17825,
        code: "68 1d 68 2c 41 61 00 10 be 5b 01 c0 be 5b 00 a0 39 20 be 5a 01 10 30 07 00 01 41 62 00 10 21 60 01 62 00 10 ff b8 00 2e 7e 62 00 02 30 03 00 14 21 40 ff b8 00 a2 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 01 40 30 03 00 10 21 40 ff b8 ff ed be 5a 01 40 30 03 00 01 79 00 be 5e 01 40 be 5a 00 40 be 5a 02 10 60 04 be 5a 01 f0 79 00 7e 66 00 0e 70 0b ff e8 70 0b ff d8 70 0b 00 7d 68 1c 00 60 00 00 ff b8 00 2e be 5a 01 40 30 03 00 02 79 00 be 5e 01 40 7e 62 00 06 30 03 00 00 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 0e be 5a 01 10 30 07 80 00 51 00 30 07 f0 f0 41 00 be 5e 01 90 70 0b 00 06 30 03 00 01 7e 66 00 08 be 5a 01 40 30 03 00 0a 21 20 ff b8 ff d8 70 0b 00 4c 68 1c 79 58 01 50 ff b8 00 47 be 5b 00 a0 be 5f 01 c0 7e 62 00 02 30 03 00 08 21 40 ff b8 00 3c 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 be 5a 00 70 be 5a 01 10 41 00 be 5a 01 90 41 00 be 5e 01 10 70 0b ff e8 70 0b 00 27 70 0b 00 25 be 5a 01 60 30 03 00 02 79 00 be 5e 01 60 38 03 00 01 11 70 be 5b 01 70 60 0a be 5b 01 70 70 02 7e 67 00 12 70 02 be 5b 00 50 60 01 7e 63 00 12 70 02 60 0e be 5f 01 70 be 5a 01 60 30 03 00 1c 21 20 ff b8 ff df 30 03 00 01 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 17 79 58 00 30 79 5c 01 e0 ff b8 00 04 70 0b 00 0f be 5b 01 a0 be 5f 01 20 7e 62 00 08 30 03 00 01 79 00 7e 66 00 08 70 0b ff e6 7e 62 00 0e 30 03 00 02 70 02 21 80 7e 66 00 12 ff f8 00 04 70 0b 00 08 30 03 00 64 7e 66 00 08 70 0b 00 16 30 03 00 06 7e 62 00 12 21 80 ff f8 00 04 70 0b 00 0d 38 01 3f c0 00 00 be 5b 00 10 60 0b be 5b 00 10 60 03 be 5f 00 f0 68 1c be 5a 01 f0 30 03 00 02 79 00 be 5e 01 f0 be 5a 01 90 30 07 f0 f0 49 00 51 00 7e 66 00 04 be 5a 01 f0 30 03 00 0f 21 20 ff b8 ff ec 00 61 00 10 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB17825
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
];
