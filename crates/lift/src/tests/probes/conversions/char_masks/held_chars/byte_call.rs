//! Local BYTE or converted CHAR passed through a callee division (FB15164-FB15171).

use crate::tests::Case;

pub(in crate::tests) const HELD_CHARS_BYTE_CALL: &[Case] = &[
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15164,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 08 68 36 00 00 00 ff 68 2c be 5e 00 40 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15164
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
  sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15165,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 08 68 36 00 00 00 ff 68 2c be 5e 00 40 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15165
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
  sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT; sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15166,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 08 68 36 00 00 00 ff be 5e 00 40 30 03 00 0a be 5a 00 10 60 00 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15166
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
  sn := BYTE_TO_INT(kb);
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT; sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15167,
        code: "68 1d 68 2c 41 61 00 00 be 59 00 08 68 36 00 00 00 ff be 5e 00 40 30 03 00 0a be 5a 00 10 60 00 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15167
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
  sn := BYTE_TO_INT(kb);
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15168,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 08 68 36 00 00 00 ff 7e 65 00 01 00 61 00 00 68 2c 7e 61 00 01 be 5e 00 40 68 1c 00 61 00 00 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 66 00 02 7e 62 00 02 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15168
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
  sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15169,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 08 68 36 00 00 00 ff 7e 65 00 01 00 61 00 00 68 2c 7e 61 00 01 be 5e 00 40 68 1c 00 61 00 00 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 66 00 02 7e 62 00 02 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15169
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
  sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15170,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 08 68 36 00 00 00 ff 7e 65 00 01 7e 61 00 01 be 5e 00 40 30 03 00 0a be 5a 00 10 60 00 7e 66 00 02 7e 62 00 02 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15170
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
  sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15171,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 59 00 08 68 36 00 00 00 ff 7e 65 00 01 7e 61 00 01 be 5e 00 40 30 03 00 0a be 5a 00 10 60 00 7e 66 00 02 7e 62 00 02 be 5e 00 50 fe 0a 00 50 fb 72 3b 1b fe 0a ff b0 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15171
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
  sn := CHAR_TO_INT(BYTE_TO_CHAR(kb));
  inst(a := 10 / kj);
END_FUNCTION_BLOCK
"#,
    },
];
