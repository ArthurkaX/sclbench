//! A word of an ANY temporary the code only moves to or from INT variables
//! is an INT member of the source's view, `cnt := view.num` of `view AT tmp :
//! STRUCT syn : BYTE; typ : BYTE; num : INT; blk : WORD; ptr : DWORD;
//! END_STRUCT` as `L LW 2; T #cnt`: with the OK flag WORD_TO_INT of an
//! ARRAY OF WORD's element copies the flag, which the code does not. The
//! bytes are the mega upload's FC157 (a synthetic project) up to its reads
//! of the view, its write `L #n; T LW 2` and its last four instructions;
//! its SFC calls and the DB members they name are left out.

use crate::tests::Case;

pub(in crate::tests) const TYPED_VIEWS: &[Case] = &[Case {
    number: 157,
    code: "68 1d 68 2c 41 61 00 0c fb cb 00 02 fe 04 fb 03 00 00 7e 67 00 00 fb cb 00 02 fe 04 fb 03 00 20 7e 67 00 04 fb cb 00 02 fe 04 fb 02 00 40 7e 66 00 08 7e 61 00 01 fb c5 00 08 7e 62 00 02 fb c6 00 0a 7e 62 00 04 fb c6 00 0c 7e 63 00 06 fb c7 00 0e fb c2 00 04 7e 66 00 02 68 1c 00 61 00 0c 68 2c 65 00",
    ssb: "01 00 00 14 00 00 00 16 01 05 01 05 06 02 02 05 02 04 02 06 02 16 03 16 05 05 05 00",
    declarations: r#"
VAR_INPUT
  src : ANY ;	
  n : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : INT ;	
  kind : BYTE ;	
  cnt : INT ;	
  dbn : WORD ;	
  area : DWORD ;	
END_VAR
VAR_IN_OUT
  dst : ANY ;	
END_VAR
VAR_TEMP
  tmp : ANY ;	
  rc : INT ;	
END_VAR
"#,
    source: "",
}];
