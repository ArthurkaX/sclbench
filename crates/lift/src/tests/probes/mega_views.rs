//! Blocks of the mega test project (a synthetic S7-SCL project compiled by
//! STEP 7, downloaded to PLCSIM and uploaded) with AT views the lifter
//! refused and now lifts; the upload keeps no names, so each source is the
//! lifted text. The SCL sources are in the project's `50_99_doubts.scl`
//! and neighbours.
//!
//! FC64: `v AT copy : ARRAY[0..7] OF BYTE` over a DATE_AND_TIME TEMP, `L LB 0`
//! after the copy by two double words. FC194: `sv.num` of `sv AT src` over an
//! ANY input is `L W [AR1,P#2.0]` through the formal's pointer. FC195:
//! `rawb[0] := 1` over an IN_OUT UDT whose first member is a WORD is
//! `T B [AR1,P#0.0]`. FC157: `view.ptr` of `view AT tmp : STRUCT .. ptr :
//! DWORD END_STRUCT` over an ANY TEMP is `L LD 6`, a padded overlay's value.

use crate::tests::Case;

pub(in crate::tests) const MEGA_VIEWS: &[Case] = &[
    Case {
        number: 64,
        code: "68 1d 68 2c 41 61 00 0a fb cb 00 02 fe 04 fb 02 00 00 7e 66 00 0c fb 68 00 0c fb 03 00 10 fe 04 fb 03 00 00 7e 67 00 00 fb 03 00 20 7e 67 00 04 7e 61 00 00 68 36 00 00 00 ff 68 0c 7e 66 00 08 30 03 00 5a 21 40 ff b8 00 0b 30 03 07 d0 7e 62 00 08 79 00 fb c6 00 04 70 0b 00 09 30 03 07 6c 7e 62 00 08 79 00 fb c6 00 04 7e 61 00 01 68 36 00 00 00 ff 68 0c fb c6 00 06 7e 61 00 02 68 36 00 00 00 ff 68 0c fb c6 00 08 7e 61 00 03 68 36 00 00 00 ff 68 0c fb c6 00 0a 7e 61 00 04 68 36 00 00 00 ff 68 0c fb c6 00 0c 7e 61 00 05 68 36 00 00 00 ff 68 0c fb c6 00 0e 68 1c 00 61 00 0a 68 2c 65 00",
        ssb: "01 00 00 12 00 00 00 0e 01 05 02 05 02 05 02 05 02 05 02 05 02 0e 05 05 05 00",
        declarations: "",
        source: r#"FUNCTION FC64 : VOID
VAR_INPUT
  IN0 : DATE_AND_TIME;
END_VAR
VAR_OUTPUT
  OUT1 : INT;
  OUT2 : INT;
  OUT3 : INT;
  OUT4 : INT;
  OUT5 : INT;
  OUT6 : INT;
END_VAR
VAR_TEMP
  TEMP7 : DATE_AND_TIME;
  TEMP7_bytes AT TEMP7 : ARRAY[0..7] OF BYTE;
  TEMP8 : INT;
END_VAR
BEGIN
  TEMP7 := IN0;
  TEMP8 := WORD_BCD_TO_INT(BYTE_TO_WORD(TEMP7_bytes[0]));
  IF TEMP8 < 90 THEN
    OUT1 := 2000 + TEMP8;
  ELSE
    OUT1 := 1900 + TEMP8;
  END_IF;
  OUT2 := WORD_BCD_TO_INT(BYTE_TO_WORD(TEMP7_bytes[1]));
  OUT3 := WORD_BCD_TO_INT(BYTE_TO_WORD(TEMP7_bytes[2]));
  OUT4 := WORD_BCD_TO_INT(BYTE_TO_WORD(TEMP7_bytes[3]));
  OUT5 := WORD_BCD_TO_INT(BYTE_TO_WORD(TEMP7_bytes[4]));
  OUT6 := WORD_BCD_TO_INT(BYTE_TO_WORD(TEMP7_bytes[5]));
END_FUNCTION
"#,
    },
    Case {
        number: 194,
        code: "68 1d 68 2c 41 61 00 00 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 02 fb 68 00 02 fb 03 00 10 fe 04 fb 02 00 10 fb c6 00 06 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 06 01 16 01 05 02 00",
        declarations: "",
        source: r#"FUNCTION FC194 : VOID
VAR_INPUT
  IN0 : DWORD;
  IN1 : ANY;
  IN1_words AT IN1 : ARRAY[0..4] OF WORD;
END_VAR
VAR_OUTPUT
  OUT2 : INT;
END_VAR
BEGIN
  OUT2 := WORD_TO_INT(IN1_words[1]);
END_FUNCTION
"#,
    },
    Case {
        number: 195,
        code: "68 1d 68 2c 41 61 00 00 28 01 fb cb 00 02 fe 04 70 02 fb 02 00 00 7e 66 00 02 70 02 fb 68 00 02 fb 03 00 10 fe 04 70 02 fb 05 00 00 68 2c 65 00",
        ssb: "01 00 00 19 00 00 00 11 03 03 11 03 04 04 03 05 03 02 03 02 03 10 03 01 00 00 0f 00 02 03 04 03",
        declarations: "",
        source: r#"FUNCTION FC195 : VOID
VAR_IN_OUT
  IO0 : STRUCT
    IO1 : STRUCT
      IO2 : WORD;
      IO3 : INT;
      IO4 : BYTE;
      IO5 : BYTE;
    END_STRUCT;
    IO6 : ARRAY[0..15] OF BYTE;
    IO7 : WORD;
  END_STRUCT;
  IO0_bytes AT IO0 : ARRAY[0..23] OF BYTE;
END_VAR
BEGIN
  IO0_bytes[0] := B#16#1;
END_FUNCTION
"#,
    },
];
