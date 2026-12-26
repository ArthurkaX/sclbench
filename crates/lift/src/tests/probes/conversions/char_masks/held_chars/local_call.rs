//! Local CHAR converted and passed to a callee (FB15140-FB15147).

use crate::tests::Case;

pub(in crate::tests) const HELD_CHARS_LOCAL_CALL: &[Case] = &[
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15140,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 40 68 2c be 5a 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15140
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15141,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 40 68 2c be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15141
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15142,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 40 be 5a 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15142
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15143,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 00 be 5e 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15143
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15144,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 40 00 61 00 00 68 2c be 5a 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15144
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15145,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 40 00 61 00 00 68 2c be 5a 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15145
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15146,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 40 be 5a 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15146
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15147,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 00 be 5e 00 40 be 5a 00 40 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15147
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
  sn := CHAR_TO_INT(kc);
  inst(a := sn);
END_FUNCTION_BLOCK
"#,
    },
];
