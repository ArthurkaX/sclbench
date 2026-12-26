//! An FB's `VAR_OUTPUT` holding a constant across a branch is not kept held
//! when `TAK` brings the constant back from ACCU2: `outti := T#100MS; IF bo
//! THEN statwo := W#16#F0F0; outti := T#100MS + inti` is `L T#100MS; T #outti;
//! A #bo; JCN ..; L W#16#F0F0; T #statwo; TAK; L #inti; +D`, where `outti +
//! inti` reloads `#outti`; linear code, `TEMP` and `STAT` stay held. Generated
//! by gen_tests.py from oracle runs lift700, lift701.

use crate::tests::Case;

pub(in crate::tests) const TAK_OUT_CONSTANTS: &[Case] = &[
    Case {
        number: 15601,
        code: "68 1d 68 2c 41 61 00 00 38 09 00 00 00 64 be 5f 00 30 30 07 f0 f0 be 5e 00 50 70 02 be 5b 00 10 60 0d be 5f 00 30 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 0b 01 0b 02 04 04 0b 04 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
END_VAR
VAR_OUTPUT
  outti : TIME ;	
END_VAR
VAR
  statwo : WORD ;	
  statti : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15601
VAR_INPUT
  bo : BOOL;
  inti : TIME;
END_VAR
VAR_OUTPUT
  outti : TIME;
END_VAR
VAR
  statwo : WORD;
  statti : TIME;
END_VAR
BEGIN
  outti := T#100MS;
  statwo := W#16#F0F0;
  outti := T#100MS + inti;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `outti := outti + inti;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15602,
        code: "68 1d 68 2c 41 61 00 00 38 09 00 00 00 64 be 5f 00 30 30 07 f0 f0 be 5e 00 50 70 02 be 5b 00 10 60 0d be 5f 00 30 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 0b 01 0b 02 04 04 0b 04 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
END_VAR
VAR_OUTPUT
  outti : TIME ;	
END_VAR
VAR
  statwo : WORD ;	
  statti : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15602
VAR_INPUT
  bo : BOOL;
  inti : TIME;
END_VAR
VAR_OUTPUT
  outti : TIME;
END_VAR
VAR
  statwo : WORD;
  statti : TIME;
END_VAR
BEGIN
  outti := T#100MS;
  statwo := W#16#F0F0;
  outti := T#100MS + inti;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 15603,
        code: "68 1d 68 2c 41 61 00 06 38 09 00 00 00 64 7e 67 00 00 fb 80 00 02 ff b8 00 0c 30 07 f0 f0 7e 66 00 04 70 02 fb c3 00 04 60 0d 7e 67 00 00 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 0b 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15603 : VOID
VAR_INPUT
  bo : BOOL;
  inti : TIME;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  tmpti := T#100MS;
  IF bo THEN
    tmpwo := W#16#F0F0;
    tmpti := T#100MS + inti;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `tmpti := tmpti + inti;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15604,
        code: "68 1d 68 2c 41 61 00 06 38 09 00 00 00 64 7e 67 00 00 fb 80 00 02 ff b8 00 0c 30 07 f0 f0 7e 66 00 04 70 02 fb c3 00 04 60 0d 7e 67 00 00 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 0b 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15604 : VOID
VAR_INPUT
  bo : BOOL;
  inti : TIME;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  tmpti := T#100MS;
  IF bo THEN
    tmpwo := W#16#F0F0;
    tmpti := T#100MS + inti;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15605,
        code: "68 1d 68 2c 41 61 00 00 38 09 00 00 00 64 be 5f 00 60 79 58 00 00 ff b8 00 0c 30 07 f0 f0 be 5e 00 50 70 02 be 5b 00 10 60 0d be 5f 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 0b 01 0b 02 04 04 0b 04 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
END_VAR
VAR_OUTPUT
  outti : TIME ;	
END_VAR
VAR
  statwo : WORD ;	
  statti : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15605
VAR_INPUT
  bo : BOOL;
  inti : TIME;
END_VAR
VAR_OUTPUT
  outti : TIME;
END_VAR
VAR
  statwo : WORD;
  statti : TIME;
END_VAR
BEGIN
  statti := T#100MS;
  IF bo THEN
    statwo := W#16#F0F0;
    statti := T#100MS + inti;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `statti := statti + inti;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15606,
        code: "68 1d 68 2c 41 61 00 00 38 09 00 00 00 64 be 5f 00 60 79 58 00 00 ff b8 00 0c 30 07 f0 f0 be 5e 00 50 70 02 be 5b 00 10 60 0d be 5f 00 60 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 0b 01 0b 02 04 04 0b 04 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
END_VAR
VAR_OUTPUT
  outti : TIME ;	
END_VAR
VAR
  statwo : WORD ;	
  statti : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15606
VAR_INPUT
  bo : BOOL;
  inti : TIME;
END_VAR
VAR_OUTPUT
  outti : TIME;
END_VAR
VAR
  statwo : WORD;
  statti : TIME;
END_VAR
BEGIN
  statti := T#100MS;
  IF bo THEN
    statwo := W#16#F0F0;
    statti := T#100MS + inti;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 15607,
        code: "68 1d 68 2c 41 61 00 06 30 03 00 0a fb c6 00 0e fb 80 00 02 ff b8 00 0c 30 07 f0 f0 7e 66 00 04 70 02 fb c2 00 06 79 00 fb c6 00 0e 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15607 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outin := 10;
  IF bo THEN
    tmpwo := W#16#F0F0;
    outin := 10 + ini;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15608,
        code: "68 1d 68 2c 41 61 00 06 30 03 00 0a fb c6 00 0e fb 80 00 02 ff b8 00 0d 30 07 f0 f0 7e 66 00 04 fb c2 00 0e fb c2 00 06 79 00 fb c6 00 0e 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15608 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outin := 10;
  IF bo THEN
    tmpwo := W#16#F0F0;
    outin := outin + ini;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15609,
        code: "68 1d 68 2c 41 61 00 06 38 01 3f c0 00 00 fb c7 00 10 fb 80 00 02 ff b8 00 0c 30 07 f0 f0 7e 66 00 04 70 02 fb c3 00 08 60 0f fb c7 00 10 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15609 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outre := 1.5;
  IF bo THEN
    tmpwo := W#16#F0F0;
    outre := 1.5 + inr;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15610,
        code: "68 1d 68 2c 41 61 00 06 38 01 3f c0 00 00 fb c7 00 10 fb 80 00 02 ff b8 00 0d 30 07 f0 f0 7e 66 00 04 fb c3 00 10 fb c3 00 08 60 0f fb c7 00 10 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15610 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outre := 1.5;
  IF bo THEN
    tmpwo := W#16#F0F0;
    outre := outre + inr;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15611,
        code: "68 1d 68 2c 41 61 00 06 38 07 00 00 12 34 fb c7 00 12 fb 80 00 02 ff b8 00 0c 30 07 f0 f0 7e 66 00 04 70 02 fb c3 00 0c 68 47 fb c7 00 12 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15611 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outdw := DW#16#1234;
  IF bo THEN
    tmpwo := W#16#F0F0;
    outdw := DW#16#1234 OR indw;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15612,
        code: "68 1d 68 2c 41 61 00 06 38 07 00 00 12 34 fb c7 00 12 fb 80 00 02 ff b8 00 0d 30 07 f0 f0 7e 66 00 04 fb c3 00 12 fb c3 00 0c 68 47 fb c7 00 12 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15612 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outdw := DW#16#1234;
  IF bo THEN
    tmpwo := W#16#F0F0;
    outdw := outdw OR indw;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15613,
        code: "68 1d 68 2c 41 61 00 06 38 09 00 00 00 64 fb c7 00 14 fb 80 00 02 ff b8 00 07 fb c3 00 04 60 0d fb c7 00 14 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 0b 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15613 : VOID
VAR_INPUT
  bo : BOOL;
  inti : TIME;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outti := T#100MS;
  IF bo THEN
    outti := T#100MS + inti;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15614,
        code: "68 1d 68 2c 41 61 00 06 38 09 00 00 00 64 fb c7 00 14 fb 80 00 02 ff b8 00 09 fb c3 00 14 fb c3 00 04 60 0d fb c7 00 14 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 0b 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15614 : VOID
VAR_INPUT
  bo : BOOL;
  inti : TIME;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outti := T#100MS;
  IF bo THEN
    outti := outti + inti;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15615,
        code: "68 1d 68 2c 41 61 00 06 38 09 00 00 00 64 fb c7 00 14 fb 80 00 02 ff b8 00 0c fb c2 00 0a 7e 66 00 04 70 02 fb c3 00 04 60 0d fb c7 00 14 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 0b 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15615 : VOID
VAR_INPUT
  bo : BOOL;
  inti : TIME;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outti := T#100MS;
  IF bo THEN
    tmpwo := inwo;
    outti := T#100MS + inti;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15616,
        code: "68 1d 68 2c 41 61 00 06 38 09 00 00 00 64 fb c7 00 14 fb 80 00 02 ff b8 00 0d fb c2 00 0a 7e 66 00 04 fb c3 00 14 fb c3 00 04 60 0d fb c7 00 14 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 0b 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15616 : VOID
VAR_INPUT
  bo : BOOL;
  inti : TIME;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outti := T#100MS;
  IF bo THEN
    tmpwo := inwo;
    outti := outti + inti;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15617,
        code: "68 1d 68 2c 41 61 00 06 30 03 00 0a fb c6 00 0e fb 80 00 02 ff b8 00 0c 30 07 f0 f0 7e 66 00 04 70 02 fb c2 00 06 21 40 fb 92 00 16 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15617 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outin := 10;
  IF bo THEN
    tmpwo := W#16#F0F0;
    bo2 := 10 < ini;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15618,
        code: "68 1d 68 2c 41 61 00 06 30 03 00 0a fb c6 00 0e fb 80 00 02 ff b8 00 0d 30 07 f0 f0 7e 66 00 04 fb c2 00 0e fb c2 00 06 21 40 fb 92 00 16 68 1c 00 61 00 06 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 01 01 07 01 05 01 08 01 04 01 06 01 05 02 08 02 06 02 0b 02 01 02 0b 05 04 05 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : DINT ;	
  ini : INT ;	
  inr : REAL ;	
  inwo : WORD ;	
  indw : DWORD ;	
END_VAR
VAR_OUTPUT
  outin : INT ;	
  outre : REAL ;	
  outdw : DWORD ;	
  outti : TIME ;	
  bo2 : BOOL ;	
END_VAR
VAR_TEMP
  tmpti : TIME ;	
  tmpwo : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC15618 : VOID
VAR_INPUT
  bo : BOOL;
  inti : DINT;
  ini : INT;
  inr : REAL;
  inwo : WORD;
  indw : DWORD;
END_VAR
VAR_OUTPUT
  outin : INT;
  outre : REAL;
  outdw : DWORD;
  outti : TIME;
  bo2 : BOOL;
END_VAR
VAR_TEMP
  tmpti : TIME;
  tmpwo : WORD;
END_VAR
BEGIN
  outin := 10;
  IF bo THEN
    tmpwo := W#16#F0F0;
    bo2 := outin < ini;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 15619,
        code: "68 1d 68 2c 41 61 00 00 38 09 00 00 00 64 be 5f 00 30 79 58 00 00 ff b8 00 0c 30 07 f0 f0 be 5e 00 50 70 02 be 5b 00 10 60 0d be 5f 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 0b 01 0b 02 04 04 0b 04 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
END_VAR
VAR_OUTPUT
  outti : TIME ;	
END_VAR
VAR
  statwo : WORD ;	
  statti : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15619
VAR_INPUT
  bo : BOOL;
  inti : TIME;
END_VAR
VAR_OUTPUT
  outti : TIME;
END_VAR
VAR
  statwo : WORD;
  statti : TIME;
END_VAR
BEGIN
  outti := T#100MS;
  IF bo THEN
    statwo := W#16#F0F0;
    outti := T#100MS + inti;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 15620,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 09 00 00 00 64 be 5f 00 30 79 58 00 00 ff b8 00 0e 30 07 f0 f0 be 5e 00 50 38 09 00 00 00 64 be 5b 00 10 60 0d be 5f 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 01 01 0b 01 0b 02 04 04 0b 04 00",
        declarations: r#"
VAR_INPUT
  bo : BOOL ;	
  inti : TIME ;	
END_VAR
VAR_OUTPUT
  outti : TIME ;	
END_VAR
VAR
  statwo : WORD ;	
  statti : TIME ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB15620
VAR_INPUT
  bo : BOOL;
  inti : TIME;
END_VAR
VAR_OUTPUT
  outti : TIME;
END_VAR
VAR
  statwo : WORD;
  statti : TIME;
END_VAR
BEGIN
  outti := T#100MS;
  IF bo THEN
    statwo := W#16#F0F0;
    outti := T#100MS + inti;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
];
