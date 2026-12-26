//! FCs reading a bit or a held store again after an assignment, loop or call (FC15266-FC15285).

use crate::tests::Case;

pub(in crate::tests) const DEBUG_REREADS_FCS: &[Case] = &[
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT; sb := xo XOR tb;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15266,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 00 60 00 00 fb 92 00 0a 00 60 00 00 fb 84 00 0a 41 60 00 08 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15266 : VOID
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
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  xo := tb;
  sb := tb XOR xo;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT; sb := xo XOR tb;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15267,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 00 60 00 00 fb 92 00 0a 41 62 00 0c 00 62 00 0c fb 84 00 0a 41 60 00 08 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15267 : VOID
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
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  xo := tb;
  sb := tb XOR xo;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15268,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 00 60 00 08 41 60 00 00 00 60 00 00 05 60 00 08 fb 92 00 0a 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15268 : VOID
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
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  tb := sb;
  xo := tb XOR sb;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15269,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 05 21 40 ff b8 00 0b 7e 62 00 02 30 03 00 01 79 00 7e 66 00 02 70 0b ff f2 68 1c 00 60 00 08 41 60 00 00 41 62 00 0c 00 62 00 0c 05 60 00 08 fb 92 00 0a 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15269 : VOID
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
  WHILE tv < 5 DO
    tv := tv + 1;
  END_WHILE;
  tb := sb;
  xo := tb XOR sb;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT; IF NOT (xo XOR tb) THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15270,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 00 60 00 00 41 60 00 00 fb c3 00 02 fb c3 00 04 60 01 68 07 7e 67 00 04 fb c2 00 06 fb c6 00 0c 00 60 00 00 fb 84 00 0a 68 2d ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15270 : VOID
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
  tb := tb;
  td := -(ka MOD kb);
  kr := ki;
  IF NOT (tb XOR xo) THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT; IF NOT (xo XOR tb) THEN`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15271,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 00 60 00 00 41 60 00 00 fb c3 00 02 fb c3 00 04 60 01 68 07 7e 67 00 04 fb c2 00 06 fb c6 00 0c 41 62 00 0c 00 62 00 0c fb 84 00 0a 68 2d ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15271 : VOID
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
  tb := tb;
  td := -(ka MOD kb);
  kr := ki;
  IF NOT (tb XOR xo) THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15272,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 00 60 00 00 41 60 00 08 fb c3 00 02 fb c3 00 04 60 01 7e 67 00 04 00 60 00 08 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15272 : VOID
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
  sb := tb;
  td := ka MOD kb;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15273,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 00 60 00 00 41 60 00 08 fb c3 00 02 fb c3 00 04 60 01 7e 67 00 04 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15273 : VOID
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
  sb := tb;
  td := ka MOD kb;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15274,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c3 00 02 fb c3 00 04 39 20 41 60 00 00 00 60 00 00 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15274 : VOID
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
  tb := ka > kb;
  IF tb THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15275,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c3 00 02 fb c3 00 04 39 20 41 60 00 00 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15275 : VOID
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
  tb := ka > kb;
  IF tb THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT; sb := ka > (kb * ka);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15276,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c3 00 04 fb c3 00 02 60 0a fb c3 00 02 70 02 39 20 41 60 00 08 00 60 00 08 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15276 : VOID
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
  sb := ka > kb * ka;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT; sb := ka > (kb * ka);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15277,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c3 00 04 fb c3 00 02 60 0a fb c3 00 02 70 02 39 20 41 60 00 08 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15277 : VOID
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
  sb := ka > kb * ka;
  IF sb THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15278,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c2 00 06 30 03 00 ff 21 60 fb 92 00 0a fb 80 00 0a ff b8 00 06 30 03 00 02 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15278 : VOID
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
  xo := ki <> 255;
  IF xo THEN
    kr := 2;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15279,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c2 00 06 30 03 00 ff 21 60 fb 92 00 0a fb 80 00 0a ff b8 00 06 30 03 00 02 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15279 : VOID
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
  xo := ki <> 255;
  IF xo THEN
    kr := 2;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15280,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 fb c3 00 08 68 5f 7e 67 00 04 7e 62 00 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15280 : VOID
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
  td := TRUNC(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15281,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 7e 62 00 02 30 03 00 02 79 00 7e 66 00 02 fb c3 00 08 68 5f 7e 67 00 04 70 02 30 03 00 16 21 20 ff b8 00 06 30 03 00 01 fb c6 00 0c 68 1c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15281 : VOID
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
  td := TRUNC(xr);
  IF tv > 22 THEN
    kr := 1;
  END_IF;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15282,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c2 00 06 7e 66 00 02 30 03 00 07 7e 66 00 0a 7e 62 00 02 30 03 00 03 79 00 fb c6 00 0c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15282 : VOID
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
  tv := ki;
  sv := 7;
  kr := tv + 3;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15283,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 fb c2 00 06 7e 66 00 02 30 03 00 07 7e 66 00 0a 70 02 30 03 00 03 79 00 fb c6 00 0c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15283 : VOID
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
  tv := ki;
  sv := 7;
  kr := tv + 3;
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15284,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 38 03 00 00 00 00 7e 67 00 04 30 03 00 05 7e 66 00 0a 7e 63 00 04 fb c6 00 0c 00 61 00 0c 68 2c 65 00",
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
FUNCTION FC15284 : VOID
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
  td := 0;
  sv := 5;
  kr := DINT_TO_INT(td);
END_FUNCTION
"#,
    },
    // The source writes `ka : DINT; kb : DINT; ki : INT; xr : REAL; xo : BOOL; kr : INT; tb : BOOL; tv : INT; td : DINT; sb : BOOL; sv : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15285,
        code: "68 1d 68 2c 41 61 00 0c fb c2 00 06 7e 66 00 02 fb c3 00 02 38 03 00 00 00 03 39 20 41 60 00 00 fb c3 00 04 38 03 00 00 00 04 39 20 41 60 00 08 38 03 00 00 00 00 7e 67 00 04 30 03 00 05 7e 66 00 0a 70 02 fb c6 00 0c 00 61 00 0c 68 2c 65 00",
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
        source: r#"FUNCTION FC15285 : VOID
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
  td := 0;
  sv := 5;
  kr := DINT_TO_INT(td);
END_FUNCTION
"#,
    },
];
