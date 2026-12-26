//! Scl_CreateDebugInfo keeps a zero dividend of an INT MOD after a computed
//! operand it spills, `/I; L 0; TAK; T LW 2; TAK; L #kc; ITD; TAK; ITD; TAK;
//! MOD` for `(255 / kb) + (0 MOD kc)`; without it SCL folds the MOD. Generated
//! by gen_tests.py from oracle runs lift695, lift696.

use crate::tests::Case;

pub(in crate::tests) const SPILLED_ZERO_REMAINDERS: &[Case] = &[
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (255 / kb) + (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15399,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 ff fb c2 00 02 60 00 30 03 00 00 70 02 7e 66 00 02 70 02 fb c2 00 04 68 1e 70 02 68 1e 70 02 60 01 7e 62 00 02 79 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15399 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 255 / kb + 0 MOD kc;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (255 / kb) + (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15400,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 ff fb c2 00 02 60 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC15400 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 255 / kb;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (255 / kb) + (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15401,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 ff fb c2 00 02 60 00 7e 66 00 02 30 03 00 00 fb c2 00 04 68 1e 70 02 68 1e 70 02 60 01 7e 66 00 04 7e 62 00 02 7e 62 00 04 79 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15401 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 255 / kb + 0 MOD kc;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (255 / kb) + (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15402,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 ff fb c2 00 02 60 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC15402 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 255 / kb;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (kb * 3) - (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15403,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 30 03 00 03 60 04 30 03 00 00 70 02 7e 66 00 02 70 02 fb c2 00 04 68 1e 70 02 68 1e 70 02 60 01 7e 62 00 02 70 02 59 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15403 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := kb * 3 - 0 MOD kc;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (kb * 3) - (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15404,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 02 30 03 00 03 60 04 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC15404 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := kb * 3;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (kb * 3) - (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15405,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 30 03 00 03 60 04 7e 66 00 02 30 03 00 00 fb c2 00 04 68 1e 70 02 68 1e 70 02 60 01 7e 66 00 04 7e 62 00 02 7e 62 00 04 59 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15405 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := kb * 3 - 0 MOD kc;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (kb * 3) - (0 MOD kc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15406,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 30 03 00 03 60 04 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC15406 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := kb * 3;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (0 MOD kc) + (255 / kb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15411,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c2 00 04 68 1e 70 02 68 1e 70 02 60 01 30 03 00 ff 70 02 7e 66 00 02 70 02 fb c2 00 02 60 00 7e 62 00 02 79 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15411 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 0 MOD kc + 255 / kb;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (0 MOD kc) + (255 / kb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15412,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 ff fb c2 00 02 60 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC15412 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 255 / kb;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (0 MOD kc) + (255 / kb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15413,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 00 fb c2 00 04 68 1e 70 02 68 1e 70 02 60 01 7e 66 00 02 30 03 00 ff fb c2 00 02 60 00 7e 66 00 04 7e 62 00 02 7e 62 00 04 79 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15413 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 0 MOD kc + 255 / kb;
END_FUNCTION
"#,
    },
    // The source writes `kb : INT; kc : INT; kda : DINT; kdc : DINT; ko : INT; kd : DINT; ko := (0 MOD kc) + (255 / kb);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15414,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 ff fb c2 00 02 60 00 fb c6 00 0a 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 0c 00 00 00 05 01 05 01 07 01 07 01 05 02 07 02 00",
        declarations: r#"
VAR_INPUT
  kb : INT ;	
  kc : INT ;	
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  ko : INT ;	
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC15414 : VOID
VAR_INPUT
  kb : INT;
  kc : INT;
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  ko : INT;
  kd : DINT;
END_VAR
BEGIN
  ko := 255 / kb;
END_FUNCTION
"#,
    },
    // The source writes `kda : DINT; kdc : DINT; kd := (DINT#255 / kda) + (0 MOD kdc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15480,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 ff fb c3 00 02 60 0e 38 03 00 00 00 00 70 02 7e 67 00 02 70 02 fb c3 00 04 60 01 7e 63 00 02 60 0d fb c7 00 06 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 07 01 07 02 00",
        declarations: r#"
VAR_INPUT
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15480 : VOID
VAR_INPUT
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  kd : DINT;
END_VAR
BEGIN
  kd := 255 / kda + 0 MOD kdc;
END_FUNCTION
"#,
    },
    // The source writes `kda : DINT; kdc : DINT; kd := (DINT#255 / kda) + (0 MOD kdc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15481,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 00 00 ff fb c3 00 02 60 0e fb c7 00 06 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 07 01 07 02 00",
        declarations: r#"
VAR_INPUT
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  kd : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC15481 : VOID
VAR_INPUT
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  kd : DINT;
END_VAR
BEGIN
  kd := 255 / kda;
END_FUNCTION
"#,
    },
    // The source writes `kda : DINT; kdc : DINT; kd := (DINT#255 / kda) + (0 MOD kdc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15482,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 03 00 00 00 ff fb c3 00 02 60 0e 7e 67 00 02 38 03 00 00 00 00 fb c3 00 04 60 01 7e 67 00 06 7e 63 00 02 7e 63 00 06 60 0d fb c7 00 06 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 07 01 07 02 00",
        declarations: r#"
VAR_INPUT
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC15482 : VOID
VAR_INPUT
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  kd : DINT;
END_VAR
BEGIN
  kd := 255 / kda + 0 MOD kdc;
END_FUNCTION
"#,
    },
    // The source writes `kda : DINT; kdc : DINT; kd := (DINT#255 / kda) + (0 MOD kdc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 15483,
        code: "68 1d 68 2c 68 1d 41 61 00 00 38 03 00 00 00 ff fb c3 00 02 60 0e fb c7 00 06 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 07 01 07 02 00",
        declarations: r#"
VAR_INPUT
  kda : DINT ;	
  kdc : DINT ;	
END_VAR
VAR_OUTPUT
  kd : DINT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC15483 : VOID
VAR_INPUT
  kda : DINT;
  kdc : DINT;
END_VAR
VAR_OUTPUT
  kd : DINT;
END_VAR
BEGIN
  kd := 255 / kda;
END_FUNCTION
"#,
    },
];
