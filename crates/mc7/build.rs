//! `src/sysif.txt` (the Standard Library's SFC and SFB interfaces, written by
//! `tools/gen_sysif.py` from a STEP 7 installation) is not in the repository:
//! where it is missing the table is empty, and stubs of system blocks keep the
//! positional names STEP 7's own STL prints (`IN0`, `OUT5`). A build without
//! it warns; `SCLBENCH_REQUIRE_SYSIF=1` refuses the empty table for gates and
//! acceptance runs.

use std::io::ErrorKind;
use std::{env, fs, path::Path};

const MISSING: &str = "crates/mc7/src/sysif.txt is missing, so the Standard Library interface table is empty and SFC/SFB stubs keep positional names; generate it with `python3 -I tools/gen_sysif.py BIN STDLIB crates/mc7/src/sysif.txt` or copy it from the main checkout";

fn main() {
    let source = Path::new("src/sysif.txt");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-env-changed=SCLBENCH_REQUIRE_SYSIF");
    let text = match fs::read_to_string(source) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if matches!(env::var("SCLBENCH_REQUIRE_SYSIF").as_deref(), Ok("1")) {
                panic!("{MISSING}");
            }
            println!("cargo:warning={MISSING}");
            String::new()
        }
        Err(err) => panic!("cannot read {}: {err}", source.display()),
    };
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR for a build script");
    fs::write(Path::new(&out).join("sysif.txt"), text).expect("OUT_DIR is writable");
}
