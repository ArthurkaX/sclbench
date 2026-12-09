//! Blocks of the mega test project's upload that the lifter refused and now
//! lifts; the upload keeps no names, so each source is the lifted text.
//!
//! FC288: `TEMP3 := TEMP2[IN0]`, a row of a two-dimensional INT ARRAY into
//! an ARRAY[1..3] OF INT (both scalar INT arrays: one SFC20 over a row).
//! FC91: `SHR(IN := d, N := (3 - i) * 8)` with Scl_SetOKFlag: the count check
//! `LAR1; TAK; L 0; <I; JC; TAK; TAR1` ends in SRD like the rotations.

use crate::tests::Case;

pub(in crate::tests) const MEGA_DATA_FCS: &[Case] = &[
    Case {
        number: 288,
        code: "68 1d 68 2c 41 61 00 12 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 30 60 0a fe 04 be 63 00 00 7e 67 00 0c 70 02 7e 67 00 14 70 02 be 62 00 20 7e 66 00 10 7e 62 00 0c fb c6 00 04 68 2c 65 00",
        ssb: "01 00 00 1a 00 00 00 05 01 05 02 10 05 02 01 00 02 00 01 00 03 00 05 05 10 05 01 01 00 03 00 05 05 00",
        declarations: "",
        source: r#"FUNCTION FC288 : VOID
VAR_INPUT
  IN0 : INT;
END_VAR
VAR_OUTPUT
  OUT1 : INT;
END_VAR
VAR_TEMP
  TEMP2 : ARRAY[1..2, 1..3] OF INT;
  TEMP2_dwords AT TEMP2 : ARRAY[1..3] OF DWORD;
  TEMP3 : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  TEMP3 := TEMP2[IN0];
  OUT1 := TEMP3[1];
END_FUNCTION
"#,
    },
    Case {
        number: 91,
        code: "68 1d 68 2c 41 61 00 0a fb c2 00 08 30 03 00 00 21 40 fb c2 00 08 30 03 00 3c 41 62 00 0a 21 20 01 62 00 0a ff b8 00 09 68 1c fb 92 00 04 00 61 00 0a 68 2c 65 01 fb c3 00 02 7e 67 00 00 68 1c 00 61 00 0a 68 2c 30 03 00 00 7e 66 00 08 7e 62 00 08 30 03 00 03 21 c0 ff b8 00 82 7e 62 00 08 59 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 0a 30 03 00 08 60 04 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 0a 7e 63 00 00 fe 04 70 02 38 07 00 00 00 00 21 40 ff f8 00 07 70 02 fe 05 68 23 70 0b 00 05 68 1c 41 61 00 0a 7e 67 00 04 68 1c 00 61 00 0a 68 2c fb c2 00 08 7e 62 00 08 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 0a 68 1e 38 03 00 00 00 08 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 0a 7e 63 00 04 70 02 7e 67 00 0c 70 02 68 2e 68 36 ff ff ff 00 70 02 ff 88 00 05 68 1c 41 61 00 0a 68 36 00 00 00 ff 68 1c 00 61 00 0a 68 2c 7e 67 00 10 fb cb 00 06 fe 04 fb 02 00 00 7e 66 00 14 fb 68 00 14 fb 03 00 10 7e 63 00 0c 60 0d fe 04 7e 63 00 10 fb 05 00 00 7e 62 00 08 30 03 00 01 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 0a 7e 66 00 08 70 0b ff 7b fb c2 00 08 30 03 00 04 79 00 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 0a fb c6 00 08 68 1d fb 92 00 04 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 15 00 00 00 07 01 01 06 10 03 01 00 00 3f 00 02 03 05 03 06 05 06 05 05 05",
        declarations: "",
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC91 : BOOL
VAR_INPUT
  IN0 : DINT;
END_VAR
VAR_IN_OUT
  IO1 : ARRAY[0..63] OF BYTE;
  IO2 : INT;
END_VAR
VAR_TEMP
  TEMP3 : DWORD;
  TEMP4 : DWORD;
  TEMP5 : INT;
END_VAR
BEGIN
  IF IO2 < 0 OR IO2 > 60 THEN
    FC91 := FALSE;
    RETURN;
  END_IF;
  TEMP3 := DINT_TO_DWORD(IN0);
  FOR TEMP5 := 0 TO 3 DO
    TEMP4 := SHR(IN := TEMP3, N := (3 - TEMP5) * 8);
    IO1[IO2 + TEMP5] := DWORD_TO_BYTE(TEMP4);
  END_FOR;
  IO2 := IO2 + 4;
  FC91 := TRUE;
END_FUNCTION
"#,
    },
];
