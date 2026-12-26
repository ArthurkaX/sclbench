//! IEC functions of STEP 7's library on DATE_AND_TIME, AD_DT_TM (FC 1) and
//! SB_DT_TM (FC 35): the result is a DATE_AND_TIME passed by a pointer to
//! the variable it is assigned to, as an input's is. Blocks of the mega test
//! project's upload (megaupl2), the callees as their stubs (the names are the
//! library's, tables of mc7: `iec.txt`).

use crate::tests::Case;

pub(in crate::tests) const IEC_DT_CALLERS: &[Case] = &[
    Case {
        number: 254,
        code: "68 1d 68 2c 41 61 00 10 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 fe 04 fb 03 00 00 7e 67 00 00 fb 03 00 20 7e 67 00 04 30 07 00 00 7e 66 00 12 38 07 87 00 00 00 7e 67 00 14 fb c3 00 02 7e 67 00 18 30 07 00 00 7e 66 00 1c 38 07 87 00 00 40 7e 67 00 1e 3d 01 70 0b 00 08 87 00 00 90 87 00 00 c0 87 00 00 e0 7e 63 00 08 fb cb 00 06 fe 04 70 02 fb 02 00 00 7e 66 00 12 70 02 fb 68 00 12 fb 03 00 10 fe 04 70 02 fb 07 00 00 7e 63 00 0c fb 07 00 20 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0e 01 0e 02 0e 05 0e 05 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;
  dtv : DATE_AND_TIME ;
END_VAR
VAR_OUTPUT
  oDt : DATE_AND_TIME ;
END_VAR
VAR_TEMP
  dtv_c : DATE_AND_TIME ;
  res_dt : DATE_AND_TIME ;
END_VAR
"#,
        source: r#"FUNCTION FC254 : VOID
VAR_INPUT
  t : TIME;
  dtv : DATE_AND_TIME;
END_VAR
VAR_OUTPUT
  oDt : DATE_AND_TIME;
END_VAR
VAR_TEMP
  dtv_c : DATE_AND_TIME;
  res_dt : DATE_AND_TIME;
END_VAR
BEGIN
  dtv_c := dtv;
  res_dt := FC1(T := dtv_c, D := t);
  oDt := res_dt;
END_FUNCTION
"#,
    },
    Case {
        number: 255,
        code: "68 1d 68 2c 41 61 00 10 fb cb 00 04 fe 04 fb 02 00 00 7e 66 00 12 fb 68 00 12 fb 03 00 10 fe 04 fb 03 00 00 7e 67 00 00 fb 03 00 20 7e 67 00 04 30 07 00 00 7e 66 00 12 38 07 87 00 00 00 7e 67 00 14 fb c3 00 02 7e 67 00 18 30 07 00 00 7e 66 00 1c 38 07 87 00 00 40 7e 67 00 1e 3d 23 70 0b 00 08 87 00 00 90 87 00 00 c0 87 00 00 e0 7e 63 00 08 fb cb 00 06 fe 04 70 02 fb 02 00 00 7e 66 00 12 70 02 fb 68 00 12 fb 03 00 10 fe 04 70 02 fb 07 00 00 7e 63 00 0c fb 07 00 20 00 61 00 10 68 2c 65 00",
        ssb: "01 00 00 0a 00 00 00 0b 01 0e 01 0e 02 0e 05 0e 05 00",
        declarations: r#"
VAR_INPUT
  t : TIME ;
  dtv : DATE_AND_TIME ;
END_VAR
VAR_OUTPUT
  oDt : DATE_AND_TIME ;
END_VAR
VAR_TEMP
  dtv_c : DATE_AND_TIME ;
  res_dt : DATE_AND_TIME ;
END_VAR
"#,
        source: r#"FUNCTION FC255 : VOID
VAR_INPUT
  t : TIME;
  dtv : DATE_AND_TIME;
END_VAR
VAR_OUTPUT
  oDt : DATE_AND_TIME;
END_VAR
VAR_TEMP
  dtv_c : DATE_AND_TIME;
  res_dt : DATE_AND_TIME;
END_VAR
BEGIN
  dtv_c := dtv;
  res_dt := FC35(T := dtv_c, D := t);
  oDt := res_dt;
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const IEC_DT_CALLEES: &[Case] = &[
    Case {
        number: 1,
        code: "65 00",
        ssb: "01 00 00 28 00 00 00 0e 01 0b 01 0e 06 06 05 04 05 04 05 07 05 02 05 02 05 02 05 02 05 02 05 02 05 02 05 02 05 02 05 01 05 01 05 01 05 06 05 64",
        declarations: r#"
VAR_INPUT
  T : DATE_AND_TIME ;
  D : TIME ;
END_VAR
"#,
        source: "",
    },
    Case {
        number: 35,
        code: "65 00",
        ssb: "01 00 00 28 00 00 00 0e 01 0b 01 0e 06 06 05 04 05 04 05 07 05 02 05 02 05 02 05 02 05 02 05 02 05 02 05 02 05 02 05 01 05 01 05 01 05 06 05 2d",
        declarations: r#"
VAR_INPUT
  T : DATE_AND_TIME ;
  D : TIME ;
END_VAR
"#,
        source: "",
    },
];
