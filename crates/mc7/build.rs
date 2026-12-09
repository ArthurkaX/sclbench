//! `src/sysif.txt` (the Standard Library's SFC and SFB interfaces, written by
//! `tools/gen_sysif.py` from a STEP 7 installation) is not in the repository:
//! where it is missing the table is empty, and stubs of system blocks keep the
//! positional names STEP 7's own STL prints (`IN0`, `OUT5`).

use std::{env, fs, path::Path};

fn main() {
    let source = Path::new("src/sysif.txt");
    println!("cargo:rerun-if-changed={}", source.display());
    let text = fs::read_to_string(source).unwrap_or_default();
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR for a build script");
    fs::write(Path::new(&out).join("sysif.txt"), text).expect("OUT_DIR is writable");
}
