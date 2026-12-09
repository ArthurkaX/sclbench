//! An SFB called through an instance DB of the program, `SFB4.DB9301(IN :=
//! go, PT := pt); q := DB9301.Q`, from an FC and from an FB: the DB's record
//! names the SFB (`DbOrigin::Sfb`). Taken from the oracle run ltim1204b
//! (synthetic blocks, probe2); the lifted text is the source's but for the
//! options the code does not show (debug).

use crate::tests::{Case, DbCase};

pub(in crate::tests) const SFB_INSTANCE_DB_DBS: &[DbCase] = &[
    DbCase {
        number: 9301,
        ssb: "0b 04 00 0e 00 00 00 01 01 0b 01 01 02 0b 02 02 04 0b 04 0b 04 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[],
    },
    DbCase {
        number: 9313,
        ssb: "0b 04 00 0e 00 00 00 01 01 0b 01 01 02 0b 02 02 04 0b 04 0b 04 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[],
    },
    DbCase {
        number: 9317,
        ssb: "0b 05 00 0e 00 00 00 01 01 0b 01 01 02 0b 02 02 04 0b 04 0b 04 00",
        image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        names: &[],
    },
];

pub(in crate::tests) const SFB_INSTANCE_DB_FCS: &[Case] = &[
    Case {
        number: 7301,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 02 fb 78 24 55 41 40 00 00 fb c3 00 04 7e 47 00 02 fe 0b 84 00 00 00 fb 7c fb 76 00 04 fb 7c 00 40 00 06 fb 92 00 06 7e 43 00 08 fb c7 00 08 fb 80 00 02 68 2d 41 40 00 00 38 09 00 00 03 e8 7e 47 00 02 fe 0b 84 00 00 00 fb 7c fb 76 00 04 fb 7c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 01 01 0b 01 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  pt : TIME ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  et : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC7301 : VOID
VAR_INPUT
  go : BOOL;
  pt : TIME;
END_VAR
VAR_OUTPUT
  q : BOOL;
  et : TIME;
END_VAR
BEGIN
  SFB4.DB9301(IN := go, PT := pt);
  q := DB9301.Q;
  et := DB9301.ET;
  SFB4.DB9301(IN := NOT go, PT := T#1S);
END_FUNCTION
"#,
    },
    Case {
        number: 7317,
        code: "68 1d 68 2c 41 61 00 00 fb 80 00 02 fb 78 24 65 41 40 00 00 fb c3 00 04 7e 47 00 02 fe 0b 84 00 00 00 fb 7c fb 76 00 05 fb 7c 00 40 00 06 fb 92 00 06 7e 43 00 08 fb c7 00 08 fb 80 00 02 68 2d 41 40 00 00 38 09 00 00 03 e8 7e 47 00 02 fe 0b 84 00 00 00 fb 7c fb 76 00 05 fb 7c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 08 00 00 00 01 01 0b 01 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
  pt : TIME ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
  et : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC7317 : VOID
VAR_INPUT
  go : BOOL;
  pt : TIME;
END_VAR
VAR_OUTPUT
  q : BOOL;
  et : TIME;
END_VAR
BEGIN
  SFB5.DB9317(IN := go, PT := pt);
  q := DB9317.Q;
  et := DB9317.ET;
  SFB5.DB9317(IN := NOT go, PT := T#1S);
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const SFB_INSTANCE_DB_FBS: &[Case] = &[
    Case {
        number: 7302,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 fb 78 24 55 41 40 00 00 38 09 00 00 07 d0 7e 47 00 02 fe 6f 00 02 fe 0b 84 00 00 00 fb 7c fb 76 00 04 fb 7c fe 6b 00 02 00 40 00 06 79 da 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 01 01 01 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB7302
VAR_INPUT
  go : BOOL;
END_VAR
VAR_OUTPUT
  q : BOOL;
END_VAR
BEGIN
  SFB4.DB9301(IN := go, PT := T#2S);
  q := DB9301.Q;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 7314,
        code: "68 1d 68 2c 41 61 00 00 79 58 00 00 fb 78 24 61 41 40 00 00 38 09 00 00 07 d0 7e 47 00 02 fe 6f 00 02 fe 0b 84 00 00 00 fb 7c fb 76 00 04 fb 7c fe 6b 00 02 00 40 00 06 79 da 00 10 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 04 00 00 00 01 01 01 02 00",
        declarations: r#"
VAR_INPUT
  go : BOOL ;	
END_VAR
VAR_OUTPUT
  q : BOOL ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB7314
VAR_INPUT
  go : BOOL;
END_VAR
VAR_OUTPUT
  q : BOOL;
END_VAR
BEGIN
  SFB4.DB9313(IN := go, PT := T#2S);
  q := DB9313.Q;
END_FUNCTION_BLOCK
"#,
    },
];
