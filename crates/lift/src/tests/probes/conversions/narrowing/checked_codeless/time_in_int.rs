//! A TIME compared by an INT operation narrowed through DINT_TO_INT (TIME_IN_INT_COMPARES).

use crate::tests::Case;

pub(in crate::tests) const TIME_IN_INT_COMPARES: &[Case] = &[
    // The source writes `outb := DINT_TO_DATE(TIME_TO_DINT(kt)) >= DINT_TO_DATE(kx);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 29035,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 08 fb c3 00 02 70 02 70 02 21 a0 fb 92 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 10 00 00 00 07 01 07 01 08 01 0b 01 09 01 07 02 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  kr : REAL ;	
  kt : TIME ;	
  kdate : DATE ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outtm : TIME ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC29035 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  kr : REAL;
  kt : TIME;
  kdate : DATE;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outtm : TIME;
END_VAR
BEGIN
  outb := DINT_TO_INT(TIME_TO_DINT(kt)) >= DINT_TO_INT(kx);
END_FUNCTION
"#,
    },
    // The source writes `outb := DINT_TO_DATE(kx) <> DINT_TO_DATE(TIME_TO_DINT(kt));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 29047,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 08 21 60 fb 92 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 10 00 00 00 07 01 07 01 08 01 0b 01 09 01 07 02 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  kr : REAL ;	
  kt : TIME ;	
  kdate : DATE ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outtm : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC29047 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  kr : REAL;
  kt : TIME;
  kdate : DATE;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outtm : TIME;
END_VAR
BEGIN
  outb := DINT_TO_INT(kx) <> DINT_TO_INT(TIME_TO_DINT(kt));
END_FUNCTION
"#,
    },
    // The source writes `outb := DINT_TO_DATE(TIME_TO_DINT(kt)) >= DINT_TO_DATE(kx);`;
    // the lifted text recompiles to the same code.
    Case {
        number: 29048,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 08 fb c3 00 02 21 a0 fb 92 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 10 00 00 00 07 01 07 01 08 01 0b 01 09 01 07 02 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  kr : REAL ;	
  kt : TIME ;	
  kdate : DATE ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outtm : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC29048 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  kr : REAL;
  kt : TIME;
  kdate : DATE;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outtm : TIME;
END_VAR
BEGIN
  outb := DINT_TO_INT(TIME_TO_DINT(kt)) >= DINT_TO_INT(kx);
END_FUNCTION
"#,
    },
    // The source writes `outb := DINT_TO_DATE(kx + ky) > DINT_TO_DATE(TIME_TO_DINT(kt));`;
    // the lifted text recompiles to the same code.
    Case {
        number: 29051,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 04 60 0d fb c3 00 08 21 20 fb 92 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 10 00 00 00 07 01 07 01 08 01 0b 01 09 01 07 02 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  kr : REAL ;	
  kt : TIME ;	
  kdate : DATE ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outtm : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC29051 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  kr : REAL;
  kt : TIME;
  kdate : DATE;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outtm : TIME;
END_VAR
BEGIN
  outb := DINT_TO_INT(kx + ky) > DINT_TO_INT(TIME_TO_DINT(kt));
END_FUNCTION
"#,
    },
    Case {
        number: 29052,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 08 21 60 fb 92 00 0e 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 10 00 00 00 07 01 07 01 08 01 0b 01 09 01 07 02 01 02 0b 02 00",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  kr : REAL ;	
  kt : TIME ;	
  kdate : DATE ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outtm : TIME ;	
END_VAR
"#,
        source: r#"FUNCTION FC29052 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  kr : REAL;
  kt : TIME;
  kdate : DATE;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outtm : TIME;
END_VAR
BEGIN
  outb := DINT_TO_INT(kx) <> DINT_TO_INT(TIME_TO_DINT(kt));
END_FUNCTION
"#,
    },
];
