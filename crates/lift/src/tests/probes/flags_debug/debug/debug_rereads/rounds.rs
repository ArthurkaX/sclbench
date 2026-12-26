//! Held stores read again across ROUND in function blocks and FCs (FB15306-FB15307, FC15308-FC15309).

use crate::tests::Case;

pub(in crate::tests) const DEBUG_REREADS_ROUNDS: &[Case] = &[
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15306,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5b 00 50 68 5c 7e 67 00 04 7e 62 00 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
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
FUNCTION_BLOCK FB15306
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
  td := ROUND(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; sb : BOOL; sv : INT; tb : BOOL; tv : INT; td : DINT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15307,
        code: "68 1d 68 2c 41 61 00 08 be 5a 00 40 7e 66 00 02 be 5b 00 00 38 03 00 00 00 03 39 20 41 60 00 00 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 be 5b 00 50 68 5c 7e 67 00 04 70 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 be 5e 00 80 68 1c 00 61 00 08 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15307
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
  td := ROUND(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15308,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 fb c3 00 08 68 5c 7e 67 00 04 7e 62 00 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 05 05 05 07 05 01 05 05 05 00",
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
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
  sb : BOOL ;	
  sv : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15308 : VOID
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
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
  sb : BOOL;
  sv : INT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  sb := kb > 4;
  tv := tv + 2;
  td := ROUND(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15309,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 fb c3 00 08 68 5c 7e 67 00 04 70 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 07 01 07 01 05 01 08 01 01 02 05 02 01 05 05 05 07 05 01 05 05 05 00",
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
VAR_TEMP
  tb : BOOL ;	
  tv : INT ;	
  td : DINT ;	
  sb : BOOL ;	
  sv : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC15309 : VOID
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
VAR_TEMP
  tb : BOOL;
  tv : INT;
  td : DINT;
  sb : BOOL;
  sv : INT;
END_VAR
BEGIN
  tv := ki;
  tb := ka > 3;
  sb := kb > 4;
  tv := tv + 2;
  td := ROUND(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
];
