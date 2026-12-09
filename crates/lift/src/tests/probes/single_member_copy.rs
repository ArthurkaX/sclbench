//! A STRUCT of one member copied from an ARRAY OF STRUCT element at a variable
//! index, unoptimized with Scl_CreateDebugInfo: the whole copy adds the zero
//! offset with the variable part first (`L LD 2; L L#0; +D`), the member's
//! copy with the constant first (oracle lreal1204m FC38717/38718,
//! FC38725/38726; lreal1204 FC38551, FC38569, recompile round lrl1204a: the
//! member text of a whole copy gave DIFF MC5CODE, LOCDATALEN 10->6). Generated
//! by gen_tests.py from oracle runs lreal1204m.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const SINGLE_MEMBER_COPY_DBS: &[DbCase] = &[DbCase {
    number: 38700,
    ssb: "05 2c 97 14 00 00 00 11 04 02 10 04 01 01 00 08 00 11 04 01 07 04 11 04 01 07 04 00",
    image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
    names: &[
        "arr4[1].x",
        "arr4[2].x",
        "arr4[3].x",
        "arr4[4].x",
        "arr4[5].x",
        "arr4[6].x",
        "arr4[7].x",
        "arr4[8].x",
        "cur4.x",
    ],
}];

pub(in crate::tests) const SINGLE_MEMBER_COPY: &[Case] = &[
    // The source writes `DB38700.cur4 := DB38700.arr4[i];`.
    Case {
        number: 38717,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 00 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fe 63 00 02 fb 78 97 2c be 43 00 00 7e 47 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC38717 : VOID
VAR_INPUT
  i : INT;
END_VAR
BEGIN
  DB38700.cur4.x := DB38700.arr4[i].x;
END_FUNCTION
"#,
    },
    Case {
        number: 38718,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 38 03 ff ff ff ff 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 38 03 00 00 00 00 7e 63 00 02 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 02 fe 63 00 02 fb 78 97 2c be 43 00 00 7e 47 00 20 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC38718 : VOID
VAR_INPUT
  i : INT;
END_VAR
BEGIN
  DB38700.cur4.x := DB38700.arr4[i].x;
END_FUNCTION
"#,
    },
    // The source writes `DB38700.cur4 := DB38700.arr4[i];`.
    Case {
        number: 38725,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 38 03 ff ff ff ff 7e 63 00 02 60 0d 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a 7e 67 00 02 7e 63 00 02 38 03 00 00 00 00 60 0d 7e 67 00 02 fe 63 00 02 fb 78 97 2c be 43 00 00 7e 47 00 20 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC38725 : VOID
VAR_INPUT
  i : INT;
END_VAR
BEGIN
  DB38700.cur4.x := DB38700.arr4[i].x;
END_FUNCTION
"#,
    },
    Case {
        number: 38726,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c2 00 02 68 1e 7e 67 00 02 38 03 ff ff ff ff 7e 63 00 02 60 0d 7e 67 00 02 7e 63 00 02 38 03 00 00 00 20 60 0a 7e 67 00 02 38 03 00 00 00 00 7e 63 00 02 60 0d 7e 67 00 02 fe 63 00 02 fb 78 97 2c be 43 00 00 7e 47 00 20 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 02 00 00 00 05 01 00",
        declarations: r#"
VAR_INPUT
  i : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC38726 : VOID
VAR_INPUT
  i : INT;
END_VAR
BEGIN
  DB38700.cur4.x := DB38700.arr4[i].x;
END_FUNCTION
"#,
    },
];
