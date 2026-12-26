//! Callee block passed CHAR-converted or BYTE-converted INT values (FB15131).

use crate::tests::Case;

pub(in crate::tests) const HELD_CHAR_CALLEES: &[Case] = &[Case {
    number: 15131,
    code: "68 1d 68 2c 41 61 00 00 be 5a 00 00 30 03 00 01 79 00 be 5e 00 10 68 2c 65 00",
    ssb: "01 00 00 04 00 00 00 05 01 05 02 00",
    declarations: r#"
VAR_INPUT
  a : INT ;	
END_VAR
VAR_OUTPUT
  o : INT ;	
END_VAR
"#,
    source: r#"FUNCTION_BLOCK FB15131
VAR_INPUT
  a : INT;
END_VAR
VAR_OUTPUT
  o : INT;
END_VAR
BEGIN
  o := a + 1;
END_FUNCTION_BLOCK
"#,
}];
