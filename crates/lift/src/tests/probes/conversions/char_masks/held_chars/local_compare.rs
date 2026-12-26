//! Local CHAR converted and compared with a CHAR literal (FB15148-FB15155).

use crate::tests::Case;

pub(in crate::tests) const HELD_CHARS_LOCAL_COMPARE: &[Case] = &[
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15148,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 20 68 2c be 59 00 00 28 61 21 80 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15148
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15149,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 20 68 2c 28 61 21 80 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB15149
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15150,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 20 be 59 00 00 28 61 21 80 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB15150
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15151,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 20 28 61 21 80 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB15151
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15152,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 20 00 61 00 00 68 2c be 59 00 00 28 61 21 80 41 62 00 00 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB15152
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15153,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 20 00 61 00 00 68 2c be 59 00 00 28 61 21 80 41 62 00 00 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB15153
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15154,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 20 be 59 00 00 28 61 21 80 41 62 00 00 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB15154
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15155,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 20 be 59 00 00 28 61 21 80 41 62 00 00 00 62 00 00 ff b8 00 06 30 03 00 01 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 16 00 00 00 03 01 02 01 05 01 05 02 05 02 05 04 15 1b 3b 11 04 02 05 01 05 02 00",
        declarations: r#"
VAR_INPUT
  kc : CHAR ;	
  kb : BYTE ;	
  kj : INT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kn : INT ;	
END_VAR
VAR
  sn : INT ;	
  inst : FB 15131;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB15155
VAR_INPUT
  kc : CHAR;
  kb : BYTE;
  kj : INT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kn : INT;
END_VAR
VAR
  sn : INT;
  inst : FB15131;
END_VAR
BEGIN
  ko := CHAR_TO_INT(kc);
  IF kc = 'a' THEN
    kn := 1;
  END_IF;
END_FUNCTION_BLOCK
"#,
    },
];
