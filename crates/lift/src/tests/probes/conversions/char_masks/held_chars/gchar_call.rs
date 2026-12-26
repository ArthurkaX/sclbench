//! Global DB CHAR converted, passed to a callee and read back (FB15132-FB15139).

use crate::tests::Case;

pub(in crate::tests) const HELD_CHARS_GCHAR_CALL: &[Case] = &[
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15132,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 68 2c be 5a 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15132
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15133,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 68 2c be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15133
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15134,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 be 5a 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15134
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15135,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15135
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15136,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 00 61 00 00 68 2c be 5a 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15136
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15137,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 00 61 00 00 68 2c be 5a 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15137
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15138,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 be 5a 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15138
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15139,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 00 be 5e 00 20 be 5a 00 20 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 be 5a 00 60 be 5e 00 20 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15139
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
  ko := CHAR_TO_INT(DB15130.gchar);
  inst(a := ko);
  ko := inst.o;
END_FUNCTION_BLOCK
"#,
    },
];
