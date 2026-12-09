//! Blocks of the mega test project (a synthetic S7-SCL project compiled by
//! STEP 7, downloaded to PLCSIM and uploaded) whose lifted text compiled to
//! other code than the original in a recompile round, and hand-written cases of
//! its uploads (FC148: DINT_TO_DATE with no check stores the DINT as it is, `L
//! #days; L L#7; +D; T #d2`, Scl_SetOKFlag:='n', optimized, no debug info; the
//! upload keeps no names, so its source is the lifted text).
//!
//! FC156: `dnum := BLOCK_DB_TO_WORD(dbp); WORD_TO_BLOCK_DB(dnum).DW[idx] :=
//! W#16#BEEF` is `L #dbp; T #dnum; T LW 8; ..; OPN DB [LW 8]`; the lifter
//! folded the staged number to the formal and wrote `dbp.DW[idx]`, which
//! compiles to `OPN #dbp` with no staging. The variable holding the number is
//! the argument of WORD_TO_BLOCK_DB.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const MEGA_RECOMPILE_FCS: &[Case] = &[
    Case {
        number: 156,
        code: "68 1d 68 2c 41 62 00 06 fb ca 00 02 7e 66 00 00 7e 66 00 08 fb c2 00 04 68 1e 38 03 00 00 00 08 60 0a 30 07 be ef fb 68 00 08 70 02 fe 04 70 02 be 46 00 00 7e 62 00 00 7e 66 00 08 fb c2 00 04 68 1e 38 03 00 00 00 08 60 0a fb 69 00 08 fe 04 be 53 00 00 7e 67 00 02 7e 62 00 00 7e 66 00 08 fb c2 00 04 68 1e 38 03 00 00 00 08 60 0a 38 03 00 00 00 03 60 0d fb 68 00 08 fe 04 79 40 00 00 41 60 00 06 fb c2 00 06 7e 66 00 08 fb 69 00 08 41 52 00 01 fb c2 00 06 7e 66 00 08 fb c2 00 04 30 03 00 01 79 00 68 1e 38 03 00 00 00 08 60 0a 7e 63 00 02 fb 68 00 08 70 02 fe 04 70 02 be 47 00 00 30 07 00 0f 7e 66 00 08 7e 62 00 00 fb 69 00 08 7e 56 00 02 fb c2 00 06 7e 66 00 08 fb 68 00 08 7e 42 00 00 30 07 00 00 21 80 ff b8 00 08 30 03 00 00 fb c6 00 08 70 0b 00 06 7e 62 00 00 fb c6 00 08 68 1c 00 62 00 06 68 2c 65 00",
        ssb: "01 00 00 0e 00 00 00 19 01 05 01 04 01 05 06 04 05 06 05 01 05 00",
        declarations: "",
        source: r#"FUNCTION FC156 : INT
VAR_INPUT
  IN0 : BLOCK_DB;
  IN1 : INT;
  IN2 : WORD;
END_VAR
VAR_TEMP
  TEMP3 : WORD;
  TEMP4 : DWORD;
  TEMP5 : BOOL;
END_VAR
BEGIN
  TEMP3 := BLOCK_DB_TO_WORD(IN0);
  WORD_TO_BLOCK_DB(TEMP3).DW[IN1] := W#16#BEEF;
  TEMP4 := WORD_TO_BLOCK_DB(TEMP3).DD[IN1];
  TEMP5 := WORD_TO_BLOCK_DB(TEMP3).DX[IN1, 3];
  WORD_TO_BLOCK_DB(IN2).DX[1, 2] := TEMP5;
  WORD_TO_BLOCK_DB(IN2).DD[IN1 + 1] := TEMP4;
  WORD_TO_BLOCK_DB(W#16#F).DW[2] := TEMP3;
  IF WORD_TO_BLOCK_DB(IN2).DW[0] = W#16#0 THEN
    FC156 := 0;
  ELSE
    FC156 := WORD_TO_INT(TEMP3);
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 148,
        code: "68 1d 68 2c 41 61 00 04 fb c3 00 02 fb c7 00 08 fb c3 00 04 38 03 00 00 00 02 60 0a fb c7 00 0a fb c2 00 06 fb c7 00 0c fb c3 00 0c 38 03 00 00 00 07 60 0d fb c6 00 0e fb c3 00 04 38 07 00 00 00 00 39 a0 70 02 ff f8 00 03 68 07 7e 67 00 00 38 03 00 00 03 e8 60 0e fb c7 00 10 68 1c 00 61 00 04 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0b 01 07 01 09 01 07 02 0b 02 07 02 09 02 07 02 0a 05 00",
        declarations: r#"
VAR_INPUT
  IN0 : TIME;
  IN1 : DINT;
  IN2 : DATE;
END_VAR
VAR_OUTPUT
  OUT3 : DINT;
  OUT4 : TIME;
  OUT5 : DINT;
  OUT6 : DATE;
  OUT7 : DINT;
END_VAR
VAR_TEMP
  TEMP8 : TIME_OF_DAY;
END_VAR
"#,
        source: r#"FUNCTION FC148 : VOID
VAR_INPUT
  IN0 : TIME;
  IN1 : DINT;
  IN2 : DATE;
END_VAR
VAR_OUTPUT
  OUT3 : DINT;
  OUT4 : TIME;
  OUT5 : DINT;
  OUT6 : DATE;
  OUT7 : DINT;
END_VAR
VAR_TEMP
  TEMP8 : TIME_OF_DAY;
END_VAR
BEGIN
  OUT3 := TIME_TO_DINT(IN0);
  OUT4 := DINT_TO_TIME(IN1 * 2);
  OUT5 := DATE_TO_DINT(IN2);
  OUT6 := DINT_TO_DATE(OUT5 + 7);
  TEMP8 := DINT_TO_TOD(ABS(IN1));
  OUT7 := TOD_TO_DINT(TEMP8) / 1000;
END_FUNCTION
"#,
    },
];

/// A TIMER, a COUNTER and the block types as formals, and a call passing T59 and
/// C34 (mega upload FC217, FC279, FC280); the upload keeps no names.
pub(in crate::tests) const MEGA_UPLOAD_OBJECTS: &[Case] = &[
    Case {
        number: 217,
        code: "68 1d 68 2c 41 61 00 00 fb d8 00 04 7e 42 00 00 fb c6 00 0a 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 16 01 19 01 1d 01 1c 01 04 02 00",
        declarations: "",
        source: r#"FUNCTION FC217 : VOID
VAR_INPUT
  IN0 : ANY;
  IN1 : BLOCK_DB;
  IN2 : TIMER;
  IN3 : COUNTER;
END_VAR
VAR_OUTPUT
  OUT4 : WORD;
END_VAR
BEGIN
  OUT4 := IN1.DW[0];
END_FUNCTION
"#,
    },
    Case {
        number: 279,
        code: "68 1d 68 2c 41 61 00 00 30 03 00 00 fb c6 00 06 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 18 01 17 01 05 02 00",
        declarations: "",
        source: r#"FUNCTION FC279 : VOID
VAR_INPUT
  IN0 : BLOCK_FC;
  IN1 : BLOCK_FB;
END_VAR
VAR_OUTPUT
  OUT2 : INT;
END_VAR
BEGIN
  OUT2 := 0;
END_FUNCTION
"#,
    },
    Case {
        number: 280,
        code: "68 1d 68 2c 41 61 00 00 38 07 10 05 00 10 7e 67 00 02 30 07 00 c8 7e 66 00 06 38 07 84 00 01 20 7e 67 00 08 3d d9 70 0b 00 0c 87 00 00 10 00 c8 00 00 00 3b 00 00 00 22 00 00 87 00 00 60 7e 62 00 0c fb c6 00 04 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 05 01 04 02 00",
        declarations: "",
        source: r#"FUNCTION FC280 : VOID
VAR_INPUT
  IN0 : INT;
END_VAR
VAR_OUTPUT
  OUT1 : WORD;
END_VAR
BEGIN
  FC217(IN0 := DB200.STAT3, IN1 := DB200, IN2 := T59, IN3 := C34, OUT4 := OUT1);
END_FUNCTION
"#,
    },
];

/// The callee of FC280.
pub(in crate::tests) const MEGA_UPLOAD_OBJECTS_CALLEES: &[Case] = &[Case {
    number: 217,
    code: "68 1d 68 2c 41 61 00 00 fb d8 00 04 7e 42 00 00 fb c6 00 0a 68 2c 65 00",
    ssb: "01 00 00 0a 00 00 00 16 01 19 01 1d 01 1c 01 04 02 00",
    declarations: "",
    source: r#"FUNCTION FC217 : VOID
VAR_INPUT
  IN0 : ANY;
  IN1 : BLOCK_DB;
  IN2 : TIMER;
  IN3 : COUNTER;
END_VAR
VAR_OUTPUT
  OUT4 : WORD;
END_VAR
BEGIN
  OUT4 := IN1.DW[0];
END_FUNCTION
"#,
}];

/// DB200 of the upload, which the ANY actual of FC280 points into.
pub(in crate::tests) const MEGA_UPLOAD_OBJECTS_DBS: &[DbCase] = &[DbCase {
    number: 200,
    ssb: "05 c8 00 56 00 22 00 11 04 09 05 0c 01 0c 10 04 01 00 00 1f 00 02 04 10 04 01 00 00 0f 00 05 04 11 04 02 10 04 01 01 00 03 00 11 04 02 05 04 08 04 13 0c 0a 0b 0c 0e 04 10 04 01 01 00 04 00 07 04 11 04 06 05 0c 01 04 08 0c 13 0c 08 11 04 02 02 0c 04 04 10 0c 01 01 00 04 00 05 04 05 00 01 0a 05 68 65 6c 6c 6f e8 03 00 00 03 00 00 00 c0 3f 08 03 61 62 63 01 01 00 00 01 04 00 07 00 00",
    image: "00 07 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 14 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 0b 00 00 00 00 00 00 40 20 00 00 00 00 00 00 00 00 0a 05 77 6f 72 6c 64 00 00 00 00 00 00 00 09 c4 90 01 01 00 00 00 00 02 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 03 00 00 3f c0 00 00 08 03 61 62 63 00 00 00 00 00 01 00 00 00 00 07 00 07 00 07 00 07",
    names: &[],
}];
