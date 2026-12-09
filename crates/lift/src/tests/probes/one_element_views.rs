//! A view of one element over a STRUCT TEMP is a plain STRUCT, `t_view AT
//! t : STRUCT .. END_STRUCT; t_view := DB950.plain[k].v`: as `ARRAY[0..0] OF
//! STRUCT` (`t_view[0] := ..`) the compiler's scratch cell of the copy from a
//! variable subscript moves 4 bytes up, `T LD 28` for `T LD 24`, while the
//! STRUCT keeps the cell a copy into `t` itself takes (oracle stv1: FC953 is
//! this source, FC952 the ARRAY form, FC954 the copy into `t`; mega upload
//! FC150 and FB306 recompiled equal only with the STRUCT). The source writes
//! `FC953 := y + INT_TO_REAL(t.p_a)`, which compiles to the same code.

use crate::tests::{Case, DbCase};

pub(in crate::tests) const ONE_ELEMENT_VIEWS: &[Case] = &[Case {
    number: 953,
    code: "68 1d 68 2c 41 61 00 16 38 01 00 00 00 00 7e 67 00 00 fb c2 00 02 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 a0 60 0a 38 03 00 00 05 00 60 0d fe 04 fb 78 03 b6 be 43 00 00 7e 67 00 04 70 02 7e 67 00 18 70 02 be 43 00 20 7e 67 00 08 be 43 00 40 7e 67 00 0c be 43 00 60 7e 67 00 10 00 60 00 0e ff b8 00 09 7e 63 00 00 7e 63 00 0a 60 0f 7e 67 00 00 68 1c 00 62 00 10 ff b8 00 0a 7e 63 00 00 38 01 3f 80 00 00 60 0f 7e 67 00 00 7e 62 00 04 68 1e 68 06 7e 63 00 00 60 0f fb c7 00 04 68 1c 00 61 00 16 68 2c 65 00",
    ssb: "01 00 00 21 00 00 00 05 01 08 06 08 05 11 05 05 05 05 08 05 11 05 02 08 05 01 05 10 05 01 00 00 03 00 01 05 02 05 05 05",
    declarations: r#"
VAR_INPUT
  k : INT ;	
END_VAR
VAR_OUTPUT
  RET_VAL : REAL ;	
END_VAR
VAR_TEMP
  y : REAL ;	
  t : STRUCT 	
   p_a : INT ;	
   p_r : REAL ;	
   p_s : STRUCT 	
    p_x : REAL ;	
    p_f : BOOL ;	
   END_STRUCT ;	
   p_g : ARRAY  [0 .. 3 ] OF BOOL ;	
   p_b : BYTE ;	
  END_STRUCT ;	
  m : INT ;	
END_VAR
"#,
    source: r#"FUNCTION FC953 : REAL
VAR_INPUT
  k : INT;
END_VAR
VAR_TEMP
  y : REAL;
  t : STRUCT
    p_a : INT;
    p_r : REAL;
    p_s : STRUCT
      p_x : REAL;
      p_f : BOOL;
    END_STRUCT;
    p_g : ARRAY[0..3] OF BOOL;
    p_b : BYTE;
  END_STRUCT;
  t_view AT t : STRUCT
    a : INT;
    r : REAL;
    s : STRUCT
      x : REAL;
      f : BOOL;
    END_STRUCT;
    g : ARRAY[0..3] OF BOOL;
    b : BYTE;
  END_STRUCT;
  m : INT;
END_VAR
BEGIN
  y := 0.0;
  t_view := DB950.plain[k].v;
  IF t.p_s.p_f THEN
    y := y + t.p_s.p_x;
  END_IF;
  IF t.p_g[2] THEN
    y := y + 1.0;
  END_IF;
  FC953 := DINT_TO_REAL(INT_TO_DINT(t.p_a)) + y;
END_FUNCTION
"#,
}];

pub(in crate::tests) const ONE_ELEMENT_VIEWS_DBS: &[DbCase] = &[DbCase {
    number: 950,
    ssb: "05 b6 03 4d 00 00 00 11 04 02 10 04 01 01 00 08 00 11 04 02 11 04 05 05 04 08 04 11 04 02 08 04 01 04 10 04 01 00 00 03 00 01 04 02 04 08 04 10 04 01 01 00 08 00 11 04 02 11 04 05 05 04 08 04 11 04 02 08 04 01 04 10 04 01 00 00 03 00 01 04 02 04 08 04",
    image: "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
    names: &[
        "rec[1].v.a",
        "rec[1].v.r",
        "rec[1].v.s.x",
        "rec[1].v.s.f",
        "rec[1].v.g[0]",
        "rec[1].v.g[1]",
        "rec[1].v.g[2]",
        "rec[1].v.g[3]",
        "rec[1].v.b",
        "rec[1].w",
        "rec[2].v.a",
        "rec[2].v.r",
        "rec[2].v.s.x",
        "rec[2].v.s.f",
        "rec[2].v.g[0]",
        "rec[2].v.g[1]",
        "rec[2].v.g[2]",
        "rec[2].v.g[3]",
        "rec[2].v.b",
        "rec[2].w",
        "rec[3].v.a",
        "rec[3].v.r",
        "rec[3].v.s.x",
        "rec[3].v.s.f",
        "rec[3].v.g[0]",
        "rec[3].v.g[1]",
        "rec[3].v.g[2]",
        "rec[3].v.g[3]",
        "rec[3].v.b",
        "rec[3].w",
        "rec[4].v.a",
        "rec[4].v.r",
        "rec[4].v.s.x",
        "rec[4].v.s.f",
        "rec[4].v.g[0]",
        "rec[4].v.g[1]",
        "rec[4].v.g[2]",
        "rec[4].v.g[3]",
        "rec[4].v.b",
        "rec[4].w",
        "rec[5].v.a",
        "rec[5].v.r",
        "rec[5].v.s.x",
        "rec[5].v.s.f",
        "rec[5].v.g[0]",
        "rec[5].v.g[1]",
        "rec[5].v.g[2]",
        "rec[5].v.g[3]",
        "rec[5].v.b",
        "rec[5].w",
        "rec[6].v.a",
        "rec[6].v.r",
        "rec[6].v.s.x",
        "rec[6].v.s.f",
        "rec[6].v.g[0]",
        "rec[6].v.g[1]",
        "rec[6].v.g[2]",
        "rec[6].v.g[3]",
        "rec[6].v.b",
        "rec[6].w",
        "rec[7].v.a",
        "rec[7].v.r",
        "rec[7].v.s.x",
        "rec[7].v.s.f",
        "rec[7].v.g[0]",
        "rec[7].v.g[1]",
        "rec[7].v.g[2]",
        "rec[7].v.g[3]",
        "rec[7].v.b",
        "rec[7].w",
        "rec[8].v.a",
        "rec[8].v.r",
        "rec[8].v.s.x",
        "rec[8].v.s.f",
        "rec[8].v.g[0]",
        "rec[8].v.g[1]",
        "rec[8].v.g[2]",
        "rec[8].v.g[3]",
        "rec[8].v.b",
        "rec[8].w",
        "plain[1].v.a",
        "plain[1].v.r",
        "plain[1].v.s.x",
        "plain[1].v.s.f",
        "plain[1].v.g[0]",
        "plain[1].v.g[1]",
        "plain[1].v.g[2]",
        "plain[1].v.g[3]",
        "plain[1].v.b",
        "plain[1].w",
        "plain[2].v.a",
        "plain[2].v.r",
        "plain[2].v.s.x",
        "plain[2].v.s.f",
        "plain[2].v.g[0]",
        "plain[2].v.g[1]",
        "plain[2].v.g[2]",
        "plain[2].v.g[3]",
        "plain[2].v.b",
        "plain[2].w",
        "plain[3].v.a",
        "plain[3].v.r",
        "plain[3].v.s.x",
        "plain[3].v.s.f",
        "plain[3].v.g[0]",
        "plain[3].v.g[1]",
        "plain[3].v.g[2]",
        "plain[3].v.g[3]",
        "plain[3].v.b",
        "plain[3].w",
        "plain[4].v.a",
        "plain[4].v.r",
        "plain[4].v.s.x",
        "plain[4].v.s.f",
        "plain[4].v.g[0]",
        "plain[4].v.g[1]",
        "plain[4].v.g[2]",
        "plain[4].v.g[3]",
        "plain[4].v.b",
        "plain[4].w",
        "plain[5].v.a",
        "plain[5].v.r",
        "plain[5].v.s.x",
        "plain[5].v.s.f",
        "plain[5].v.g[0]",
        "plain[5].v.g[1]",
        "plain[5].v.g[2]",
        "plain[5].v.g[3]",
        "plain[5].v.b",
        "plain[5].w",
        "plain[6].v.a",
        "plain[6].v.r",
        "plain[6].v.s.x",
        "plain[6].v.s.f",
        "plain[6].v.g[0]",
        "plain[6].v.g[1]",
        "plain[6].v.g[2]",
        "plain[6].v.g[3]",
        "plain[6].v.b",
        "plain[6].w",
        "plain[7].v.a",
        "plain[7].v.r",
        "plain[7].v.s.x",
        "plain[7].v.s.f",
        "plain[7].v.g[0]",
        "plain[7].v.g[1]",
        "plain[7].v.g[2]",
        "plain[7].v.g[3]",
        "plain[7].v.b",
        "plain[7].w",
        "plain[8].v.a",
        "plain[8].v.r",
        "plain[8].v.s.x",
        "plain[8].v.s.f",
        "plain[8].v.g[0]",
        "plain[8].v.g[1]",
        "plain[8].v.g[2]",
        "plain[8].v.g[3]",
        "plain[8].v.b",
        "plain[8].w",
    ],
}];
