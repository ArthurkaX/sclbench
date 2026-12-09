//! A constant a variable holds is printed as the variable, which is the code
//! without Scl_CreateDebugInfo (`o := 0; f(a := o / t)` is `L 0; T #o; L #t;
//! /I`, oracle lift437 FB10274) but not always with it: where the compiler
//! took the value from ACCU1 with no instruction and no `TAK` ever moved it,
//! only the literal fits, and the variable would be an `L` the code has not.
//! `kv := 5; kr := 5 * ky` is `L 5; T #kv; L #ky; *I` (the probe's FB18759,
//! its n twin FB18760 the same bytes), as `DINT#70000 - ky` (FB18693), `ky *
//! 2.5` (FB18769), `DINT#70000 + DWORD_TO_DINT(kys)` (FC18627), `W#16#F0 AND
//! INT_TO_BCD_WORD(kyc)` (FB18895) and `DINT_TO_DWORD(kys) AND DW#16#F0F0`
//! (FB18903) are; a value a `TAK` put in ACCU1 is the variable, `kv * ky`
//! (FB18755), `DINT_TO_REAL(kyc) + kv` (FB18635), `kv + INT_TO_DINT(kyc)`
//! (FC18621), and a held constant beside another literal keeps its name, `kv +
//! 7` (FB18632), `kv = 7` (FC18954), `kv + 2.5` (FC18646), `kv + (ky + kz)`
//! (FB18648), as SCL folds an operation of two constants into one. Generated
//! by gen_tests.py from oracle runs lift800, lift801, lift802.

use crate::tests::Case;

pub(in crate::tests) const HELD_CONSTANT_LITERAL: &[Case] = &[
    Case {
        number: 18759,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 05 be 5e 00 20 be 5a 00 00 60 04 be 5e 00 10 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 05 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ky : INT ;	
END_VAR
VAR_OUTPUT
  kr : INT ;	
  kv : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18759
VAR_INPUT
  ky : INT;
END_VAR
VAR_OUTPUT
  kr : INT;
  kv : INT;
END_VAR
BEGIN
  kv := 5;
  kr := 5 * ky;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 18760,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 05 be 5e 00 20 be 5a 00 00 60 04 be 5e 00 10 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 05 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ky : INT ;	
END_VAR
VAR_OUTPUT
  kr : INT ;	
  kv : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18760
VAR_INPUT
  ky : INT;
END_VAR
VAR_OUTPUT
  kr : INT;
  kv : INT;
END_VAR
BEGIN
  kv := 5;
  kr := 5 * ky;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kv := DINT#70000; kr := DINT#70000 - ky;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18693,
        code: "68 1d 68 2c 41 61 00 00 38 03 00 01 11 70 be 5f 00 40 be 5b 00 00 60 09 be 5f 00 20 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 07 02 07 04 00",
        declarations: r#"
VAR_INPUT
  ky : DINT ;	
END_VAR
VAR_OUTPUT
  kr : DINT ;	
END_VAR
VAR
  kv : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18693
VAR_INPUT
  ky : DINT;
END_VAR
VAR_OUTPUT
  kr : DINT;
END_VAR
VAR
  kv : DINT;
END_VAR
BEGIN
  kv := 70000;
  kr := 70000 - ky;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kr := ky * 2.5;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18769,
        code: "68 1d 68 2c 41 61 00 00 38 01 40 20 00 00 be 5f 00 40 be 5b 00 00 60 07 be 5f 00 20 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 08 01 08 02 08 04 00",
        declarations: r#"
VAR_INPUT
  ky : REAL ;	
END_VAR
VAR_OUTPUT
  kr : REAL ;	
END_VAR
VAR
  kv : REAL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18769
VAR_INPUT
  ky : REAL;
END_VAR
VAR_OUTPUT
  kr : REAL;
END_VAR
VAR
  kv : REAL;
END_VAR
BEGIN
  kv := 2.5;
  kr := 2.5 * ky;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 18633,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 05 be 5e 00 20 be 5a 00 00 70 02 79 00 be 5e 00 10 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 04 01 05 02 05 04 00",
        declarations: r#"
VAR_INPUT
  kys : WORD ;	
END_VAR
VAR_OUTPUT
  kr : INT ;	
END_VAR
VAR
  kv : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB18633
VAR_INPUT
  kys : WORD;
END_VAR
VAR_OUTPUT
  kr : INT;
END_VAR
VAR
  kv : INT;
END_VAR
BEGIN
  kv := 5;
  kr := WORD_TO_INT(kys) + kv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kv := DINT#70000; kr := DINT#70000 + DWORD_TO_DINT(kys);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18627,
        code: "68 1d 68 2c 41 61 00 04 38 03 00 01 11 70 7e 67 00 00 fb c3 00 02 60 0d fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 06 01 07 02 07 05 00",
        declarations: r#"
VAR_INPUT
  kys : DWORD ;	
END_VAR
VAR_OUTPUT
  kr : DINT ;	
END_VAR
VAR_TEMP
  kv : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC18627 : VOID
VAR_INPUT
  kys : DWORD;
END_VAR
VAR_OUTPUT
  kr : DINT;
END_VAR
VAR_TEMP
  kv : DINT;
END_VAR
BEGIN
  kv := 70000;
  kr := 70000 + DWORD_TO_DINT(kys);
END_FUNCTION
"#,
    },
    // The source writes `kv := DINT#70000; kr := DINT#70000 + INT_TO_DINT(kyc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18629,
        code: "68 1d 68 2c 41 61 00 04 38 03 00 01 11 70 7e 67 00 00 fb c2 00 02 68 1e 60 0d fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 07 02 07 05 00",
        declarations: r#"
VAR_INPUT
  kyc : INT ;	
END_VAR
VAR_OUTPUT
  kr : DINT ;	
END_VAR
VAR_TEMP
  kv : DINT ;	
END_VAR
"#,
        source: r#"FUNCTION FC18629 : VOID
VAR_INPUT
  kyc : INT;
END_VAR
VAR_OUTPUT
  kr : DINT;
END_VAR
VAR_TEMP
  kv : DINT;
END_VAR
BEGIN
  kv := 70000;
  kr := 70000 + INT_TO_DINT(kyc);
END_FUNCTION
"#,
    },
    Case {
        number: 18895,
        code: "68 1d 68 2c 41 61 00 00 30 07 00 f0 be 5e 00 20 be 5a 00 00 68 08 41 00 be 5e 00 10 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 04 02 04 02 00",
        declarations: r#"
VAR_INPUT
  kyc : INT ;	
END_VAR
VAR_OUTPUT
  kr : WORD ;	
  kv : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18895
VAR_INPUT
  kyc : INT;
END_VAR
VAR_OUTPUT
  kr : WORD;
  kv : WORD;
END_VAR
BEGIN
  kv := W#16#F0;
  kr := W#16#F0 AND INT_TO_BCD_WORD(kyc);
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kr := DINT_TO_DWORD(kys) AND DW#16#F0F0;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18903,
        code: "68 1d 68 2c 41 61 00 00 38 07 00 00 f0 f0 be 5f 00 40 be 5b 00 00 68 37 be 5f 00 20 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 06 02 06 04 00",
        declarations: r#"
VAR_INPUT
  kys : DINT ;	
END_VAR
VAR_OUTPUT
  kr : DWORD ;	
END_VAR
VAR
  kv : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18903
VAR_INPUT
  kys : DINT;
END_VAR
VAR_OUTPUT
  kr : DWORD;
END_VAR
VAR
  kv : DWORD;
END_VAR
BEGIN
  kv := DW#16#F0F0;
  kr := DW#16#F0F0 AND DINT_TO_DWORD(kys);
END_FUNCTION_BLOCK
"#,
    },
];

pub(in crate::tests) const HELD_CONSTANT_NAMED: &[Case] = &[
    Case {
        number: 18755,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 05 be 5e 00 20 be 5a 00 20 be 5a 00 00 60 04 be 5e 00 10 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 05 02 05 02 00",
        declarations: r#"
VAR_INPUT
  ky : INT ;	
END_VAR
VAR_OUTPUT
  kr : INT ;	
  kv : INT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB18755
VAR_INPUT
  ky : INT;
END_VAR
VAR_OUTPUT
  kr : INT;
  kv : INT;
END_VAR
BEGIN
  kv := 5;
  kr := kv * ky;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 18635,
        code: "68 1d 68 2c 41 61 00 00 38 01 40 20 00 00 be 5f 00 40 be 5b 00 00 68 06 70 02 60 0f be 5f 00 20 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 07 01 08 02 08 04 00",
        declarations: r#"
VAR_INPUT
  kyc : DINT ;	
END_VAR
VAR_OUTPUT
  kr : REAL ;	
END_VAR
VAR
  kv : REAL ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION_BLOCK FB18635
VAR_INPUT
  kyc : DINT;
END_VAR
VAR_OUTPUT
  kr : REAL;
END_VAR
VAR
  kv : REAL;
END_VAR
BEGIN
  kv := 2.5;
  kr := DINT_TO_REAL(kyc) + kv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `kv := DINT#70000; kr := kv + INT_TO_DINT(kyc);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18621,
        code: "68 1d 68 2c 41 61 00 04 38 03 00 01 11 70 7e 67 00 00 fb c2 00 02 68 1e 70 02 60 0d fb c7 00 04 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 05 01 07 02 07 05 00",
        declarations: r#"
VAR_INPUT
  kyc : INT ;	
END_VAR
VAR_OUTPUT
  kr : DINT ;	
END_VAR
VAR_TEMP
  kv : DINT ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC18621 : VOID
VAR_INPUT
  kyc : INT;
END_VAR
VAR_OUTPUT
  kr : DINT;
END_VAR
VAR_TEMP
  kv : DINT;
END_VAR
BEGIN
  kv := 70000;
  kr := INT_TO_DINT(kyc) + kv;
END_FUNCTION
"#,
    },
    Case {
        number: 18632,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 05 be 5e 00 10 30 03 00 07 79 00 be 5e 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 02 05 04 00",
        declarations: r#"
VAR_OUTPUT
  kr : INT ;	
END_VAR
VAR
  kv : INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18632
VAR_OUTPUT
  kr : INT;
END_VAR
VAR
  kv : INT;
END_VAR
BEGIN
  kv := 5;
  kr := kv + 7;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 18954,
        code: "68 1d 68 2c 41 61 00 02 30 03 00 05 7e 66 00 00 30 03 00 07 21 80 fb 92 00 02 00 61 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 01 02 05 05 00",
        declarations: r#"
VAR_OUTPUT
  kb : BOOL ;	
END_VAR
VAR_TEMP
  kv : INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC18954 : VOID
VAR_OUTPUT
  kb : BOOL;
END_VAR
VAR_TEMP
  kv : INT;
END_VAR
BEGIN
  kv := 5;
  kb := kv = 7;
END_FUNCTION
"#,
    },
    Case {
        number: 18646,
        code: "68 1d 68 2c 41 61 00 04 38 01 40 20 00 00 7e 67 00 00 68 2e 60 0f fb c7 00 02 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 08 02 08 05 00",
        declarations: r#"
VAR_OUTPUT
  kr : REAL ;	
END_VAR
VAR_TEMP
  kv : REAL ;	
END_VAR
"#,
        source: r#"FUNCTION FC18646 : VOID
VAR_OUTPUT
  kr : REAL;
END_VAR
VAR_TEMP
  kv : REAL;
END_VAR
BEGIN
  kv := 2.5;
  kr := kv + 2.5;
END_FUNCTION
"#,
    },
    // The source writes `kr := kv + (ky + kz);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 18648,
        code: "68 1d 68 2c 41 61 00 00 be 5a 00 40 68 0c be 5e 00 30 be 5a 00 00 be 5a 00 10 79 00 be 5a 00 30 79 00 be 5e 00 20 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 05 01 05 01 05 02 05 04 04 04 00",
        declarations: r#"
VAR_INPUT
  ky : INT ;	
  kz : INT ;	
END_VAR
VAR_OUTPUT
  kr : INT ;	
END_VAR
VAR
  kv : INT ;	
  kxs : WORD ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB18648
VAR_INPUT
  ky : INT;
  kz : INT;
END_VAR
VAR_OUTPUT
  kr : INT;
END_VAR
VAR
  kv : INT;
  kxs : WORD;
END_VAR
BEGIN
  kv := WORD_BCD_TO_INT(kxs);
  kr := ky + kz + kv;
END_FUNCTION_BLOCK
"#,
    },
];
