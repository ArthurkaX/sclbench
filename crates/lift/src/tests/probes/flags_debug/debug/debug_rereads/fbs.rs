//! Function blocks reading a bit or a held store again after an assignment, loop or call (FB15246-FB15265).

use crate::tests::Case;

pub(in crate::tests) const DEBUG_REREADS_FBS: &[Case] = &[
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15246,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 00 60 00 00 79 da 00 70 79 58 00 70 05 60 00 00 79 da 00 90 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15246
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  xo := tb;
  sb := xo XOR tb;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15247,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 00 60 00 00 79 da 00 70 41 62 00 08 00 62 00 08 05 60 00 00 79 da 00 90 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15247
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  xo := tb;
  sb := xo XOR tb;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15248,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 79 58 00 90 41 60 00 00 00 60 00 00 79 5c 00 90 79 da 00 70 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15248
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  tb := sb;
  xo := tb XOR sb;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15249,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 79 58 00 90 41 60 00 00 41 62 00 08 00 62 00 08 79 5c 00 90 79 da 00 70 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15249
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  tb := sb;
  xo := tb XOR sb;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT; IF NOT (xo XOR tb) THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15250,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 00 60 00 00 41 60 00 00 be 5b 00 00 be 5b 00 20 60 01 68 07 7e 67 00 04 be 5a 00 40 be 5e 00 80 00 60 00 00 79 5c 00 70 68 2d ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15250
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tb := tb;
  td := -(ka MOD kb);
  kr := ki;
  IF NOT (tb XOR xo) THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT; IF NOT (xo XOR tb) THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15251,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 41 60 00 00 be 5b 00 00 be 5b 00 20 60 01 68 07 7e 67 00 04 be 5a 00 40 be 5e 00 80 41 62 00 08 00 62 00 08 79 5c 00 70 68 2d ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15251
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tb := tb;
  td := -(ka MOD kb);
  kr := ki;
  IF NOT (tb XOR xo) THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15252,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 00 60 00 00 79 da 00 90 be 5b 00 00 be 5b 00 20 60 01 7e 67 00 04 79 58 00 90 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15252
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  sb := tb;
  td := ka MOD kb;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15253,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 79 da 00 90 be 5b 00 00 be 5b 00 20 60 01 7e 67 00 04 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15253
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  sb := tb;
  td := ka MOD kb;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15254,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5b 00 00 be 5b 00 20 39 20 41 60 00 00 00 60 00 00 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15254
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tb := ka > kb;
  IF tb THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15255,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5b 00 00 be 5b 00 20 39 20 41 60 00 00 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15255
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tb := ka > kb;
  IF tb THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT; sb := ka > (kb * ka);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15256,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5b 00 20 be 5b 00 00 60 0a be 5b 00 00 70 02 39 20 79 da 00 90 79 58 00 90 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15256
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  sb := ka > kb * ka;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT; sb := ka > (kb * ka);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15257,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5b 00 20 be 5b 00 00 60 0a be 5b 00 00 70 02 39 20 79 da 00 90 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15257
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  sb := ka > kb * ka;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15258,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5a 00 40 30 03 00 ff 21 60 79 da 00 70 79 58 00 70 ff b8 00 06 30 03 00 02 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15258
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  xo := ki <> 255;
  IF xo THEN
    kr := 2;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15259,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5a 00 40 30 03 00 ff 21 60 79 da 00 70 ff b8 00 06 30 03 00 02 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15259
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  xo := ki <> 255;
  IF xo THEN
    kr := 2;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15260,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5b 00 50 68 5f 7e 67 00 04 7e 62 00 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15260
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tv := tv + 2;
  td := TRUNC(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15261,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5b 00 50 68 5f 7e 67 00 04 70 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15261
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tv := tv + 2;
  td := TRUNC(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15262,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5a 00 40 7e 66 00 02 30 03 00 07 be 5e 00 a0 7e 62 00 02 30 03 00 03 79 00 be 5e 00 80 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15262
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tv := ki;
  sv := 7;
  kr := tv + 3;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15263,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 be 5a 00 40 7e 66 00 02 30 03 00 07 be 5e 00 a0 70 02 30 03 00 03 79 00 be 5e 00 80 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15263
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  tv := ki;
  sv := 7;
  kr := tv + 3;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15264,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 38 03 00 00 00 00 7e 67 00 04 30 03 00 05 be 5e 00 a0 7e 63 00 04 be 5e 00 80 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15264
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  td := 0;
  sv := 5;
  kr := DINT_TO_INT(td);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15265,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 38 03 00 00 00 00 7e 67 00 04 30 03 00 05 be 5e 00 a0 70 02 be 5e 00 80 00 61 00 08 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 04 05 04 01 05 05 05 07 05 00",
        declarations: r#"
VAR_INPUT
  ka : DINT ;	
  kb : DINT ;	
  ki : INT ;	
  xr : REAL ;	
END_VAR
VAR_OUTPUT
  xo : BOOL ;	
  kr : INT ;	
END_VAR
VAR
  sb : BOOL ;	
  sv : INT ;	
END_VAR
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15265
VAR_INPUT
  ka : DINT;
  kb : DINT;
  ki : INT;
  xr : REAL;
END_VAR
VAR_OUTPUT
  xo : BOOL;
  kr : INT;
END_VAR
VAR
  sb : BOOL;
  sv : INT;
END_VAR
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  td := 0;
  sv := 5;
  kr := DINT_TO_INT(td);
END_FUNCTION_BLOCK
"#,
    },
];
