//! DINT_TO_TOD range checks beside the codeless TIME_OF_DAY conversion (CHECKED_TOD).

use crate::tests::Case;

pub(in crate::tests) const CHECKED_TOD: &[Case] = &[
    Case {
        number: 27012,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27012 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka))) - ky;
END_FUNCTION
"#,
    },
    Case {
        number: 27014,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27014 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := ky - TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka)));
END_FUNCTION
"#,
    },
    Case {
        number: 27018,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 39 20 fb 92 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27018 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outb := TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka))) > ky;
END_FUNCTION
"#,
    },
    Case {
        number: 27019,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27019 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outb := ky = TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka)));
END_FUNCTION
"#,
    },
    Case {
        number: 27021,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c 68 2e 68 36 ff ff 80 00 ff 88 00 0a 68 56 ff ff 80 00 ff 88 00 05 68 1c 41 61 00 00 70 02 fb c6 00 14 68 1c 00 61 00 00 68 2c 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27021 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outi := DINT_TO_INT(TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka))));
END_FUNCTION
"#,
    },
    Case {
        number: 27022,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c 68 06 fb c7 00 16 68 2c 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27022 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outr := DINT_TO_REAL(TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka))));
END_FUNCTION
"#,
    },
    Case {
        number: 27056,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27056 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := TOD_TO_DINT(DINT_TO_TOD(ROUND(kr))) - ky;
END_FUNCTION
"#,
    },
    Case {
        number: 27058,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27058 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := ky - TOD_TO_DINT(DINT_TO_TOD(ROUND(kr)));
END_FUNCTION
"#,
    },
    Case {
        number: 27062,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 39 20 fb 92 00 18 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27062 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outb := TOD_TO_DINT(DINT_TO_TOD(ROUND(kr))) > ky;
END_FUNCTION
"#,
    },
    Case {
        number: 27186,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27186 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka))) - ky;
END_FUNCTION
"#,
    },
    Case {
        number: 27188,
        code: "68 1d 68 2c 41 61 00 00 fb c2 00 06 68 1e 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27188 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := ky - TOD_TO_DINT(DINT_TO_TOD(INT_TO_DINT(ka)));
END_FUNCTION
"#,
    },
    Case {
        number: 27230,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27230 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := TOD_TO_DINT(DINT_TO_TOD(ROUND(kr))) - ky;
END_FUNCTION
"#,
    },
    Case {
        number: 27232,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 5c ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2e 68 36 80 00 00 00 70 02 ff 28 00 09 38 07 05 26 5b ff 39 c0 70 02 ff f8 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 04 70 02 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 21 00 00 00 07 01 07 01 05 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 05 02 08 02 01 02 0a 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kb : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outi : INT ;	
  outr : REAL ;	
  outb : BOOL ;	
  outt : TIME_OF_DAY ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27232 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kb : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outi : INT;
  outr : REAL;
  outb : BOOL;
  outt : TIME_OF_DAY;
END_VAR
BEGIN
  outd := ky - TOD_TO_DINT(DINT_TO_TOD(ROUND(kr)));
END_FUNCTION
"#,
    },
];
