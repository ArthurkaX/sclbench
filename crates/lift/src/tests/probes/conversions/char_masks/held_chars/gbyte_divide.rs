//! Global DB BYTE or converted CHAR used in a division (FB15172-FB15179).

use crate::tests::Case;

pub(in crate::tests) const HELD_CHARS_GBYTE_DIVIDE: &[Case] = &[
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15172,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff 68 2c be 5e 00 20 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15172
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
  ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15173,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff 68 2c be 5e 00 20 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15173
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
  ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT; ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15174,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff be 5e 00 20 30 03 00 0a be 5a 00 10 60 00 be 5e 00 30 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15174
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
  ko := BYTE_TO_INT(DB15130.gbyte);
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT; ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15175,
        code: "68 1d 68 2c 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff be 5e 00 20 30 03 00 0a be 5a 00 10 60 00 be 5e 00 30 68 2c 65 00",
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
        source: r#"FUNCTION_BLOCK FB15175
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
  ko := BYTE_TO_INT(DB15130.gbyte);
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15176,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff 7e 65 00 01 00 61 00 00 68 2c 7e 61 00 01 be 5e 00 20 68 1c 00 61 00 00 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15176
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
  ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15177,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff 7e 65 00 01 00 61 00 00 68 2c 7e 61 00 01 be 5e 00 20 68 1c 00 61 00 00 68 2c 30 03 00 0a be 5a 00 10 60 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 be 5e 00 30 68 1c 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15177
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
  ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15178,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff 7e 65 00 01 7e 61 00 01 be 5e 00 20 30 03 00 0a be 5a 00 10 60 00 be 5e 00 30 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15178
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
  ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kc : CHAR; kb : BYTE; kj : INT; ko : INT; kn : INT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15179,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb 78 3b 1a 7e 41 00 01 68 36 00 00 00 ff 7e 65 00 01 7e 61 00 01 be 5e 00 20 30 03 00 0a be 5a 00 10 60 00 be 5e 00 30 00 61 00 00 68 2c 65 00",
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
FUNCTION_BLOCK FB15179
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
  ko := CHAR_TO_INT(BYTE_TO_CHAR(DB15130.gbyte));
  kn := 10 / kj;
END_FUNCTION_BLOCK
"#,
    },
];
