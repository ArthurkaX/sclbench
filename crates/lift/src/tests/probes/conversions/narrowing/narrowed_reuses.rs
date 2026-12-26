//! A narrowing's store leaves the whole value in ACCU1, and the next statement
//! goes on with it, `L #dv; T #nv; L #kv; +D` for `nv := DINT_TO_INT(dv); dv
//! := (kv + dv) - dv`, `L #dw; T #wn; L #wv; OD` for DWORD_TO_WORD. Generated
//! by gen_tests.py from oracle runs lift661.

use crate::tests::Case;

pub(in crate::tests) const NARROWED_REUSES: &[Case] = &[
    // The source writes `dv := (kv + dv) - dv;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14151,
        code: "68 1d 68 2c 41 61 00 14 7e 63 00 00 7e 66 00 08 fb c3 00 02 60 0d 7e 63 00 00 60 09 7e 67 00 00 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 07 01 06 01 05 01 05 01 07 05 06 05 05 05 04 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  kv : DINT ;	
  wv : DWORD ;	
  ka : INT ;	
  inc : INT ;	
END_VAR
VAR_TEMP
  dv : DINT ;	
  dw : DWORD ;	
  nv : INT ;	
  wn : WORD ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC14151 : VOID
VAR_INPUT
  kv : DINT;
  wv : DWORD;
  ka : INT;
  inc : INT;
END_VAR
VAR_TEMP
  dv : DINT;
  dw : DWORD;
  nv : INT;
  wn : WORD;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  nv := DINT_TO_INT(dv);
  dv := dv + kv - dv;
END_FUNCTION
"#,
    },
    // The source writes `dv := (kv + dv) - dv;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14152,
        code: "68 1d 68 2c 68 1d 41 61 00 14 7e 63 00 00 7e 66 00 08 fb c3 00 02 7e 63 00 00 60 0d 7e 67 00 16 7e 63 00 16 7e 63 00 00 60 09 7e 67 00 00 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 07 01 06 01 05 01 05 01 07 05 06 05 05 05 04 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  kv : DINT ;	
  wv : DWORD ;	
  ka : INT ;	
  inc : INT ;	
END_VAR
VAR_TEMP
  dv : DINT ;	
  dw : DWORD ;	
  nv : INT ;	
  wn : WORD ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC14152 : VOID
VAR_INPUT
  kv : DINT;
  wv : DWORD;
  ka : INT;
  inc : INT;
END_VAR
VAR_TEMP
  dv : DINT;
  dw : DWORD;
  nv : INT;
  wn : WORD;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  nv := DINT_TO_INT(dv);
  dv := kv + dv - dv;
END_FUNCTION
"#,
    },
    // The source writes `dv := (kv + dv) - dv;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14153,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 60 be 5e 00 a0 be 5b 00 00 60 0d be 5b 00 60 60 09 be 5f 00 60 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 07 01 06 01 05 01 05 01 07 04 06 04 05 04 04 04 10 04 01 01 00 04 00 05 04",
        declarations: r#"
VAR_INPUT
  kv : DINT ;	
  wv : DWORD ;	
  ka : INT ;	
  inc : INT ;	
END_VAR
VAR
  dv : DINT ;	
  dw : DWORD ;	
  nv : INT ;	
  wn : WORD ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB14153
VAR_INPUT
  kv : DINT;
  wv : DWORD;
  ka : INT;
  inc : INT;
END_VAR
VAR
  dv : DINT;
  dw : DWORD;
  nv : INT;
  wn : WORD;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  nv := DINT_TO_INT(dv);
  dv := dv + kv - dv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `dv := (kv + dv) - dv;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14154,
        code: "68 1d 68 2c 68 1d 41 61 00 00 be 5b 00 60 be 5e 00 a0 be 5b 00 00 be 5b 00 60 60 0d 7e 67 00 02 7e 63 00 02 be 5b 00 60 60 09 be 5f 00 60 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 07 01 06 01 05 01 05 01 07 04 06 04 05 04 04 04 10 04 01 01 00 04 00 05 04",
        declarations: r#"
VAR_INPUT
  kv : DINT ;	
  wv : DWORD ;	
  ka : INT ;	
  inc : INT ;	
END_VAR
VAR
  dv : DINT ;	
  dw : DWORD ;	
  nv : INT ;	
  wn : WORD ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB14154
VAR_INPUT
  kv : DINT;
  wv : DWORD;
  ka : INT;
  inc : INT;
END_VAR
VAR
  dv : DINT;
  dw : DWORD;
  nv : INT;
  wn : WORD;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  nv := DINT_TO_INT(dv);
  dv := kv + dv - dv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `dw := (wv OR dw) XOR wv;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14155,
        code: "68 1d 68 2c 41 61 00 14 7e 63 00 04 7e 66 00 0a fb c3 00 04 68 47 fb c3 00 04 68 57 7e 67 00 04 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 07 01 06 01 05 01 05 01 07 05 06 05 05 05 04 05 10 05 01 01 00 04 00 05 05",
        declarations: r#"
VAR_INPUT
  kv : DINT ;	
  wv : DWORD ;	
  ka : INT ;	
  inc : INT ;	
END_VAR
VAR_TEMP
  dv : DINT ;	
  dw : DWORD ;	
  nv : INT ;	
  wn : WORD ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION FC14155 : VOID
VAR_INPUT
  kv : DINT;
  wv : DWORD;
  ka : INT;
  inc : INT;
END_VAR
VAR_TEMP
  dv : DINT;
  dw : DWORD;
  nv : INT;
  wn : WORD;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  wn := DWORD_TO_WORD(dw);
  dw := (dw OR wv) XOR wv;
END_FUNCTION
"#,
    },
    // The source writes `dw := (wv OR dw) XOR wv;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 14156,
        code: "68 1d 68 2c 41 61 00 00 be 5b 00 80 be 5e 00 b0 be 5b 00 20 68 47 be 5b 00 20 68 57 be 5f 00 80 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 07 01 06 01 05 01 05 01 07 04 06 04 05 04 04 04 10 04 01 01 00 04 00 05 04",
        declarations: r#"
VAR_INPUT
  kv : DINT ;	
  wv : DWORD ;	
  ka : INT ;	
  inc : INT ;	
END_VAR
VAR
  dv : DINT ;	
  dw : DWORD ;	
  nv : INT ;	
  wn : WORD ;	
  arrv : ARRAY  [1 .. 4 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB14156
VAR_INPUT
  kv : DINT;
  wv : DWORD;
  ka : INT;
  inc : INT;
END_VAR
VAR
  dv : DINT;
  dw : DWORD;
  nv : INT;
  wn : WORD;
  arrv : ARRAY[1..4] OF INT;
END_VAR
BEGIN
  wn := DWORD_TO_WORD(dw);
  dw := (dw OR wv) XOR wv;
END_FUNCTION_BLOCK
"#,
    },
];
