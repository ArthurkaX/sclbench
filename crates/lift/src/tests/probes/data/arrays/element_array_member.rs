//! ARRAY members spanning an element, of 1-D and 2-D outer arrays. Generated
//! by gen_tests.py from oracle runs lift396b, lift416, lift417.

use crate::tests::Case;

pub(in crate::tests) const ELEMENT_ARRAY_MEMBER_FBS: &[Case] = &[
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT aa : INT; intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9971,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 40 60 0a 38 03 00 00 00 20 60 0d fe 0d 60 0d 7e 63 00 00 70 02 fe 04 70 02 be 57 00 20 70 02 7e 67 00 0c 70 02 7e 62 00 04 be 56 00 40 68 2c 65 00",
        ssb: "01 00 00 2b 00 00 00 05 04 05 04 11 04 02 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 02 05 04 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    aa : INT ;	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9971
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      aa : INT;
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  rec.grid[idx, 2].intv := tint;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT aa : INT; intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9972,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a be 5a 00 10 68 1e 60 0d 38 03 00 00 00 01 60 09 38 03 00 00 00 40 60 0a 38 03 00 00 00 20 60 0d fe 0d 60 0d 7e 63 00 00 70 02 fe 04 70 02 be 57 00 20 70 02 7e 67 00 0c 70 02 7e 62 00 04 be 56 00 40 68 2c 65 00",
        ssb: "01 00 00 2b 00 00 00 05 04 05 04 11 04 02 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 02 05 04 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    aa : INT ;	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9972
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      aa : INT;
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  rec.grid[idx, jj].intv := tint;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT aa : INT; intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9973,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 02 60 0d 38 03 00 00 00 40 60 0a 38 03 00 00 00 20 60 0d fe 0d 60 0d fe 04 be 53 00 20 7e 67 00 00 70 02 7e 67 00 08 70 02 be 52 00 40 7e 66 00 04 68 2c 65 00",
        ssb: "01 00 00 2b 00 00 00 05 04 05 04 11 04 02 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 02 05 04 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    aa : INT ;	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9973
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      aa : INT;
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  tint := rec.grid[2, idx].intv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT aa : INT; intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9974,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 40 60 0a 38 03 00 00 00 20 60 0d fe 0d 60 0d 30 03 00 05 70 02 fe 04 70 02 be 56 00 20 68 2c 65 00",
        ssb: "01 00 00 2b 00 00 00 05 04 05 04 11 04 02 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 02 05 04 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    aa : INT ;	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9974
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      aa : INT;
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  rec.grid[idx, 2].intv[1] := 5;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT aa : INT; intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9975,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a be 5a 00 10 70 02 7e 67 00 08 70 02 30 03 00 01 79 00 68 1e 7e 63 00 08 60 0d 38 03 00 00 00 01 60 09 38 03 00 00 00 40 60 0a 38 03 00 00 00 20 60 0d fe 0d 60 0d fe 04 be 53 00 20 7e 67 00 00 70 02 7e 67 00 08 70 02 be 52 00 40 7e 66 00 04 68 2c 65 00",
        ssb: "01 00 00 2b 00 00 00 05 04 05 04 11 04 02 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 02 05 04 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    aa : INT ;	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9975
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      aa : INT;
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  tint := rec.grid[idx, jj + 1].intv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; row : ARRAY[1..4] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9976,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 30 60 0a 38 03 00 00 00 10 60 0d fe 0d 60 0d 7e 63 00 00 70 02 fe 04 70 02 be 57 00 20 70 02 7e 67 00 0c 70 02 7e 62 00 04 be 56 00 40 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 05 04 05 04 11 04 03 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 01 10 04 01 01 00 03 00 05 04 10 04 01 01 00 04 00 11 04 01 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05 00",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
   row : ARRAY  [1 .. 4 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9976
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
    row : ARRAY[1..4] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  rec.grid[idx, 2].intv := tint;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; row : ARRAY[1..4] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9977,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a be 5a 00 10 68 1e 60 0d 38 03 00 00 00 01 60 09 38 03 00 00 00 30 60 0a 38 03 00 00 00 10 60 0d fe 0d 60 0d 7e 63 00 00 70 02 fe 04 70 02 be 57 00 20 70 02 7e 67 00 0c 70 02 7e 62 00 04 be 56 00 40 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 05 04 05 04 11 04 03 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 01 10 04 01 01 00 03 00 05 04 10 04 01 01 00 04 00 11 04 01 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05 00",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
   row : ARRAY  [1 .. 4 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9977
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
    row : ARRAY[1..4] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  rec.grid[idx, jj].intv := tint;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; row : ARRAY[1..4] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9978,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 02 60 0d 38 03 00 00 00 30 60 0a 38 03 00 00 00 10 60 0d fe 0d 60 0d fe 04 be 53 00 20 7e 67 00 00 70 02 7e 67 00 08 70 02 be 52 00 40 7e 66 00 04 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 05 04 05 04 11 04 03 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 01 10 04 01 01 00 03 00 05 04 10 04 01 01 00 04 00 11 04 01 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05 00",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
   row : ARRAY  [1 .. 4 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9978
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
    row : ARRAY[1..4] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  tint := rec.grid[2, idx].intv;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; row : ARRAY[1..4] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9979,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 30 60 0a 38 03 00 00 01 30 60 0d fe 0d 60 0d 7e 63 00 00 70 02 fe 04 70 02 be 57 00 20 70 02 7e 67 00 0c 70 02 7e 62 00 04 be 56 00 40 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 05 04 05 04 11 04 03 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 01 10 04 01 01 00 03 00 05 04 10 04 01 01 00 04 00 11 04 01 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05 00",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
   row : ARRAY  [1 .. 4 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9979
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
    row : ARRAY[1..4] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  rec.row[idx].intv := tint;
END_FUNCTION_BLOCK
"#,
    },
    // The source writes `idx : INT; jj : INT; rec : STRUCT cnt : INT; grid : ARRAY[1..2, 1..3] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; row : ARRAY[1..4] OF STRUCT intv : ARRAY[1..3] OF INT; END_STRUCT; END_STRUCT;`;
    // the lifted text recompiles to the same code.
    Case {
        number: 9980,
        code: "68 1d 68 2c 41 61 00 06 be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 30 60 0a 38 03 00 00 01 30 60 0d fe 0d 60 0d fe 04 be 53 00 20 7e 67 00 00 70 02 7e 67 00 08 70 02 be 52 00 40 7e 66 00 04 68 2c 65 00",
        ssb: "01 00 00 3c 00 00 00 05 04 05 04 11 04 03 05 04 10 04 02 01 00 02 00 01 00 03 00 11 04 01 10 04 01 01 00 03 00 05 04 10 04 01 01 00 04 00 11 04 01 10 04 01 01 00 03 00 05 04 10 05 01 01 00 03 00 05 05 00",
        declarations: r#"
VAR
  idx : INT ;	
  jj : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
   row : ARRAY  [1 .. 4 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9980
VAR
  idx : INT;
  jj : INT;
  rec : STRUCT
    cnt : INT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
    row : ARRAY[1..4] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
END_VAR
BEGIN
  tint := rec.row[idx].intv;
END_FUNCTION_BLOCK
"#,
    },
    Case {
        number: 9908,
        code: "68 1d 68 2c 41 61 00 1c be 5a 00 00 68 1e 38 03 00 00 00 01 60 09 38 03 00 00 00 03 60 0a 38 03 00 00 00 01 60 0d 38 03 00 00 00 30 60 0a 38 03 00 00 04 10 60 0d 7e 63 00 00 7e 67 00 22 70 02 7e 67 00 28 70 02 be 5a 00 10 7e 66 00 26 70 02 fb 68 00 26 be 5b 00 20 7e 63 00 28 60 0d fe 04 7e 63 00 22 fb 07 00 00 7e 62 00 04 7e 67 00 22 be 5a 00 10 7e 66 00 26 70 02 fb 68 00 26 be 5b 00 20 7e 63 00 28 60 0d fe 04 7e 63 00 22 fb 06 00 20 68 2c 65 00",
        ssb: "01 00 00 98 00 00 00 05 03 11 03 03 05 03 10 03 01 01 00 04 00 11 03 08 05 03 01 03 10 03 01 01 00 03 00 05 03 10 03 01 00 00 01 00 08 03 10 03 01 01 00 04 00 03 03 10 03 01 00 00 07 00 01 03 10 03 01 00 00 17 00 01 03 10 03 01 01 00 02 00 04 03 10 03 02 01 00 02 00 01 00 03 00 11 03 01 10 03 01 01 00 03 00 05 03 10 05 01 01 00 03 00 05 05 10 05 01 00 00 01 00 08 05 10 05 01 01 00 04 00 03 05 10 05 01 00 00 07 00 01 05 10 05 01 00 00 17 00 01 05 10 05 01 01 00 02 00 04 05 00",
        declarations: r#"
VAR_IN_OUT
  idx : INT ;	
  rec : STRUCT 	
   cnt : INT ;	
   arr : ARRAY  [1 .. 4 ] OF STRUCT 	
    aa : INT ;	
    fl : BOOL ;	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
    realv : ARRAY  [0 .. 1 ] OF REAL ;	
    charv : ARRAY  [1 .. 4 ] OF CHAR ;	
    bit8v : ARRAY  [0 .. 7 ] OF BOOL ;	
    bit24v : ARRAY  [0 .. 23 ] OF BOOL ;	
    wordv : ARRAY  [1 .. 2 ] OF WORD ;	
   END_STRUCT ;	
   grid : ARRAY  [1 .. 2, 1 .. 3 ] OF STRUCT 	
    intv : ARRAY  [1 .. 3 ] OF INT ;	
   END_STRUCT ;	
  END_STRUCT ;	
END_VAR
VAR_TEMP
  tint : ARRAY  [1 .. 3 ] OF INT ;	
  treal : ARRAY  [0 .. 1 ] OF REAL ;	
  tchar : ARRAY  [1 .. 4 ] OF CHAR ;	
  tbit8 : ARRAY  [0 .. 7 ] OF BOOL ;	
  tbit24 : ARRAY  [0 .. 23 ] OF BOOL ;	
  tword : ARRAY  [1 .. 2 ] OF WORD ;	
END_VAR
"#,
        source: r#"FUNCTION_BLOCK FB9908
VAR_IN_OUT
  idx : INT;
  rec : STRUCT
    cnt : INT;
    arr : ARRAY[1..4] OF STRUCT
      aa : INT;
      fl : BOOL;
      intv : ARRAY[1..3] OF INT;
      realv : ARRAY[0..1] OF REAL;
      charv : ARRAY[1..4] OF CHAR;
      bit8v : ARRAY[0..7] OF BOOL;
      bit24v : ARRAY[0..23] OF BOOL;
      wordv : ARRAY[1..2] OF WORD;
    END_STRUCT;
    grid : ARRAY[1..2, 1..3] OF STRUCT
      intv : ARRAY[1..3] OF INT;
    END_STRUCT;
  END_STRUCT;
END_VAR
VAR_TEMP
  tint : ARRAY[1..3] OF INT;
  treal : ARRAY[0..1] OF REAL;
  tchar : ARRAY[1..4] OF CHAR;
  tbit8 : ARRAY[0..7] OF BOOL;
  tbit24 : ARRAY[0..23] OF BOOL;
  tword : ARRAY[1..2] OF WORD;
END_VAR
BEGIN
  rec.grid[idx, 2].intv := tint;
END_FUNCTION_BLOCK
"#,
    },
];
