//! REAL comparisons on their bit words, with a DINT beside the bits (REAL_BITS_COMPARES, REAL_BITS_BESIDE).

use crate::tests::Case;

pub(in crate::tests) const REAL_BITS_COMPARES: &[Case] = &[
    Case {
        number: 27104,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 2c fb c3 00 0c 70 02 7e 67 00 02 70 02 fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 60 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27104 : VOID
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
  outb := REAL_TO_DWORD(kr) <> REAL_TO_DWORD(ks + kr);
END_FUNCTION
"#,
    },
    Case {
        number: 27109,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0c fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 0a 68 2c 70 02 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC27109 : VOID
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
  outb := REAL_TO_DWORD(ks + kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
    Case {
        number: 27111,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0c fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c2 00 06 68 1e 68 06 68 2c 68 2c 70 02 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC27111 : VOID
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
  outb := REAL_TO_DWORD(ks + kr) = REAL_TO_DWORD(INT_TO_REAL(ka));
END_FUNCTION
"#,
    },
    Case {
        number: 27113,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0c fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 0c 60 14 70 02 7e 67 00 02 70 02 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c 7e 63 00 02 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27113 : VOID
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
  outb := REAL_TO_DWORD(ks + kr) = REAL_TO_DWORD(SQRT(ks));
END_FUNCTION
"#,
    },
    Case {
        number: 27139,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 2c fb c3 00 02 68 2c 70 02 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC27139 : VOID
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
  outb := REAL_TO_DWORD(kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 27140,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 68 2c fb c3 00 0a 68 2c 70 02 70 02 39 60 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC27140 : VOID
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
  outb := DINT_TO_DWORD(kx) <> REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
    Case {
        number: 27144,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 2c fb c3 00 0a 70 02 7e 67 00 02 70 02 fb c3 00 0c 60 07 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 60 ff b8 00 07 38 03 00 00 00 01 fb c7 00 12 68 1c 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27144 : VOID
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
  IF REAL_TO_DWORD(kr) <> REAL_TO_DWORD(kr * ks) THEN
    outd := 1;
  END_IF;
END_FUNCTION
"#,
    },
    Case {
        number: 27145,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0c fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 02 68 2c 70 02 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC27145 : VOID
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
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 27146,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 68 2c fb c3 00 0c 70 02 7e 67 00 02 70 02 fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 60 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27146 : VOID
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
  outb := DINT_TO_DWORD(kx) <> REAL_TO_DWORD(ks + kr);
END_FUNCTION
"#,
    },
    Case {
        number: 27171,
        code: "68 1d 68 2c 41 61 00 00 38 01 3f c0 00 00 68 2c fb c3 00 0e 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27171 : VOID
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
  outb := REAL_TO_DWORD(1.5) = kw;
END_FUNCTION
"#,
    },
    Case {
        number: 27173,
        code: "68 1d 68 2c 41 61 00 00 38 01 3f c0 00 00 68 2c 38 07 3f c0 00 00 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27173 : VOID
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
  outb := REAL_TO_DWORD(1.5) = DW#16#3FC00000;
END_FUNCTION
"#,
    },
    Case {
        number: 27277,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 2c fb c3 00 0a 68 2c 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27277 : VOID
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
  outb := REAL_TO_DWORD(kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
    Case {
        number: 27313,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 68 2c fb c3 00 02 68 2c 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27313 : VOID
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
  outb := REAL_TO_DWORD(kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 27319,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0c fb c3 00 0a 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 02 68 2c 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
FUNCTION FC27319 : VOID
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
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 27452,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 0c 70 02 7e 67 00 02 70 02 fb c3 00 0a 60 0f 7e 63 00 02 70 02 39 60 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION FC27452 : VOID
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
  outb := REAL_TO_DWORD(kr) <> REAL_TO_DWORD(ks + kr);
END_FUNCTION
"#,
    },
    Case {
        number: 27487,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 02 70 02 70 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC27487 : VOID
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
  outb := REAL_TO_DWORD(kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 27667,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0c fb c3 00 0a 60 0f fb c3 00 02 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"FUNCTION FC27667 : VOID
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
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 27803,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0a 7e 67 00 02 00 61 00 00 68 2c fb c3 00 0c 60 14 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 68 1c 00 61 00 00 68 2c 7e 63 00 06 7e 67 00 06 68 1c 00 61 00 00 68 2c 7e 63 00 02 7e 63 00 06 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27803 : VOID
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
  outb := REAL_TO_DWORD(kr) = REAL_TO_DWORD(SQRT(ks));
END_FUNCTION
"#,
    },
    Case {
        number: 27860,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 02 7e 67 00 02 00 61 00 00 68 2c fb c3 00 0c 60 14 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 7e 67 00 06 68 1c 00 61 00 00 68 2c 7e 63 00 06 7e 67 00 06 68 1c 00 61 00 00 68 2c 7e 63 00 02 7e 63 00 06 39 60 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC27860 : VOID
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
  outb := DINT_TO_DWORD(kx) <> REAL_TO_DWORD(SQRT(ks));
END_FUNCTION
"#,
    },
    Case {
        number: 28147,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0a 7e 67 00 02 fb c3 00 0a 7e 67 00 06 7e 63 00 02 7e 63 00 06 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC28147 : VOID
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
  outb := REAL_TO_DWORD(kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
    Case {
        number: 28321,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0a 7e 67 00 02 fb c3 00 0a 7e 67 00 06 7e 63 00 02 7e 63 00 06 39 80 fb 92 00 18 00 61 00 00 68 2c 65 00",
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
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC28321 : VOID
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
  outb := REAL_TO_DWORD(kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
];

pub(in crate::tests) const REAL_BITS_BESIDE: &[Case] = &[
    Case {
        number: 29201,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 02 68 2c 70 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC29201 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 29203,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a 60 14 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 68 2c fb c3 00 02 68 2c 70 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC29203 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(SQRT(ks)) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 29204,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 68 2c fb c3 00 0a 70 02 7e 67 00 02 70 02 fb c3 00 08 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC29204 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := DINT_TO_DWORD(kx) = REAL_TO_DWORD(ks + kr);
END_FUNCTION
"#,
    },
    Case {
        number: 29206,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 0b ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c2 00 06 68 1e 70 02 7e 67 00 02 70 02 38 03 ff ff ff ff 60 0d ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb cb 00 0e fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 60 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC29206 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks - kr) <> DINT_TO_DWORD(karr[ka]);
END_FUNCTION
"#,
    },
    Case {
        number: 29213,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 03 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 08 68 2c 70 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC29213 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks / kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
    Case {
        number: 29215,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c3 00 02 68 2c 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC29215 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 29218,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 68 2c fb c3 00 0a 70 02 7e 67 00 02 70 02 fb c3 00 08 60 0f ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC29218 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := DINT_TO_DWORD(kx) = REAL_TO_DWORD(ks + kr);
END_FUNCTION
"#,
    },
    Case {
        number: 29220,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 0b ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 68 1c 00 61 00 00 68 2c fb c2 00 06 68 1e 70 02 7e 67 00 02 70 02 38 03 00 00 00 01 60 09 ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 38 03 00 00 00 20 60 0a ff 18 00 04 70 0b 00 05 68 1c 41 61 00 00 fb cb 00 0e fe 04 70 02 7e 67 00 06 70 02 fb 02 00 00 7e 66 00 0a fb 68 00 0a fb 03 00 10 7e 63 00 06 60 0d fe 04 fb 03 00 00 68 1c 00 61 00 00 68 2c 7e 63 00 02 70 02 39 60 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC29220 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks - kr) <> DINT_TO_DWORD(karr[ka]);
END_FUNCTION
"#,
    },
    Case {
        number: 29229,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 0f fb c3 00 02 70 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='y'}
FUNCTION FC29229 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 29232,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 02 fb c3 00 0a 70 02 7e 67 00 02 70 02 fb c3 00 08 60 0f 7e 63 00 02 70 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC29232 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := DINT_TO_DWORD(kx) = REAL_TO_DWORD(ks + kr);
END_FUNCTION
"#,
    },
    Case {
        number: 29243,
        code: "68 1d 68 2c 41 61 00 00 fb c3 00 0a fb c3 00 08 60 0f fb c3 00 02 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"FUNCTION FC29243 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks + kr) = DINT_TO_DWORD(kx);
END_FUNCTION
"#,
    },
    Case {
        number: 29297,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0a fb c3 00 08 60 03 7e 67 00 02 7e 63 00 02 7e 67 00 02 fb c3 00 08 7e 67 00 06 7e 63 00 02 7e 63 00 06 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC29297 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks / kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
    Case {
        number: 29311,
        code: "68 1d 68 2c 68 1d 41 61 00 00 fb c3 00 0a fb c3 00 08 60 03 7e 67 00 02 7e 63 00 02 7e 67 00 02 fb c3 00 08 7e 67 00 06 7e 63 00 02 7e 63 00 06 39 80 fb 92 00 12 00 61 00 00 68 2c 65 00",
        ssb: "01 00 00 1b 00 00 00 07 01 07 01 05 01 08 01 08 01 06 01 10 01 01 01 00 04 00 07 01 07 02 01 02 06 02",
        declarations: r#"
VAR_INPUT
  kx : DINT ;	
  ky : DINT ;	
  ka : INT ;	
  kr : REAL ;	
  ks : REAL ;	
  kw : DWORD ;	
  karr : ARRAY  [1 .. 4 ] OF DINT ;	
END_VAR
VAR_OUTPUT
  outd : DINT ;	
  outb : BOOL ;	
  outw : DWORD ;	
END_VAR
"#,
        source: r#"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'}
FUNCTION FC29311 : VOID
VAR_INPUT
  kx : DINT;
  ky : DINT;
  ka : INT;
  kr : REAL;
  ks : REAL;
  kw : DWORD;
  karr : ARRAY[1..4] OF DINT;
END_VAR
VAR_OUTPUT
  outd : DINT;
  outb : BOOL;
  outw : DWORD;
END_VAR
BEGIN
  outb := REAL_TO_DWORD(ks / kr) = REAL_TO_DWORD(kr);
END_FUNCTION
"#,
    },
];
