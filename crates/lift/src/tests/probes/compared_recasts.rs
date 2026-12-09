//! Scl_SetOKFlag in a comparison: the copy of the flag right after an
//! operand's load is that operand's conversion without code, also where the
//! other operand stays in ACCU1 from its store (tw := wv; IF tw =
//! INT_TO_WORD(ix)), and a folded function whose operand the compiler folds
//! away entirely is refused (tw := SHR(IN := 16#1, N := 3) OR wv). Generated
//! by gen_tests.py from oracle runs lift542, lift543, lift544.

use crate::tests::Case;

pub(in crate::tests) const COMPARED_RECASTS: &[Case] = &[
    // The source writes `IF tw = INT_TO_WORD(ix) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13145,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 68 2c 7e 62 00 00 70 02 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13145 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF tw = INT_TO_WORD(ix) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF INT_TO_WORD(ix) = tw THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13146,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 68 2c 7e 62 00 00 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13146 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF INT_TO_WORD(ix) = tw THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF WORD_TO_INT(wv) < ix THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13147,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 06 68 2c fb c2 00 02 21 40 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13147 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF WORD_TO_INT(wv) < ix THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF ix > WORD_TO_INT(wv) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13148,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 06 68 2c fb c2 00 02 70 02 21 20 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13148 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF ix > WORD_TO_INT(wv) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF tx = DINT_TO_DWORD(dv) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13149,
        code: "68 1d 68 2c 41 61 00 14 fb c3 00 04 68 2c 7e 63 00 10 70 02 39 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13149 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF tx = DINT_TO_DWORD(dv) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF DINT_TO_DWORD(dv) <> tx THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13150,
        code: "68 1d 68 2c 41 61 00 14 fb c3 00 04 68 2c 7e 63 00 10 39 60 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13150 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF DINT_TO_DWORD(dv) <> tx THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF tw = INT_TO_WORD(ix + 1) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13151,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 68 1c 00 61 00 14 68 2c 7e 62 00 00 70 02 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13151 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF tw = INT_TO_WORD(ix + 1) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF tw <> INT_TO_WORD(ix) OR wv = INT_TO_WORD(ti) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13152,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 68 2c 7e 62 00 00 70 02 21 60 7e 62 00 04 41 62 00 14 00 61 00 14 68 2c fb c2 00 06 70 02 21 80 01 62 00 14 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13152 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF tw <> INT_TO_WORD(ix) OR wv = INT_TO_WORD(ti) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF tw = INT_TO_WORD(ix) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13153,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 06 7e 66 00 00 fb c2 00 02 68 2c 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13153 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tw := wv;
  IF tw = INT_TO_WORD(ix) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF ti = WORD_TO_INT(wv) THEN tr := 1.0; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13154,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 7e 66 00 04 fb c2 00 06 68 2c 21 80 ff b8 00 07 38 01 3f 80 00 00 7e 67 00 0a 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13154 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  ti := ix;
  IF ti = WORD_TO_INT(wv) THEN
    tr := 1.0;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF INT_TO_WORD(ix) = tw THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13155,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 06 7e 66 00 00 fb c2 00 02 68 2c 7e 62 00 00 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13155 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tw := wv;
  IF INT_TO_WORD(ix) = tw THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF tx <> DINT_TO_DWORD(td) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13156,
        code: "68 1d 68 2c 41 61 00 14 fb c3 00 04 7e 67 00 10 68 2c 7e 63 00 06 68 2c 39 60 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13156 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tx := DINT_TO_DWORD(dv);
  IF tx <> DINT_TO_DWORD(td) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF ti < WORD_TO_INT(wv) THEN tr := 1.0; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13157,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 30 03 00 02 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 66 00 04 fb c2 00 06 68 1c 00 61 00 14 68 2c 21 40 ff b8 00 07 38 01 3f 80 00 00 7e 67 00 0a 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13157 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  ti := ix + 2;
  IF ti < WORD_TO_INT(wv) THEN
    tr := 1.0;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF tw = INT_TO_WORD(ix + 1) THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13158,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 06 7e 66 00 00 fb c2 00 02 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 68 1c 00 61 00 14 68 2c 7e 62 00 00 70 02 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13158 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tw := wv;
  IF tw = INT_TO_WORD(ix + 1) THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
    // The source writes `IF WORD_TO_INT(tw) = ix THEN ti := 1; END_IF;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 13159,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 06 7e 66 00 00 68 2c fb c2 00 02 21 80 ff b8 00 06 30 03 00 01 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC13159 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tw := wv;
  IF WORD_TO_INT(tw) = ix THEN
    ti := 1;
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const FOLDED_AWAY: &[Case] = &[
    Case {
        number: 13160,
        code: "68 1d 68 2c 41 61 00 14 68 2c fb c2 00 06 7e 66 00 00 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC13160 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tw := SHR(IN := 16#1, N := 3) OR wv;
  td := td + 1;
END_FUNCTION
"#,
    },
    Case {
        number: 13161,
        code: "68 1d 68 2c 41 61 00 14 68 2c 7e 63 00 10 7e 67 00 10 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC13161 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  tx := tx XOR SHR(IN := DW#16#1, N := 3);
  td := td + 1;
END_FUNCTION
"#,
    },
    Case {
        number: 13162,
        code: "68 1d 68 2c 41 61 00 14 68 2c 68 2c fb c2 00 02 7e 66 00 04 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC13162 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  ti := ix + WORD_TO_INT(SHR(IN := 16#1, N := 3));
  td := td + 1;
END_FUNCTION
"#,
    },
    Case {
        number: 13163,
        code: "68 1d 68 2c 41 61 00 14 fb c2 00 02 30 03 00 02 21 20 ff b8 00 09 00 61 00 14 68 2c fb c2 00 06 7e 66 00 00 7e 63 00 06 38 03 00 00 00 01 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 14 7e 67 00 06 68 1c 00 61 00 14 68 2c 65 00",
        ssb: "01 00 00 14 00 00 00 05 01 07 01 04 01 04 05 02 05 05 05 07 05 08 05 03 05 06 05 00",
        declarations: r#"
VAR_INPUT
  ix : INT ;	
  dv : DINT ;	
  wv : WORD ;	
END_VAR
VAR_TEMP
  tw : WORD ;	
  tb : BYTE ;	
  ti : INT ;	
  td : DINT ;	
  tr : REAL ;	
  tc : CHAR ;	
  tx : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC13163 : VOID
VAR_INPUT
  ix : INT;
  dv : DINT;
  wv : WORD;
END_VAR
VAR_TEMP
  tw : WORD;
  tb : BYTE;
  ti : INT;
  td : DINT;
  tr : REAL;
  tc : CHAR;
  tx : DWORD;
END_VAR
BEGIN
  IF ix > 2 THEN
    tw := wv OR SHR(IN := 16#1, N := 3);
  END_IF;
  td := td + 1;
END_FUNCTION
"#,
    },
];
