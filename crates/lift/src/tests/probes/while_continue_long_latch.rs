//! A WHILE whose body starts with an IF CONTINUE and ends with the increment after other statements: no FOR (the CONTINUE has no increment block to go to). Oracle lift808 FB25462.

use crate::tests::Case;

pub(in crate::tests) const WHILE_CONTINUE_LONG_LATCH: &[Case] = &[
    // The lifted text recompiles to the same code.
    Case {
        number: 25462,
        code: "68 1d 68 2c 68 1d 41 61 00 00 30 03 00 02 be 5e 00 20 be 5a 00 20 30 03 00 1e 21 c0 41 62 00 00 00 62 00 00 ff b8 00 18 79 58 00 00 ff b8 00 04 70 0b ff f1 be 5a 00 10 be 5a 00 20 79 00 be 5e 00 10 be 5a 00 20 30 03 00 02 79 00 be 5e 00 20 70 0b ff e1 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 06 00 00 00 01 01 05 04 05 04 00",
        declarations: r#"
VAR_INPUT
  jumpflag : BOOL ;	
END_VAR
VAR
  totalvalue : INT ;	
  stepindex : INT ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION_BLOCK FB25462
VAR_INPUT
  jumpflag : BOOL;
END_VAR
VAR
  totalvalue : INT;
  stepindex : INT;
END_VAR
BEGIN
  stepindex := 2;
  WHILE stepindex <= 30 DO
    IF jumpflag THEN
      CONTINUE;
    END_IF;
    totalvalue := totalvalue + stepindex;
    stepindex := stepindex + 2;
  END_WHILE;
END_FUNCTION_BLOCK
"#,
    },
];
